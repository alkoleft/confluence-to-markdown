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
        render_attachment_relative_path(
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
        render_attachment_relative_path(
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
        render_attachment_relative_path(template, &first),
        render_attachment_relative_path(template, &second)
    );
}

#[test]
fn empty_optional_document_template_vars_render_empty() {
    let attachment = attachment("content-456", "");

    assert_eq!(
        render_attachment_relative_path(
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
        render_attachment_relative_path(
            "{space_name}/attachments/{attachment_file_id}{attachment_extension}",
            &attachment,
        ),
        std::path::PathBuf::from("{attachment_file_id}/attachments/content-456.png")
    );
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
