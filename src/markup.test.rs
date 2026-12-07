use super::*;

fn kinds(text: &str) -> Vec<(MarkupKind, String)> {
    let c: Vec<char> = text.chars().collect();
    scan(text).iter().map(|m| (m.kind, m.text(&c))).collect()
}

#[test]
fn color_codes_their_end_and_line_breaks() {
    assert_eq!(
        kinds("|Cffed3123Золото|r|n|cFFFFCC00x|R|N"),
        vec![
            (MarkupKind::Color(0xffed3123), "|Cffed3123".into()),
            (MarkupKind::Reset, "|r".into()),
            (MarkupKind::NewLine, "|n".into()),
            (MarkupKind::Color(0xFFFFCC00), "|cFFFFCC00".into()),
            (MarkupKind::Reset, "|R".into()),
            (MarkupKind::NewLine, "|N".into()),
        ]
    );
    // Not eight hex digits: no color.
    assert_eq!(kinds("|cffed31"), vec![]);
}

#[test]
fn formats_fill_in() {
    assert_eq!(kinds("%s (%s %d уровня) 100%"), vec![(MarkupKind::Format, "%s".into()), (MarkupKind::Format, "%s".into()), (MarkupKind::Format, "%d".into())]);
}

#[test]
fn links_end_before_a_color_codes_end_and_punctuation() {
    assert_eq!(
        kinds("сайте: |cffffcc00http://xgm.ru/forum|r, https://warraft.org/post/1."),
        vec![
            (MarkupKind::Color(0xffffcc00), "|cffffcc00".into()),
            (MarkupKind::Link, "http://xgm.ru/forum".into()),
            (MarkupKind::Reset, "|r".into()),
            (MarkupKind::Link, "https://warraft.org/post/1".into()),
        ]
    );
    assert_eq!(kinds("a://"), vec![]);
}

#[test]
fn a_links_slashes_are_no_comment() {
    assert!(slashes_in_links("Полная информация: |cffffcc00http://xgm.ru/forum|r"));
    assert!(slashes_in_links("no slashes"));
    assert!(!slashes_in_links("text // comment"));
    assert!(!slashes_in_links("http://a.b // comment"));
}

#[test]
fn a_text_highlighted_with_its_markup() {
    let toks = semantic_tokens("a|cffffcc00b%s|r", 3, 5, SemanticType::String, Modifiers::NONE);
    let got: Vec<(usize, usize, SemanticType)> = toks.iter().map(|t| (t.start_col, t.end_col, t.ty)).collect();
    assert_eq!(
        got,
        vec![
            (5, 6, SemanticType::String),
            (6, 16, SemanticType::Keyword),
            (16, 17, SemanticType::String),
            (17, 19, SemanticType::Parameter),
            (19, 21, SemanticType::Keyword),
        ]
    );
}

#[test]
fn trigstr_a_string_of_the_maps_table() {
    assert_eq!(kinds("TRIGSTR_001"), vec![(MarkupKind::TrigStr, "TRIGSTR_001".into())]);
    assert_eq!(kinds("|cffffcc00TRIGSTR_7|r"), vec![
        (MarkupKind::Color(0xffffcc00), "|cffffcc00".into()),
        (MarkupKind::TrigStr, "TRIGSTR_7".into()),
        (MarkupKind::Reset, "|r".into()),
    ]);
    // No digits, or inside a word: not one.
    assert_eq!(kinds("TRIGSTR_ xTRIGSTR_1 MY_TRIGSTR_2"), vec![]);
    let tokens = semantic_tokens("TRIGSTR_003", 1, 10, SemanticType::String, Modifiers::NONE);
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].ty, SemanticType::Macro);
}
