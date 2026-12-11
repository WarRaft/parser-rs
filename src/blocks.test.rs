use super::*;

fn block(opener: &'static str, closer: &'static str, line: usize, parts: &[usize], end: Option<usize>, until: usize) -> Block {
    Block { opener, closer, line, parts: parts.to_vec(), end, until }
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
