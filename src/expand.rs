//! Text put in place, with where every piece of it is written: the one
//! engine of macros (vJASS's `textmacro`, cJass's `define`) and includes
//! (`//! import`, `include`), for the editor and the build alike (the
//! wc3-rs README, "Languages", "Macros").
//!
//! The text made is [`Mapped`]: its pieces, each a run of one line that
//! comes from one place ([`Spelling`]: a file, a line, a column), and the
//! expansion that put it there ([`Expansion`]: a macro used, where it's
//! defined and where it's used, the expansion it's in). So a position of
//! the text made tells where its text is written (clang's spelling
//! location) and the chain of expansions that made it (its expansion
//! locations): a problem caused by a macro's body alone is said at its
//! definition, one caused by an argument where the macro is used.

/// Where text is written: a file, a line, the column of its first
/// character (1-based, codepoints).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spelling {
    pub file: String,
    pub line: usize,
    pub col: usize,
}

impl Spelling {
    pub fn new(file: &str, line: usize, col: usize) -> Spelling {
        Spelling { file: file.to_string(), line, col }
    }

    /// `n` characters further on its line.
    pub fn at(&self, n: usize) -> Spelling {
        Spelling { col: self.col + n, ..self.clone() }
    }
}

/// A macro used: its name, where it's defined (the definition's line),
/// where it's used, and the expansion it's used in (`None`: in the text as
/// written).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expansion {
    pub name: String,
    pub defined: Spelling,
    pub used: Spelling,
    pub parent: Option<usize>,
}

/// A run of one line of the text made that comes from one place: on the
/// made text's `line` (1-based), from `col` (1-based, codepoints), `len`
/// characters; written at `from`; put there by `expansion` (`None`: as
/// written).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub line: usize,
    pub col: usize,
    pub len: usize,
    pub from: Spelling,
    pub expansion: Option<usize>,
}

/// One line of text being made, with its pieces (columns from 1 on this
/// line), before it's put in [`Mapped`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    /// `(col, len, from, expansion)`.
    pub pieces: Vec<(usize, usize, Spelling, Option<usize>)>,
}

impl Line {
    /// `text` (without line breaks), written at `from`.
    pub fn written(text: &str, from: Spelling, expansion: Option<usize>) -> Line {
        let mut l = Line::default();
        // An empty line keeps where it's written: a piece of no characters.
        if text.is_empty() {
            l.pieces.push((1, 0, from, expansion));
        } else {
            l.push(text, from, expansion);
        }
        l
    }

    /// Appends `text`, written at `from`.
    pub fn push(&mut self, text: &str, from: Spelling, expansion: Option<usize>) {
        let len = text.chars().count();
        if len == 0 {
            return;
        }
        let col = self.text.chars().count() + 1;
        self.text.push_str(text);
        self.pieces.push((col, len, from, expansion));
    }

    /// Appends the characters `from..to` (columns, 1-based, end exclusive)
    /// of `other`, keeping where each is written.
    pub fn push_part(&mut self, other: &Line, from: usize, to: usize) {
        for (col, len, spelled, expansion) in &other.pieces {
            let (a, b) = ((*col).max(from), (col + len).min(to));
            if a >= b {
                continue;
            }
            let text: String = other.text.chars().skip(a - 1).take(b - a).collect();
            self.push(&text, spelled.at(a - col), *expansion);
        }
    }

    /// Where the character at `col` is written, and its expansion.
    pub fn origin(&self, col: usize) -> Option<(Spelling, Option<usize>)> {
        self.pieces.iter().find(|(c, len, _, _)| (*c..c + len).contains(&col)).map(|(c, _, s, e)| (s.at(col - c), *e))
    }

    /// Each `$name$` of this line (vJASS's textmacro parameter) replaced
    /// by the argument given for `name`, the rest as it is; what isn't a
    /// parameter's name between two `$` stays, both `$` (`$X$Y$`: `Y`
    /// isn't looked at).
    pub fn substitute(&self, params: &[String], args: &[Line]) -> Line {
        let chars: Vec<char> = self.text.chars().collect();
        let mut out = Line::default();
        let mut start = 1;
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '$'
                && let Some(len) = chars[i + 1..].iter().position(|c| *c == '$')
            {
                let name: String = chars[i + 1..i + 1 + len].iter().collect();
                if let Some(k) = params.iter().position(|p| *p == name) {
                    out.push_part(self, start, i + 1);
                    let arg = &args[k];
                    out.push_part(arg, 1, arg.text.chars().count() + 1);
                    i += len + 2;
                    start = i + 1;
                    continue;
                }
                // Not one: the pair as it is, its second `$` no start
                // of another (JassHelper's `Ttextmacro.run`).
                i += len + 2;
                continue;
            }
            i += 1;
        }
        out.push_part(self, start, chars.len() + 1);
        // Nothing left (an empty line): it keeps where it's written.
        if out.pieces.is_empty()
            && let Some((_, _, from, expansion)) = self.pieces.first()
        {
            out.pieces.push((1, 0, from.clone(), *expansion));
        }
        out
    }
}

