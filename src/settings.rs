//! A file's settings: the language sections of a project's `wc3.bni`
//! (`[jass]`, `[vjass]`, `[zinc]`, `[cjass]`, `[lua]`, `[as]`, `[lint]`)
//! and the same keys in the file's own **header**, `@section.key=value`
//! (the wc3-rs README, "Languages").
//!
//! ```text
//! // @vjass.enable=0
//! // @lint.unused-local=off
//! globals ...
//! ```
//!
//! The header is the comments at a file's top, before its first line of
//! code, in its language's line comment. It's read before the file is
//! parsed and doesn't change while it is: a setting below the first line
//! of code is a comment. A header's line is a setting when it reads
//! `@name.name`; any other comment (`// @author Me`) is a comment.
//!
//! [`Settings::set`] checks a key the same way wherever it's written; a
//! key that means something only for a whole project (`[jass] file=`) is
//! refused in a header.

use crate::token::ParseError;

/// One `@section.key=value` of a header: its parts, and where each is
/// (1-based line, codepoint columns, end exclusive).
#[derive(Debug, Clone, PartialEq)]
pub struct HeaderSetting {
    pub section: String,
    pub key: String,
    pub value: String,
    pub line: usize,
    /// The `@`.
    pub start: usize,
    /// Past the value.
    pub end: usize,
    /// `section`, `key` and `value`, each `(start, end)` on `line`; the
    /// `=` between them.
    pub section_at: (usize, usize),
    pub eq: usize,
    pub key_at: (usize, usize),
    pub value_at: (usize, usize),
}

/// A file's header: its settings, what doesn't read as one, and the line
/// of its first code (one past its last line without any).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Header {
    pub settings: Vec<HeaderSetting>,
    pub errors: Vec<ParseError>,
    pub end_line: usize,
}

/// The header of `src`, whose line comment is `line_comment` (`//`,
/// `--`): blank lines and line comments from the top, a leading byte-order
/// mark skipped.
pub fn header(src: &str, line_comment: &str) -> Header {
    let mut out = Header::default();
    let mut n = 0;
    for (i, text) in crate::lines::lines(src).enumerate() {
        n = i + 1;
        let text = if i == 0 { text.strip_prefix('\u{feff}').unwrap_or(text) } else { text };
        let trimmed = text.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        let Some(comment) = trimmed.strip_prefix(line_comment) else {
            out.end_line = n;
            return out;
        };
        // Where the comment's text starts, in codepoints.
        let lead = text.chars().count() - trimmed.chars().count() + line_comment.chars().count();
        if let Some(s) = setting(comment, lead, n) {
            match s {
                Ok(s) => out.settings.push(s),
                Err(e) => out.errors.push(e),
            }
        }
    }
    out.end_line = n + 1;
    out
}

/// Is `comment` (a line comment's text, after its opener) a setting,
/// and which: `None` for any other comment. `lead` is the codepoints
/// before it on its line.
fn setting(comment: &str, lead: usize, line: usize) -> Option<Result<HeaderSetting, ParseError>> {
    let body = comment.trim_start();
    let at = lead + comment.chars().count() - body.chars().count() + 1;
    let rest = body.strip_prefix('@')?;
    let name = |s: &str| s.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).count();
    let section_len = name(rest);
    if section_len == 0 || rest[section_len..].chars().next() != Some('.') {
        return None;
    }
    let section = &rest[..section_len];
    let after_dot = &rest[section_len + 1..];
    let key_len = name(after_dot);
    let key = &after_dot[..key_len];
    let section_at = (at + 1, at + 1 + section_len);
    let key_at = (section_at.1 + 1, section_at.1 + 1 + key_len);
    let tail = &after_dot[key_len..];
    let total = 1 + rest.chars().count();
    let fail = |message: &str| Some(Err(ParseError { message: message.into(), line, col: at, end_col: at + total }));
    if key.is_empty() {
        return fail("a setting is @section.key=value: the key is missing");
    }
    let Some(value) = tail.trim_start().strip_prefix('=') else {
        return fail("a setting is @section.key=value: '=' and the value are missing");
    };
    let value_start = key_at.1 + (tail.chars().count() - value.chars().count());
    let eq = value_start - 1;
    // The value is one word (`1`, `0`, a number, `off`); after it, a
    // comment of its own at most.
    let value = value.trim_start();
    let v_len = value.find(char::is_whitespace).unwrap_or(value.len());
    let v = &value[..v_len];
    let after = value[v_len..].trim_start();
    if !after.is_empty() && !after.starts_with("//") && !after.starts_with("--") {
        return fail("a setting's value is one word (a comment may follow it)");
    }
    let v_start = value_start + (tail.trim_start().strip_prefix('=').map_or(0, |r| r.chars().count()) - value.chars().count());
    let value_at = (v_start, v_start + v.chars().count());
    Some(Ok(HeaderSetting {
        section: section.into(),
        key: key.into(),
        value: v.into(),
        line,
        start: at,
        end: value_at.1,
        section_at,
        eq,
        key_at,
        value_at,
    }))
}

