use confluence_to_markdown::export_state::attachments::{
    AttachmentPathParts, attachment_file_id, render_attachment_relative_path,
};

#[test]
fn attachment_path_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/export_state_attachment_paths.rs",
    );
}

#[test]
fn cloud_style_attachment_path_keeps_file_id() {
    let attachment = attachment("content-456", "cloud-guid-123");

    assert_eq!(
        attachment_file_id(attachment.attachment_id, attachment.file_id),
        "cloud-guid-123"
    );
    assert_eq!(
        render_path(
            "{space_name}/attachments/{attachment_file_id}{attachment_extension}",
            &attachment,
        ),
        std::path::PathBuf::from("Test/attachments/cloud-guid-123.png")
    );
}

#[test]
fn data_center_attachment_path_falls_back_to_content_id() {
    let attachment = attachment("content-456", "");

    assert_eq!(
        attachment_file_id(attachment.attachment_id, attachment.file_id),
        "content-456"
    );
    assert_eq!(
        render_path(
            "{space_name}/attachments/{attachment_file_id}{attachment_extension}",
            &attachment,
        ),
        std::path::PathBuf::from("Test/attachments/content-456.png")
    );
}

#[test]
fn two_data_center_attachments_get_distinct_paths() {
    let first = attachment("123", "");
    let second = attachment("124", "");

    let template = "{space_name}/attachments/{attachment_file_id}{attachment_extension}";

    assert_ne!(
        render_path(template, &first),
        render_path(template, &second)
    );
}

#[test]
fn empty_optional_document_template_vars_render_empty() {
    let attachment = attachment("content-456", "");

    assert_eq!(
        render_path(
            "{homepage_title}{ancestor_titles}{homepage_id}{attachment_file_id}",
            &attachment,
        ),
        std::path::PathBuf::from("content-456")
    );
}

#[test]
fn substituted_values_are_not_reprocessed_as_template_placeholders() {
    let mut attachment = attachment("content-456", "");
    attachment.space_name = "{attachment_file_id}";

    assert_eq!(
        render_path(
            "{space_name}/attachments/{attachment_file_id}{attachment_extension}",
            &attachment,
        ),
        std::path::PathBuf::from("{attachment_file_id}/attachments/content-456.png")
    );
}

#[test]
fn unknown_or_missing_media_type_preserves_title_extension() {
    let mut docx = AttachmentPathParts::new(
        "content-456",
        "cloud-guid-123",
        "Report Final.docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "TS",
        "Test",
    );
    assert_eq!(
        render_path(
            "{space_name}/attachments/{attachment_file_id}{attachment_extension}",
            &docx,
        ),
        std::path::PathBuf::from("Test/attachments/cloud-guid-123.docx")
    );

    docx.media_type = "";
    docx.title = "Report Final.csv";
    assert_eq!(
        render_path(
            "{space_name}/attachments/{attachment_file_id}{attachment_extension}",
            &docx,
        ),
        std::path::PathBuf::from("Test/attachments/cloud-guid-123.csv")
    );
}

#[test]
fn drawio_attachment_extensions_do_not_depend_on_comment() {
    let mut source = AttachmentPathParts::new(
        "source-id",
        "source-file",
        "Business Process",
        "application/vnd.jgraph.mxfile",
        "TS",
        "Test",
    );
    source.comment = "not a draw.io marker";
    assert_eq!(
        render_path(
            "{space_name}/attachments/{attachment_file_id}{attachment_extension}",
            &source,
        ),
        std::path::PathBuf::from("Test/attachments/source-file.drawio")
    );

    let mut preview = AttachmentPathParts::new(
        "preview-id",
        "preview-file",
        "Business Process.drawio.png",
        "image/png",
        "TS",
        "Test",
    );
    preview.comment = "not a draw.io marker";
    assert_eq!(
        render_path(
            "{space_name}/attachments/{attachment_file_id}{attachment_extension}",
            &preview,
        ),
        std::path::PathBuf::from("Test/attachments/preview-file.drawio.png")
    );
}

#[test]
fn remote_attachment_ids_are_sanitized_before_path_rendering() {
    let cases = [
        (
            attachment("content-456", "../../../outside"),
            std::path::PathBuf::from("Test/attachments/_.._.._outside.png"),
        ),
        (
            attachment("content-456", "/tmp/outside"),
            std::path::PathBuf::from("Test/attachments/_tmp_outside.png"),
        ),
        (
            attachment("content-456", "folder/outside"),
            std::path::PathBuf::from("Test/attachments/folder_outside.png"),
        ),
        (
            attachment("../content-456", ""),
            std::path::PathBuf::from("Test/attachments/_content-456.png"),
        ),
        (
            attachment("/content-456", ""),
            std::path::PathBuf::from("Test/attachments/_content-456.png"),
        ),
        (
            attachment("content/456", ""),
            std::path::PathBuf::from("Test/attachments/content_456.png"),
        ),
    ];

    for (attachment, expected) in cases {
        let rendered = render_path(
            "{space_name}/attachments/{attachment_file_id}{attachment_extension}",
            &attachment,
        );

        assert_eq!(rendered, expected);
        assert!(
            rendered
                .components()
                .all(|component| matches!(component, std::path::Component::Normal(_))),
            "{rendered:?} must remain a plain relative path"
        );
    }
}

#[test]
fn literal_template_path_traversal_is_rejected() {
    let attachment = attachment("content-456", "cloud-guid-123");

    for template in [
        "../leak/{attachment_file_id}{attachment_extension}",
        "/tmp/{attachment_file_id}{attachment_extension}",
        "attachments/../../leak/{attachment_file_id}{attachment_extension}",
    ] {
        let error = render_attachment_relative_path(template, &attachment)
            .expect_err("unsafe literal template component must be rejected");

        assert!(
            error
                .to_string()
                .contains("unsafe attachment path template"),
            "{error}"
        );
    }
}

fn render_path(template: &str, attachment: &AttachmentPathParts<'_>) -> std::path::PathBuf {
    render_attachment_relative_path(template, attachment).expect("render attachment path")
}

fn attachment<'a>(attachment_id: &'a str, file_id: &'a str) -> AttachmentPathParts<'a> {
    AttachmentPathParts::new(
        attachment_id,
        file_id,
        "file.png",
        "image/png",
        "TS",
        "Test",
    )
}
