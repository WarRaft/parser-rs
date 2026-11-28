use super::*;

#[test]
fn a_line_knows_where_each_character_is_written() {
    let mut l = Line::written("call ", Spelling::new("a.j", 3, 5), None);
    l.push("F()", Spelling::new("b.j", 9, 1), Some(0));
    assert_eq!(l.text, "call F()");
    assert_eq!(l.origin(1), Some((Spelling::new("a.j", 3, 5), None)));
    assert_eq!(l.origin(6), Some((Spelling::new("b.j", 9, 1), Some(0))));
    assert_eq!(l.origin(8), Some((Spelling::new("b.j", 9, 3), Some(0))));
    assert_eq!(l.origin(9), None);
}

#[test]
fn a_parameter_becomes_its_argument_written_where_it_s_given() {
    // `//! textmacro T takes NAME` ... body `function $NAME$_init takes ...`
    let body = Line::written("function $NAME$_init $X$ $$", Spelling::new("m.j", 2, 1), Some(0));
    let arg = Line::written("Hero", Spelling::new("u.j", 7, 24), None);
    let made = body.substitute(&["NAME".to_string()], &[arg]);
    assert_eq!(made.text, "function Hero_init $X$ $$");
    // `function ` from the body; `Hero` from the call; `_init` from the body again.
    assert_eq!(made.origin(1), Some((Spelling::new("m.j", 2, 1), Some(0))));
    assert_eq!(made.origin(10), Some((Spelling::new("u.j", 7, 24), None)));
    assert_eq!(made.origin(14), Some((Spelling::new("m.j", 2, 16), Some(0))));
}

#[test]
fn mapped_text_its_origins_and_chains() {
    let mut m = Mapped::default();
    let outer = m.expansion(Expansion { name: "A".into(), defined: Spelling::new("m.j", 1, 1), used: Spelling::new("u.j", 5, 1), parent: None });
    let inner = m.expansion(Expansion { name: "B".into(), defined: Spelling::new("m.j", 9, 1), used: Spelling::new("m.j", 2, 1), parent: Some(outer) });
    m.push_line(&Line::written("globals", Spelling::new("u.j", 1, 1), None));
    m.push_line(&Line::written("    integer x", Spelling::new("m.j", 10, 1), Some(inner)));
    assert_eq!(m.text, "globals\n    integer x\n");
    assert_eq!(m.origin(2, 5), Some((Spelling::new("m.j", 10, 5), Some(inner))));
    assert_eq!(m.chain(Some(inner)).iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["B", "A"]);
    // A line a macro made is said where the outermost macro is used.
    assert_eq!(m.written_line(2), Some(Spelling::new("u.j", 5, 1)));
    assert_eq!(m.written_line(1), Some(Spelling::new("u.j", 1, 1)));
}

#[test]
fn an_empty_line_keeps_where_it_s_written() {
    let empty = Line::written("", Spelling::new("m.j", 4, 1), None);
    let made = empty.substitute(&[], &[]);
    assert_eq!(made.text, "");
    let mut m = Mapped::default();
    m.push_line(&made);
    assert_eq!(m.written_line(1), Some(Spelling::new("m.j", 4, 1)));
}

#[test]
fn two_expansions_seen_as_one() {
    // inner: a.j's line 1 made by a macro `M` (defined at a.j:9) from `X`.
    let mut inner = Mapped::default();
    let m = inner.expansion(Expansion { name: "M".into(), defined: Spelling::new("a.j", 9, 1), used: Spelling::new("a.j", 1, 1), parent: None });
    let mut l = Line::written("call ", Spelling::new("a.j", 9, 5), Some(m));
    l.push("F()", Spelling::new("a.j", 1, 3), None);
    inner.push_line(&l);
    // outer: the inner text as it is (its name `a.j*`).
    let mut outer = Mapped::default();
    outer.push_line(&Line::written("call F()", Spelling::new("a.j*", 1, 1), None));
    let both = Mapped::compose(&outer, &inner, "a.j*");
    assert_eq!(both.origin(1, 1), Some((Spelling::new("a.j", 9, 5), Some(m))));
    assert_eq!(both.origin(1, 7), Some((Spelling::new("a.j", 1, 4), None)));
}