/// `tokens` (a file's semantic tokens) with its header's settings shown
/// as settings: the comment each is in split around it, `@section` a
/// decorator, the key a property, `.` and `=` operators, the value a
/// number (`1`, `0`, a limit) or an enum member (`off` ...). The same text
/// below the header stays a comment: it sets nothing.
pub fn highlight(header: &Header, tokens: &mut Vec<crate::SemanticToken>) {
    use crate::{Modifiers, SemanticToken, SemanticType as T};
    for s in &header.settings {
        let (a, e) = (s.start, s.end);
        let mut kept = Vec::new();
        tokens.retain(|t| {
            let over = t.line == s.line && t.end_line == s.line && t.start_col < e && t.end_col > a;
            if over {
                if t.start_col < a {
                    kept.push(SemanticToken { end_col: a, ..*t });
                }
                if t.end_col > e {
                    kept.push(SemanticToken { start_col: e, ..*t });
                }
            }
            !over
        });
        tokens.extend(kept);
        let one = |from: usize, to: usize, ty| SemanticToken::new(s.line, from, to, ty, Modifiers::NONE);
        let value = if s.value.chars().all(|c| c.is_ascii_digit()) && !s.value.is_empty() { T::Number } else { T::EnumMember };
        tokens.push(one(a, s.section_at.1, T::Decorator));
        tokens.push(one(s.section_at.1, s.section_at.1 + 1, T::Operator));
        tokens.push(one(s.key_at.0, s.key_at.1, T::Property));
        tokens.push(one(s.eq, s.eq + 1, T::Operator));
        if s.value_at.1 > s.value_at.0 {
            tokens.push(one(s.value_at.0, s.value_at.1, value));
        }
    }
    tokens.sort_by_key(|t| (t.line, t.start_col));
}

/// `tokens` with each `@lint-ignore` shown as what it is, wherever it
/// stands: the key a decorator, the rules properties; the comment around
/// split as [`highlight`] splits it.
pub fn highlight_suppressions(found: &[Suppression], tokens: &mut Vec<crate::SemanticToken>) {
    use crate::{Modifiers, SemanticToken, SemanticType as T};
    for s in found {
        let (a, e) = (s.start, s.rules.last().map_or(s.end, |(_, (_, end))| *end));
        let mut kept = Vec::new();
        tokens.retain(|t| {
            let over = t.line == s.line && t.end_line == s.line && t.start_col < e && t.end_col > a;
            if over {
                if t.start_col < a {
                    kept.push(SemanticToken { end_col: a, ..*t });
                }
                if t.end_col > e {
                    kept.push(SemanticToken { start_col: e, ..*t });
                }
            }
            !over
        });
        tokens.extend(kept);
        tokens.push(SemanticToken::new(s.line, s.start, s.end, T::Decorator, Modifiers::NONE));
        for (k, (_, (from, to))) in s.rules.iter().enumerate() {
            tokens.push(SemanticToken::new(s.line, *from, *to, T::Property, Modifiers::NONE));
            if k + 1 < s.rules.len() {
                tokens.push(SemanticToken::new(s.line, *to, to + 1, T::Operator, Modifiers::NONE));
            }
        }
    }
    tokens.sort_by_key(|t| (t.line, t.start_col));
}

