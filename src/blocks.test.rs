use super::*;
use crate::Punct;

fn block(opener: &'static str, closer: &'static str, line: usize, parts: &[usize], end: Option<usize>, until: usize) -> Block {
    Block { opener, closer, line, col: 1, head: (line, 1), parts: parts.to_vec(), end, until, stop: (until, 0) }
}

#[test]
fn levels_and_folds_of_blocks() {
    // 1 function, 2 if, 3 x, 4 else, 5 y, 6 endif, 7 endfunction
    let b = [block("function", "endfunction", 1, &[], Some(7), 7), block("if", "endif", 2, &[4], Some(6), 6)];
    assert_eq!(levels(&b, 7), [0, 1, 2, 1, 2, 1, 0]);
    assert_eq!(folds(&b), [(1, 7), (2, 4), (4, 6)]);
}

#[test]
fn what_a_line_break_closes() {
    // 1 function, 2 loop (open, cut off by 3 endfunction).
    let b = [block("function", "endfunction", 1, &[], Some(3), 3), block("loop", "endloop", 2, &[], None, 3)];
    assert_eq!(to_close(&b, 2).map(|b| b.closer), Some("endloop"));
    assert_eq!(to_close(&b, 1), None);
    // 1 function, 2 if (left open), 3 if (typed now), 4 endif, 5 endfunction:
    // the new one took the endif; the one before is open, so close it.
    let b = [block("function", "endfunction", 1, &[], Some(5), 5), block("if", "endif", 2, &[], None, 5), block("if", "endif", 3, &[], Some(4), 4)];
    assert_eq!(to_close(&b, 3).map(|b| b.line), Some(3));
    // An if open in another function: not this one's.
    let b = [
        block("function", "endfunction", 1, &[], Some(3), 3),
        block("if", "endif", 2, &[], None, 3),
        block("function", "endfunction", 4, &[], Some(7), 7),
        block("if", "endif", 5, &[], Some(6), 6),
    ];
    assert_eq!(to_close(&b, 5), None);
}

#[test]
fn brackets_and_bodies() {
    let src = "library A {\n    function f() {\n        if (x) { y(); }\n    }\n    function g();\n    function h() {\n";
    let spec = crate::lexer::LexSpec { puncts: &[Punct::LBrace, Punct::RBrace, Punct::LParen, Punct::RParen, Punct::Semicolon], ..crate::lexer::LexSpec::BASE };
    let lexed = crate::tokenize_lossy(src, &spec);
    let all = brackets(&lexed.tokens);
    // `( )` are blocks of the formatter's: `f()`, `if (x)`, `y()`, `g()`, `h()`.
    assert_eq!(all.iter().filter(|b| b.opener == "(").count(), 5);
    let b: Vec<Block> = all.into_iter().filter(|b| b.opener == "{").collect();
    let got: Vec<_> = b.iter().map(|b| (b.line, b.head, b.end)).collect();
    assert_eq!(got, [(1, (1, 1), None), (2, (2, 5), Some(4)), (3, (3, 9), Some(3)), (6, (6, 5), None)]);
    assert_eq!(body(&b, 2, 14).map(|b| b.end), Some(Some(4)));
    assert_eq!(body(&b, 5, 14), None);
    assert_eq!(body(&b, 1, 9).map(|b| b.line), Some(1));
}
