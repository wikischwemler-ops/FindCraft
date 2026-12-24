//! What to search for: name patterns (text, wildcards or regex) and content patterns.
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use regex::{Regex, RegexBuilder};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    #[default]
    All,
    Files,
    Folders,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Query {
    pub name: String,
    pub name_regex: bool,
    pub name_case: bool,
    /// Match the pattern against the whole path instead of the name.
    pub full_path: bool,
    pub content: String,
    pub content_regex: bool,
    pub content_case: bool,
    /// Also search binary files.
    pub binary: bool,
    pub kind: Kind,
    /// Only these file extensions, e.g. "c; h; hex" (empty = all).
    pub types: String,
    pub skip_noise: bool,
    /// Folders the hits must lie in.
    pub scope: Vec<String>,
}

impl Query {
    pub fn is_empty(&self) -> bool {
        self.name.trim().is_empty() && self.content.is_empty() && self.type_list().is_empty()
    }

    /// "*.C, .h hex" → ["c", "h", "hex"]
    pub fn type_list(&self) -> Vec<String> {
        self.types.split([';', ',', ' ']).map(|s| s.trim().trim_start_matches("*.").trim_start_matches('.').to_lowercase()).filter(|s| !s.is_empty()).collect()
    }

    /// Matcher for names; `None` = every name.
    pub fn name_matcher(&self) -> Result<Option<Regex>, String> {
        let t = self.name.trim();
        if t.is_empty() {
            return Ok(None);
        }
        let p = if self.name_regex { t.to_string() } else { simple_to_regex(t) };
        if p.is_empty() {
            return Ok(None);
        }
        RegexBuilder::new(&p).case_insensitive(!self.name_case).build().map(Some).map_err(short)
    }

    pub fn content_matcher(&self) -> Result<Option<RegexMatcher>, String> {
        if self.content.is_empty() {
            return Ok(None);
        }
        RegexMatcherBuilder::new()
            .case_insensitive(!self.content_case)
            .fixed_strings(!self.content_regex)
            .line_terminator(Some(b'\n'))
            .crlf(true)
            .build(&self.content)
            .map(Some)
            .map_err(short)
    }
}

/// The last line of a regex error holds the reason.
fn short(e: impl std::fmt::Display) -> String {
    let s = e.to_string();
    s.lines().last().unwrap_or("").trim_start_matches("error: ").to_string()
}

/// "*.hex; *.bin; readme" → regex. A part with * or ? must match the whole name, plain text may
/// be anywhere in it; parts separated by ";" are alternatives.
fn simple_to_regex(t: &str) -> String {
    t.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            if p.contains(['*', '?']) {
                let body: String = p
                    .chars()
                    .map(|c| match c {
                        '*' => ".*".to_string(),
                        '?' => ".".to_string(),
                        c => regex::escape(&c.to_string()),
                    })
                    .collect();
                format!("(?:^{body}$)")
            } else {
                format!("(?:{})", regex::escape(p))
            }
        })
        .collect::<Vec<_>>()
        .join("|")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(name: &str, regex: bool, s: &str) -> bool {
        Query { name: name.into(), name_regex: regex, ..Default::default() }.name_matcher().unwrap().unwrap().is_match(s)
    }

    #[test]
    fn wildcards_text_and_regex() {
        assert!(hit("*.hex", false, "Firmware.HEX"));
        assert!(!hit("*.hex", false, "firmware.hex.bak"));
        assert!(hit("*.hex; *.bin", false, "a.bin"));
        assert!(hit("ware", false, "firmware.hex"));
        assert!(hit("a.b", false, "xa.bx"));
        assert!(!hit("a.b", false, "axb"));
        assert!(hit("fw_??.bin", false, "fw_01.bin"));
        assert!(hit(r"^fw_\d+\.(hex|bin)$", true, "fw_12.hex"));
        assert!(!hit(r"^fw_\d+\.(hex|bin)$", true, "fw_x.hex"));
    }

    #[test]
    fn extensions() {
        let q = Query { types: "*.C, .h;hex".into(), ..Default::default() };
        assert_eq!(q.type_list(), ["c", "h", "hex"]);
        assert!(!q.is_empty());
    }

    #[test]
    fn errors_are_reported() {
        let q = Query { name: "*.hex".into(), name_regex: true, ..Default::default() };
        assert!(q.name_matcher().is_err());
        let q = Query { content: "(".into(), content_regex: true, ..Default::default() };
        assert!(q.content_matcher().is_err());
        let q = Query { content: "(".into(), ..Default::default() };
        assert!(q.content_matcher().is_ok());
    }
}