/// The lines below the header that read as a setting (`// @vjass.enable=0`
/// in the middle of the code): each sets nothing, and the editor says so.
pub fn stray(src: &str, line_comment: &str, header: &Header) -> Vec<HeaderSetting> {
    let mut out = Vec::new();
    for (i, text) in crate::lines::lines(src).enumerate().skip(header.end_line.saturating_sub(1)) {
        let trimmed = text.trim_start();
        let Some(at) = trimmed.find(line_comment) else { continue };
        // A comment that starts the line, or one after code.
        let before = &trimmed[..at];
        if before.contains(['"', '\'']) {
            continue;
        }
        let lead = text.chars().count() - trimmed.chars().count() + before.chars().count() + line_comment.chars().count();
        if let Some(Ok(s)) = setting(&trimmed[at + line_comment.len()..], lead, i + 1) {
            out.push(s);
        }
    }
    out
}

/// A `@lint-ignore rule[,rule]` comment: the line whose problems it
/// suppresses (its own when it ends a line of code, the next when it's
/// alone on its line), and each rule or group it names, where.
#[derive(Debug, Clone, PartialEq)]
pub struct Suppression {
    /// The line it acts on (1-based).
    pub target: usize,
    /// Its own line, and the columns of `@lint-ignore`.
    pub line: usize,
    pub start: usize,
    pub end: usize,
    /// Each rule or group named, and its columns on `line`.
    pub rules: Vec<(String, (usize, usize))>,
}

/// Every `@lint-ignore` comment of `src`, in its line comment
/// (`line_comment`), anywhere in the code: it filters what the analysis
/// found, it changes nothing about the reading. A comment after a string
/// on its line isn't looked at (a quote before it may be the string's).
pub fn suppressions(src: &str, line_comment: &str) -> Vec<Suppression> {
    const KEY: &str = "@lint-ignore";
    let mut out = Vec::new();
    for (i, text) in crate::lines::lines(src).enumerate() {
        let Some(at) = text.find(line_comment) else { continue };
        let before = &text[..at];
        if before.contains(['"', '\'']) {
            continue;
        }
        let comment = &text[at + line_comment.len()..];
        let body = comment.trim_start();
        let Some(rest) = body.strip_prefix(KEY) else { continue };
        if rest.chars().next().is_some_and(|c| !c.is_whitespace()) {
            continue;
        }
        let col = |byte: usize| text[..byte].chars().count() + 1;
        let start_byte = text.len() - body.len();
        let end_byte = start_byte + KEY.len();
        let mut rules = Vec::new();
        let list_start = end_byte + (rest.len() - rest.trim_start().len());
        let list = rest.trim_start();
        // The rules: up to a space or the end (a remark may follow).
        let list = &list[..list.find(char::is_whitespace).unwrap_or(list.len())];
        let mut b = list_start;
        for name in list.split(',') {
            if !name.is_empty() {
                rules.push((name.to_string(), (col(b), col(b + name.len()))));
            }
            b += name.len() + 1;
        }
        let alone = before.trim().is_empty();
        out.push(Suppression { target: if alone { i + 2 } else { i + 1 }, line: i + 1, start: col(start_byte), end: col(end_byte), rules });
    }
    out
}

/// Where a key can be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// In a file's header, and in `wc3.bni` for every file.
    File,
    /// In `wc3.bni` alone: it means something only for the whole project.
    Project,
}

/// The language sections, as written.
pub const LANGUAGES: [&str; 6] = ["jass", "vjass", "zinc", "cjass", "lua", "as"];

/// cJass's features, each its key in `[cjass]` and what it is (the
/// manual's sections, AdicHelper's `cJass Manual.html`). What jass-vm reads already
/// (keywords left out, locals anywhere, `!`, `&&`, `||`, `+=`, `-=`) has
/// no key.
pub const CJASS_FEATURES: [(&str, &str); 14] = [
    ("declarations", "several variables in one declaration (`integer i = 7, j, k`)"),
    ("increment", "`++` and `--`"),
    ("assignment", "`*=` and `/=`"),
    ("blocks", "`{ }` blocks (`loop { }`, `if (c) { }`)"),
    ("whilenot", "`whilenot` and `do { } whilenot`"),
    ("functions", "`type name(args) { }` functions"),
    ("line_end", "`;` between statements and `\\` joining lines"),
    ("macros", "`define`, `setdef`, `undef`"),
    ("predefined", "the predefined macros (`DATE`, `COUNTER` ...)"),
    ("include", "`include \"file\"` and `#guard`"),
    ("conditional", "`#if`, `#elseif`, `#else`, `#endif`"),
    ("error", "`#error \"message\"`"),
    ("enum", "`enum`"),
    ("stdlib", "cJass's library (`cj_types`, `cj_print` ...)"),
];

