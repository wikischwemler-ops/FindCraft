//! Command line version of FindCraft.
use clap::Parser;
use findcraft::{index, query::*, search};
use std::io::Write;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

/// Very fast file search: names and contents. Example: findc "*.hex" D:\workspace
#[derive(Parser)]
#[command(name = "findc", version, about)]
struct Args {
    /// Search as in the window: *.hex;*.bin  size:>1MB  date:week  kind:picture  a OR b  NOT c; with -r a regular expression
    name: String,
    /// Folders or drives (default: current folder)
    roots: Vec<String>,
    /// NAME is a regular expression
    #[arg(short, long)]
    regex: bool,
    /// Only files that contain this text
    #[arg(short, long, default_value = "")]
    content: String,
    /// The content pattern is a regular expression
    #[arg(short = 'e', long)]
    content_regex: bool,
    /// Only these file extensions, e.g. "c;h;hex"
    #[arg(short = 't', long = "type", default_value = "")]
    types: String,
    /// Leave out files, extensions or folders, e.g. "*.log;map;build/"
    #[arg(short = 'E', long, default_value = "")]
    exclude: String,
    /// Match upper/lower case exactly
    #[arg(short = 's', long)]
    case: bool,
    /// Match whole words only
    #[arg(short, long)]
    word: bool,
    /// Match NAME against the whole path
    #[arg(short, long)]
    path: bool,
    /// Also search binary files
    #[arg(short, long)]
    binary: bool,
    /// Skip .git, node_modules, target and similar folders
    #[arg(short = 'x', long)]
    skip_dev: bool,
    /// Changed: today, week, 7d, 2026-12, ">2026-01-01", 2025..2026
    #[arg(short, long, default_value = "")]
    date: String,
    /// Size: ">10MB", 1MB..5MB, empty, tiny, small, medium, large, huge
    #[arg(short = 'S', long, default_value = "", allow_hyphen_values = true)]
    size: String,
    /// Without subfolders
    #[arg(long)]
    flat: bool,
    /// Without hidden files and folders
    #[arg(long)]
    no_hidden: bool,
    /// Also names inside ZIP archives
    #[arg(short, long)]
    zip: bool,
    /// Do not read Office and PDF files
    #[arg(long)]
    no_docs: bool,
    /// Only print the number of hits and the time
    #[arg(long)]
    stats: bool,
}

fn main() {
    let a = Args::parse();
    let fail = |e: String| -> ! {
        eprintln!("findc: {e}");
        std::process::exit(2)
    };
    let roots = if a.roots.is_empty() { ".".into() } else { a.roots.join(";") };
    let roots = index::parse_roots(&roots).unwrap_or_else(|e| fail(format!("folder not found: {e}")));
    // Damaged PDF files are counted, not reported one by one.
    std::panic::set_hook(Box::new(|_| {}));
    let q = Query { name: a.name, name_regex: a.regex, name_case: a.case, name_word: a.word, content_word: a.word, full_path: a.path, content: a.content, content_regex: a.content_regex, content_case: a.case, binary: a.binary, skip_noise: a.skip_dev, types: a.types, exclude: a.exclude, date: a.date, size: a.size, flat: a.flat, hide_hidden: a.no_hidden, in_zip: a.zip, no_docs: a.no_docs, scope: roots.clone(), ..Default::default() };
    let t = Instant::now();
    let sh = index::scan_with(roots, a.flat);
    let s = search::start(sh.clone(), &q, || {}).unwrap_or_else(|e| fail(e));
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut n = 0u64;
    for hits in s.rx.iter() {
        let ix = sh.index.read().unwrap();
        for h in hits {
            n += 1;
            if a.stats {
                continue;
            }
            let p = ix.path(&ix.entries[h.entry as usize]);
            let r = if h.lines.is_empty() { writeln!(out, "{p}") } else { h.lines.iter().try_for_each(|l| writeln!(out, "{p}:{}: {}", l.number, l.text)) };
            if r.is_err() {
                return; // reader closed the pipe
            }
        }
    }
    let _ = out.flush();
    if a.stats {
        let st = &s.stats;
        let total = sh.index.read().unwrap().entries.len();
        println!(
            "{n} hits, {total} entries, {} files / {:.1} MB read, {} binary, {} unreadable, {} folders denied, {:.2} s",
            st.files_read.load(Relaxed), st.bytes_read.load(Relaxed) as f64 / 1e6, st.binary.load(Relaxed), st.unreadable.load(Relaxed), sh.denied.load(Relaxed), t.elapsed().as_secs_f64()
        );
    }
    std::process::exit(if n > 0 { 0 } else { 1 });
}
