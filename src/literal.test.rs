use super::*;

const WC3: NumberSpec = NumberSpec {
    exponent: false,
    leading_dot: true,
    radix_prefixes: false,
    float_suffix: false,
    trailing_dot: true,
    leading_zero_octal: true,
    dollar_hex: true,
    wrapping_ints: true,
};
const ALL: NumberSpec = NumberSpec {
    exponent: true,
    leading_dot: true,
    radix_prefixes: true,
    float_suffix: true,
    trailing_dot: false,
    leading_zero_octal: false,
    dollar_hex: false,
    wrapping_ints: false,
};

fn num(src: &str, spec: &NumberSpec) -> Result<Number, ParseError> {
    number(&mut Cursor::new(src), spec, 1, 1)
}

#[test]
fn scans_numbers() {
    assert_eq!(num("123", &WC3), Ok(Number::Int(123)));
    assert_eq!(num("0x1F", &WC3), Ok(Number::Int(31)));
    assert_eq!(num("4.25", &WC3), Ok(Number::Real(4.25)));
    assert_eq!(num("0xFFFFFFFFFFFFFFFF", &WC3), Ok(Number::Int(-1))); // wraps
}

#[test]
fn trailing_dot_reals() {
    assert_eq!(num("2144.", &WC3), Ok(Number::Real(2144.0)));
    let mut cur = Cursor::new("225.)");
    assert_eq!(number(&mut cur, &WC3, 1, 1), Ok(Number::Real(225.0)));
    assert_eq!(cur.peek(), Some(')'));
    assert_eq!(num(".5", &WC3), Ok(Number::Real(0.5)));
    // Without the option the dot is left for the next token (Lua's `..`).
    let mut cur = Cursor::new("1.)");
    assert_eq!(number(&mut cur, &ALL, 1, 1), Ok(Number::Int(1)));
    assert_eq!(cur.peek(), Some('.'));
}

#[test]
fn leading_zero_octal() {
    assert_eq!(num("017", &WC3), Ok(Number::Int(15)));
    assert_eq!(num("0", &WC3), Ok(Number::Int(0)));
    assert_eq!(num("00", &WC3), Ok(Number::Int(0)));
    assert_eq!(num("0.5", &WC3), Ok(Number::Real(0.5)));
    assert_eq!(num("017.5", &WC3), Ok(Number::Real(17.5)));
    assert_eq!(num("017.", &WC3), Ok(Number::Real(17.0)));
    let err = num("08", &WC3).unwrap_err();
    assert!(err.message.contains("invalid octal literal '08'"), "{err:?}");
    // Without the option it's decimal.
    assert_eq!(num("017", &ALL), Ok(Number::Int(17)));
}

#[test]
fn dollar_hex() {
    assert_eq!(num("$A", &WC3), Ok(Number::Int(10)));
    assert_eq!(num("$ff", &WC3), Ok(Number::Int(255)));
    assert_eq!(num("$FFFFFFFF", &WC3), Ok(Number::Int(0xFFFF_FFFF)));
    let mut cur = Cursor::new("$984)");
    assert_eq!(number(&mut cur, &WC3, 1, 1), Ok(Number::Int(0x984)));
    assert_eq!(cur.peek(), Some(')'));
    let err = num("$g", &WC3).unwrap_err();
    assert!(err.message.contains("invalid literal '$'"), "{err:?}");
}

#[test]
fn optional_number_forms() {
    assert_eq!(num("1e3", &ALL), Ok(Number::Real(1000.0)));
    assert_eq!(num("2.5E-1", &ALL), Ok(Number::Real(0.25)));
    assert_eq!(num("0b101", &ALL), Ok(Number::Int(5)));
    assert_eq!(num("0o17", &ALL), Ok(Number::Int(15)));
    assert_eq!(num("1.5f", &ALL), Ok(Number::Real(1.5)));
    // without the options those stop early
    let mut cur = Cursor::new("1e3");
    assert_eq!(number(&mut cur, &WC3, 1, 1), Ok(Number::Int(1)));
    assert_eq!(cur.peek(), Some('e'));
    // `1e` with no digits is `1` followed by an identifier
    let mut cur = Cursor::new("1else");
    assert_eq!(number(&mut cur, &ALL, 1, 1), Ok(Number::Int(1)));
}

