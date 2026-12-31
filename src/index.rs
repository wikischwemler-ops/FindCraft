//! File index: every file and folder below the search roots, kept compactly in memory.
//! Built by a parallel directory walk; append-only while it grows, so searches can already run
//! over the part that exists. A copy on disk makes the next program start instant.
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DIR: u8 = 1;
/// Content is only in the cloud (OneDrive …): reading it would start a download.
pub const CLOUD: u8 = 2;
/// Hidden or system file.
pub const HIDDEN: u8 = 4;

/// Properties of a folder that hold for everything below it.
pub const IN_NOISE: u8 = 1;
pub const IN_HIDDEN: u8 = 2;

/// Folders with generated or third-party files that developers usually do not search.
const NOISE: [&str; 9] = [".git", "node_modules", "target", "__pycache__", ".venv", ".vs", ".gradle", ".pio", "$recycle.bin"];

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub dir: u32,
    off: u32,
    len: u16,
    pub flags: u8,
    pub size: u64,
    /// Seconds since 1970 (0 = unknown).
    pub mtime: i64,
    /// Time of creation, like `mtime`.
    pub ctime: i64,
}

/// What a search condition looks at.
pub struct Item<'a> {
    pub name: &'a str,
    pub folder: &'a str,
    pub size: u64,
    pub mtime: i64,
    pub ctime: i64,
    pub flags: u8,
}

impl Item<'_> {
    pub fn is_dir(&self) -> bool {
        self.flags & DIR != 0
    }
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.flags & DIR != 0
    }
}

#[derive(Default)]
pub struct Index {
    pub entries: Vec<Entry>,
    /// Full path of each folder, with `IN_NOISE` and `IN_HIDDEN`.
    pub dirs: Vec<(String, u8)>,
    names: String,
}

impl Index {
    pub fn name(&self, e: &Entry) -> &str {
        let o = e.off as usize;
        &self.names[o..o + e.len as usize]
    }
    pub fn folder(&self, e: &Entry) -> &str {
        &self.dirs[e.dir as usize].0
    }
    pub fn item<'a>(&'a self, e: &Entry) -> Item<'a> {
        Item { name: self.name(e), folder: self.folder(e), size: e.size, mtime: e.mtime, ctime: e.ctime, flags: e.flags }
    }
    pub fn path(&self, e: &Entry) -> String {
        join(self.folder(e), self.name(e))
    }
    /// Adds a folder with its children. Fails only if the names exceed 4 GB.
    fn add(&mut self, path: String, inherit: u8, children: &[Child]) -> bool {
        let dir = self.dirs.len() as u32;
        self.dirs.push((path, inherit));
        for c in children {
            let (Ok(off), Ok(len)) = (u32::try_from(self.names.len()), u16::try_from(c.name.len())) else { return false };
            self.names.push_str(&c.name);
            self.entries.push(Entry { dir, off, len, flags: c.flags, size: c.size, mtime: c.mtime, ctime: c.ctime });
        }
        true
    }
}

/// Extension of a name without the dot; "" if it has none (also for names like ".gitignore").
pub fn extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[i + 1..],
        _ => "",
    }
}

pub fn join(dir: &str, name: &str) -> String {
    let mut s = String::with_capacity(dir.len() + name.len() + 1);
    s.push_str(dir);
    if !dir.ends_with('\\') {
        s.push('\\');
    }
    s.push_str(name);
    s
}

struct Child {
    name: String,
    flags: u8,
    size: u64,
    mtime: i64,
    ctime: i64,
}

/// A folder with `IN_…` and its children.
type Found = (String, u8, Vec<Child>);

