use confluence_to_markdown::markdown::{normalize_unicode_whitespace, storage_body_to_markdown};

#[test]
fn nbsp_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata("tests/parity/conversion_nbsp.rs");
}

#[test]
fn em_with_leading_nbsp_preserves_separator() {
    assert_eq!(storage_body_to_markdown("<em>&nbsp;text</em>"), "*text*");

    let out = storage_body_to_markdown("word<em>&nbsp;text</em>");

    assert!(
        out.contains("word *text*") || out.contains("word  *text*"),
        "{out}"
    );
}

#[test]
fn em_with_trailing_nbsp_preserves_separator() {
    assert_eq!(storage_body_to_markdown("<em>text&nbsp;</em>"), "*text*");

    let out = storage_body_to_markdown("<em>text&nbsp;</em>word");

    assert!(
        out.contains("*text* word") || out.contains("*text*  word"),
        "{out}"
    );
}

#[test]
fn em_with_both_nbsp_preserves_surrounding_separators() {
    let out = storage_body_to_markdown("word<em>&nbsp;text&nbsp;</em>end");

    assert!(
        out.contains("word *text* end") || out.contains("word  *text*  end"),
        "{out}"
    );
}

#[test]
fn strong_with_nbsp_preserves_separator() {
    let leading = storage_body_to_markdown("word<strong>&nbsp;text</strong>");
    let trailing = storage_body_to_markdown("<strong>text&nbsp;</strong>word");

    assert!(
        leading.contains("word **text**") || leading.contains("word  **text**"),
        "{leading}"
    );
    assert!(
        trailing.contains("**text** word") || trailing.contains("**text**  word"),
        "{trailing}"
    );
}

#[test]
fn code_with_nbsp_preserves_separator() {
    let leading = storage_body_to_markdown("word<code>&nbsp;text</code>");
    let trailing = storage_body_to_markdown("<code>text&nbsp;</code>word");

    assert!(
        leading.contains("word `text`") || leading.contains("word  `text`"),
        "{leading}"
    );
    assert!(
        trailing.contains("`text` word") || trailing.contains("`text`  word"),
        "{trailing}"
    );
}

#[test]
fn i_and_b_aliases_with_nbsp_preserve_separator() {
    let italic = storage_body_to_markdown("word<i>&nbsp;text</i>");
    let bold = storage_body_to_markdown("word<b>&nbsp;text</b>");

    assert!(
        italic.contains("word *text*") || italic.contains("word  *text*"),
        "{italic}"
    );
    assert!(
        bold.contains("word **text**") || bold.contains("word  **text**"),
        "{bold}"
    );
}

#[test]
fn real_world_confluence_example_keeps_space_before_emphasis() {
    let out = storage_body_to_markdown("property<em>&nbsp;JungerRoot</em> .");

    assert!(!out.contains("property*JungerRoot*"), "{out}");
    assert!(out.contains("property"), "{out}");
    assert!(out.contains("*JungerRoot*"), "{out}");
}

#[test]
fn multiple_nbsp_in_sequence_preserve_text_and_formatting() {
    let out = storage_body_to_markdown("word<em>&nbsp;&nbsp;text</em>");

    assert!(out.contains("*text*") || out.contains("* text*"), "{out}");
}

#[test]
fn mixed_regular_whitespace_still_converts_normally() {
    let out = storage_body_to_markdown("see <em>figure 1</em> below");

    assert!(out.contains("see *figure 1* below"), "{out}");
}

#[test]
fn inline_style_modifiers_are_spaced_from_adjacent_text_and_trimmed() {
    let cases = [
        ("word<em> italic </em>tail", "word *italic* tail"),
        ("word<em>italic</em>tail", "word *italic* tail"),
        ("word<strong> bold </strong>tail", "word **bold** tail"),
        ("word<strong>bold</strong>tail", "word **bold** tail"),
        ("word<i> italic </i>tail", "word *italic* tail"),
        ("word<i>italic</i>tail", "word *italic* tail"),
        ("word<b> bold </b>tail", "word **bold** tail"),
        ("word<b>bold</b>tail", "word **bold** tail"),
        ("word<code> code </code>tail", "word `code` tail"),
        ("word<code>code</code>tail", "word `code` tail"),
    ];

    for (html, expected) in cases {
        let out = storage_body_to_markdown(html);

        assert_eq!(out, expected, "{html}");
    }
}

#[test]
fn normalize_unicode_whitespace_replaces_nbsp() {
    let out = normalize_unicode_whitespace("\u{a0}text\u{a0}");

    assert_eq!(out, " text ");
}

#[test]
fn normalize_unicode_whitespace_replaces_em_space() {
    let out = normalize_unicode_whitespace("\u{2003}text");

    assert_eq!(out, " text");
}

#[test]
fn normalize_unicode_whitespace_replaces_thin_space() {
    let out = normalize_unicode_whitespace("text\u{2009}end");

    assert_eq!(out, "text end");
}

#[test]
fn normalize_unicode_whitespace_preserves_newlines_tabs_and_plain_text() {
    assert_eq!(
        normalize_unicode_whitespace("text\nwith\twhitespace"),
        "text\nwith\twhitespace"
    );
    assert_eq!(normalize_unicode_whitespace("normal text"), "normal text");
}
