const HTML_ELEMENTS: &[&str] = &[
    "a",
    "abbr",
    "acronym",
    "address",
    "area",
    "article",
    "aside",
    "audio",
    "b",
    "base",
    "bdi",
    "bdo",
    "blockquote",
    "body",
    "br",
    "button",
    "canvas",
    "caption",
    "cite",
    "code",
    "col",
    "colgroup",
    "data",
    "datalist",
    "dd",
    "del",
    "details",
    "dfn",
    "dialog",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "fieldset",
    "figcaption",
    "figure",
    "font",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "i",
    "iframe",
    "img",
    "input",
    "ins",
    "kbd",
    "keygen",
    "label",
    "legend",
    "li",
    "link",
    "main",
    "map",
    "mark",
    "menu",
    "menuitem",
    "meta",
    "meter",
    "nav",
    "noscript",
    "object",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "picture",
    "pre",
    "progress",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "script",
    "section",
    "select",
    "small",
    "source",
    "span",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "track",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
];

/// Escapes Confluence template placeholders that Markdown renderers may treat as HTML.
#[must_use]
pub fn escape_template_placeholders(text: &str) -> String {
    let mut output = Vec::new();
    let mut in_fence = false;

    for line in text.split('\n') {
        if is_code_fence(line) {
            in_fence = !in_fence;
            output.push(line.to_string());
            continue;
        }

        if in_fence {
            output.push(line.to_string());
        } else {
            output.push(escape_line_outside_fence(line));
        }
    }

    output.join("\n")
}

fn escape_line_outside_fence(line: &str) -> String {
    let mut output = String::with_capacity(line.len());
    let mut remaining = line;

    while let Some(start) = remaining.find('`') {
        let before_code = &remaining[..start];
        output.push_str(&escape_angle_bracket_placeholders(before_code));
        let code_start = start + 1;
        let Some(relative_end) = remaining[code_start..].find('`') else {
            output.push_str(&escape_angle_bracket_placeholders(&remaining[start..]));
            return output;
        };
        let code_end = code_start + relative_end + 1;
        output.push_str(&remaining[start..code_end]);
        remaining = &remaining[code_end..];
    }

    output.push_str(&escape_angle_bracket_placeholders(remaining));
    output
}

fn escape_angle_bracket_placeholders(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut remaining = text;

    while let Some(start) = remaining.find('<') {
        output.push_str(&remaining[..start]);
        let after_open = &remaining[start + 1..];
        let Some(end) = after_open.find('>') else {
            output.push_str(&remaining[start..]);
            return output;
        };
        let inner = &after_open[..end];
        if inner.contains('<') {
            output.push('<');
            remaining = after_open;
            continue;
        }
        output.push_str(&escape_if_placeholder(inner));
        remaining = &after_open[end + 1..];
    }

    output.push_str(remaining);
    output
}

fn escape_if_placeholder(inner: &str) -> String {
    if is_autolink_uri(inner) || is_autolink_email(inner) || is_html_element(inner) {
        format!("<{inner}>")
    } else {
        format!(r"\<{inner}\>")
    }
}

fn is_code_fence(line: &str) -> bool {
    line.starts_with("```") || line.starts_with("~~~")
}

fn is_html_element(inner: &str) -> bool {
    if inner.starts_with('!') {
        return true;
    }
    let stripped = inner.trim().trim_start_matches('/');
    let tag_name = stripped
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    HTML_ELEMENTS.contains(&tag_name.as_str())
}

fn is_autolink_uri(inner: &str) -> bool {
    let Some((scheme, rest)) = inner.split_once(':') else {
        return false;
    };
    let mut scheme_chars = scheme.chars();
    let Some(first) = scheme_chars.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && (2..=32).contains(&scheme.len())
        && scheme_chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '.' | '-'))
        && rest
            .chars()
            .all(|ch| !ch.is_whitespace() && ch != '<' && ch != '>')
}

fn is_autolink_email(inner: &str) -> bool {
    if inner
        .chars()
        .any(|ch| ch.is_whitespace() || ch == '<' || ch == '>')
    {
        return false;
    }
    let Some((local, domain)) = inner.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && local.chars().all(is_email_local_char)
        && domain.split('.').all(is_email_domain_label)
}

fn is_email_local_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(
            ch,
            '.' | '!'
                | '#'
                | '$'
                | '%'
                | '&'
                | '\''
                | '*'
                | '+'
                | '/'
                | '='
                | '?'
                | '^'
                | '_'
                | '`'
                | '{'
                | '|'
                | '}'
                | '~'
                | '-'
        )
}

fn is_email_domain_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && label
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric())
        && label
            .chars()
            .last()
            .is_some_and(|ch| ch.is_ascii_alphanumeric())
        && label
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
}