/// An index together with its progress; shared between scanner, search and GUI.
pub struct Shared {
    pub roots: Vec<String>,
    /// Only the roots themselves were read, not their subfolders.
    pub shallow: bool,
    pub index: RwLock<Index>,
    /// Folders read but not yet in the index. They go in together a few times per second:
    /// thousands of single writes would keep the window waiting for its turn to read.
    found: Mutex<(Vec<Found>, Option<Instant>)>,
    pub done: AtomicBool,
    pub cancel: AtomicBool,
    /// Folders that could not be read (no permission).
    pub denied: AtomicU64,
    /// Unix time at which the scan started, so later changes count as unseen.
    pub taken: AtomicU64,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Shared {
    fn new(roots: Vec<String>, shallow: bool, taken: u64) -> Self {
        Shared { roots, shallow, index: Default::default(), found: Default::default(), done: false.into(), cancel: false.into(), denied: 0.into(), taken: taken.into() }
    }
    /// Moves the folders found so far into the index.
    fn flush(&self, found: Vec<Found>) {
        crate::pool::calm(false); // the window may wait for this lock
        let mut ix = self.index.write().unwrap();
        for (path, inherit, children) in found {
            if !ix.add(path, inherit, &children) {
                self.cancel.store(true, Relaxed);
                break;
            }
        }
        drop(ix);
        crate::pool::calm(true);
    }
    pub fn is_done(&self) -> bool {
        self.done.load(Relaxed)
    }
    pub fn age(&self) -> u64 {
        now().saturating_sub(self.taken.load(Relaxed))
    }
    /// True if every one of `roots` lies inside this index.
    pub fn covers(&self, roots: &[String]) -> bool {
        !self.shallow && roots.iter().all(|r| in_scope(r, &self.roots))
    }
}

/// Is `path` one of `scope` or below it? (case-insensitive)
pub fn in_scope(path: &str, scope: &[String]) -> bool {
    scope.iter().any(|s| {
        let s = s.trim_end_matches('\\');
        path.get(..s.len()).is_some_and(|p| p.eq_ignore_ascii_case(s) || p.to_lowercase() == s.to_lowercase())
            && matches!(path.as_bytes().get(s.len()), None | Some(b'\\'))
    })
}

/// Splits at ";" and ",". Folder names can contain a comma: what exists as a whole stays whole.
fn split_roots(text: &str) -> Vec<String> {
    let exists = |s: &str| std::path::Path::new(s.trim().trim_matches('"')).is_dir();
    let mut out = vec![];
    for part in text.split(';') {
        let p: Vec<&str> = part.split(',').collect();
        let mut i = 0;
        while i < p.len() {
            // The longest one first; more than a few commas in one name are not expected.
            let to = (i + 2..=p.len().min(i + 6)).rev().find(|&to| exists(&p[i..to].join(","))).unwrap_or(i + 1);
            out.push(p[i..to].join(","));
            i = to;
        }
    }
    out
}

/// "D:; C:\Users" → checked, absolute folders without nested duplicates.
pub fn parse_roots(text: &str) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = Vec::new();
    for part in split_roots(text) {
        let p = part.trim().trim_matches('"').replace('/', "\\");
        if p.is_empty() {
            continue;
        }
        let p = if p.len() == 2 && p.ends_with(':') { p + "\\" } else { p };
        let abs = std::path::absolute(&p).map_err(|e| format!("{p}: {e}"))?;
        if !abs.is_dir() {
            return Err(p);
        }
        let s = abs.to_string_lossy().into_owned();
        v.push(if s.len() > 3 { s.trim_end_matches('\\').to_string() } else { s });
    }
    v.sort_by_key(|s| s.len());
    let mut out: Vec<String> = Vec::new();
    for s in v {
        if !in_scope(&s, &out) {
            out.push(s);
        }
    }
    Ok(out)
}

/// Starts the parallel scan in the background.
pub fn scan(roots: Vec<String>) -> Arc<Shared> {
    scan_with(roots, false)
}

pub fn scan_with(roots: Vec<String>, shallow: bool) -> Arc<Shared> {
    let shared = Arc::new(Shared::new(roots, shallow, now()));
    let sh = shared.clone();
    std::thread::spawn(move || {
        crate::pool::scan().scope(|s| sh.roots.iter().for_each(|r| walk(s, r.clone(), 0, &sh)));
        let rest = std::mem::take(&mut sh.found.lock().unwrap().0);
        sh.flush(rest);
        sh.done.store(true, Relaxed);
    });
    shared
}

fn walk<'s>(s: &rayon::Scope<'s>, path: String, inherit: u8, sh: &'s Shared) {
    if sh.cancel.load(Relaxed) {
        return;
    }
    let Ok(rd) = std::fs::read_dir(&path) else {
        sh.denied.fetch_add(1, Relaxed);
        return;
    };
    let mut children = Vec::new();
    let mut sub = Vec::new();
    for e in rd.flatten() {
        // On Windows both come with the directory listing, without another disk access.
        let (Ok(ft), Ok(m)) = (e.file_type(), e.metadata()) else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        let mut flags = 0;
        if m.is_dir() || is_dir_link(&m) {
            flags |= DIR;
        }
        if is_cloud_only(&m) {
            flags |= CLOUD;
        }
        if attrs(&m) & 6 != 0 {
            flags |= HIDDEN;
        }
        // Links and junctions are listed but not followed (no loops, no duplicates).
        if ft.is_dir() && !ft.is_symlink() {
            let noise = NOISE.iter().any(|n| name.eq_ignore_ascii_case(n)) as u8 * IN_NOISE;
            sub.push((join(&path, &name), inherit | noise | if flags & HIDDEN != 0 { IN_HIDDEN } else { 0 }));
        }
        let unix = |t: io::Result<SystemTime>| t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
        let (mtime, ctime) = (unix(m.modified()), unix(m.created()));
        children.push(Child { name, flags, size: if flags & DIR != 0 { 0 } else { m.len() }, mtime, ctime });
    }
    let ready = {
        let mut f = sh.found.lock().unwrap();
        f.0.push((path, inherit, children));
        // The first ones at once, so the first hits show up without delay.
        let due = f.1.is_none_or(|t| t.elapsed() > Duration::from_millis(25));
        due.then(|| {
            f.1 = Some(Instant::now());
            std::mem::take(&mut f.0)
        })
    };
    if let Some(found) = ready {
        sh.flush(found);
    }
    if sh.shallow {
        return;
    }
    for (p, n) in sub {
        s.spawn(move |s| walk(s, p, n, sh));
    }
}