/// Text made of pieces from several places: see the module.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mapped {
    pub text: String,
    pub pieces: Vec<Piece>,
    pub expansions: Vec<Expansion>,
    /// The number of lines made.
    pub lines: usize,
}

impl Mapped {
    /// Adds an expansion, its index.
    pub fn expansion(&mut self, e: Expansion) -> usize {
        self.expansions.push(e);
        self.expansions.len() - 1
    }

    /// Appends `line` and a line break.
    pub fn push_line(&mut self, line: &Line) {
        self.lines += 1;
        self.text.push_str(&line.text);
        self.text.push('\n');
        for (col, len, from, expansion) in &line.pieces {
            self.pieces.push(Piece { line: self.lines, col: *col, len: *len, from: from.clone(), expansion: *expansion });
        }
    }

    /// Where the character at `line`, `col` (1-based) of the text made is
    /// written, and the expansion that put it there.
    pub fn origin(&self, line: usize, col: usize) -> Option<(Spelling, Option<usize>)> {
        let first = self.pieces.partition_point(|p| p.line < line);
        self.pieces[first..]
            .iter()
            .take_while(|p| p.line == line)
            .find(|p| (p.col..p.col + p.len).contains(&col))
            .map(|p| (p.from.at(col - p.col), p.expansion))
    }

    /// The expansions `expansion` is in, itself first, the outermost last.
    pub fn chain(&self, expansion: Option<usize>) -> Vec<&Expansion> {
        let mut out = Vec::new();
        let mut at = expansion;
        while let Some(k) = at {
            let e = &self.expansions[k];
            out.push(e);
            at = e.parent;
        }
        out
    }

    /// `outer`, a text made over `inner`'s text (named `inner_name` in its
    /// pieces), with where each piece of it is written as `inner` says:
    /// two expansions one after the other (cJass's, then JassHelper's)
    /// seen as one. A piece of `outer` from `inner`'s text keeps `outer`'s
    /// expansion when it has one, else takes `inner`'s.
    pub fn compose(outer: &Mapped, inner: &Mapped, inner_name: &str) -> Mapped {
        let shift = inner.expansions.len();
        let through = |s: &Spelling| -> Spelling {
            if s.file == inner_name { inner.origin(s.line, s.col).map_or_else(|| s.clone(), |(sp, _)| sp) } else { s.clone() }
        };
        let mut out = Mapped { text: outer.text.clone(), pieces: Vec::new(), expansions: inner.expansions.clone(), lines: outer.lines };
        for e in &outer.expansions {
            out.expansions.push(Expansion { name: e.name.clone(), defined: through(&e.defined), used: through(&e.used), parent: e.parent.map(|p| p + shift) });
        }
        for p in &outer.pieces {
            let mine = p.expansion.map(|k| k + shift);
            if p.from.file != inner_name {
                out.pieces.push(Piece { expansion: mine, ..p.clone() });
                continue;
            }
            // The run of `inner`'s text it is, split where `inner`'s pieces are.
            let mut col = 0;
            if p.len == 0 {
                let (from, e) = inner.origin(p.from.line, p.from.col).unwrap_or((p.from.clone(), None));
                out.pieces.push(Piece { from, expansion: mine.or(e), ..p.clone() });
                continue;
            }
            while col < p.len {
                let at = p.from.col + col;
                let found = inner.pieces.iter().find(|q| q.line == p.from.line && (q.col..q.col + q.len).contains(&at));
                let (from, e, len) = match found {
                    Some(q) => (q.from.at(at - q.col), q.expansion, (q.col + q.len - at).min(p.len - col)),
                    None => (p.from.at(col), None, p.len - col),
                };
                out.pieces.push(Piece { line: p.line, col: p.col + col, len, from, expansion: mine.or(e) });
                col += len;
            }
        }
        out
    }

    /// Where line `line` of the text made is said to be in the text as
    /// written: where the outermost expansion it's in is used, else where
    /// its first piece is written.
    pub fn written_line(&self, line: usize) -> Option<Spelling> {
        let first = self.pieces.partition_point(|p| p.line < line);
        let p = self.pieces.get(first).filter(|p| p.line == line)?;
        Some(match self.chain(p.expansion).last() {
            Some(outer) => outer.used.clone(),
            None => p.from.clone(),
        })
    }
}

#[cfg(test)]
#[path = "expand.test.rs"]
mod tests;
