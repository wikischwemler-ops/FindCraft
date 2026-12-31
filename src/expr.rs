//! The search language, modelled on the search box of Windows Explorer:
//! `*.hex größe:>1MB datum:woche NICHT backup`. German and English words both work.
use crate::index::{extension, Item, HIDDEN};
use chrono::{Datelike, Days, Local, Months, NaiveDate, TimeZone};
use regex::{Regex, RegexBuilder};

/// Half-open range [from, to).
pub type Range = (i64, i64);

#[derive(Clone, Debug)]
pub enum Expr {
    All,
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Not(Box<Expr>),
    Name(Regex),
    Path(Regex),
    Folder(Regex),
    Ext(Vec<String>),
    Size(Range),
    Modified(Range),
    Created(Range),
    Kind(Group),
    IsDir(bool),
    Hidden(bool),
}

impl Expr {
    pub fn matches(&self, it: &Item, buf: &mut String) -> bool {
        match self {
            Expr::All => true,
            Expr::And(v) => v.iter().all(|e| e.matches(it, buf)),
            Expr::Or(v) => v.iter().any(|e| e.matches(it, buf)),
            Expr::Not(e) => !e.matches(it, buf),
            Expr::Name(r) => r.is_match(it.name),
            Expr::Path(r) => {
                buf.clear();
                buf.push_str(it.folder);
                if !it.folder.ends_with('\\') {
                    buf.push('\\');
                }
                buf.push_str(it.name);
                r.is_match(buf)
            }
            Expr::Folder(r) => r.is_match(it.folder),
            Expr::Ext(v) => !it.is_dir() && has_ext(it.name, v),
            Expr::Size(r) => !it.is_dir() && within(it.size.min(i64::MAX as u64) as i64, *r),
            Expr::Modified(r) => it.mtime != 0 && within(it.mtime, *r),
            Expr::Created(r) => it.ctime != 0 && within(it.ctime, *r),
            Expr::Kind(g) => {
                if *g == Group::Folder {
                    it.is_dir()
                } else {
                    !it.is_dir() && g.extensions().iter().any(|e| e.eq_ignore_ascii_case(extension(it.name)))
                }
            }
            Expr::IsDir(d) => it.is_dir() == *d,
            Expr::Hidden(h) => (it.flags & HIDDEN != 0) == *h,
        }
    }

    /// Joins conditions; comparing numbers comes before text patterns.
    pub fn and(v: Vec<Expr>) -> Expr {
        let mut v: Vec<Expr> = v.into_iter().filter(|e| !matches!(e, Expr::All)).collect();
        v.sort_by_key(Expr::cost);
        match v.len() {
            0 => Expr::All,
            1 => v.pop().unwrap(),
            _ => Expr::And(v),
        }
    }

    fn cost(&self) -> u32 {
        match self {
            Expr::All | Expr::IsDir(_) | Expr::Hidden(_) | Expr::Size(_) | Expr::Modified(_) | Expr::Created(_) => 0,
            Expr::Ext(_) => 1,
            Expr::Kind(_) => 2,
            Expr::Name(_) => 3,
            Expr::Path(_) | Expr::Folder(_) => 5,
            Expr::Not(e) => e.cost(),
            Expr::And(v) | Expr::Or(v) => v.iter().map(Expr::cost).sum::<u32>() + 1,
        }
    }

    /// The name patterns that a hit must contain, to highlight them.
    pub fn marks(&self, out: &mut Vec<Regex>) {
        match self {
            Expr::Name(r) => out.push(r.clone()),
            Expr::And(v) | Expr::Or(v) => v.iter().for_each(|e| e.marks(out)),
            _ => {}
        }
    }
}

fn within(x: i64, r: Range) -> bool {
    x >= r.0 && x < r.1
}

pub fn has_ext(name: &str, list: &[String]) -> bool {
    let e = extension(name);
    list.iter().any(|t| t.eq_ignore_ascii_case(e) || (!e.is_ascii() && *t == e.to_lowercase()))
}

/// Kinds of files, like "Art" in Explorer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Picture,
    Video,
    Music,
    Document,
    Program,
    Archive,
    Code,
    Mail,
    Folder,
}

