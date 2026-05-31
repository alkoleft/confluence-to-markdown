use confluence_to_markdown::markdown::storage_body_to_markdown;

#[test]
fn emoticon_conversion_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/conversion_emoticons.rs",
    );
}

#[test]
fn atlassian_check_mark_emoticon_converts_to_unicode() {
    let html = concat!(
        r#"<img class="emoticon emoticon-tick""#,
        r#" data-emoji-id="atlassian-check_mark""#,
        r#" data-emoji-fallback=":check_mark:""#,
        r#" data-emoji-shortname=":check_mark:""#,
        r#" alt="(tick)" />"#
    );

    assert_eq!(storage_body_to_markdown(html), "\u{2705}");
}

#[test]
fn atlassian_cross_mark_emoticon_converts_to_unicode() {
    let html = concat!(
        r#"<img class="emoticon emoticon-cross""#,
        r#" data-emoji-id="atlassian-cross_mark""#,
        r#" data-emoji-fallback=":cross_mark:""#,
        r#" data-emoji-shortname=":cross_mark:""#,
        r#" alt="(error)" />"#
    );

    assert_eq!(storage_body_to_markdown(html), "\u{274c}");
}

#[test]
fn unicode_emoji_prefers_non_shortname_fallback() {
    let html = concat!(
        r#"<img class="emoticon emoticon-blue-star""#,
        r#" data-emoji-id="1f6e0""#,
        r#" data-emoji-fallback=""#,
        "\u{1f6e0}\u{fe0f}",
        r#"""#,
        r#" data-emoji-shortname=":tools:""#,
        r#" alt="(blue star)" />"#
    );

    assert_eq!(storage_body_to_markdown(html), "\u{1f6e0}\u{fe0f}");
}

#[test]
fn unicode_emoji_fallback_direct_is_used() {
    let html = concat!(
        r#"<img class="emoticon""#,
        r#" data-emoji-id="1f600""#,
        r#" data-emoji-fallback=""#,
        "\u{1f600}",
        r#"""#,
        r#" alt="smile" />"#
    );

    assert_eq!(storage_body_to_markdown(html), "\u{1f600}");
}

#[test]
fn custom_emoji_uuid_falls_back_to_shortname() {
    let html = concat!(
        r#"<img class="emoticon emoticon-blue-star""#,
        r#" data-emoji-id="fb5b359f-23fa-44bd-872b-676e207eaaef""#,
        r#" data-emoji-fallback=":alert-1:""#,
        r#" data-emoji-shortname=":alert-1:""#,
        r#" alt="(blue star)" />"#
    );

    assert_eq!(storage_body_to_markdown(html), ":alert-1:");
}

#[test]
fn non_emoticon_image_uses_generic_markdown_image_conversion() {
    let out = storage_body_to_markdown(r#"<img src="http://example.com/image.png" alt="photo" />"#);

    assert!(!out.contains("emoticon"));
    assert!(out.contains("example.com"));
}

#[test]
fn emoticon_converts_inline_in_text() {
    let html = concat!(
        r#"Status: <img class="emoticon emoticon-tick""#,
        r#" data-emoji-id="atlassian-check_mark""#,
        r#" data-emoji-fallback=":check_mark:""#,
        r#" alt="(tick)" /> Done"#
    );

    let out = storage_body_to_markdown(html);

    assert!(out.contains("\u{2705}"), "{out}");
    assert!(out.contains("Done"), "{out}");
}
