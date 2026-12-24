use findcraft::{index, query::*, search};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

fn sample() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let w = |p: &str, b: &[u8]| {
        let f = t.path().join(p);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, b).unwrap();
    };
    w("a/firmware.hex", b":10000000AABB\r\n:00000001FF\r\n");
    w("a/b/Notes.TXT", "Grüße aus UTF-8\nzweite Zeile TODO: x\n".as_bytes());
    w("a/b/ansi.txt", b"Gr\xfc\xdfe aus ANSI\r\n");
    let mut u16le = vec![0xFF, 0xFE];
    u16le.extend("Grüße aus UTF-16\r\n".encode_utf16().flat_map(u16::to_le_bytes));
    w("a/b/wide.txt", &u16le);
    w("node_modules/lib/todo.txt", b"TODO: lib\n");
    w("bin/data.bin", b"\0\x01\x02TODO: bin\0");
    w("ab/other.txt", b"nothing\n");
    w("empty.txt", b"");
    t
}

fn run(root: &Path, scope: &Path, q: Query) -> BTreeSet<String> {
    let sh = index::scan(index::parse_roots(&root.to_string_lossy()).unwrap());
    let scope = index::parse_roots(&scope.to_string_lossy()).unwrap();
    let s = search::start(sh.clone(), &Query { scope, ..q }, || {}).unwrap();
    let hits: Vec<_> = s.rx.iter().flatten().collect();
    let ix = sh.index.read().unwrap();
    let set: BTreeSet<String> = hits.iter().map(|h| ix.name(&ix.entries[h.entry as usize]).to_string()).collect();
    assert_eq!(set.len(), hits.len(), "no duplicates");
    set
}

fn set(v: &[&str]) -> BTreeSet<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn names() {
    let t = sample();
    let q = |n: &str| Query { name: n.into(), ..Default::default() };
    assert_eq!(run(t.path(), t.path(), q("*.hex")), set(&["firmware.hex"]));
    assert_eq!(run(t.path(), t.path(), q("notes")), set(&["Notes.TXT"]));
    assert_eq!(run(t.path(), t.path(), Query { name_case: true, ..q("notes") }), set(&[]));
    assert_eq!(run(t.path(), t.path(), Query { kind: Kind::Folders, ..q("a*") }), set(&["a", "ab"]));
    assert_eq!(run(t.path(), t.path(), Query { full_path: true, name_regex: true, ..q(r"\\a\\b\\.*txt$") }), set(&["Notes.TXT", "ansi.txt", "wide.txt"]));
}

#[test]
fn types() {
    let t = sample();
    let q = Query { types: "HEX; bin".into(), ..Default::default() };
    assert_eq!(run(t.path(), t.path(), q), set(&["firmware.hex", "data.bin"]));
}

#[test]
fn scope_is_a_folder_not_a_prefix() {
    let t = sample();
    let got = run(t.path(), &t.path().join("a"), Query { name: "*.txt".into(), ..Default::default() });
    assert_eq!(got, set(&["Notes.TXT", "ansi.txt", "wide.txt"]));
}

#[test]
fn contents() {
    let t = sample();
    let q = |c: &str| Query { content: c.into(), ..Default::default() };
    assert_eq!(run(t.path(), t.path(), q("todo")), set(&["Notes.TXT", "todo.txt"]));
    assert_eq!(run(t.path(), t.path(), Query { binary: true, ..q("TODO") }), set(&["Notes.TXT", "todo.txt", "data.bin"]));
    assert_eq!(run(t.path(), t.path(), Query { skip_noise: true, ..q("TODO") }), set(&["Notes.TXT"]));
    assert_eq!(run(t.path(), t.path(), Query { content_regex: true, ..q(r"^:[0-9A-F]+$") }), set(&["firmware.hex"]));
    // UTF-8, UTF-16 and old Windows encoding
    assert_eq!(run(t.path(), t.path(), q("grüße")), set(&["Notes.TXT", "ansi.txt", "wide.txt"]));
    assert_eq!(run(t.path(), t.path(), Query { name: "*.hex".into(), ..q("todo") }), set(&[]));
}

#[test]
fn match_positions() {
    let t = sample();
    let sh = index::scan(index::parse_roots(&t.path().to_string_lossy()).unwrap());
    let q = Query { name: "ansi.txt".into(), content: "ße".into(), scope: sh.roots.clone(), ..Default::default() };
    let s = search::start(sh, &q, || {}).unwrap();
    let h: Vec<_> = s.rx.iter().flatten().collect();
    let l = &h[0].lines[0];
    assert_eq!((l.number, l.text.as_str()), (1, "Grüße aus ANSI"));
    assert_eq!(&l.text[l.spans[0].0..l.spans[0].1], "ße");
}

#[test]
fn index_survives_saving() {
    let t = sample();
    let sh = index::scan(index::parse_roots(&t.path().to_string_lossy()).unwrap());
    while !sh.is_done() {
        std::thread::yield_now();
    }
    let f = t.path().join("index.bin");
    index::save(&sh, &f).unwrap();
    let b = index::load(&f).unwrap();
    let list = |s: &index::Shared| {
        let ix = s.index.read().unwrap();
        ix.entries.iter().map(|e| (ix.path(e), e.size, e.mtime, e.flags)).collect::<Vec<_>>()
    };
    assert_eq!(list(&sh), list(&b));
    assert_eq!(sh.roots, b.roots);
    let bytes = fs::read(&f).unwrap();
    fs::write(&f, &bytes[..bytes.len() / 2]).unwrap();
    assert!(index::load(&f).is_err());
}

#[test]
fn roots() {
    let t = sample();
    let p = t.path().to_string_lossy().into_owned();
    assert_eq!(index::parse_roots(&format!("{p}\\a;{p}; {p}\\")).unwrap().len(), 1);
    assert!(index::parse_roots(&format!("{p}\\missing")).is_err());
}