/// Search word, further words, German and English label.
pub const GROUPS: [(Group, &[&str], &str, &str); 9] = [
    (Group::Document, &["dokument", "dokumente", "document", "documents", "docs"], "Dokumente", "Documents"),
    (Group::Picture, &["bild", "bilder", "foto", "fotos", "picture", "pictures", "image", "photo"], "Bilder", "Pictures"),
    (Group::Video, &["video", "videos", "film", "filme", "movie"], "Videos", "Videos"),
    (Group::Music, &["musik", "audio", "music"], "Musik und Ton", "Music and sound"),
    (Group::Program, &["programm", "programme", "program", "programs", "app"], "Programme", "Programs"),
    (Group::Archive, &["archiv", "archive", "archives", "zip"], "Archive", "Archives"),
    (Group::Code, &["code", "quellcode", "source"], "Quellcode", "Source code"),
    (Group::Mail, &["mail", "email", "e-mail"], "E-Mail", "E-mail"),
    (Group::Folder, &["ordner", "folder", "folders"], "Ordner", "Folders"),
];

impl Group {
    fn parse(s: &str) -> Option<Group> {
        GROUPS.iter().find(|g| g.1.contains(&s)).map(|g| g.0)
    }
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Group::Picture => &["jpg", "jpeg", "png", "gif", "bmp", "webp", "svg", "tif", "tiff", "heic", "heif", "avif", "ico", "psd", "raw", "cr2", "cr3", "nef", "arw", "dng", "jfif"],
            Group::Video => &["mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "mpg", "mpeg", "flv", "3gp", "mts", "m2ts", "vob", "ogv"],
            Group::Music => &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma", "mid", "midi", "aiff", "aif"],
            Group::Document => &["pdf", "docx", "doc", "docm", "xlsx", "xls", "xlsm", "pptx", "ppt", "pptm", "odt", "ods", "odp", "rtf", "txt", "md", "csv", "epub", "xps", "tex", "one"],
            Group::Program => &["exe", "msi", "bat", "cmd", "ps1", "com", "scr", "msix", "appx", "lnk", "jar", "apk"],
            Group::Archive => &["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "zst", "cab", "iso", "lz4"],
            Group::Code => &["rs", "py", "c", "h", "cpp", "hpp", "cc", "cs", "js", "ts", "jsx", "tsx", "java", "kt", "go", "php", "rb", "swift", "html", "css", "scss", "json", "xml", "yaml", "yml", "toml", "sql", "sh", "ino", "asm", "s", "lua", "vb", "cmake", "xaml"],
            Group::Mail => &["eml", "msg", "pst", "ost", "mbox"],
            Group::Folder => &[],
        }
    }
}

// ---- sizes ----

/// Size classes of Explorer: word(s), range, German and English label.
pub const SIZES: [(&[&str], Range, &str, &str); 7] = [
    (&["leer", "empty"], (0, 1), "Leer (0 KB)", "Empty (0 KB)"),
    (&["winzig", "tiny"], (1, 16 << 10), "Winzig (bis 16 KB)", "Tiny (up to 16 KB)"),
    (&["klein", "small"], (16 << 10, 1 << 20), "Klein (16 KB – 1 MB)", "Small (16 KB – 1 MB)"),
    (&["mittel", "medium"], (1 << 20, 128 << 20), "Mittel (1 – 128 MB)", "Medium (1 – 128 MB)"),
    (&["groß", "gross", "large"], (128 << 20, 1 << 30), "Groß (128 MB – 1 GB)", "Large (128 MB – 1 GB)"),
    (&["riesig", "huge"], (1 << 30, 4 << 30), "Riesig (1 – 4 GB)", "Huge (1 – 4 GB)"),
    (&["gigantisch", "gigantic"], (4 << 30, i64::MAX), "Gigantisch (über 4 GB)", "Gigantic (over 4 GB)"),
];

/// "10MB" → [first, next) where "10MB" alone means 10 up to 11 MB.
fn size_unit(s: &str) -> Option<Range> {
    let s = s.trim().replace(',', ".");
    let at = s.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(s.len());
    let k = match s[at..].trim() {
        "" | "b" | "byte" | "bytes" => 1u64,
        "k" | "kb" => 1 << 10,
        "m" | "mb" => 1 << 20,
        "g" | "gb" => 1 << 30,
        "t" | "tb" => 1 << 40,
        _ => return None,
    } as f64;
    let n: f64 = s[..at].parse().ok()?;
    let v = (n * k) as i64;
    Some((v, v.saturating_add(k as i64)))
}

