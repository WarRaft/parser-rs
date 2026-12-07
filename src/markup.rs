//! What the game reads inside a text it shows (a BNI value, a JASS
//! string): color codes `|cAARRGGBB` (`|C` too), `|r` ending one, `|n`
//! breaking a line; what fills in a format (`%d`, `%s`: `%` and a
//! letter); links (`http://...`), which the game shows as text but
//! an editor opens; and `TRIGSTR_<n>`, string `n` of the map's
//! `war3map.wts` (a hover shows it). Each found at its characters in the text, for
//! highlighting, the color picker, links, and lint that leaves a link's
//! `//` alone.

use crate::semantic::{Modifiers, SemanticToken, SemanticType};

/// What a piece of markup is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkupKind {
    /// `|cAARRGGBB`: the color, `0xAARRGGBB`.
    Color(u32),
    /// `|r`: back to the text's color.
    Reset,
    /// `|n`: a line break.
    NewLine,
    /// `%d`, `%s` ...: what a format fills in.
    Format,
    /// `scheme://...`: a link.
    Link,
    /// `TRIGSTR_<digits>`: a string of the map's `war3map.wts`.
    TrigStr,
}

/// A piece of markup: its kind and its characters `start..end` (counted
/// in `char`s from the text's start, end exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Markup {
    pub kind: MarkupKind,
    pub start: usize,
    pub end: usize,
}

impl Markup {
    /// The link's text, for a link.
    pub fn text(&self, chars: &[char]) -> String {
        chars[self.start..self.end].iter().collect()
    }
}

/// The markup in `text`, in order, never overlapping.
pub fn scan(text: &str) -> Vec<Markup> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let at = |k: usize| c.get(i + k).copied();
        let found = match c[i] {
            '|' => match at(1).map(|x| x.to_ascii_lowercase()) {
                Some('c') if (2..10).all(|k| at(k).is_some_and(|x| x.is_ascii_hexdigit())) => {
                    let hex: String = c[i + 2..i + 10].iter().collect();
                    Some((MarkupKind::Color(u32::from_str_radix(&hex, 16).expect("hex digits")), 10))
                }
                Some('r') => Some((MarkupKind::Reset, 2)),
                Some('n') => Some((MarkupKind::NewLine, 2)),
                _ => None,
            },
            '%' if at(1).is_some_and(|x| x.is_ascii_alphabetic()) => Some((MarkupKind::Format, 2)),
            'T' if (i == 0 || !c[i - 1].is_ascii_alphanumeric() && c[i - 1] != '_' || out.last().is_some_and(|m: &Markup| m.end == i)) && c[i..].starts_with(&TRIGSTR) && at(8).is_some_and(|x| x.is_ascii_digit()) => {
                Some((MarkupKind::TrigStr, 8 + c[i + 8..].iter().take_while(|x| x.is_ascii_digit()).count()))
            }
            // A word's start: after markup too (`|cffffcc00http://...`).
            x if x.is_ascii_alphabetic() && (i == 0 || !c[i - 1].is_ascii_alphanumeric() || out.last().is_some_and(|m: &Markup| m.end == i)) => {
                link(&c, i).map(|n| (MarkupKind::Link, n))
            }
            _ => None,
        };
        match found {
            Some((kind, n)) => {
                out.push(Markup { kind, start: i, end: i + n });
                i += n;
            }
            None => i += 1,
        }
    }
    out
}

const TRIGSTR: [char; 8] = ['T', 'R', 'I', 'G', 'S', 'T', 'R', '_'];

/// The length of a link starting at `i` (`scheme://` and what follows,
/// up to a space, a quote, a `|` or the end; `.,;:!?)` at its end left
/// out), if one does.
fn link(c: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    while j < c.len() && (c[j].is_ascii_alphanumeric() || matches!(c[j], '+' | '.' | '-')) {
        j += 1;
    }
    if c.get(j) != Some(&':') || c.get(j + 1) != Some(&'/') || c.get(j + 2) != Some(&'/') {
        return None;
    }
    let mut end = j + 3;
    while end < c.len() && !c[end].is_whitespace() && !matches!(c[end], '"' | '|' | '<' | '>') {
        end += 1;
    }
    while end > j + 3 && matches!(c[end - 1], '.' | ',' | ';' | ':' | '!' | '?' | ')') {
        end -= 1;
    }
    (end > j + 3).then_some(end - i)
}

/// The semantic tokens of a text on one line, its first character at
/// `line`, `col`: the text as `ty` (with `mods`), its color codes, `|r` and
/// `|n` keywords, its formats parameters (as `~Name` in `TriggerStrings`),
/// `TRIGSTR_<n>` a macro (the text it stands for); a link stays text (the
/// editor underlines it).
pub fn semantic_tokens(text: &str, line: usize, col: usize, ty: SemanticType, mods: Modifiers) -> Vec<SemanticToken> {
    let len = text.chars().count();
    let mut out = Vec::new();
    let mut at = 0;
    for m in scan(text) {
        let marked = match m.kind {
            MarkupKind::Color(_) | MarkupKind::Reset | MarkupKind::NewLine => SemanticType::Keyword,
            MarkupKind::Format => SemanticType::Parameter,
            MarkupKind::TrigStr => SemanticType::Macro,
            MarkupKind::Link => continue,
        };
        if m.start > at {
            out.push(SemanticToken::new(line, col + at, col + m.start, ty, mods));
        }
        out.push(SemanticToken::new(line, col + m.start, col + m.end, marked, Modifiers::NONE));
        at = m.end;
    }
    if len > at {
        out.push(SemanticToken::new(line, col + at, col + len, ty, mods));
    }
    out
}

/// The tokens of a text written on line `at` of the file (`line` its
/// text), from column `col` to `end_col` (end exclusive), `quote`
/// characters at each end its quotes (0 or 1): it as `ty`, its markup
/// highlighted. `None` when it has no markup (but links) or isn't there.
pub fn marked_tokens(line: &str, at: usize, col: usize, end_col: usize, quote: usize, ty: SemanticType, mods: Modifiers) -> Option<Vec<SemanticToken>> {
    if col == 0 || end_col < col + 2 * quote {
        return None;
    }
    let text: String = line.chars().skip(col - 1 + quote).take(end_col - col - 2 * quote).collect();
    if scan(&text).iter().all(|m| m.kind == MarkupKind::Link) {
        return None;
    }
    let mut out = Vec::new();
    if quote > 0 {
        out.push(SemanticToken::new(at, col, col + quote, ty, mods));
    }
    out.extend(semantic_tokens(&text, at, col + quote, ty, mods));
    if quote > 0 {
        out.push(SemanticToken::new(at, end_col - quote, end_col, ty, mods));
    }
    Some(out)
}

/// Is every `//` in `text` part of a link (`http://`)?
pub fn slashes_in_links(text: &str) -> bool {
    let links: Vec<Markup> = scan(text).into_iter().filter(|m| m.kind == MarkupKind::Link).collect();
    let c: Vec<char> = text.chars().collect();
    (0..c.len().saturating_sub(1)).filter(|&k| c[k] == '/' && c[k + 1] == '/').all(|k| links.iter().any(|l| l.start <= k && k + 2 <= l.end))
}

#[cfg(test)]
#[path = "markup.test.rs"]
mod tests;