#[test]
fn a_dot_without_digits_is_not_part_of_the_number() {
    let mut cur = Cursor::new("1..2");
    assert_eq!(number(&mut cur, &ALL, 1, 1), Ok(Number::Int(1)));
    assert_eq!(cur.peek(), Some('.'));
}

#[test]
fn scans_strings_with_escapes() {
    let mut cur = Cursor::new(r#""a\n\"b\\" rest"#);
    assert_eq!(string(&mut cur, 1, 1), Ok("a\n\"b\\".to_string()));
    assert_eq!(cur.peek(), Some(' '));
    let mut cur = Cursor::new(r#"'it\'s \x41\65\u{263A}'"#);
    assert_eq!(quoted(&mut cur, '\'', false, false, 1, 1), Ok("it's AA☺".to_string()));
}

#[test]
fn reports_unterminated_string() {
    let err = string(&mut Cursor::new("\"abc\nx"), 3, 7).unwrap_err();
    assert!(err.message.contains("unterminated string"));
    assert_eq!((err.line, err.col), (3, 7));
}

#[test]
fn packs_rawcodes() {
    assert_eq!(rawcode(&mut Cursor::new("'hfoo'"), false, 1, 1), Ok(0x68666f6f));
    assert_eq!(rawcode(&mut Cursor::new("'d'"), false, 1, 1), Ok(100));
    for bad in ["'ab'", "'abc'", "''", "'abcde'"] {
        let err = rawcode(&mut Cursor::new(bad), false, 1, 1).unwrap_err();
        assert!(err.message.contains("must be 1 or 4 characters"), "{bad}: {err:?}");
    }
}

#[test]
fn scans_lua_long_brackets() {
    let cur = Cursor::new("[==[");
    assert_eq!(long_bracket_level(&cur, 0), Some(2));
    assert_eq!(long_bracket_level(&Cursor::new("[=x"), 0), None);
    let mut cur = Cursor::new("[[\nline1\n]] ]]");
    assert_eq!(long_bracket(&mut cur, "long string", 1, 1), Ok("line1\n".to_string()));
    assert_eq!((cur.line(), cur.col()), (3, 3));
    let mut cur = Cursor::new("[=[ a ]] b ]=]");
    assert_eq!(long_bracket(&mut cur, "long string", 1, 1), Ok(" a ]] b ".to_string()));
    let err = long_bracket(&mut Cursor::new("[[ open"), "long string", 1, 1).unwrap_err();
    assert_eq!(err.message, "unterminated long string");
}

#[test]
fn scans_heredocs() {
    let mut cur = Cursor::new("\"\"\"a\n\"b\"\n\"\"\"x");
    assert_eq!(heredoc(&mut cur, 1, 1), Ok("a\n\"b\"\n".to_string()));
    assert_eq!(cur.peek(), Some('x'));
}

/// JASS's (`jass`): a line break is part of a string or a rawcode; a
/// string's escapes are the game's (`\b \t \r \n \f \" \' \\`).
#[test]
fn jass_literals() {
    let mut cur = Cursor::new("\"a\nb\" x");
    assert_eq!(quoted(&mut cur, '"', true, false, 1, 1), Ok("a\nb".to_string()));
    assert_eq!(cur.line(), 2);
    assert!(quoted(&mut Cursor::new("\"a\nb\""), '"', false, false, 1, 1).is_err());
    assert_eq!(quoted(&mut Cursor::new("\"a\nb\""), '"', false, true, 1, 1), Ok("a\nb".to_string()));
    // pjass's escapes; any other an error (a backslash before a line break too).
    let escapes = r#""a\\b\"c\nd\te\bf\rg\f" x"#;
    assert_eq!(quoted(&mut Cursor::new(escapes), '"', true, false, 1, 1), Ok("a\\b\"c\nd\te\u{8}f\rg\u{c}".to_string()));
    assert!(quoted(&mut Cursor::new(r#""UI\FrameDef""#), '"', true, false, 1, 1).is_err());
    assert!(quoted(&mut Cursor::new("\"a\\\nb\""), '"', true, false, 1, 1).is_err());
    assert_eq!(rawcode(&mut Cursor::new("'ab\nc'"), true, 1, 1), Ok(i64::from_be_bytes([0, 0, 0, 0, b'a', b'b', b'\n', b'c'])));
    assert!(rawcode(&mut Cursor::new("'ab\nc'"), false, 1, 1).is_err());
    // An escape alone is its character (the game's: 1.26 read `'\n'` as
    // 10, `'\''` as 39); `\q` it refuses. Else a backslash is a byte; an
    // emoji four; a lost byte one.
    assert_eq!(rawcode(&mut Cursor::new(r"'\\'"), true, 1, 1), Ok(92));
    assert_eq!(rawcode(&mut Cursor::new(r"'\n'"), true, 1, 1), Ok(10));
    assert_eq!(rawcode(&mut Cursor::new(r"'\t'"), true, 1, 1), Ok(9));
    assert_eq!(rawcode(&mut Cursor::new(r"'\''"), true, 1, 1), Ok(39));
    assert!(rawcode(&mut Cursor::new(r"'\q'"), true, 1, 1).is_err());
    assert!(rawcode(&mut Cursor::new(r"'\n'"), false, 1, 1).is_err());
    // A backslash anywhere else the game refuses (1.26: '\\ab', 'a\\b',
    // '\n\n', 'a\'bc'); a double quote is a byte ('"' 34).
    for refused in [r"'\\ab'", r"'a\\b'", r"'ab\\'", r"'\n\n'", r"'\nab'", r"'a\nb'", r"'\\\\'", r"'\'\''"] {
        assert!(rawcode(&mut Cursor::new(refused), true, 1, 1).is_err(), "{refused}");
    }
    assert_eq!(rawcode(&mut Cursor::new(r#"'\"'"#), true, 1, 1), Ok(34));
    assert_eq!(rawcode(&mut Cursor::new(r#"'"'"#), true, 1, 1), Ok(34));
    assert_eq!(rawcode(&mut Cursor::new(r#"'a"bc'"#), true, 1, 1), Ok(1_629_643_363));
    assert_eq!(rawcode(&mut Cursor::new("'😀'"), true, 1, 1), Ok(i64::from_be_bytes([0, 0, 0, 0, 0xF0, 0x9F, 0x98, 0x80])));
    assert_eq!(rawcode_bytes("a\u{FFFD}b\u{FFFD}"), b"a?b?");
    assert!(rawcode(&mut Cursor::new(r"'a\bc'"), true, 1, 1).is_err());
}

#[test]
fn a_lone_carriage_return_ends_a_string() {
    let mut c = crate::Cursor::new("\"ab\rc\"");
    assert!(string(&mut c, 1, 1).is_err());
}

/// JASS's integers wrap as the game reads them (32 bits; 64 here keep
/// that): 1.26 read `12345678901234567890` as -350287150 and
/// `0x100000000` as 0 (wc3-run's tests/maps/literals); `08` it refused.
#[test]
fn jass_integers_wrap() {
    let as32 = |src: &str| match num(src, &WC3) {
        Ok(Number::Int(v)) => v as u32 as i32,
        other => panic!("{src}: {other:?}"),
    };
    assert_eq!(as32("12345678901234567890"), -350_287_150);
    assert_eq!(as32("99999999999"), 1_215_752_191);
    assert_eq!(as32("0x100000000"), 0);
    assert_eq!(as32("0x1234567890ABCDEF12"), 0x90AB_CDEF_12u64 as u32 as i32);
    assert_eq!(as32("$ffffffff"), -1);
    assert!(num("08", &WC3).is_err());
    assert!(num("12345678901234567890", &ALL).is_err());
}

/// A JASS string's `\'` is a quote (1.26 read `"a\'b"` as 3 characters).
#[test]
fn jass_string_escaped_single_quote() {
    assert_eq!(quoted(&mut Cursor::new(r#""a\'b""#), '"', true, false, 1, 1), Ok("a'b".to_string()));
    assert!(quoted(&mut Cursor::new(r#""a\qb""#), '"', true, false, 1, 1).is_err());
}