/// A file's settings: the defaults, a project's `wc3.bni` over them, the
/// file's header over that.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// `[jass] enable`: the project's JASS sources are read (never the
    /// game's: `common.j` still declares the natives). Off, vJASS, Zinc
    /// and cJass are off too.
    pub jass: bool,
    /// `[vjass] enable`: a `.j` file is vJASS (on by default).
    pub vjass: bool,
    /// `[zinc] enable`: `.zn` files and `//! zinc` blocks.
    pub zinc: bool,
    /// `[cjass] enable`: cJass's features, each on unless its key says
    /// otherwise; off by default.
    pub cjass: bool,
    /// `[lua] enable`.
    pub lua: bool,
    /// `[as] enable`: AngelScript.
    pub angelscript: bool,
    /// `[jass] strict`: strict JASS, exactly the game's.
    pub strict: bool,
    /// `[jass] string_limit`, `concat_limit`: `long-string`'s, in bytes.
    pub string_limit: Option<usize>,
    pub concat_limit: Option<usize>,
    /// `[cjass] <feature>`: the features set by name.
    pub cjass_features: Vec<(&'static str, bool)>,
    /// `[lint] <rule or group>=off|warning|error`, in the order set.
    pub lint: Vec<(String, String)>,
    /// The sections whose `enable` was written (`[vjass] enable=1` with
    /// `[jass] enable=0` is a contradiction, not a default).
    pub enabled_explicitly: Vec<&'static str>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            jass: true,
            vjass: true,
            zinc: true,
            cjass: false,
            lua: true,
            angelscript: true,
            strict: false,
            string_limit: None,
            concat_limit: None,
            cjass_features: Vec::new(),
            lint: Vec::new(),
            enabled_explicitly: Vec::new(),
        }
    }
}

impl Settings {
    /// Where `section`'s `key` can be set, `None` for no such key.
    pub fn scope(section: &str, key: &str) -> Option<Scope> {
        match (section, key) {
            (s, "enable") if LANGUAGES.contains(&s) => Some(Scope::File),
            ("jass", "strict" | "string_limit" | "concat_limit") => Some(Scope::File),
            ("jass", "file" | "vm") => Some(Scope::Project),
            ("cjass", k) if CJASS_FEATURES.iter().any(|(f, _)| *f == k) => Some(Scope::File),
            ("lint", k) if crate::find_rule(k).is_some() || crate::find_group(k).is_some() => Some(Scope::File),
            _ => None,
        }
    }

