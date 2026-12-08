//! Quick fixes (the editor's light bulb) for the languages whose code is a
//! tree of statements in braces or `... end` (Zinc, Lua, AngelScript):
//! a place found by tokens, then **proved by reading the result again**:
//! the file fixed must give the tree the fix means (`meaning`: the
//! program's tree without its lines, an empty `else` being none), else
//! the fix isn't offered. JASS has its own, with more fixes (`jass-rs`'
//! `fix`).
//!
//! A language gives its lexer's [`LexSpec`], its tree (`None` when the
//! text doesn't parse), how its blocks close and what its lint found
//! (the unused locals, the modifiers that do nothing): [`Language`].

use crate::diagnostic::{apply_edits, Edit};
use crate::kind::{Kw, Punct, TokenKind};
use crate::lexer::{tokenize_lossy, LexSpec};
use crate::span::Span;
use crate::token::Token;
use crate::tree::Node;

/// What a language gives the fixes.
pub struct Language<'a> {
    pub spec: &'a LexSpec,
    /// The program's tree; `None` when it doesn't parse.
    pub tree: &'a dyn Fn(&str) -> Option<Node>,
    /// `else { }` (Zinc, AngelScript) rather than `else end` (Lua).
    pub braces: bool,
    /// The types a local may be of to go without a trace (AngelScript's
    /// value types: another's declaration runs its constructor); `None`:
    /// any.
    pub value_types: Option<&'a [&'a str]>,
}

/// A fix that can be made at some lines: its name, its title and its
/// edits.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub name: &'static str,
    pub title: &'static str,
    pub edits: Vec<Edit>,
}

/// What the language's lint found, that a fix takes away.
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// Unused locals: the line of each's declaration and its name.
    pub unused: Vec<(usize, String)>,
    /// Modifiers that do nothing (Zinc's `private` outside a library):
    /// each's line and word.
    pub modifiers: Vec<(usize, &'static str)>,
}

/// The fixes that change lines `from..=to` (from 1) of `src`, each place
/// alone, proved: an empty `else` removed (no comment in it), an unused
/// local removed with its line (its value a literal or a name, the line
/// its alone), a modifier that does nothing removed.
pub fn actions(src: &str, lang: &Language, found: &Found, from: usize, to: usize) -> Vec<Action> {
    let lexed = tokenize_lossy(src, lang.spec);
    let toks: Vec<&Token<TokenKind>> = lexed.tokens.iter().filter(|t| !matches!(t.kind, TokenKind::Eof)).collect();
    let within = |l: usize| (from..=to).contains(&l);
    let commented = |a: (usize, usize), b: (usize, usize)| lexed.comments.iter().any(|c| (c.start_line, c.start_col) >= a && (c.start_line, c.start_col) < b);
    let mut offered: Vec<(Action, Change)> = Vec::new();

    // `else {}` / `else end`.
    for (i, t) in toks.iter().enumerate() {
        if !matches!(t.kind, TokenKind::Keyword(Kw::Else)) || !within(t.line) || i == 0 {
            continue;
        }
        let prev = toks[i - 1];
        let (end, closer) = if lang.braces {
            match (toks.get(i + 1), toks.get(i + 2)) {
                (Some(o), Some(c)) if is(o, Punct::LBrace) && is(c, Punct::RBrace) => ((c.end_line, c.end_col), (c.line, c.col)),
                _ => continue,
            }
        } else {
            match toks.get(i + 1) {
                Some(e) if matches!(e.kind, TokenKind::Keyword(Kw::End)) => ((t.end_line, t.end_col), (e.line, e.col)),
                _ => continue,
            }
        };
        if commented((t.line, t.col), closer) {
            continue;
        }
        let edit = Edit { span: Span::new(prev.end_line, prev.end_col, end.0, end.1), text: String::new() };
        offered.push((Action { name: "empty-else", title: "Remove the empty 'else'", edits: vec![edit] }, Change::None));
    }

    // An unused local's line.
    for (line, name) in &found.unused {
        if !within(*line) || lexed.comments.iter().any(|c| c.start_line <= *line && c.end_line >= *line) {
            continue;
        }
        let on: Vec<&&Token<TokenKind>> = toks.iter().filter(|t| t.line == *line).collect();
        if !lone_local(&on, name, lang) {
            continue;
        }
        let edit = Edit { span: Span::new(*line, 1, line + 1, 1), text: String::new() };
        offered.push((Action { name: "unused-local", title: "Remove the unused local", edits: vec![edit] }, Change::Gone(*line)));
    }

    // A modifier that does nothing.
    for (line, word) in &found.modifiers {
        if !within(*line) {
            continue;
        }
        let Some(t) = toks.iter().find(|t| t.line == *line && matches!(&t.kind, TokenKind::Keyword(k) if k.to_string().trim_matches('\'') == *word)) else { continue };
        let next = toks.iter().find(|n| (n.line, n.col) > (t.line, t.col));
        let end = next.map_or((t.end_line, t.end_col), |n| (n.line, n.col));
        let edit = Edit { span: Span::new(t.line, t.col, end.0, end.1), text: String::new() };
        let title = if *word == "public" { "Remove 'public'" } else { "Remove 'private'" };
        offered.push((Action { name: "useless-modifier", title, edits: vec![edit] }, Change::Word(*line, word)));
    }

    if offered.is_empty() {
        return Vec::new();
    }
    let Some(tree) = (lang.tree)(src) else { return Vec::new() };
    offered
        .into_iter()
        .filter(|(a, change)| (lang.tree)(&apply_edits(src, &a.edits)).is_some_and(|fixed| meaning(&fixed, &Change::None) == meaning(&tree, change)))
        .map(|(a, _)| a)
        .collect()
}

