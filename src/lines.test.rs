use super::*;

#[test]
fn every_break_ends_a_line() {
    let src = "a\r\nb\nc\rd";
    assert_eq!(lines(src).collect::<Vec<_>>(), ["a", "b", "c", "d"]);
    assert_eq!(line_starts(src), [0, 3, 5, 7]);
    assert_eq!(line(src, 3), Some("c"));
    assert_eq!(line(src, 5), None);
}

#[test]
fn a_break_at_the_end() {
    // As `str::lines`: no empty line after it; but it starts one for an
    // editor.
    assert_eq!(lines("a\r").collect::<Vec<_>>(), ["a"]);
    assert_eq!(lines("a\r\n\r\n").collect::<Vec<_>>(), ["a", ""]);
    assert_eq!(line_count("a\r"), 2);
    assert_eq!(line_count(""), 1);
}

#[test]
fn normalized_breaks() {
    assert_eq!(normalize("a\r\nb\rc\n"), "a\nb\nc\n");
    assert!(matches!(normalize("a\nb"), std::borrow::Cow::Borrowed(_)));
}

#[test]
fn split_counts_as_editors_do() {
    assert_eq!(split("a\r\nb\rc\n").collect::<Vec<_>>(), ["a", "b", "c", ""]);
    assert_eq!(split("").collect::<Vec<_>>(), [""]);
}

#[test]
fn split_inclusive_keeps_the_breaks() {
    assert_eq!(split_inclusive("a\r\nb\rc\n").collect::<Vec<_>>(), ["a\r\n", "b\r", "c\n"]);
    assert_eq!(split_inclusive("a\rb").collect::<Vec<_>>(), ["a\r", "b"]);
    assert_eq!(split_inclusive("").count(), 0);
}
