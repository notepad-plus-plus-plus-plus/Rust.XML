//! XML serialization: compact and pretty writers.

use crate::dom::{Document, NodeId, NodeKind};

/// Serializes with the original structure: declaration and DOCTYPE from the
/// parse, elements with attributes in order, text escaped, CDATA verbatim.
pub(crate) fn to_xml(doc: &Document) -> String {
    let mut out = String::new();
    write_document(&mut out, doc, false);
    out
}

/// Serializes with two-space indentation.
///
/// Pretty printing only inserts line breaks where content cannot be mixed:
/// an element whose children are all elements is broken across lines, while
/// elements containing text or CDATA keep everything inline so that mixed
/// content is preserved byte-for-byte apart from indentation of pure
/// element structure.
pub(crate) fn to_xml_pretty(doc: &Document) -> String {
    let mut out = String::new();
    write_document(&mut out, doc, true);
    out
}

fn write_document(out: &mut String, doc: &Document, pretty: bool) {
    if let Some(decl) = &doc.declaration {
        out.push_str("<?xml version=\"");
        out.push_str(&decl.version);
        out.push('"');
        if let Some(encoding) = &decl.encoding {
            out.push_str(" encoding=\"");
            out.push_str(encoding);
            out.push('"');
        }
        if let Some(standalone) = decl.standalone {
            out.push_str(" standalone=\"");
            out.push_str(if standalone { "yes" } else { "no" });
            out.push('"');
        }
        out.push_str("?>\n");
    }
    for &node in &doc.prolog_nodes {
        write_node(out, doc, node, pretty.then_some(0));
        out.push('\n');
    }
    if let Some(doctype) = &doc.doctype {
        out.push_str(doctype);
        out.push('\n');
    }
    if let Some(root) = doc.root_id() {
        write_node(out, doc, root, pretty.then_some(0));
    }
    for &node in &doc.epilog_nodes {
        out.push('\n');
        write_node(out, doc, node, pretty.then_some(0));
    }
    out.push('\n');
}

/// `indent` is the number of two-space units; `None` means compact output
/// (or mixed content, which is never reflowed).
fn write_node(out: &mut String, doc: &Document, node: NodeId, indent: Option<usize>) {
    match doc.kind(node) {
        NodeKind::Element { name, attributes } => {
            push_indent(out, indent);
            out.push('<');
            out.push_str(name);
            for (k, v) in attributes {
                out.push(' ');
                out.push_str(k);
                out.push_str("=\"");
                escape_attr(out, v);
                out.push('"');
            }
            let children = doc.children(node);
            if children.is_empty() {
                out.push_str("/>");
                return;
            }
            out.push('>');
            let all_elements = children
                .iter()
                .all(|&c| matches!(doc.kind(c), NodeKind::Element { .. }));
            let break_lines = indent.is_some() && all_elements;
            for &child in children {
                if break_lines {
                    out.push('\n');
                }
                let child_indent = if break_lines {
                    indent.map(|i| i + 1)
                } else {
                    None
                };
                write_node(out, doc, child, child_indent);
            }
            if break_lines {
                out.push('\n');
                push_indent(out, indent);
            }
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
        // Text and CDATA never indent themselves: they are laid out by
        // their parent, and mixed content stays inline.
        NodeKind::Text(text) => escape_text(out, text),
        NodeKind::CData(text) => {
            out.push_str("<![CDATA[");
            out.push_str(text);
            out.push_str("]]>");
        }
        NodeKind::Comment(text) => {
            push_indent(out, indent);
            out.push_str("<!--");
            out.push_str(text);
            out.push_str("-->");
        }
        NodeKind::Pi { target, data } => {
            push_indent(out, indent);
            out.push_str("<?");
            out.push_str(target);
            if !data.is_empty() {
                out.push(' ');
                out.push_str(data);
            }
            out.push_str("?>");
        }
    }
}

fn push_indent(out: &mut String, units: Option<usize>) {
    if let Some(units) = units {
        for _ in 0..units {
            out.push_str("  ");
        }
    }
}

fn escape_text(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

fn escape_attr(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}