pub fn parse_size(s: &str) -> Option<Range> {
    let s = s.trim().to_lowercase();
    SIZES.iter().find(|c| c.0.contains(&s.as_str())).map(|c| c.1).or_else(|| compare(&s, true, size_unit))
}

/// `>x`, `>=x`, `<x`, `<=x`, `=x`, `a..b` or `x`. For sizes ">10MB" starts right after 10 MB,
/// for dates ">2026" after that whole year.
fn compare(s: &str, exact: bool, unit: impl Fn(&str) -> Option<Range>) -> Option<Range> {
    let after = |r: Range| if exact { r.0 + 1 } else { r.1 };
    if let Some((a, b)) = s.split_once("..") {
        let lo = if a.trim().is_empty() { i64::MIN } else { unit(a)?.0 };
        let hi = if b.trim().is_empty() { i64::MAX } else { after(unit(b)?) };
        return Some((lo, hi));
    }
    if let Some(x) = s.strip_prefix(">=") {
        return Some((unit(x)?.0, i64::MAX));
    }
    if let Some(x) = s.strip_prefix("<=") {
        return Some((i64::MIN, after(unit(x)?)));
    }
    if let Some(x) = s.strip_prefix('>') {
        return Some((after(unit(x)?), i64::MAX));
    }
    if let Some(x) = s.strip_prefix('<') {
        return Some((i64::MIN, unit(x)?.0));
    }
    unit(s.strip_prefix('=').unwrap_or(s))
}

// ---- dates (local time) ----

/// Words for periods: search words, German and English label.
pub const DATES: [(&[&str], &str, &str); 10] = [
    (&["heute", "today"], "Heute", "Today"),
    (&["gestern", "yesterday"], "Gestern", "Yesterday"),
    (&["woche", "diesewoche", "week", "thisweek"], "Diese Woche", "This week"),
    (&["letztewoche", "lastweek"], "Letzte Woche", "Last week"),
    (&["monat", "diesermonat", "month", "thismonth"], "Dieser Monat", "This month"),
    (&["letztermonat", "lastmonth"], "Letzter Monat", "Last month"),
    (&["jahr", "diesesjahr", "year", "thisyear"], "Dieses Jahr", "This year"),
    (&["letztesjahr", "lastyear"], "Letztes Jahr", "Last year"),
    (&["7t", "7d"], "Letzte 7 Tage", "Last 7 days"),
    (&["30t", "30d"], "Letzte 30 Tage", "Last 30 days"),
];

fn stamp(d: NaiveDate) -> i64 {
    let t = d.and_hms_opt(0, 0, 0).unwrap();
    // Midnight can be skipped by a clock change; then the first valid hour counts.
    (0..4).find_map(|h| Local.from_local_datetime(&(t + chrono::Duration::hours(h))).earliest()).map_or(0, |t| t.timestamp())
}

fn days(a: NaiveDate, b: NaiveDate) -> Option<Range> {
    Some((stamp(a), stamp(b)))
}

fn date_unit(s: &str, today: NaiveDate) -> Option<Range> {
    let s = s.trim();
    let tomorrow = today + Days::new(1);
    let monday = today - Days::new(today.weekday().num_days_from_monday() as u64);
    let month = today.with_day(1)?;
    let year = |y: i32| NaiveDate::from_ymd_opt(y, 1, 1);
    match DATES.iter().position(|d| d.0.contains(&s)) {
        Some(0) => return days(today, tomorrow),
        Some(1) => return days(today - Days::new(1), today),
        Some(2) => return days(monday, monday + Days::new(7)),
        Some(3) => return days(monday - Days::new(7), monday),
        Some(4) => return days(month, month + Months::new(1)),
        Some(5) => return days(month - Months::new(1), month),
        Some(6) => return days(year(today.year())?, year(today.year() + 1)?),
        Some(7) => return days(year(today.year() - 1)?, year(today.year())?),
        _ => {}
    }
    // "14d" / "14t" = the last 14 days
    if let Some(n) = s.strip_suffix(['d', 't']).and_then(|n| n.parse::<u64>().ok()) {
        return days(today.checked_sub_days(Days::new(n.max(1) - 1))?, tomorrow);
    }
    let parts: Vec<&str> = if s.contains('.') { s.split('.').rev().collect() } else { s.split('-').collect() };
    let n = |i: usize| parts.get(i).and_then(|p| p.parse::<u32>().ok());
    let y = n(0).filter(|y| (1601..=9998).contains(y) || (parts.len() == 3 && *y < 100))?;
    let y = if y < 100 { y + 2000 } else { y } as i32;
    match parts.len() {
        1 => days(year(y)?, year(y + 1)?),
        2 => {
            let a = NaiveDate::from_ymd_opt(y, n(1)?, 1)?;
            days(a, a + Months::new(1))
        }
        3 => {
            let a = NaiveDate::from_ymd_opt(y, n(1)?, n(2)?)?;
            days(a, a + Days::new(1))
        }
        _ => None,
    }
}

