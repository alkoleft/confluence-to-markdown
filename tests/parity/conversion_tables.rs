use confluence_to_markdown::markdown::storage_body_to_markdown;

#[test]
fn table_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata("tests/parity/conversion_tables.rs");
}

#[test]
fn pipe_character_in_cell_is_escaped() {
    let html = r"
        <table>
            <tr>
                <th>Column 1</th>
                <th>Column 2</th>
            </tr>
            <tr>
                <td>Value with | pipe</td>
                <td>Normal value</td>
            </tr>
        </table>
        ";

    let result = storage_body_to_markdown(html);

    assert!(result.contains(r"Value with \| pipe"), "{result}");
    assert!(result.contains("Column 1"), "{result}");
    assert!(result.contains("Column 2"), "{result}");
}

#[test]
fn multiple_pipes_in_cell_are_escaped() {
    let html = r"
        <table>
            <tr>
                <th>Header</th>
            </tr>
            <tr>
                <td>Value | with | multiple | pipes</td>
            </tr>
        </table>
        ";

    let result = storage_body_to_markdown(html);

    assert_eq!(result.matches(r"\|").count(), 3, "{result}");
    assert!(result.contains("Value"), "{result}");
    assert!(result.contains("pipes"), "{result}");
}

#[test]
fn pipe_character_in_header_is_escaped() {
    let html = r"
        <table>
            <tr>
                <th>Column | 1</th>
                <th>Column | 2</th>
            </tr>
            <tr>
                <td>Value 1</td>
                <td>Value 2</td>
            </tr>
        </table>
        ";

    let result = storage_body_to_markdown(html);

    assert_eq!(result.matches(r"\|").count(), 2, "{result}");
    assert!(result.contains("Column"), "{result}");
    assert!(result.contains("Value 1"), "{result}");
    assert!(result.contains("Value 2"), "{result}");
}

#[test]
fn table_without_pipes_keeps_markdown_table_structure() {
    let html = r"
        <table>
            <tr>
                <th>Name</th>
                <th>Age</th>
            </tr>
            <tr>
                <td>John</td>
                <td>30</td>
            </tr>
        </table>
        ";

    let result = storage_body_to_markdown(html);

    assert!(result.contains("Name"), "{result}");
    assert!(result.contains("Age"), "{result}");
    assert!(result.contains("John"), "{result}");
    assert!(result.contains("30"), "{result}");
    assert!(result.contains('|'), "{result}");
    assert!(result.contains("---"), "{result}");
    assert!(!result.contains(r"\|"), "{result}");
}

#[test]
fn link_in_table_cell_preserves_markdown_target() {
    let html = r#"
        <table>
            <tr><th>Resource</th></tr>
            <tr><td><a href="https://example.com/doc">Example doc</a></td></tr>
        </table>
        "#;

    let result = storage_body_to_markdown(html);

    assert!(
        result.contains("[Example doc](https://example.com/doc)"),
        "{result}"
    );
}

