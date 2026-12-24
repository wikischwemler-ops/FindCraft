//! Runs a query over an index (also while the index still grows) and streams the hits.
use crate::index::{extension, in_scope, Entry, Index, Shared, CLOUD};
use crate::query::{Kind, Query};
use grep_matcher::{LineTerminator, Matcher};
use grep_regex::RegexMatcher;
use grep_searcher::{BinaryDetection, Encoding, Searcher, SearcherBuilder, Sink, SinkFinish, SinkMatch};
use rayon::prelude::*;
use regex::Regex;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Lines kept per file for the preview; further ones are only counted.
pub const MAX_LINES: usize = 200;
const MAX_COUNT: u64 = 100_000;
const MAX_LINE_CHARS: usize = 300;

#[derive(Debug, Clone)]
pub struct Line {
    pub number: u64,
    pub text: String,
    /// Byte ranges of the matches inside `text`.
    pub spans: Vec<(usize, usize)>,
}

#[derive(Debug, Clone)]
pub struct Hit {
    /// Position in `Index::entries`.
    pub entry: u32,
    /// Number of matching lines (0 for a pure name search).
    pub count: u64,
    pub lines: Vec<Line>,
}

#[derive(Default)]
pub struct Stats {
    pub files_read: AtomicU64,
    pub bytes_read: AtomicU64,
    pub binary: AtomicU64,
    pub unreadable: AtomicU64,
    pub cloud: AtomicU64,
    pub millis: AtomicU64,
}

pub struct Search {
    pub rx: Receiver<Vec<Hit>>,
    pub stats: Arc<Stats>,
    pub done: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

impl Search {
    pub fn cancel(&self) {
        self.cancel.store(true, Relaxed);
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Starts the search. `wake` is called when new hits are there and at the end.
pub fn start(shared: Arc<Shared>, q: &Query, wake: impl Fn() + Send + Sync + 'static) -> Result<Search, String> {
    let names = q.name_matcher()?;
    let content = q.content_matcher()?;
    let types = q.type_list();
    let q = q.clone();
    let (tx, rx) = channel();
    let s = Search { rx, stats: Default::default(), done: Default::default(), cancel: Default::default() };
    let (stats, done, cancel) = (s.stats.clone(), s.done.clone(), s.cancel.clone());
    std::thread::spawn(move || {
        let t = Instant::now();
        Run { shared, q, types, names, content, stats: stats.clone(), cancel, tx, wake: &wake }.run();
        stats.millis.store(t.elapsed().as_millis() as u64, Relaxed);
        done.store(true, Relaxed);
        wake();
    });
    Ok(s)
}

struct Run<'a> {
    shared: Arc<Shared>,
    q: Query,
    types: Vec<String>,
    names: Option<Regex>,
    content: Option<RegexMatcher>,
    stats: Arc<Stats>,
    cancel: Arc<AtomicBool>,
    tx: Sender<Vec<Hit>>,
    wake: &'a (dyn Fn() + Sync),
}

impl Run<'_> {
    fn run(self) {
        // Everything inside the index's own roots? Then the folder check is not needed.
        let scoped = !self.shared.roots.iter().all(|r| in_scope(r, &self.q.scope));
        let mut pos = 0;
        while !self.cancel.load(Relaxed) {
            // Read "done" first: entries added before it are then certainly seen below.
            let done = self.shared.is_done();
            let ix = self.shared.index.read().unwrap();
            let end = ix.entries.len().min(pos + 200_000);
            let last = done && end == ix.entries.len();
            let found: Vec<u32> = ix.entries[pos..end]
                .par_iter()
                .enumerate()
                .with_min_len(4096)
                .map_init(|| (self.names.clone(), String::new()), |(re, buf), (i, e)| self.accept(&ix, e, re.as_ref(), scoped, buf).then_some((pos + i) as u32))
                .flatten()
                .collect();
            pos = end;
            if self.content.is_some() {
                let files: Vec<(u32, String)> = found.iter().map(|&i| (i, ix.path(&ix.entries[i as usize]))).collect();
                drop(ix);
                self.contents(&files);
            } else {
                drop(ix);
                if !found.is_empty() {
                    let _ = self.tx.send(found.into_iter().map(|entry| Hit { entry, count: 0, lines: vec![] }).collect());
                    (self.wake)();
                }
            }
            if last {
                break;
            }
            if !done {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    fn is_type(&self, ext: &str) -> bool {
        self.types.iter().any(|t| t.eq_ignore_ascii_case(ext) || (!ext.is_ascii() && *t == ext.to_lowercase()))
    }

    fn accept(&self, ix: &Index, e: &Entry, re: Option<&Regex>, scoped: bool, buf: &mut String) -> bool {
        match self.q.kind {
            Kind::Files if e.is_dir() => return false,
            Kind::Folders if !e.is_dir() => return false,
            _ => {}
        }
        if self.content.is_some() && e.is_dir() {
            return false;
        }
        let name = ix.name(e);
        if !self.types.is_empty() && (e.is_dir() || !self.is_type(extension(name))) {
            return false;
        }
        let ok = match re {
            None => true,
            Some(re) if self.q.full_path => {
                let d = ix.folder(e);
                buf.clear();
                buf.push_str(d);
                if !d.ends_with('\\') {
                    buf.push('\\');
                }
                buf.push_str(name);
                re.is_match(buf)
            }
            Some(re) => re.is_match(name),
        };
        if !ok || (self.q.skip_noise && ix.dirs[e.dir as usize].1) || (scoped && !in_scope(ix.folder(e), &self.q.scope)) {
            return false;
        }
        if self.content.is_some() {
            if e.flags & CLOUD != 0 {
                self.stats.cloud.fetch_add(1, Relaxed);
                return false;
            }
            return e.size > 0;
        }
        true
    }

    fn contents(&self, files: &[(u32, String)]) {
        let matcher = self.content.as_ref().unwrap();
        let build = |enc: Option<&str>| {
            SearcherBuilder::new()
                .line_terminator(LineTerminator::crlf())
                .line_number(true)
                .heap_limit(Some(64 << 20))
                .binary_detection(if self.q.binary { BinaryDetection::convert(0) } else { BinaryDetection::quit(0) })
                .encoding(enc.and_then(|e| Encoding::new(e).ok()))
                .build()
        };
        // Umlauts in old Windows (ANSI) files are other bytes than in UTF-8: try those files again.
        let ansi = !self.q.content.is_ascii();
        files.par_iter().with_max_len(1).for_each_init(
            || (matcher.clone(), build(None), build(Some("windows-1252"))),
            |(m, utf8, latin), (entry, path)| {
                if self.cancel.load(Relaxed) {
                    return;
                }
                self.stats.files_read.fetch_add(1, Relaxed);
                let mut got = self.one(m, utf8, path, true);
                if ansi && matches!(&got, Ok(c) if c.count == 0 && !c.binary) {
                    got = self.one(m, latin, path, false);
                }
                match got {
                    Ok(c) => {
                        if c.binary && c.count == 0 {
                            self.stats.binary.fetch_add(1, Relaxed);
                        }
                        if c.count > 0 {
                            let _ = self.tx.send(vec![Hit { entry: *entry, count: c.count, lines: c.lines }]);
                            (self.wake)();
                        }
                    }
                    Err(_) if self.cancel.load(Relaxed) => {}
                    Err(_) => {
                        self.stats.unreadable.fetch_add(1, Relaxed);
                    }
                }
            },
        );
    }

    fn one<'m>(&self, m: &'m RegexMatcher, s: &mut Searcher, path: &str, count_bytes: bool) -> io::Result<Collect<'m>> {
        let file = std::fs::File::open(path)?;
        let mut c = Collect { m, lines: vec![], count: 0, binary: false };
        s.search_reader(m, Input { file, cancel: &self.cancel, bytes: count_bytes.then_some(&self.stats.bytes_read) }, &mut c)?;
        Ok(c)
    }
}

/// File reader that stops on cancel and counts the bytes.
struct Input<'a> {
    file: std::fs::File,
    cancel: &'a AtomicBool,
    bytes: Option<&'a AtomicU64>,
}

impl Read for Input<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        let n = self.file.read(buf)?;
        if let Some(b) = self.bytes {
            b.fetch_add(n as u64, Relaxed);
        }
        Ok(n)
    }
}

