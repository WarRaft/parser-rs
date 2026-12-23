//! Scanners for the literal forms of the supported languages: numbers
//! (whose exact syntax a [`NumberSpec`] picks), quoted strings with
//! backslash escapes, four-character codes ("rawcodes", e.g. `'hfoo'`),
//! Lua long brackets (`[[...]]`, `[==[...]==]`) and AngelScript heredocs
//! (`"""..."""`). Each scanner expects the cursor to sit on the literal's
//! first character and reports errors at `(line, col)`, the literal's
//! start, which the caller captured before calling in.

use crate::cursor::Cursor;
use crate::token::ParseError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    Int(i64),
    Real(f64),
}

/// Which number forms a language has, beyond the always-on decimal
/// integers, `0x` hex integers, and `1.5` reals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NumberSpec {
    /// `1e10`, `1.5E-3` (Lua, AngelScript).
    pub exponent: bool,
    /// `.5` (JASS, Lua, AngelScript). The lexer checks for it, since the
    /// number starts at the `.`.
    pub leading_dot: bool,
    /// `0b1010` binary, `0o17` octal, `0d42` decimal (AngelScript).
    pub radix_prefixes: bool,
    /// A trailing `f`/`F`/`d`/`D` on a real: `1.5f` (AngelScript).
    pub float_suffix: bool,
    /// `2144.` reals: a dot with no digits after it (JASS).
    pub trailing_dot: bool,
    /// `017` octal integers: a leading `0` (JASS, like C). Reals stay
    /// decimal: `017.5` is 17.5.
    pub leading_zero_octal: bool,
    /// `$1F` hex integers (JASS). The lexer checks for it, since the
    /// number starts at the `$`.
    pub dollar_hex: bool,
    /// Integers of any length, wrapping (JASS: the game reads every
    /// integer literal into 32 bits, wrapping: `12345678901234567890` is
    /// -350287150; 64 bits here keep that), not an error past 64 bits.
    pub wrapping_ints: bool,
}

/// `digits` in `radix`, wrapping at 64 bits; `None` for none or a digit
/// that isn't one.
fn wrapping_radix(digits: &str, radix: u32) -> Option<u64> {
    if digits.is_empty() {
        return None;
    }
    digits.chars().try_fold(0u64, |a, c| Some(a.wrapping_mul(u64::from(radix)).wrapping_add(u64::from(c.to_digit(radix)?))))
}

