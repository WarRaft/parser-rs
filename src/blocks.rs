//! A language's blocks, one model for every use: formatting (a line's
//! level), folding, outline and sticky scroll (a declaration's end), and
//! closing what's left open as a line is broken (`loop` → `endloop`).
//! Each language finds its blocks by its tokens (`jass_rs::blocks`,
//! `lua_rs::blocks`; `{ }` languages by [`brackets`]: Zinc, AngelScript,
//! cJass); what's worked out of them is here, the same for all.
//!
//! A block is read tolerantly, as code is typed: a closer closes the
//! innermost open block it closes, and any opened inside it and not
//! closed stop there, left open (`end: None`).

/// One block: what opened it and where, where it's split (an `if`'s
/// `elseif` and `else`), where it ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// What opens it, in its language's words: `function`, `if`, `{`,
    /// `//! textmacro`.
    pub opener: &'static str,
    /// What closes it: `endfunction`, `}`, `//! endtextmacro`.
    pub closer: &'static str,
    /// The opener's line and column (1-based, codepoints).
    pub line: usize,
    pub col: usize,
    /// Where the statement it's the block of starts: a keyword block's
    /// opener; a `{`'s, the first token after the `;`, `{` or `}` before
    /// it (`function f() {` from `function`). A declaration whose name is
    /// in there has it for its body ([`body`]).
    pub head: (usize, usize),
    /// The lines that split its body, standing at its own level (an
    /// `if`'s `elseif` and `else`).
    pub parts: Vec<usize>,
    /// Its closer's line; `None`: not closed.
    pub end: Option<usize>,
    /// The line it stops at: its closer's, an outer closer's that cut it
    /// off, or past the end (the line count + 1).
    pub until: usize,
    /// Where exactly: that closer's line and column; past the end
    /// `(until, 0)`.
    pub stop: (usize, usize),
}

impl Block {
    /// Is `line` inside it (not its opener's, a part's or its closer's)?
    pub fn holds(&self, line: usize) -> bool {
        self.line < line && line < self.until && !self.parts.contains(&line)
    }
}

/// Builds a language's blocks as its tokens come, the one place they're
/// opened, split and closed: a language says only which of its tokens
/// open, split and close what. Read tolerantly, as code is typed: a
/// closer closes the innermost open block it closes, those inside it left
/// open stop there; a closer with nothing to close is nothing.
#[derive(Debug, Default)]
pub struct Builder {
    out: Vec<Block>,
    /// The open blocks, innermost last: their indexes in `out`.
    stack: Vec<usize>,
}

impl Builder {
    pub fn new() -> Builder {
        Builder::default()
    }

    /// A block opened by `opener` at `at` (line, column), to be closed by
    /// `closer`, of the statement starting at `head`.
    pub fn open(&mut self, opener: &'static str, closer: &'static str, at: (usize, usize), head: (usize, usize)) {
        self.stack.push(self.out.len());
        self.out.push(Block { opener, closer, line: at.0, col: at.1, head, parts: Vec::new(), end: None, until: 0, stop: (0, 0) });
    }

    /// The innermost open block.
    pub fn top(&self) -> Option<&Block> {
        self.stack.last().map(|&b| &self.out[b])
    }

    /// A part of the innermost open block at `line` (an `if`'s `else`), if
    /// it's `opener`'s.
    pub fn part(&mut self, opener: &str, line: usize) {
        if let Some(&b) = self.stack.last().filter(|&&b| self.out[b].opener == opener) {
            self.out[b].parts.push(line);
        }
    }

    /// `closer` at `at` closes the innermost open block it closes; those
    /// opened inside it stop there. Whether it closed one.
    pub fn close(&mut self, closer: &str, at: (usize, usize)) -> bool {
        let Some(k) = self.stack.iter().rposition(|&b| self.out[b].closer == closer) else { return false };
        for &b in &self.stack[k..] {
            self.out[b].until = at.0;
            self.out[b].stop = at;
        }
        self.out[self.stack[k]].end = Some(at.0);
        self.stack.truncate(k);
        true
    }

    /// The blocks, in the order they opened; those left open go on past
    /// the end, line `past` (the line count + 1).
    pub fn finish(mut self, past: usize) -> Vec<Block> {
        for &b in &self.stack {
            self.out[b].until = past;
            self.out[b].stop = (past, 0);
        }
        self.out
    }
}