pub fn parse_date(s: &str) -> Option<Range> {
    parse_date_at(s, Local::now().date_naive())
}

fn parse_date_at(s: &str, today: NaiveDate) -> Option<Range> {
    // "diese woche" and "dieseWoche" are the same
    let s: String = s.to_lowercase().split_whitespace().collect();
    compare(&s, false, |x| date_unit(x, today))
}

// ---- parser ----

pub struct Parsed {
    pub expr: Expr,
    /// From `inhalt:…`
    pub content: Option<String>,
}

#[derive(Debug, PartialEq, Clone)]
enum Tok {
    /// Text and whether it was completely in quotes.
    Word(String, bool),
    /// key:value
    Pair(String, String, bool),
    Or,
    And,
    Not,
    Alt,
    Open,
    Close,
}

const KEYS: [(&str, &[&str]); 9] = [
    ("size", &["größe", "groesse", "size"]),
    ("date", &["datum", "geändert", "geaendert", "änderungsdatum", "date", "modified", "datemodified"]),
    ("created", &["erstellt", "erstelldatum", "created", "datecreated"]),
    ("kind", &["art", "kind"]),
    ("ext", &["endung", "typ", "ext", "type", "fileext"]),
    ("name", &["name", "dateiname", "filename"]),
    ("folder", &["ordner", "pfad", "folder", "path"]),
    ("content", &["inhalt", "content"]),
    ("attr", &["attribut", "attr", "ist", "is"]),
];

fn key(s: &str) -> Option<&'static str> {
    let s = s.to_lowercase();
    KEYS.iter().find(|k| k.1.contains(&s.as_str())).map(|k| k.0)
}

fn lex(s: &str) -> Vec<Tok> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut depth, mut out) = (0, 0, vec![]);
    while i < c.len() {
        match c[i] {
            x if x.is_whitespace() => i += 1,
            ';' | ',' | '|' => {
                out.push(Tok::Alt);
                i += 1;
            }
            '(' => {
                out.push(Tok::Open);
                depth += 1;
                i += 1;
            }
            ')' if depth > 0 => {
                out.push(Tok::Close);
                depth -= 1;
                i += 1;
            }
            '-' if c.get(i + 1).is_some_and(|n| !n.is_whitespace()) => {
                out.push(Tok::Not);
                i += 1;
            }
            _ => {
                let (mut w, mut k, mut quoted, mut plain) = (String::new(), None, false, false);
                while i < c.len() && !c[i].is_whitespace() && !matches!(c[i], ';' | '|') && !(c[i] == ')' && depth > 0) {
                    // A comma separates like ";", but not in size:>1,5MB, ext:c,h and content:a,b.
                    let next = c.get(i + 1).copied().unwrap_or(' ');
                    let inside = match k {
                        Some("size") => next.is_ascii_digit() && w.ends_with(|c: char| c.is_ascii_digit()),
                        Some("ext" | "content") => !next.is_whitespace(),
                        _ => false,
                    };
                    if c[i] == ',' && !inside {
                        break;
                    }
                    match c[i] {
                        '"' => {
                            quoted = true;
                            i += 1;
                            while i < c.len() && c[i] != '"' {
                                w.push(c[i]);
                                i += 1;
                            }
                            i += 1;
                        }
                        ':' if k.is_none() && !quoted && key(&w).is_some() => {
                            k = key(&w);
                            w.clear();
                            plain = false;
                            i += 1;
                        }
                        x => {
                            w.push(x);
                            plain = true;
                            i += 1;
                        }
                    }
                }
                let quoted = quoted && !plain;
                out.push(match (k, w.as_str()) {
                    (Some(k), _) => Tok::Pair(k.into(), w, quoted),
                    (None, "OR" | "ODER") if !quoted => Tok::Or,
                    (None, "AND" | "UND") if !quoted => Tok::And,
                    (None, "NOT" | "NICHT") if !quoted => Tok::Not,
                    _ => Tok::Word(w, quoted),
                });
            }
        }
    }
    out
}

