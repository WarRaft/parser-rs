//! Line breaks, one rule for every language and tool: `\r\n`, `\n` and a
//! lone `\r` each end a line, as the game reads a script's statements and
//! as VS Code counts lines (a JASS `//` comment is the exception: it goes
//! on past a lone `\r`, to a `\n`, as the game reads it: the lexer's
//! `comment_to_lf`; its lines are still counted so). Lines and columns of a
//! [`crate::Span`] count them so; anything that finds a line by its
//! number goes through here, so a file with lone carriage returns (old
//! Mac files, protected maps' scripts) is read where its spans point.

/// Is `c` a character that can break a line (`\n` or `\r`)? A `\r` before
/// a `\n` is part of that break: see [`break_len`] for where one ends.
pub fn is_break(c: char) -> bool {
    c == '\n' || c == '\r'
}

/// The bytes of the line break at the start of `rest`: 2 for `\r\n`, 1 for
/// `\n` or a lone `\r`, 0 for none.
pub fn break_len(rest: &str) -> usize {
    match rest.as_bytes() {
        [b'\r', b'\n', ..] => 2,
        [b'\n' | b'\r', ..] => 1,
        _ => 0,
    }
}

/// The byte offset where each line starts, line 1's (0) first. A break at
/// the very end starts one more (empty) line, as editors count.
pub fn line_starts(src: &str) -> Vec<usize> {
    let bytes = src.as_bytes();
    let mut starts = vec![0];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => {
                i += 2;
                starts.push(i);
            }
            b'\n' | b'\r' => {
                i += 1;
                starts.push(i);
            }
            _ => i += 1,
        }
    }
    starts
}

/// How many lines `src` has, as [`line_starts`] counts them.
pub fn line_count(src: &str) -> usize {
    line_starts(src).len()
}

/// The lines of `src` without their breaks, as `str::lines` gives them (no
/// empty line after a break at the end) but with a lone `\r` a break too.
pub fn lines(src: &str) -> Lines<'_> {
    Lines { rest: src }
}

/// See [`lines`].
pub struct Lines<'a> {
    rest: &'a str,
}

impl<'a> Iterator for Lines<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        if self.rest.is_empty() {
            return None;
        }
        let end = self.rest.find(is_break).unwrap_or(self.rest.len());
        let line = &self.rest[..end];
        self.rest = &self.rest[end + break_len(&self.rest[end..])..];
        Some(line)
    }
}

/// Every line of `src` without its break, as editors count them: one more
/// than its breaks (an empty one after a break at the end), as
/// `str::split('\n')` gives them for `\n` alone.
pub fn split(src: &str) -> impl Iterator<Item = &str> {
    let starts = line_starts(src);
    let ends: Vec<usize> = starts.iter().skip(1).copied().chain(std::iter::once(src.len())).collect();
    starts.into_iter().zip(ends).map(move |(s, e)| {
        let line = &src[s..e];
        &line[..line.len() - line.len().min(trailing_break(line))]
    })
}

/// Every line of `src` with its break, as `str::split_inclusive('\n')`
/// gives them for `\n` alone: joined again, they're `src`.
pub fn split_inclusive(src: &str) -> impl Iterator<Item = &str> {
    let mut starts = line_starts(src);
    if starts.last() == Some(&src.len()) {
        starts.pop();
    }
    let ends: Vec<usize> = starts.iter().skip(1).copied().chain(std::iter::once(src.len())).collect();
    starts.into_iter().zip(ends).map(move |(s, e)| &src[s..e])
}

fn trailing_break(line: &str) -> usize {
    if line.ends_with("\r\n") {
        2
    } else if line.ends_with('\n') || line.ends_with('\r') {
        1
    } else {
        0
    }
}

/// Line `n` (from 1) of `src`, without its break.
pub fn line(src: &str, n: usize) -> Option<&str> {
    lines(src).nth(n.checked_sub(1)?)
}

/// `src` with every line break made `\n`: for tools that split on `\n`
/// themselves. Lines keep their numbers; a `\r\n`'s line keeps its
/// columns.
pub fn normalize(src: &str) -> std::borrow::Cow<'_, str> {
    if !src.contains('\r') {
        return std::borrow::Cow::Borrowed(src);
    }
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(at) = rest.find('\r') {
        out.push_str(&rest[..at]);
        out.push('\n');
        rest = &rest[at + break_len(&rest[at..])..];
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

#[cfg(test)]
#[path = "lines.test.rs"]
mod tests;
