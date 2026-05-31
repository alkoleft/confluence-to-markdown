use confluence_to_markdown::export_state::template_placeholders::escape_template_placeholders;

#[test]
fn template_placeholder_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/export_state_template_placeholders.rs",
    );
}

#[test]
fn template_placeholder_text_is_escaped() {
    assert_eq!(
        escape_template_placeholders("Replace <medical device> here."),
        r"Replace \<medical device\> here."
    );
    assert_eq!(
        escape_template_placeholders("Page: Literature Search Report: <TOPIC>"),
        r"Page: Literature Search Report: \<TOPIC\>"
    );

    let complex =
        escape_template_placeholders("the <(e.g., clinical performance)> of <medical device>.");
    assert!(complex.contains(r"\<(e.g., clinical performance)\>"));
    assert!(complex.contains(r"\<medical device\>"));
    assert!(
        escape_template_placeholders("the <medical device/equivalent device> here")
            .contains(r"\<medical device/equivalent device\>")
    );
    assert!(
        escape_template_placeholders("use the </insert excerpt> function")
            .contains(r"\</insert excerpt\>")
    );
}

#[test]
fn template_placeholder_preserves_html_tags() {
    assert_eq!(
        escape_template_placeholders("text<br/>more text"),
        "text<br/>more text"
    );
    assert_eq!(
        escape_template_placeholders("text<br />more text"),
        "text<br />more text"
    );
    assert_eq!(
        escape_template_placeholders("text<BR/>more text"),
        "text<BR/>more text"
    );
    assert_eq!(escape_template_placeholders("</div>"), "</div>");
}

#[test]
fn template_placeholder_preserves_inline_and_fenced_code() {
    assert_eq!(
        escape_template_placeholders("Use `<TOPIC>` here."),
        "Use `<TOPIC>` here."
    );

    let fenced = escape_template_placeholders("before\n```\n<TOPIC>\n<medical device>\n```\nafter");
    assert!(fenced.contains("<TOPIC>"));
    assert!(fenced.contains("<medical device>"));
    assert!(!fenced.contains(r"\<TOPIC\>"));

    let tilde = escape_template_placeholders("before\n~~~\n<TOPIC>\n~~~\nafter");
    assert!(tilde.contains("<TOPIC>"));

    let mixed = escape_template_placeholders(
        "Replace <TOPIC> here.\n```\n<TOPIC>\n```\nAlso <medical device>.",
    );
    let lines = mixed.lines().collect::<Vec<_>>();
    assert!(lines[0].contains(r"\<TOPIC\>"));
    assert_eq!(lines[2], "<TOPIC>");
    assert!(lines[4].contains(r"\<medical device\>"));
}

#[test]
fn template_placeholder_preserves_markdown_autolinks() {
    assert_eq!(
        escape_template_placeholders("URL: <https://api.airamed.de/v1/udi>."),
        "URL: <https://api.airamed.de/v1/udi>."
    );
    assert_eq!(
        escape_template_placeholders("see <http://example.com/path?q=1>"),
        "see <http://example.com/path?q=1>"
    );
    assert_eq!(
        escape_template_placeholders("contact <mailto:foo@bar.com>"),
        "contact <mailto:foo@bar.com>"
    );
    assert_eq!(
        escape_template_placeholders("contact <foo@bar.com> now"),
        "contact <foo@bar.com> now"
    );
    assert_eq!(
        escape_template_placeholders("<https://x y>"),
        r"\<https://x y\>"
    );
    assert_eq!(escape_template_placeholders("<foo@-bar>"), r"\<foo@-bar\>");
    assert_eq!(
        escape_template_placeholders("<foo@bar..com>"),
        r"\<foo@bar..com\>"
    );
}