struct Parser {
    t: Vec<Tok>,
    i: usize,
    case: bool,
    whole: bool,
    full_path: bool,
}

/// Makes a pattern match only whole words, like "ab" in VS Code.
pub fn whole_word(p: &str) -> String {
    format!(r"\b{{start-half}}(?:{p})\b{{end-half}}")
}

/// The same for plain text. A text that starts or ends with a separator needs no word border
/// there: ".c" is found in "main.c".
pub fn whole_text(t: &str) -> String {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let a = if word(t.chars().next()) { r"\b{start-half}" } else { "" };
    let b = if word(t.chars().last()) { r"\b{end-half}" } else { "" };
    format!("{a}{}{b}", regex::escape(t))
}

pub fn parse(s: &str, case: bool, full_path: bool) -> Result<Parsed, String> {
    parse_with(s, case, false, full_path)
}

pub fn parse_with(s: &str, case: bool, whole: bool, full_path: bool) -> Result<Parsed, String> {
    let (t, content) = take_content(lex(s))?;
    let mut p = Parser { t, i: 0, case, whole, full_path };
    let mut all = vec![];
    while p.i < p.t.len() {
        all.push(p.or()?);
        // A stray ")" or ";" is ignored.
        p.i += 1;
    }
    Ok(Parsed { expr: Expr::and(all), content })
}