#[cfg(windows)]
fn attrs(m: &std::fs::Metadata) -> u32 {
    std::os::windows::fs::MetadataExt::file_attributes(m)
}
#[cfg(not(windows))]
fn attrs(_: &std::fs::Metadata) -> u32 {
    0
}
fn is_dir_link(m: &std::fs::Metadata) -> bool {
    attrs(m) & 0x10 != 0
}
fn is_cloud_only(m: &std::fs::Metadata) -> bool {
    // OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS
    attrs(m) & (0x1000 | 0x4_0000 | 0x40_0000) != 0
}

// ---- copy on disk ----

const MAGIC: &[u8; 8] = b"FCIDX\0\0\x02";

pub fn cache_file() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("FindCraft").join("index.bin")
}

fn put_str(w: &mut impl Write, s: &str) -> io::Result<()> {
    w.write_all(&(s.len() as u32).to_le_bytes())?;
    w.write_all(s.as_bytes())
}
fn get<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}
fn bad() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "damaged index")
}
fn get_str(r: &mut impl Read) -> io::Result<String> {
    let n = u32::from_le_bytes(get(r)?) as u64;
    let mut v = Vec::new();
    if r.take(n).read_to_end(&mut v)? as u64 != n {
        return Err(bad());
    }
    String::from_utf8(v).map_err(|_| bad())
}

pub fn save(sh: &Shared, file: &Path) -> io::Result<()> {
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let mut w = BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp)?);
    let ix = sh.index.read().unwrap();
    w.write_all(MAGIC)?;
    w.write_all(&sh.taken.load(Relaxed).to_le_bytes())?;
    w.write_all(&sh.denied.load(Relaxed).to_le_bytes())?;
    w.write_all(&(sh.roots.len() as u32).to_le_bytes())?;
    for r in &sh.roots {
        put_str(&mut w, r)?;
    }
    w.write_all(&(ix.dirs.len() as u32).to_le_bytes())?;
    for (p, n) in &ix.dirs {
        put_str(&mut w, p)?;
        w.write_all(&[*n])?;
    }
    put_str(&mut w, &ix.names)?;
    w.write_all(&(ix.entries.len() as u32).to_le_bytes())?;
    for e in &ix.entries {
        w.write_all(&e.dir.to_le_bytes())?;
        w.write_all(&e.len.to_le_bytes())?;
        w.write_all(&[e.flags])?;
        w.write_all(&e.size.to_le_bytes())?;
        w.write_all(&e.mtime.to_le_bytes())?;
        w.write_all(&e.ctime.to_le_bytes())?;
    }
    drop(ix);
    w.into_inner().map_err(|e| e.into_error())?;
    std::fs::rename(&tmp, file)
}

pub fn load(file: &Path) -> io::Result<Shared> {
    let mut r = BufReader::with_capacity(1 << 20, std::fs::File::open(file)?);
    if &get::<8>(&mut r)? != MAGIC {
        return Err(bad());
    }
    let taken = u64::from_le_bytes(get(&mut r)?);
    let denied = u64::from_le_bytes(get(&mut r)?);
    let mut roots = Vec::new();
    for _ in 0..u32::from_le_bytes(get(&mut r)?) {
        roots.push(get_str(&mut r)?);
    }
    let mut ix = Index::default();
    for _ in 0..u32::from_le_bytes(get(&mut r)?) {
        let p = get_str(&mut r)?;
        ix.dirs.push((p, get::<1>(&mut r)?[0]));
    }
    ix.names = get_str(&mut r)?;
    let mut off = 0usize;
    for _ in 0..u32::from_le_bytes(get(&mut r)?) {
        let b: [u8; 31] = get(&mut r)?;
        let dir = u32::from_le_bytes(b[0..4].try_into().unwrap());
        let len = u16::from_le_bytes(b[4..6].try_into().unwrap());
        let e = Entry { dir, off: off as u32, len, flags: b[6], size: u64::from_le_bytes(b[7..15].try_into().unwrap()), mtime: i64::from_le_bytes(b[15..23].try_into().unwrap()), ctime: i64::from_le_bytes(b[23..31].try_into().unwrap()) };
        if dir as usize >= ix.dirs.len() || ix.names.get(off..off + len as usize).is_none() {
            return Err(bad());
        }
        off += len as usize;
        ix.entries.push(e);
    }
    let sh = Shared::new(roots, false, taken);
    sh.denied.store(denied, Relaxed);
    *sh.index.write().unwrap() = ix;
    sh.done.store(true, Relaxed);
    Ok(sh)
}
