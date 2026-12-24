//! What to search for: name patterns (text, wildcards or regex) and content patterns.
use crate::expr::{self, Expr};
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use regex::RegexBuilder;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    #[default]
    All,
    Files,
    Folders,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Query {
    pub name: String,
    pub name_regex: bool,
    pub name_case: bool,
    pub name_word: bool,
    /// Match the pattern against the whole path instead of the name.
    pub full_path: bool,
    pub content: String,
    pub content_regex: bool,
    pub content_case: bool,
    pub content_word: bool,
    /// Also search binary files.
    pub binary: bool,
    pub kind: Kind,
    /// Only these file extensions, e.g. "c; h; hex" (empty = all).
    pub types: String,
    /// Files, extensions and folders to leave out: "*.log; map; build\\".
    pub exclude: String,
    /// Conditions as in the search language: ">10MB", "woche", "bild".
    pub size: String,
    pub date: String,
    pub group: String,
    pub skip_noise: bool,
    /// Leave out hidden and system files and everything below hidden folders.
    pub hide_hidden: bool,
    /// Only the folders themselves, without their subfolders.
    pub flat: bool,
    /// Also look for names inside ZIP archives.
    pub in_zip: bool,
    /// Do not read the text of Office and PDF files.
    pub no_docs: bool,
    /// Folders the hits must lie in.
    pub scope: Vec<String>,
}

/// A query ready to run.
pub struct Compiled {
    pub expr: Expr,
    pub content: Option<RegexMatcher>,
    /// Content text, also if it came from `inhalt:…` in the name field.
    pub content_text: String,
}

impl Query {
    pub fn is_empty(&self) -> bool {
        [&self.name, &self.types, &self.size, &self.date, &self.group].iter().all(|s| s.trim().is_empty()) && self.content.is_empty()
    }

    pub fn compile(&self) -> Result<Compiled, String> {
        let t = self.name.trim();
        let mut content_text = self.content.clone();
        let mut all = vec![];
        if self.name_regex && !t.is_empty() {
            let r = RegexBuilder::new(&if self.name_word { expr::whole_word(t) } else { t.to_string() }).case_insensitive(!self.name_case).build().map_err(short)?;
            all.push(if self.full_path { Expr::Path(r) } else { Expr::Name(r) });
        } else {
            let p = expr::parse_with(t, self.name_case, self.name_word, self.full_path)?;
            all.push(p.expr);
            if let Some(c) = p.content {
                if !content_text.is_empty() {
                    return Err("inhalt: / content: 2×".into());
                }
                content_text = c;
            }
        }
        let types = expr::type_list(&self.types);
        if !types.is_empty() {
            all.push(Expr::Ext(types));
        }
        if !self.size.trim().is_empty() {
            all.push(Expr::Size(expr::parse_size(&self.size).ok_or_else(|| self.size.clone())?));
        }
        if !self.date.trim().is_empty() {
            all.push(Expr::Modified(expr::parse_date(&self.date).ok_or_else(|| self.date.clone())?));
        }
        if !self.group.is_empty() {
            all.push(expr::kind(&self.group).ok_or_else(|| self.group.clone())?);
        }
        all.extend(expr::exclude(&self.exclude));
        match self.kind {
            Kind::Files => all.push(Expr::IsDir(false)),
            Kind::Folders => all.push(Expr::IsDir(true)),
            Kind::All => {}
        }
        let content = if content_text.is_empty() {
            None
        } else {
            let pattern = match (self.content_word, self.content_regex) {
                (false, _) => content_text.clone(),
                (true, true) => expr::whole_word(&content_text),
                (true, false) => expr::whole_text(&content_text),
            };
            let m = RegexMatcherBuilder::new()
                .case_insensitive(!self.content_case)
                .fixed_strings(!self.content_regex && !self.content_word)
                .line_terminator(Some(b'\n'))
                .crlf(true)
                .build(&pattern)
                .map_err(short)?;
            Some(m)
        };
        Ok(Compiled { expr: Expr::and(all), content, content_text })
    }
}

/// Why a regular expression is invalid, if it is.
pub fn regex_error(p: &str) -> Option<String> {
    RegexBuilder::new(p).build().err().map(short)
}

/// The last line of a regex error holds the reason.
fn short(e: impl std::fmt::Display) -> String {
    let s = e.to_string();
    s.lines().last().unwrap_or("").trim_start_matches("error: ").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_reported() {
        let q = Query { name: "*.hex".into(), name_regex: true, ..Default::default() };
        assert!(q.compile().is_err());
        let q = Query { content: "(".into(), content_regex: true, ..Default::default() };
        assert!(q.compile().is_err());
        let q = Query { content: "(".into(), ..Default::default() };
        assert!(q.compile().is_ok());
        let q = Query { size: "viel".into(), ..Default::default() };
        assert!(q.compile().is_err());
    }

    #[test]
    fn filters_alone_are_a_search() {
        assert!(Query::default().is_empty());
        assert!(Query { hide_hidden: true, ..Default::default() }.is_empty());
        for q in [Query { types: "c".into(), ..Default::default() }, Query { size: "leer".into(), ..Default::default() }, Query { date: "heute".into(), ..Default::default() }, Query { group: "bild".into(), ..Default::default() }] {
            assert!(!q.is_empty());
        }
    }
}