/// Contents are read after everything else is checked, so `inhalt:` must hold for the whole
/// search: not inside brackets, after NOT or next to OR.
fn take_content(t: Vec<Tok>) -> Result<(Vec<Tok>, Option<String>), String> {
    let (mut depth, mut found, mut or, mut wrong) = (0, None, false, false);
    let mut out = vec![];
    for (i, tok) in t.iter().enumerate() {
        match tok {
            Tok::Open => depth += 1,
            Tok::Close => depth -= 1,
            Tok::Or => or |= depth == 0,
            Tok::Pair(k, v, _) if k == "content" => {
                if v.is_empty() {
                    continue; // still typing
                }
                let before = i.checked_sub(1).map(|j| &t[j]);
                wrong |= depth > 0 || matches!(before, Some(Tok::Not | Tok::Alt)) || t.get(i + 1) == Some(&Tok::Alt) || found.is_some();
                found = Some(v.clone());
                continue;
            }
            _ => {}
        }
        out.push(tok.clone());
    }
    if found.is_some() && (wrong || or) {
        return Err("inhalt: / content: (1×, + OR, NOT)".into());
    }
    Ok((out, found))
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn eat(&mut self, t: Tok) -> bool {
        let y = self.peek() == Some(&t);
        self.i += y as usize;
        y
    }
    fn or(&mut self) -> Result<Expr, String> {
        let mut v = vec![self.and()?];
        while self.eat(Tok::Or) {
            v.push(self.and()?);
        }
        Ok(either(v))
    }
    fn and(&mut self) -> Result<Expr, String> {
        let mut v = vec![];
        loop {
            match self.peek() {
                None | Some(Tok::Or | Tok::Close) => break,
                Some(Tok::And | Tok::Alt) => self.i += 1,
                _ => v.push(self.alt()?),
            }
        }
        Ok(Expr::and(v))
    }
    /// a;b;c binds tighter than "and", so `*.c;*.h size:>1MB` does what one expects.
    fn alt(&mut self) -> Result<Expr, String> {
        let mut v = vec![self.unary()?];
        while self.eat(Tok::Alt) {
            if matches!(self.peek(), None | Some(Tok::Or | Tok::And | Tok::Close | Tok::Alt)) {
                continue;
            }
            v.push(self.unary()?);
        }
        Ok(either(v))
    }
    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat(Tok::Not) {
            if matches!(self.peek(), None | Some(Tok::Or | Tok::And | Tok::Close | Tok::Alt)) {
                return Ok(Expr::All);
            }
            return Ok(match self.unary()? {
                Expr::All => Expr::All,
                e => Expr::Not(Box::new(e)),
            });
        }
        if self.eat(Tok::Open) {
            let e = self.or()?;
            self.eat(Tok::Close);
            return Ok(e);
        }
        let t = self.peek().cloned();
        self.i += 1;
        match t {
            Some(Tok::Word(w, q)) => self.word(&w, q, false),
            Some(Tok::Pair(k, v, q)) => self.pair(&k, &v, q),
            _ => Ok(Expr::All),
        }
    }

    fn word(&self, w: &str, quoted: bool, only_name: bool) -> Result<Expr, String> {
        if w.is_empty() {
            return Ok(Expr::All);
        }
        let path = !only_name && (self.full_path || w.contains('\\'));
        let p = if quoted || !w.contains(['*', '?']) {
            if self.whole { whole_text(w) } else { regex::escape(w) }
        } else {
            let body: String = w
                .chars()
                .map(|c| match c {
                    '*' => ".*".into(),
                    '?' => ".".into(),
                    c => regex::escape(&c.to_string()),
                })
                .collect();
            if path { format!("(?:^|\\\\){body}$") } else { format!("^{body}$") }
        };
        let r = RegexBuilder::new(&p).case_insensitive(!self.case).build().map_err(|e| e.to_string())?;
        Ok(if path { Expr::Path(r) } else { Expr::Name(r) })
    }

    fn pair(&self, k: &str, v: &str, quoted: bool) -> Result<Expr, String> {
        if v.is_empty() {
            return Ok(Expr::All); // still typing
        }
        let low = v.to_lowercase();
        let bad = || format!("{k}: {v}");
        Ok(match k {
            "size" => Expr::Size(parse_size(v).ok_or_else(bad)?),
            "date" => Expr::Modified(parse_date(v).ok_or_else(bad)?),
            "created" => Expr::Created(parse_date(v).ok_or_else(bad)?),
            "kind" => Expr::Kind(Group::parse(&low).ok_or_else(bad)?),
            "ext" => Expr::Ext(type_list(v)),
            "name" => self.word(v, quoted, true)?,
            "folder" => Expr::Folder(RegexBuilder::new(&regex::escape(v)).case_insensitive(!self.case).build().map_err(|e| e.to_string())?),
            _ => match low.as_str() {
                "versteckt" | "hidden" => Expr::Hidden(true),
                "ordner" | "folder" => Expr::IsDir(true),
                "datei" | "file" => Expr::IsDir(false),
                _ => return Err(bad()),
            },
        })
    }
}

fn either(mut v: Vec<Expr>) -> Expr {
    if v.len() == 1 { v.pop().unwrap() } else { Expr::Or(v) }
}

/// "*.C, .h hex" → ["c", "h", "hex"]
pub fn type_list(s: &str) -> Vec<String> {
    s.split([';', ',', ' ']).map(|s| s.trim().trim_start_matches("*.").trim_start_matches('.').to_lowercase()).filter(|s| !s.is_empty()).collect()
}

/// Files to leave out: "*.log; map; min.js; build\\". A plain word is a whole name or an extension,
/// with \\ or / at the end it is a folder with everything in it. None if the text is empty.
pub fn exclude(s: &str) -> Option<Expr> {
    let mut all = vec![];
    // A separator inside quotes belongs to the name; no file name contains a quote.
    let mut inside = false;
    let parts = s.split(|c| {
        inside ^= c == '"';
        !inside && matches!(c, ';' | ',')
    });
    for w in parts.map(|w| w.trim().trim_matches('"').trim()) {
        let folder = w.ends_with(['\\', '/']);
        let w = w.trim_end_matches(['\\', '/']);
        if w.is_empty() {
            continue;
        }
        let glob = |w: &str| w.chars().map(|c| match c { '*' => ".*".into(), '?' => ".".into(), c => regex::escape(&c.to_string()) }).collect::<String>();
        let p = if folder {
            format!(r"(?:^|\\){}(?:\\|$)", glob(w).replace(".*", r"[^\\]*"))
        } else if w.contains(['*', '?']) {
            format!("^{}$", glob(w))
        } else {
            format!(r"^(?:.*\.)?{}$", regex::escape(w.trim_start_matches('.')))
        };
        let r = RegexBuilder::new(&p).case_insensitive(true).build().ok()?;
        all.push(if folder { Expr::Path(r) } else { Expr::Name(r) });
    }
    (!all.is_empty()).then(|| Expr::Not(Box::new(Expr::Or(all))))
}