    /// Sets `section`'s `key` to `value`, written where `scope` says (a
    /// header: [`Scope::File`]); why not, when it can't be. A
    /// [`Scope::Project`] key (`[jass] file=`, `vm=`) is the caller's to read: here
    /// it's refused, in a header with why.
    pub fn set(&mut self, section: &str, key: &str, value: &str, scope: Scope) -> Result<(), String> {
        let known = match Settings::scope(section, key) {
            Some(s) => s,
            None if section == "lint" => return Err(format!("unknown lint rule or group '{key}' (they are listed in the wc3-rs README)")),
            None if LANGUAGES.contains(&section) => return Err(format!("unknown setting '{key}' in [{section}] (expected {})", Settings::expected(section))),
            None => return Err(format!("unknown section '{section}' (expected {} or lint)", LANGUAGES.join(", "))),
        };
        if known == Scope::Project {
            return Err(match scope {
                Scope::File => format!("'{section}.{key}' is the whole project's: it's set in wc3.bni, not in a file"),
                Scope::Project => format!("'{key}' in [{section}] is read by the project"),
            });
        }
        let flag = || match value {
            "1" => Ok(true),
            "0" => Ok(false),
            _ => Err(format!("'{key}' is 1 or 0")),
        };
        match (section, key) {
            (s, "enable") => {
                let on = flag()?;
                let slot = match s {
                    "jass" => &mut self.jass,
                    "vjass" => &mut self.vjass,
                    "zinc" => &mut self.zinc,
                    "cjass" => &mut self.cjass,
                    "lua" => &mut self.lua,
                    _ => &mut self.angelscript,
                };
                *slot = on;
                let s = LANGUAGES.iter().find(|l| **l == s).expect("a language");
                self.enabled_explicitly.retain(|l| l != s);
                if on {
                    self.enabled_explicitly.push(s);
                }
            }
            ("jass", "strict") => self.strict = flag()?,
            ("jass", limit) if limit.ends_with("_limit") => {
                let n: usize = value.parse().map_err(|_| format!("'{key}' takes a number of bytes (0: no limit)"))?;
                if limit == "string_limit" {
                    self.string_limit = Some(n);
                } else {
                    self.concat_limit = Some(n);
                }
            }
            ("cjass", feature) => {
                let on = flag()?;
                let name = CJASS_FEATURES.iter().find(|(f, _)| *f == feature).expect("checked").0;
                self.cjass_features.retain(|(f, _)| *f != name);
                self.cjass_features.push((name, on));
            }
            ("lint", rule) => {
                if !matches!(value, "off" | "warning" | "error") {
                    return Err(format!("unknown lint setting '{value}' (expected off, warning or error)"));
                }
                self.lint.push((rule.to_string(), value.to_string()));
            }
            _ => unreachable!("scope() knows every key"),
        }
        Ok(())
    }

    /// The keys of a language section, for a message.
    fn expected(section: &str) -> String {
        match section {
            "jass" => "'enable', 'strict', 'file', 'vm', 'string_limit' or 'concat_limit'".into(),
            "cjass" => format!("'enable' or a feature: {}", CJASS_FEATURES.map(|(f, _)| f).join(", ")),
            _ => "'enable'".into(),
        }
    }

    /// Is cJass's `feature` on: cJass on, and the feature not turned off.
    pub fn cjass_feature(&self, feature: &str) -> bool {
        self.cjass_on() && self.cjass_features.iter().rev().find(|(f, _)| *f == feature).is_none_or(|(_, on)| *on)
    }

    /// vJASS, Zinc and cJass are built on JASS: on only with it.
    pub fn vjass_on(&self) -> bool {
        self.jass && self.vjass
    }

    pub fn zinc_on(&self) -> bool {
        self.jass && self.zinc
    }

    pub fn cjass_on(&self) -> bool {
        self.jass && self.cjass
    }

    /// What the settings say together that none says alone: a language
    /// on JASS turned on while JASS is off, strict JASS with vJASS, Zinc
    /// or cJass turned on.
    pub fn conflicts(&self) -> Vec<String> {
        let mut out = Vec::new();
        for on in &self.enabled_explicitly {
            if !self.jass && matches!(*on, "vjass" | "zinc" | "cjass") {
                out.push(format!("'{on}.enable=1' with 'jass.enable=0': {on} is built on JASS"));
            }
            if self.jass && self.strict && matches!(*on, "vjass" | "zinc" | "cjass") {
                out.push(format!("'{on}.enable=1' with 'jass.strict=1': strict JASS is the game's alone"));
            }
        }
        out
    }

    /// The header's settings over these, each checked; why not, for each
    /// that can't be (a key set twice in one header among them).
    pub fn apply(&mut self, header: &Header) -> Vec<ParseError> {
        let mut errors = header.errors.clone();
        let mut seen: Vec<(&str, &str)> = Vec::new();
        for s in &header.settings {
            let at = |message: String| ParseError { message, line: s.line, col: s.start, end_col: s.end };
            if seen.contains(&(s.section.as_str(), s.key.as_str())) {
                errors.push(at(format!("'{}.{}' is already set in this header", s.section, s.key)));
                continue;
            }
            seen.push((&s.section, &s.key));
            if let Err(message) = self.set(&s.section, &s.key, &s.value, Scope::File) {
                errors.push(at(message));
            }
        }
        errors
    }
}

#[cfg(test)]
#[path = "settings.test.rs"]
mod tests;
