use super::*;

#[test]
fn a_header_s_settings_and_where_they_are() {
    let h = header("\u{feff}// @vjass.enable=0\n  //  @lint.unused-local = off  \n\nglobals\n// @jass.strict=1\n", "//");
    assert_eq!(h.end_line, 4);
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    let s: Vec<_> = h.settings.iter().map(|s| (s.section.as_str(), s.key.as_str(), s.value.as_str(), s.line)).collect();
    assert_eq!(s, [("vjass", "enable", "0", 1), ("lint", "unused-local", "off", 2)]);
    // `  //  @lint.unused-local = off`: `@` at 7, the parts after it.
    let l = &h.settings[1];
    assert_eq!((l.start, l.section_at, l.key_at, l.value_at, l.end), (7, (8, 12), (13, 25), (28, 31), 31));
}

#[test]
fn other_comments_are_comments() {
    // A library's own header: not settings, not errors.
    let h = header("// @author Me\n// @dialect vjass\n// see @here\n-- @x.y=1\nfunction", "//");
    assert!(h.settings.is_empty() && h.errors.is_empty(), "{h:?}");
    assert_eq!(h.end_line, 4);
    // Lua's comment.
    let h = header("-- @lua.enable=0\n", "--");
    assert_eq!(h.settings[0].section, "lua");
    assert_eq!(h.end_line, 2);
}

#[test]
fn a_setting_without_its_value_is_an_error() {
    let h = header("// @jass.strict 1\n// @jass.\n", "//");
    let m: Vec<_> = h.errors.iter().map(|e| (e.line, e.col, e.message.as_str())).collect();
    assert_eq!(m, [(1, 4, "a setting is @section.key=value: '=' and the value are missing"), (2, 4, "a setting is @section.key=value: the key is missing")]);
}

#[test]
fn defaults_and_what_a_header_changes() {
    let d = Settings::default();
    assert!(d.jass && d.vjass_on() && d.zinc_on() && !d.cjass_on() && d.lua && d.angelscript && !d.strict);
    let mut s = Settings::default();
    let errors = s.apply(&header("// @vjass.enable=0\n// @cjass.enable=1\n// @cjass.macros=0\n", "//"));
    assert!(errors.is_empty(), "{errors:?}");
    assert!(!s.vjass_on() && s.cjass_on() && s.cjass_feature("blocks") && !s.cjass_feature("macros"));
}

#[test]
fn keys_checked_the_same_everywhere() {
    let mut s = Settings::default();
    let errors = s.apply(&header(
        "// @jass.file=a.j\n// @jass.strict=yes\n// @vjass.nope=1\n// @nope.enable=1\n// @lint.nope=off\n// @lint.unused-local=loud\n// @cjass.increment=1\n// @cjass.increment=0\n",
        "//",
    ));
    let m: Vec<_> = errors.iter().map(|e| (e.line, e.message.as_str())).collect();
    assert_eq!(
        m,
        [
            (1, "'jass.file' is the whole project's: it's set in wc3.bni, not in a file"),
            (2, "'strict' is 1 or 0"),
            (3, "unknown setting 'nope' in [vjass] (expected 'enable')"),
            (4, "unknown section 'nope' (expected jass, vjass, zinc, cjass, lua, as or lint)"),
            (5, "unknown lint rule or group 'nope' (they are listed in wc3-rs's docs/lint.md)"),
            (6, "unknown lint setting 'loud' (expected off, warning or error)"),
            (8, "'cjass.increment' is already set in this header"),
        ]
    );
    assert_eq!(Settings::scope("jass", "file"), Some(Scope::Project));
    assert_eq!(Settings::scope("cjass", "enum"), Some(Scope::File));
}

#[test]
fn languages_on_jass_need_it() {
    let mut s = Settings::default();
    s.set("jass", "enable", "0", Scope::Project).unwrap();
    assert!(!s.vjass_on() && !s.zinc_on() && !s.cjass_on() && s.lua);
    assert!(s.conflicts().is_empty(), "defaults aren't a contradiction");
    s.set("zinc", "enable", "1", Scope::File).unwrap();
    assert_eq!(s.conflicts(), ["'zinc.enable=1' with 'jass.enable=0': zinc is built on JASS"]);
    let mut s = Settings::default();
    s.set("jass", "strict", "1", Scope::File).unwrap();
    assert!(s.conflicts().is_empty(), "vJASS on by default: strict wins, no contradiction");
    s.set("vjass", "enable", "1", Scope::File).unwrap();
    assert_eq!(s.conflicts(), ["'vjass.enable=1' with 'jass.strict=1': strict JASS is the game's alone"]);
}

#[test]
fn a_header_s_settings_highlighted_in_their_comment() {
    use crate::{Modifiers, SemanticToken, SemanticType as T};
    let src = "// @vjass.enable=0 // why\nglobals\n";
    let h = header(src, "//");
    // The lexer's: the whole line a comment, then `globals`.
    let mut tokens = vec![SemanticToken::new(1, 1, 27, T::Comment, Modifiers::NONE), SemanticToken::new(2, 1, 8, T::Keyword, Modifiers::NONE)];
    highlight(&h, &mut tokens);
    let got: Vec<_> = tokens.iter().map(|t| (t.line, t.start_col, t.end_col, t.ty)).collect();
    assert_eq!(
        got,
        [
            (1, 1, 4, T::Comment),
            (1, 4, 10, T::Decorator),
            (1, 10, 11, T::Operator),
            (1, 11, 17, T::Property),
            (1, 17, 18, T::Operator),
            (1, 18, 19, T::Number),
            (1, 19, 27, T::Comment),
            (2, 1, 8, T::Keyword),
        ]
    );
}

#[test]
fn a_setting_below_the_header_is_stray() {
    let src = "// @jass.strict=1\nglobals\nendglobals // @vjass.enable=0\n// @lint.unused-local=off\nset s = \"// @x.y=1\"\n";
    let h = header(src, "//");
    let s: Vec<_> = stray(src, "//", &h).iter().map(|s| (s.line, s.start, s.section.clone())).collect();
    assert_eq!(s, [(3, 15, "vjass".to_string()), (4, 4, "lint".to_string())]);
}

#[test]
fn suppressions_on_their_line_or_the_next() {
    let src = "// @lint-ignore unused-local\nlocal integer a // @lint-ignore unused-local,strict why\nset s = \"// @lint-ignore x\"\n//@lint-ignored\n";
    let s = suppressions(src, "//");
    let got: Vec<_> = s.iter().map(|s| (s.target, s.line, s.start, s.end, s.rules.clone())).collect();
    assert_eq!(
        got,
        [
            (2, 1, 4, 16, vec![("unused-local".to_string(), (17, 29))]),
            (2, 2, 20, 32, vec![("unused-local".to_string(), (33, 45)), ("strict".to_string(), (46, 52))]),
        ]
    );
}