/// The condition for a kind chosen in the window.
pub fn kind(word: &str) -> Option<Expr> {
    Group::parse(word).map(Expr::Kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::DIR;

    fn item(name: &'static str) -> Item<'static> {
        Item { name, folder: r"D:\projekte\firmware", size: 2 << 20, mtime: stamp(NaiveDate::from_ymd_opt(2026, 12, 23).unwrap()) + 3600, ctime: stamp(NaiveDate::from_ymd_opt(2025, 3, 1).unwrap()), flags: 0 }
    }
    fn hit(q: &str, name: &'static str) -> bool {
        parse(q, false, false).unwrap().expr.matches(&item(name), &mut String::new())
    }

    #[test]
    fn wildcards_and_words() {
        assert!(hit("*.hex", "Firmware.HEX"));
        assert!(!hit("*.hex", "firmware.hex.bak"));
        assert!(hit("*.hex; *.bin", "a.bin"));
        // A comma is the same, also typed twice; in quotes it belongs to the name.
        for q in ["*.hex, *.bin", "*.hex,*.bin", "*.hex,, *.bin", ",*.bin,", "*.hex , *.bin", "*.hex,;*.bin", "size:>1,5MB, *.bin", "*.bin,size:>99GB", "ext:hex,bin"] {
            assert!(hit(q, "a.bin"), "{q}");
            assert!(q.contains("size") || !hit(q, "a.txt"), "{q}");
        }
        assert!(!hit("size:>2,5MB", "a.bin") && hit("size:>1,5MB", "a.bin"));
        assert!(hit("\"a, b\"", "a, b.txt") && !hit("\"a, b\"", "a.txt"));
        assert!(hit("ware", "firmware.hex"));
        assert!(!hit("a.b", "axb"));
        assert!(hit("fw_??.bin", "fw_01.bin"));
        assert!(hit("hex firm", "firmware.hex"));
        assert!(!hit("\"hex firm\"", "firmware.hex"));
        assert!(hit("\"Kopie (2)\"", "Notiz Kopie (2).txt"));
        assert!(hit("Kopie (2).txt", "Notiz Kopie (2).txt"));
        assert!(hit("C++", "c++ kurs.pdf"));
    }

    #[test]
    fn excluded_files() {
        assert!(exclude(" ; ").is_none());
        let keep = |q, n| exclude(q).unwrap().matches(&item(n), &mut String::new());
        for (q, gone, stays) in [("*.log", "a.LOG", "a.log.txt"), ("log", "a.log", "catalog"), (".map; min.js", "app.min.js", "admin.js"), ("Makefile", "makefile", "makefile2"), ("run-??.txt", "run-01.txt", "run-1.txt"), ("*.log, \"*.a,b\"", "x.a,b", "x.b"), ("*.log, *.tmp", "x.tmp", "x.b")] {
            assert!(!keep(q, gone), "{q} {gone}");
            assert!(keep(q, stays), "{q} {stays}");
        }
        assert!(!keep("build/", "build"));
        assert!(keep("build/", "build.c"));
    }

    #[test]
    fn whole_words() {
        let hit = |q, n| parse_with(q, false, true, false).unwrap().expr.matches(&item(n), &mut String::new());
        assert!(hit("test", "unit-test.c"));
        assert!(!hit("test", "latest.c"));
        assert!(!hit("test", "test_uart.c"));
        assert!(hit(".c", "main.c"));
        assert!(hit("lat*", "latest.c"));
    }

    #[test]
    fn logic() {
        assert!(hit("*.c;*.h größe:>1MB", "main.c"));
        assert!(!hit("*.c;*.h größe:<1MB", "main.c"));
        assert!(hit("bild ODER main", "main.c"));
        assert!(!hit("main NICHT .c", "main.c"));
        assert!(!hit("main -.c", "main.c"));
        assert!(hit("main -(x OR y)", "main.c"));
        assert!(!hit("main -(x OR .c)", "main.c"));
        assert!(hit("usb-kabel", "USB-Kabel.txt"));
        // Unfinished input while typing must not fail
        for q in ["(", ")", "a OR", "NOT", "-", ";", "a;", ",", "a,", ",,", "-,", "größe:,", "größe:", "\"abc", "a AND", "() OR ;"] {
            parse(q, false, false).unwrap();
        }
    }

    #[test]
    fn properties() {
        assert!(hit("art:code", "main.C"));
        assert!(!hit("kind:picture", "main.c"));
        assert!(hit("ext:c,h", "main.c"));
        assert!(hit("ordner:firm", "x"));
        assert!(!hit("ordner:web", "x"));
        assert!(hit(r"firmware\*.c", "main.c"));
        assert!(!hit(r"web\*.c", "main.c"));
        assert!(hit("datum:2026-12 erstellt:2025", "x"));
        assert!(hit("datum:23.12.2026", "x"));
        assert!(!hit("datum:<2026-12-23", "x"));
        assert!(parse("größe:viel", false, false).is_err());
        assert!(parse("datum:31.02.2026", false, false).is_err());
        assert!(!hit("ist:ordner", "x"));
        let dir = Item { flags: DIR, ..item("x") };
        assert!(!parse("größe:leer", false, false).unwrap().expr.matches(&dir, &mut String::new()));
    }

    #[test]
    fn sizes() {
        let m = 1i64 << 20;
        assert_eq!(parse_size(">10MB"), Some((10 * m + 1, i64::MAX)));
        assert_eq!(parse_size(">= 1,5 mb"), Some((3 * m / 2, i64::MAX)));
        assert_eq!(parse_size("1MB..5MB"), Some((m, 5 * m + 1)));
        assert_eq!(parse_size("leer"), Some((0, 1)));
        assert_eq!(parse_size("100"), Some((100, 101)));
        // The classes leave no gap.
        for w in SIZES.windows(2) {
            assert_eq!(w[0].1 .1, w[1].1 .0);
        }
    }

    #[test]
    fn dates() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let today = d(2026, 1, 1); // a Thursday
        let p = |s: &str| parse_date_at(s, today).unwrap();
        let r = |a, b| (stamp(a), stamp(b));
        assert_eq!(p("heute"), r(d(2026, 1, 1), d(2026, 1, 2)));
        assert_eq!(p("Diese Woche"), r(d(2025, 12, 29), d(2026, 1, 5)));
        assert_eq!(p("lastmonth"), r(d(2025, 12, 1), d(2026, 1, 1)));
        assert_eq!(p("letztes jahr"), r(d(2025, 1, 1), d(2026, 1, 1)));
        assert_eq!(p("7d"), r(d(2025, 12, 26), d(2026, 1, 2)));
        assert_eq!(p("2025"), r(d(2025, 1, 1), d(2026, 1, 1)));
        assert_eq!(p("1.2.2025..28.2.2025"), r(d(2025, 2, 1), d(2025, 3, 1)));
        assert_eq!(p(">2024"), (stamp(d(2025, 1, 1)), i64::MAX));
        assert_eq!(p("<=2024-06"), (i64::MIN, stamp(d(2024, 7, 1))));
        for (w, ..) in DATES {
            w.iter().for_each(|w| assert!(parse_date_at(w, today).is_some(), "{w}"));
        }
    }

    #[test]
    fn content_word() {
        let p = parse("*.c inhalt:\"void main\"", false, false).unwrap();
        assert_eq!(p.content.as_deref(), Some("void main"));
        let p = parse("*.pdf;*.docx -alt (a OR b) inhalt:ESP32", false, false).unwrap();
        assert_eq!(p.content.as_deref(), Some("ESP32"));
        assert!(p.expr.matches(&item("a.docx"), &mut String::new()));
        assert!(!p.expr.matches(&item("a alt.docx"), &mut String::new()));
        for q in ["a ODER inhalt:x", "(a inhalt:x)", "a;inhalt:x", "inhalt:x;a", "inhalt:x inhalt:y"] {
            assert!(parse(q, false, false).is_err(), "{q}");
        }
        assert!(parse("-inhalt:x", false, false).is_err());
    }
}
