//! Text of Office, OpenDocument, e-book and PDF files, and the file lists of ZIP archives.
use std::io::{self, Read};
use std::path::Path;

const MAX_PDF: u64 = 200 << 20;
const MAX_PART: u64 = 256 << 20;

fn other(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

pub fn is_document(ext: &str) -> bool {
    ["docx", "docm", "xlsx", "xlsm", "pptx", "pptm", "odt", "ods", "odp", "epub", "pdf"].iter().any(|e| e.eq_ignore_ascii_case(ext))
}

/// Text of a document, one line per paragraph, cell or slide text.
pub fn text(path: &str, ext: &str) -> io::Result<String> {
    if ext.eq_ignore_ascii_case("pdf") {
        if std::fs::metadata(path)?.len() > MAX_PDF {
            return Err(other("too large"));
        }
        // The PDF library panics on some damaged files; that must only skip the file.
        return std::panic::catch_unwind(|| pdf_extract::extract_text(Path::new(path))).map_err(|_| other("damaged PDF"))?.map_err(other);
    }
    let mut zip = zip::ZipArchive::new(io::BufReader::new(std::fs::File::open(path)?)).map_err(other)?;
    let mut names: Vec<String> = zip.file_names().filter(|n| is_text_part(n)).map(str::to_string).collect();
    names.sort_by_key(|n| (n.len(), n.clone())); // slide2 before slide10
    let mut out = String::new();
    for n in names {
        let mut b = Vec::new();
        zip.by_name(&n).map_err(other)?.take(MAX_PART).read_to_end(&mut b)?;
        xml_text(&String::from_utf8_lossy(&b), &mut out);
        out.push('\n');
    }
    Ok(out)
}

fn is_text_part(n: &str) -> bool {
    let xml = n.ends_with(".xml");
    (xml && n.starts_with("word/") && ["document", "header", "footer", "footnotes", "endnotes", "comments"].iter().any(|p| n[5..].starts_with(p)))
        || (xml && (n.starts_with("ppt/slides/slide") || n.starts_with("ppt/notesSlides/notes")))
        || n == "xl/sharedStrings.xml"
        || (xml && n.starts_with("xl/worksheets/sheet"))
        || n == "content.xml"
        || n.ends_with(".xhtml")
        || n.ends_with(".html")
}

/// Removes the tags. Ends of paragraphs and cells become line breaks.
fn xml_text(x: &str, out: &mut String) {
    let sheet = x.contains("<worksheet");
    let mut rest = x;
    // Numbers of cells with t="s" only point into sharedStrings.xml.
    let mut skip = sheet;
    while let Some(a) = rest.find('<') {
        if !skip {
            unescape(&rest[..a], out);
        }
        let Some(b) = rest[a..].find('>') else { return };
        let tag = &rest[a + 1..a + b];
        rest = &rest[a + b + 1..];
        let name = tag.split([' ', '/', '\t', '\n', '\r']).find(|s| !s.is_empty()).unwrap_or("");
        let local = name.rsplit(':').next().unwrap_or("");
        let closing = tag.starts_with('/');
        let empty = tag.ends_with('/');
        if sheet {
            match local {
                "c" if closing || empty => skip = true,
                "c" => skip = tag.contains("t=\"s\""),
                "f" if !skip || closing => skip = !closing, // formulas are not shown text
                _ => {}
            }
        }
        match local {
            "p" | "si" | "c" | "h" | "h1" | "h2" | "h3" | "h4" | "li" | "td" | "div" | "tr" if closing => {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            "br" | "line-break" => out.push('\n'),
            "tab" | "s" if empty => out.push(' '),
            "style" | "script" if !closing && !empty => {
                if let Some(e) = rest.find(&format!("</{name}")) {
                    rest = &rest[e..];
                }
            }
            _ => {}
        }
    }
}

fn unescape(s: &str, out: &mut String) {
    let mut rest = s;
    while let Some(a) = rest.find('&') {
        out.push_str(&rest[..a]);
        rest = &rest[a..];
        let Some(b) = rest.find(';').filter(|b| *b < 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let e = &rest[1..b];
        let num = e.strip_prefix("#x").map(|h| u32::from_str_radix(h, 16)).or_else(|| e.strip_prefix('#').map(str::parse));
        match (e, num) {
            ("amp", _) => out.push('&'),
            ("lt", _) => out.push('<'),
            ("gt", _) => out.push('>'),
            ("quot", _) => out.push('"'),
            ("apos", _) => out.push('\''),
            ("nbsp", _) => out.push(' '),
            (_, Some(Ok(n))) => out.push(char::from_u32(n).unwrap_or('\u{fffd}')),
            _ => out.push_str(&rest[..=b]),
        }
        rest = &rest[b + 1..];
    }
    out.push_str(rest);
}

pub struct Member {
    /// Path inside the archive with backslashes.
    pub path: String,
    pub dir: bool,
    pub size: u64,
    pub mtime: i64,
}

/// Files in a ZIP archive; only its table of contents is read.
pub fn zip_list(path: &str) -> io::Result<Vec<Member>> {
    use chrono::{Local, NaiveDate, TimeZone};
    let mut zip = zip::ZipArchive::new(io::BufReader::new(std::fs::File::open(path)?)).map_err(other)?;
    let mut v = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let f = zip.by_index_raw(i).map_err(other)?;
        let mtime = f
            .last_modified()
            .and_then(|d| NaiveDate::from_ymd_opt(d.year() as i32, d.month() as u32, d.day() as u32)?.and_hms_opt(d.hour() as u32, d.minute() as u32, d.second() as u32))
            .and_then(|d| Local.from_local_datetime(&d).earliest())
            .map_or(0, |d| d.timestamp());
        v.push(Member { path: f.name().trim_end_matches('/').replace('/', "\\"), dir: f.is_dir(), size: f.size(), mtime });
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_become_text() {
        let mut s = String::new();
        xml_text("<w:p><w:r><w:t>Rech</w:t></w:r><w:r><w:t>nung &amp; &#220;bersicht</w:t></w:r></w:p><w:p><w:t>zwei</w:t></w:p>", &mut s);
        assert_eq!(s, "Rechnung & Übersicht\nzwei\n");
        let mut s = String::new();
        xml_text(r#"<worksheet><row><c r="A1" t="s"><v>7</v></c><c r="B1"><f>SUM(A1)</f><v>4711</v></c><c r="C1" t="inlineStr"><is><t>direkt</t></is></c></row></worksheet>"#, &mut s);
        assert_eq!(s.split_whitespace().collect::<Vec<_>>(), ["4711", "direkt"]);
    }
}