#[test]
fn rich_formatted_pipe_in_table_cell_stays_in_one_column() {
    let html = r#"
        <table>
            <tr><th>Status</th></tr>
            <tr>
                <td><span style="background-color: rgb(248,230,160);">Value | pipe</span></td>
            </tr>
        </table>
        "#;

    let result = storage_body_to_markdown(html);

    assert!(
        result.contains(r#"<mark style="background: #f8e6a0;">Value \| pipe</mark>"#),
        "{result}"
    );
}

#[test]
fn nested_table_visual_fidelity_preserves_inner_table_html() {
    let html = r"
        <table>
            <tr><td>Outer</td></tr>
            <tr>
                <td>
                    <p>Inner:</p>
                    <table>
                        <tr><td>x</td><td>y</td></tr>
                        <tr><td>1</td><td>2</td></tr>
                    </table>
                </td>
            </tr>
        </table>
        ";

    let result = storage_body_to_markdown(html);

    assert!(result.contains("Inner:"), "{result}");
    assert!(result.contains("<table>"), "{result}");
    assert!(result.contains("<td>x</td>"), "{result}");
    assert!(
        !result
            .lines()
            .any(|line| line.trim_start().starts_with("| x")),
        "{result}"
    );
    assert!(
        !result
            .lines()
            .any(|line| line.trim_start().starts_with("| 1")),
        "{result}"
    );
}

#[test]
fn paragraph_in_table_cell_does_not_crash() {
    let result = storage_body_to_markdown("<table><tr><td><p>text.</p></td></tr></table>");

    assert!(result.contains("text."), "{result}");
}

#[test]
fn ordered_list_in_table_cell_does_not_crash() {
    let result =
        storage_body_to_markdown("<table><tr><td><ol><li>item</li></ol></td></tr></table>");

    assert!(result.contains("item"), "{result}");
}

#[test]
fn unordered_list_in_table_cell_does_not_crash() {
    let result =
        storage_body_to_markdown("<table><tr><td><ul><li>item</li></ul></td></tr></table>");

    assert!(result.contains("item"), "{result}");
}

#[test]
fn single_item_unordered_list_in_cell_strips_list_symbol() {
    let html = r"
        <table>
            <tr>
                <th>Header</th>
            </tr>
            <tr>
                <td><ul><li>Only item</li></ul></td>
            </tr>
        </table>
        ";

    let result = storage_body_to_markdown(html);

    assert!(result.contains("Only item"), "{result}");
    assert!(!result.contains("- Only item"), "{result}");
}

#[test]
fn multi_item_unordered_list_in_cell_keeps_list_symbols() {
    let html = r"
        <table>
            <tr>
                <th>Header</th>
            </tr>
            <tr>
                <td><ul><li>First</li><li>Second</li></ul></td>
            </tr>
        </table>
        ";

    let result = storage_body_to_markdown(html);

    assert!(result.contains("- First"), "{result}");
    assert!(result.contains("- Second"), "{result}");
}

#[test]
fn ordered_list_with_empty_paragraph_shows_default_number() {
    let result = storage_body_to_markdown(
        r#"<table><tr><th>Header</th></tr><tr><td><ol start="1"><li><p></p></li></ol></td></tr></table>"#,
    );

    assert!(result.contains('1'), "{result}");
}

#[test]
fn ordered_list_with_empty_paragraph_respects_start() {
    let result = storage_body_to_markdown(
        r#"<table><tr><th>Header</th></tr><tr><td><ol start="3"><li><p></p></li></ol></td></tr></table>"#,
    );

    assert!(result.contains('3'), "{result}");
}

#[test]
fn ordered_list_with_content_numbers_each_item() {
    let html = r#"
        <table>
            <tr><th>Header</th></tr>
            <tr><td><ol start="1"><li><p>alpha</p></li><li><p>beta</p></li></ol></td></tr>
        </table>
        "#;

    let result = storage_body_to_markdown(html);

    assert!(result.contains("1. alpha"), "{result}");
    assert!(result.contains("2. beta"), "{result}");
    assert!(result.contains("<br"), "{result}");
}

#[test]
fn unordered_list_with_paragraph_items_uses_bullet_syntax() {
    let html = r"
        <table>
            <tr><th>Header</th></tr>
            <tr><td><ul><li><p>First</p></li><li><p>Second</p></li><li><p>Third</p></li></ul></td></tr>
        </table>
        ";

    let result = storage_body_to_markdown(html);

    assert!(result.contains("- First"), "{result}");
    assert!(result.contains("<br>- Second"), "{result}");
    assert!(result.contains("<br>- Third"), "{result}");
}

#[test]
fn paragraph_boundaries_inside_table_cell_render_as_breaks() {
    let result =
        storage_body_to_markdown("<table><tr><td><p>text.</p><p>next.</p></td></tr></table>");

    assert!(result.contains("text.<br/><br/>next."), "{result}");
}