/// The blocks of brackets among `tokens` (one language's, comments not
/// among them): `{ }`, `( )`, `[ ]`. A `{`'s statement starts after the
/// `;`, `{` or `}` before it (`head`). Blocks proper are the `{ }` ones
/// (folds, bodies, what Enter closes); the formatter lays lines out by
/// all three ([`crate::format::braces`]).
pub fn brackets(tokens: &[Token<TokenKind>]) -> Vec<Block> {
    let past = tokens.iter().map(|t| t.end_line).max().unwrap_or(0) + 1;
    let mut b = Builder::new();
    let mut head: Option<(usize, usize)> = None;
    for t in tokens {
        let at = (t.line, t.col);
        match t.kind {
            TokenKind::Eof => {}
            TokenKind::Punct(Punct::LBrace) => b.open("{", "}", at, head.take().unwrap_or(at)),
            TokenKind::Punct(Punct::LParen) => b.open("(", ")", at, *head.get_or_insert(at)),
            TokenKind::Punct(Punct::LBracket) => b.open("[", "]", at, *head.get_or_insert(at)),
            TokenKind::Punct(Punct::RBrace) => {
                b.close("}", at);
                head = None;
            }
            TokenKind::Punct(Punct::Semicolon) => head = None,
            TokenKind::Punct(p) => {
                match p {
                    Punct::RParen => b.close(")", at),
                    Punct::RBracket => b.close("]", at),
                    _ => false,
                };
                head.get_or_insert(at);
            }
            _ => {
                head.get_or_insert(at);
            }
        }
    }
    b.finish(past)
}

/// The tokens of line `line` (no end of file).
pub fn line_tokens(tokens: &[Token<TokenKind>], line: usize) -> Vec<&Token<TokenKind>> {
    tokens.iter().filter(|t| t.line == line && t.kind != TokenKind::Eof).collect()
}

/// What a statement's line lacks: it starts with one of `starts` (`here`,
/// its tokens after any modifiers), has more after it, and lacks `word`
/// (an `if` its `then`, a `while` its `do`): `text` (` then`) to go after
/// its last token, at that column (1-based, codepoints).
pub fn lacking(here: &[&Token<TokenKind>], starts: &[Kw], word: Kw, text: &'static str) -> Option<(usize, &'static str)> {
    let first = match here.first()?.kind {
        TokenKind::Keyword(k) => k,
        _ => return None,
    };
    let lacks = starts.contains(&first) && here.len() > 1 && !here.iter().any(|t| t.kind == TokenKind::Keyword(word));
    lacks.then(|| (here.last().expect("more than one").end_col, text))
}

/// The `{ }` block a declaration whose name is at `line`, `col` heads:
/// the one whose statement has it before its `{` (none: a prototype,
/// `function f();`).
pub fn body(blocks: &[Block], line: usize, col: usize) -> Option<&Block> {
    blocks.iter().find(|b| b.opener == "{" && b.head <= (line, col) && (line, col) < (b.line, b.col))
}

/// What a line broken after an opener's line closes ([`to_close`]'s
/// closer), and what its line lacks: `then` after an `if`, `do` after a
/// `while`, at a column (1-based, codepoints) the opener's language says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Close {
    pub closer: Option<&'static str>,
    pub insert: Option<(usize, &'static str)>,
}

/// Each line's level (`lines` of them): the blocks it's inside.
pub fn levels(blocks: &[Block], lines: usize) -> Vec<usize> {
    // What each line adds to the one before: a block's first line inside
    // +1, its stop -1; a part out and back in.
    let mut step = vec![0i64; lines + 2];
    let mut add = |line: usize, by: i64| {
        if line <= lines {
            step[line] += by;
        }
    };
    for b in blocks {
        if b.until <= b.line + 1 {
            continue;
        }
        add(b.line + 1, 1);
        add(b.until, -1);
        for &p in b.parts.iter().filter(|&&p| b.line < p && p < b.until) {
            add(p, -1);
            add(p + 1, 1);
        }
    }
    let mut level = 0i64;
    (1..=lines).map(|l| {
        level += step[l];
        level.max(0) as usize
    }).collect()
}

/// What folds, each its first line and its closer's (1-based): a closed
/// block from its opener to its first part, each part to the next, the
/// last to its closer. Nothing between: none.
pub fn folds(blocks: &[Block]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for b in blocks {
        let Some(end) = b.end else { continue };
        let mut from = b.line;
        for &p in b.parts.iter().chain([&end]) {
            if p > from + 1 {
                out.push((from, p));
            }
            from = p;
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The block to close when a line is broken after `line`: the last one
/// opened on it, if it's left open; or, closed by a closer of an earlier
/// one of its kind (the same closer: an `if` typed above an `endif` of
/// another, a Lua `if` above its function's `end`), left open in the same
/// block of another kind as it: it.
pub fn to_close(blocks: &[Block], line: usize) -> Option<&Block> {
    let here = blocks.iter().filter(|b| b.line == line).last()?;
    if here.end.is_none() {
        return Some(here);
    }
    // Its kind is its closer (Lua's `end` closes any of its blocks). The
    // innermost block around it of another kind: what both must be in.
    let around = blocks.iter().filter(|b| b.closer != here.closer && b.holds(line)).max_by_key(|b| b.line);
    let open_before = blocks.iter().any(|b| b.closer == here.closer && b.end.is_none() && b.line < line && around.is_none_or(|a| a.line < b.line));
    open_before.then_some(here)
}

use crate::{Kw, Punct, Token, TokenKind};

#[cfg(test)]
#[path = "blocks.test.rs"]
mod tests;