/// Scans a number literal per `spec`. Hex integers wrap to 64 bits, like
/// Lua's `0xFFFFFFFFFFFFFFFF == -1` and JASS's `0xFFFFFFFF`.
pub fn number(cur: &mut Cursor, spec: &NumberSpec, line: usize, col: usize) -> Result<Number, ParseError> {
    if spec.dollar_hex && cur.peek() == Some('$') {
        cur.advance();
        let digits = cur.take_while(|c| c.is_ascii_hexdigit());
        let wrapped = if spec.wrapping_ints { wrapping_radix(&digits, 16) } else { None };
        return wrapped
            .map(Ok)
            .unwrap_or_else(|| u64::from_str_radix(&digits, 16))
            .map(|v| Number::Int(v as i64))
            .map_err(|_| ParseError::at(format!("invalid literal '${digits}'"), line, col));
    }
    let radix = match (cur.peek(), cur.peek_at(1)) {
        (Some('0'), Some('x' | 'X')) => Some(16),
        (Some('0'), Some('b' | 'B')) if spec.radix_prefixes => Some(2),
        (Some('0'), Some('o' | 'O')) if spec.radix_prefixes => Some(8),
        (Some('0'), Some('d' | 'D')) if spec.radix_prefixes => Some(10),
        _ => None,
    };
    if let Some(radix) = radix {
        let prefix: String = [cur.advance().unwrap_or('0'), cur.advance().unwrap_or('x')]
            .iter()
            .collect();
        let digits = cur.take_while(|c| c.is_digit(radix) || c == '_');
        let clean = digits.replace('_', "");
        let wrapped = if spec.wrapping_ints { wrapping_radix(&clean, radix) } else { None };
        return wrapped
            .map(Ok)
            .unwrap_or_else(|| u64::from_str_radix(&clean, radix))
            .map(|v| Number::Int(v as i64))
            .map_err(|_| ParseError::at(format!("invalid literal '{prefix}{digits}'"), line, col));
    }

    let mut s = cur.take_while(|c| c.is_ascii_digit());
    let mut is_real = false;
    if cur.peek() == Some('.') && cur.peek_at(1).is_some_and(|c| c.is_ascii_digit()) {
        cur.advance();
        s.push('.');
        s.push_str(&cur.take_while(|c| c.is_ascii_digit()));
        is_real = true;
    } else if spec.trailing_dot && !s.is_empty() && cur.peek() == Some('.') {
        cur.advance();
        is_real = true;
    }
    if spec.exponent && matches!(cur.peek(), Some('e' | 'E')) {
        let sign = matches!(cur.peek_at(1), Some('+' | '-'));
        let digit_at = if sign { 2 } else { 1 };
        if cur.peek_at(digit_at).is_some_and(|c| c.is_ascii_digit()) {
            s.push('e');
            cur.advance();
            if sign {
                s.push(cur.advance().unwrap_or('+'));
            }
            s.push_str(&cur.take_while(|c| c.is_ascii_digit()));
            is_real = true;
        }
    }
    if is_real && spec.float_suffix && matches!(cur.peek(), Some('f' | 'F' | 'd' | 'D')) {
        cur.advance();
    }
    if is_real {
        // `.5` arrives here as "" + ".5"
        let text = if s.starts_with('.') { format!("0{s}") } else { s.clone() };
        return text
            .parse()
            .map(Number::Real)
            .map_err(|_| ParseError::at(format!("invalid real literal '{s}'"), line, col));
    }
    if spec.leading_zero_octal && s.len() > 1 && s.starts_with('0') {
        let wrapped = if spec.wrapping_ints { wrapping_radix(&s, 8) } else { None };
        return wrapped
            .map(Ok)
            .unwrap_or_else(|| u64::from_str_radix(&s, 8))
            .map(|v| Number::Int(v as i64))
            .map_err(|_| ParseError::at(format!("invalid octal literal '{s}' (a leading 0 means octal: digits 0-7)"), line, col));
    }
    if spec.wrapping_ints && let Some(v) = wrapping_radix(&s, 10) {
        return Ok(Number::Int(v as i64));
    }
    s.parse()
        .map(Number::Int)
        .map_err(|_| ParseError::at(format!("invalid integer literal '{s}'"), line, col))
}

/// Scans a `"..."` string.
pub fn string(cur: &mut Cursor, line: usize, col: usize) -> Result<String, ParseError> {
    quoted(cur, '"', false, false, line, col)
}

/// Scans a `"..."` string without escapes: everything up to the next `"`
/// on the line, backslashes included. A line break ends it with an error.
pub fn raw(cur: &mut Cursor, line: usize, col: usize) -> Result<String, ParseError> {
    cur.advance(); // opening quote
    let mut s = String::new();
    loop {
        match cur.peek() {
            None => return Err(ParseError::at("unterminated string literal", line, col)),
            Some(c) if crate::lines::is_break(c) => return Err(ParseError::at("unterminated string literal", line, col)),
            Some('"') => {
                cur.advance();
                return Ok(s);
            }
            Some(c) => {
                s.push(c);
                cur.advance();
            }
        }
    }
}