/// What a fix takes out of the tree: nothing (an empty `else` is none
/// anyway), the local declared at a line, a word of the labels at a line.
enum Change {
    None,
    Gone(usize),
    Word(usize, &'static str),
}

fn is(t: &Token<TokenKind>, p: Punct) -> bool {
    matches!(t.kind, TokenKind::Punct(q) if q == p)
}

/// Whether a line's tokens are one local's declaration alone, of `name`:
/// `[local | const] type... name [= value] [;]`, its value a literal, a
/// name or a negative number (making it does nothing).
fn lone_local(on: &[&&Token<TokenKind>], name: &str, lang: &Language) -> bool {
    let at = on.iter().position(|t| matches!(&t.kind, TokenKind::Ident(n) if n == name));
    let Some(at) = at else { return false };
    let head = &on[..at];
    let words = head.iter().all(|t| matches!(t.kind, TokenKind::Ident(_) | TokenKind::Keyword(_)));
    let lua = head.len() == 1 && matches!(head[0].kind, TokenKind::Keyword(Kw::Local));
    if !words || (head.is_empty() && !lua) {
        return false;
    }
    if let Some(types) = lang.value_types {
        // The words before the name but `const`: one, a value type.
        let ty: Vec<String> = head
            .iter()
            .filter(|t| !matches!(t.kind, TokenKind::Keyword(Kw::Const)))
            .map(|t| match &t.kind {
                TokenKind::Ident(n) => n.clone(),
                TokenKind::Keyword(k) => k.to_string().trim_matches('\'').to_string(),
                _ => String::new(),
            })
            .collect();
        if !matches!(ty.as_slice(), [t] if types.contains(&t.as_str())) {
            return false;
        }
    }
    let mut rest = &on[at + 1..];
    if rest.last().is_some_and(|t| is(t, Punct::Semicolon)) {
        rest = &rest[..rest.len() - 1];
    }
    match rest {
        [] => true,
        [eq, value] => is(eq, Punct::Assign) && plain(value),
        [eq, minus, value] => is(eq, Punct::Assign) && is(minus, Punct::Minus) && matches!(value.kind, TokenKind::Int(_) | TokenKind::Real(_)),
        _ => false,
    }
}

/// A value whose making does nothing: a literal or a name.
fn plain(t: &Token<TokenKind>) -> bool {
    matches!(t.kind, TokenKind::Int(_) | TokenKind::Real(_) | TokenKind::Str(_) | TokenKind::Ident(_) | TokenKind::Keyword(Kw::True | Kw::False | Kw::Null | Kw::Nil))
}

/// A tree as text, without its lines (`(line n)` in its labels): what a
/// program means. An empty `Else` is left out, and what `change` takes:
/// a `Local` at its line, a word of the labels at its line.
fn meaning(tree: &Node, change: &Change) -> String {
    fn line_of(l: &str) -> Option<usize> {
        l.rsplit_once(" (line ")?.1.strip_suffix(')')?.parse().ok()
    }
    fn write(node: &Node, depth: usize, change: &Change, out: &mut String) {
        let line = line_of(&node.label);
        let mut label = match node.label.rfind(" (line ") {
            Some(at) if node.label.ends_with(')') => node.label[..at].to_string(),
            _ => node.label.clone(),
        };
        if let Change::Word(l, w) = change
            && line == Some(*l)
        {
            label = label.replacen(&format!(" {w}"), "", 1);
        }
        out.extend(std::iter::repeat_n(' ', depth));
        out.push_str(&label);
        out.push('\n');
        for c in &node.children {
            if c.label == "Else" && c.children.is_empty() {
                continue;
            }
            if let Change::Gone(l) = change
                && c.label.starts_with("Local ")
                && line_of(&c.label) == Some(*l)
            {
                continue;
            }
            write(c, depth + 1, change, out);
        }
    }
    let mut out = String::new();
    write(tree, 0, change, &mut out);
    out
}
