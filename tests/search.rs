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
    w("a/data.zip", &zip(&[("src/kern.rs", "fn main() {}"), ("lies.txt", "x")]));
    w("doc/brief.docx", &zip(&[("word/document.xml", "<w:document><w:p><w:r><w:t>Sehr geehrte Gr</w:t></w:r><w:r><w:t>\u{fc}\u{df}e &amp; Dank</w:t></w:r></w:p></w:document>"), ("word/styles.xml", "<a>Dank</a>")]));
    w("doc/tabelle.xlsx", &zip(&[("xl/sharedStrings.xml", "<sst><si><t>Rechnung</t></si></sst>"), ("xl/worksheets/sheet1.xml", "<worksheet><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\"><v>471199</v></c></worksheet>")]));
    w("doc/blatt.pdf", &pdf("Messprotokoll Motor"));
    w("doc/kaputt.pdf", b"%PDF-1.4\nkein echtes PDF");
    t
}

fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (n, t) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// Smallest valid PDF with one line of text.
fn pdf(text: &str) -> Vec<u8> {
    let stream = format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut at = vec![];
    for (i, o) in objects.iter().enumerate() {
        at.push(out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let xref = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1);
    at.iter().for_each(|a| out += &format!("{a:010} 00000 n \n"));
    out += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", at.len() + 1);
    out.into_bytes()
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
fn excluded() {
    let t = sample();
    let q = |e: &str| Query { content: "todo".into(), exclude: e.into(), ..Default::default() };
    assert_eq!(run(t.path(), t.path(), q("")), set(&["Notes.TXT", "todo.txt"]));
    assert_eq!(run(t.path(), t.path(), q("notes.txt")), set(&["todo.txt"]));
    assert_eq!(run(t.path(), t.path(), q("node_modules\\")), set(&["Notes.TXT"]));
    assert_eq!(run(t.path(), t.path(), q("txt")), set(&[]));
    assert!(Query { exclude: "txt".into(), ..Default::default() }.is_empty());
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
    // Whole words
    assert_eq!(run(t.path(), t.path(), Query { content_word: true, ..q("tod") }), set(&[]));
    assert_eq!(run(t.path(), t.path(), Query { content_word: true, ..q("lib") }), set(&["todo.txt"]));
    // UTF-8, UTF-16 and old Windows encoding
    assert_eq!(run(t.path(), t.path(), q("grüße")), set(&["Notes.TXT", "ansi.txt", "wide.txt", "brief.docx"]));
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
    // A comma separates too, except where it is part of a folder name.
    for d in ["one", "two", "Miller, Ann", "Miller"] {
        std::fs::create_dir_all(t.path().join(d)).unwrap();
    }
    let n = |s: &str| index::parse_roots(&s.replace('~', &p)).map(|v| v.iter().map(|r| r[p.len()..].to_string()).collect::<Vec<_>>());
    for s in ["~\\one,~\\two", "~\\one, ~\\two", "~\\one,,~\\two,", "\"~\\one\",\"~\\two\"", "~\\one; ~\\two"] {
        assert_eq!(n(s).unwrap(), ["\\one", "\\two"], "{s}");
    }
    assert_eq!(n("~\\Miller, Ann").unwrap(), ["\\Miller, Ann"]);
    assert_eq!(n("~\\one, ~\\Miller, Ann, ~\\two").unwrap(), ["\\one", "\\two", "\\Miller, Ann"]);
    assert!(n("~\\one, ~\\missing").is_err());
}

#[test]
fn documents() {
    let t = sample();
    let q = |c: &str| Query { content: c.into(), ..Default::default() };
    assert_eq!(run(t.path(), t.path(), q("grüße & dank")), set(&["brief.docx"]));
    assert_eq!(run(t.path(), t.path(), q("rechnung")), set(&["tabelle.xlsx"]));
    assert_eq!(run(t.path(), t.path(), q("471199")), set(&["tabelle.xlsx"]));
    assert_eq!(run(t.path(), t.path(), q("messprotokoll")), set(&["blatt.pdf"]));
    assert_eq!(run(t.path(), t.path(), Query { no_docs: true, ..q("grüße & dank") }), set(&[]));
    // The same through the search language
    assert_eq!(run(t.path(), t.path(), Query { name: "*.docx inhalt:geehrte".into(), ..Default::default() }), set(&["brief.docx"]));
}

#[test]
fn inside_zip() {
    let t = sample();
    let q = Query { name: "*.rs".into(), ..Default::default() };
    assert_eq!(run(t.path(), t.path(), q.clone()), set(&[]));
    assert_eq!(run(t.path(), t.path(), Query { in_zip: true, ..q }), set(&["data.zip"]));
    // Archive and content both match: still one hit
    assert_eq!(run(t.path(), t.path(), Query { name: "data.zip ODER lies".into(), in_zip: true, ..Default::default() }), set(&["data.zip"]));
}

#[test]
fn without_subfolders() {
    let t = sample();
    let q = Query { name: "*.*".into(), flat: true, ..Default::default() };
    assert_eq!(run(t.path(), t.path(), q.clone()), set(&["empty.txt"]));
    assert_eq!(run(t.path(), &t.path().join("a"), q), set(&["firmware.hex", "data.zip"]));
    let sh = index::scan_with(index::parse_roots(&t.path().to_string_lossy()).unwrap(), true);
    while !sh.is_done() {
        std::thread::yield_now();
    }
    assert_eq!(sh.index.read().unwrap().dirs.len(), 1);
    assert!(!sh.covers(&sh.roots));
}

#[test]
fn hidden_files() {
    let t = sample();
    let hide = |p: &str| assert!(std::process::Command::new("attrib").arg("+h").arg(t.path().join(p)).status().unwrap().success());
    hide("empty.txt");
    hide("a");
    let q = Query { name: "*.txt".into(), hide_hidden: true, ..Default::default() };
    assert_eq!(run(t.path(), t.path(), q), set(&["other.txt", "todo.txt"]));
    assert_eq!(run(t.path(), t.path(), Query { name: "ist:versteckt".into(), ..Default::default() }), set(&["a", "empty.txt"]));
}