/// Scans a string delimited by `quote` (`"` or `'`), decoding escapes:
/// `\n \t \r \a \b \f \v \\ \" \'`, `\xHH`, `\ddd` (decimal, up to 3
/// digits), `\u{H..}` and `\uHHHH`. `\z` skips following whitespace (Lua),
/// and an escaped line break continues the string on the next line. Any
/// other escaped character stands for itself. An unescaped line break
/// ends the string with an error.
///
/// `jass`: a JASS string, as the game (and pjass) reads it: everything up
/// to the closing quote, line breaks included; its escapes `\b \t \r \n
/// \f \" \\`, any other an error (a backslash before a line break too).
/// `multiline`: an unescaped line break is part of the string.
pub fn quoted(cur: &mut Cursor, quote: char, jass: bool, multiline: bool, line: usize, col: usize) -> Result<String, ParseError> {
    let unterminated = || ParseError::at("unterminated string literal", line, col);
    cur.advance(); // opening quote
    let mut s = String::new();
    loop {
        match cur.peek() {
            None => return Err(unterminated()),
            Some(c) if !jass && !multiline && crate::lines::is_break(c) => return Err(unterminated()),
            Some('\\') if jass => {
                let (at_line, at_col) = (cur.line(), cur.col());
                cur.advance();
                let decoded = match cur.peek() {
                    Some('b') => '\u{8}',
                    Some('t') => '\t',
                    Some('r') => '\r',
                    Some('n') => '\n',
                    Some('f') => '\u{c}',
                    Some('"') => '"',
                    Some('\'') => '\'',
                    Some('\\') => '\\',
                    _ => return Err(ParseError::at(r#"invalid escape sequence: a string's are \b \t \r \n \f \" \' \\"#, at_line, at_col)),
                };
                s.push(decoded);
                cur.advance();
            }
            Some(c) if c == quote => {
                cur.advance();
                return Ok(s);
            }
            Some('\\') => {
                cur.advance();
                let Some(e) = cur.advance() else {
                    return Err(unterminated());
                };
                match e {
                    'n' => s.push('\n'),
                    't' => s.push('\t'),
                    'r' => s.push('\r'),
                    'a' => s.push('\u{7}'),
                    'b' => s.push('\u{8}'),
                    'f' => s.push('\u{c}'),
                    'v' => s.push('\u{b}'),
                    // An escaped line break, any: one `\n` in the string.
                    '\r' => {
                        cur.eat('\n');
                        s.push('\n');
                    }
                    'z' => {
                        cur.take_while(char::is_whitespace);
                    }
                    'x' => {
                        let hex = take_up_to(cur, 2, |c| c.is_ascii_hexdigit());
                        push_code(&mut s, u32::from_str_radix(&hex, 16).ok());
                    }
                    'u' => {
                        let hex = if cur.eat('{') {
                            let h = cur.take_while(|c| c.is_ascii_hexdigit());
                            cur.eat('}');
                            h
                        } else {
                            take_up_to(cur, 4, |c| c.is_ascii_hexdigit())
                        };
                        push_code(&mut s, u32::from_str_radix(&hex, 16).ok());
                    }
                    d if d.is_ascii_digit() => {
                        let mut digits = d.to_string();
                        digits.push_str(&take_up_to(cur, 2, |c| c.is_ascii_digit()));
                        push_code(&mut s, digits.parse().ok());
                    }
                    other => s.push(other),
                }
            }
            Some(c) => {
                s.push(c);
                cur.advance();
            }
        }
    }
}

fn take_up_to(cur: &mut Cursor, n: usize, pred: impl Fn(char) -> bool) -> String {
    let mut s = String::new();
    while s.len() < n {
        match cur.peek() {
            Some(c) if pred(c) => {
                s.push(c);
                cur.advance();
            }
            _ => break,
        }
    }
    s
}

fn push_code(s: &mut String, code: Option<u32>) {
    s.push(code.and_then(char::from_u32).unwrap_or('\u{fffd}'));
}

/// Scans a `'abcd'` rawcode and packs its four bytes big-endian into an
/// integer, the way the game does. A one-character `'d'` is that
/// character's byte (100); any other length is an error. A line break in
/// it ends it with an error, unless `jass`: then, as the game reads one,
/// the quote takes every byte up to the closing one (no escapes, line
/// breaks and an emoji's four bytes too), one or four bytes
/// ([`rawcode_bytes`]).
pub fn rawcode(cur: &mut Cursor, jass: bool, line: usize, col: usize) -> Result<i64, ParseError> {
    cur.advance(); // opening quote
    let mut s = String::new();
    loop {
        match cur.peek() {
            None => return Err(ParseError::at("unterminated rawcode literal", line, col)),
            Some(c) if !jass && crate::lines::is_break(c) => {
                return Err(ParseError::at("unterminated rawcode literal", line, col));
            }
            Some('\'') => {
                cur.advance();
                break;
            }
            // `'\''`: the quote escaped, not the end (as the game reads it).
            Some('\\') if jass && cur.peek_at(1) == Some('\'') && s.is_empty() => {
                s.push('\\');
                s.push('\'');
                cur.advance();
                cur.advance();
            }
            Some(c) => {
                s.push(c);
                cur.advance();
            }
        }
    }
    // An escape, alone: its character (the game's lexer: Game.dll 1.26
    // +0x466450, and wc3-run's tests/maps/literals: `'\n'` is 10; `'\q'`
    // and `'\u0041'` it refuses).
    if jass && s.chars().count() == 2 && let Some(e) = s.strip_prefix('\\') {
        let v = match e {
            "b" => 8,
            "t" => 9,
            "n" => 10,
            "f" => 12,
            "r" => 13,
            "\"" => 34,
            "'" => 39,
            "\\" => 92,
            _ => return Err(ParseError::at(format!(r#"rawcode literal '{s}': an escape in one is \b \t \n \f \r \" \' \\, alone"#), line, col)),
        };
        return Ok(v);
    }
    // A backslash anywhere else the game refuses ('a\\b', '\\ab', '\n\n':
    // wc3-run's tests/maps/literals.sh).
    if jass && s.contains('\\') {
        return Err(ParseError::at(format!(r#"rawcode literal '{s}': a backslash in one is an escape, alone ('\n', '\\'): the game refuses any other"#), line, col));
    }
    let bytes = if jass { rawcode_bytes(&s) } else { s.clone().into_bytes() };
    if bytes.len() != 4 && bytes.len() != 1 {
        let unit = if jass { "bytes" } else { "characters" };
        return Err(ParseError::at(format!("rawcode literal '{s}' must be 1 or 4 {unit}, not {}", bytes.len()), line, col));
    }
    Ok(bytes.iter().fold(0i64, |acc, &b| (acc << 8) | i64::from(b)))
}

/// A JASS rawcode's bytes, as its text holds them: each character's UTF-8
/// bytes, but `U+FFFD`, a byte the text lost (a file that isn't UTF-8,
/// read with its invalid bytes replaced), one byte, unknown here (`?`).
pub fn rawcode_bytes(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for c in text.chars() {
        if c == '\u{FFFD}' {
            out.push(b'?');
        } else {
            let mut buf = [0; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
    }
    out
}

/// The level of a Lua long bracket opening `offset` characters ahead
/// (`[[` is level 0, `[==[` level 2), if one starts there.
pub fn long_bracket_level(cur: &Cursor, offset: usize) -> Option<usize> {
    if cur.peek_at(offset) != Some('[') {
        return None;
    }
    let mut level = 0;
    while cur.peek_at(offset + 1 + level) == Some('=') {
        level += 1;
    }
    (cur.peek_at(offset + 1 + level) == Some('[')).then_some(level)
}

/// Scans a Lua long bracket `[==[ ... ]==]` (the cursor on its first `[`)
/// and returns its contents verbatim, minus a newline right after the
/// opening bracket, as Lua does. May span lines.
pub fn long_bracket(cur: &mut Cursor, what: &str, line: usize, col: usize) -> Result<String, ParseError> {
    let level = long_bracket_level(cur, 0).unwrap_or(0);
    for _ in 0..level + 2 {
        cur.advance();
    }
    cur.eat_break();
    let close = format!("]{}]", "=".repeat(level));
    let mut s = String::new();
    while !cur.eat_str(&close) {
        match cur.advance() {
            Some(c) => s.push(c),
            None => return Err(ParseError::at(format!("unterminated {what}"), line, col)),
        }
    }
    Ok(s)
}

/// Scans an AngelScript heredoc `"""..."""` (the cursor on its first
/// quote). May span lines. Its contents are verbatim, with no escapes.
pub fn heredoc(cur: &mut Cursor, line: usize, col: usize) -> Result<String, ParseError> {
    cur.eat_str("\"\"\"");
    let mut s = String::new();
    while !cur.eat_str("\"\"\"") {
        match cur.advance() {
            Some(c) => s.push(c),
            None => return Err(ParseError::at("unterminated heredoc string", line, col)),
        }
    }
    Ok(s)
}

#[cfg(test)]
#[path = "literal.test.rs"]
mod tests;
