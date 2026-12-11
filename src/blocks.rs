//! A language's blocks, one model for every use: formatting (a line's
//! level), folding, outline and sticky scroll (a declaration's end), and
//! closing what's left open as a line is broken (`loop` → `endloop`).
//! Each language finds its blocks by its tokens (`jass_rs::blocks` ...);
//! what's worked out of them is here, the same for all.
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
    /// The opener's line (1-based).
    pub line: usize,
    /// The lines that split its body, standing at its own level (an
    /// `if`'s `elseif` and `else`).
    pub parts: Vec<usize>,
    /// Its closer's line; `None`: not closed.
    pub end: Option<usize>,
    /// The line it stops at: its closer's, an outer closer's that cut it
    /// off, or past the end (the line count + 1).
    pub until: usize,
}

impl Block {
    /// Is `line` inside it (not its opener's, a part's or its closer's)?
    pub fn holds(&self, line: usize) -> bool {
        self.line < line && line < self.until && !self.parts.contains(&line)
    }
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
/// one of its kind (an `if` typed above an `endif` of another), that
/// earlier one, left open in the same block as it.
pub fn to_close(blocks: &[Block], line: usize) -> Option<&Block> {
    let here = blocks.iter().filter(|b| b.line == line).last()?;
    if here.end.is_none() {
        return Some(here);
    }
    // The innermost block around it, of another kind: what both must be in.
    let around = blocks.iter().filter(|b| b.opener != here.opener && b.holds(line)).max_by_key(|b| b.line);
    let open_before = blocks.iter().any(|b| b.opener == here.opener && b.end.is_none() && b.line < line && around.is_none_or(|a| a.line < b.line));
    open_before.then_some(here)
}

#[cfg(test)]
#[path = "blocks.test.rs"]
mod tests;