struct Collect<'m> {
    m: &'m RegexMatcher,
    lines: Vec<Line>,
    count: u64,
    binary: bool,
}

impl Sink for Collect<'_> {
    type Error = io::Error;

    fn matched(&mut self, _: &Searcher, mat: &SinkMatch<'_>) -> io::Result<bool> {
        self.count += 1;
        if self.lines.len() < MAX_LINES {
            let mut spans = Vec::new();
            let bytes = mat.bytes();
            let _ = self.m.find_iter(bytes, |f| {
                spans.push((f.start(), f.end()));
                spans.len() < 50
            });
            self.lines.push(clip(bytes, &spans, mat.line_number().unwrap_or(0)));
        }
        Ok(self.count < MAX_COUNT)
    }

    fn finish(&mut self, _: &Searcher, f: &SinkFinish) -> io::Result<()> {
        self.binary = f.binary_byte_offset().is_some();
        Ok(())
    }
}

/// Cuts a line to a readable length around its first match and makes it valid text.
fn clip(bytes: &[u8], spans: &[(usize, usize)], number: u64) -> Line {
    let first = spans.first().map_or(0, |s| s.0);
    let mut from = if first > 80 { first - 60 } else { 0 };
    let mut to = (from + MAX_LINE_CHARS).min(bytes.len());
    // Do not cut inside a UTF-8 character.
    while from < bytes.len() && bytes[from] & 0xC0 == 0x80 {
        from += 1;
    }
    while to < bytes.len() && to > from && bytes[to] & 0xC0 == 0x80 {
        to -= 1;
    }
    let mut text = String::new();
    let mut out = Vec::new();
    if from > 0 {
        text.push('…');
    }
    let push = |text: &mut String, a: usize, b: usize| {
        for ch in String::from_utf8_lossy(&bytes[a..b]).chars() {
            match ch {
                '\t' => text.push_str("    "),
                '\r' | '\n' => {}
                c if c.is_control() => text.push('·'),
                c => text.push(c),
            }
        }
    };
    let mut at = from;
    for &(a, b) in spans {
        let (a, b) = (a.max(at), b.min(to));
        if a >= b {
            continue;
        }
        push(&mut text, at, a);
        let start = text.len();
        push(&mut text, a, b);
        out.push((start, text.len()));
        at = b;
    }
    push(&mut text, at, to);
    if to < bytes.len() && bytes[to..].iter().any(|b| !b.is_ascii_whitespace()) {
        text.push('…');
    }
    Line { number, text, spans: out }
}
