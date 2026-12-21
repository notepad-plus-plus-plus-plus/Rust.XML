//! Integration tests for parsing, DOM, serialization, and XPath.

use rust_xml::{Error, ErrorKind, XPathValue, parse, parse_bytes, to_xml, to_xml_pretty, xpath};

const CATALOG: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<catalog>
    <book id="bk101" lang="en">
        <author>Gambardella, Matthew</author>
        <title>XML Developer's Guide</title>
        <price>44.95</price>
    </book>
    <book id="bk102" lang="fr">
        <author>Ralls, Kim</author>
        <title>Midnight Rain</title>
        <price>5.95</price>
    </book>
    <!-- trailing comment -->
</catalog>"#;

// ---------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------

#[test]
fn parses_minimal_document() {
    let doc = parse("<root/>").unwrap();
    assert_eq!(doc.element_name(doc.root_id().unwrap()), Some("root"));
    let doc = parse("<root></root>").unwrap();
    assert_eq!(doc.element_name(doc.root_id().unwrap()), Some("root"));
    assert!(doc.children(doc.root_id().unwrap()).is_empty());
}

#[test]
fn parses_attributes_with_both_quote_styles() {
    let doc = parse(r#"<e a="1" b='2' c="he said &quot;hi&quot;"/>"#).unwrap();
    let root = doc.root_id().unwrap();
    assert_eq!(doc.attribute(root, "a"), Some("1"));
    assert_eq!(doc.attribute(root, "b"), Some("2"));
    assert_eq!(doc.attribute(root, "c"), Some("he said \"hi\""));
    // Attribute order is preserved.
    let attrs = doc.attributes(root);
    assert_eq!(
        attrs.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
        vec!["a", "b", "c"]
    );
}

#[test]
fn parses_entities_and_char_refs() {
    let doc = parse("<e>&lt;tag&gt; &amp; &apos;quote&apos; &#65;&#x42;</e>").unwrap();
    let root = doc.root_id().unwrap();
    assert_eq!(doc.text(root), "<tag> & 'quote' AB");
}

#[test]
fn attribute_normalization() {
    // Literal whitespace becomes spaces; character references do not.
    let doc = parse("<e a=\"x\ty\" b=\"x&#9;y\"/>").unwrap();
    let root = doc.root_id().unwrap();
    assert_eq!(doc.attribute(root, "a"), Some("x y"));
    assert_eq!(doc.attribute(root, "b"), Some("x\ty"));
}

#[test]
fn parses_cdata_comments_and_pis() {
    let doc =
        parse("<r><![CDATA[<not markup & stuff>]]><!-- note --><?php echo 1; ?><c/></r>").unwrap();
    let root = doc.root_id().unwrap();
    let kids = doc.children(root);
    assert_eq!(doc.node_text(kids[0]), Some("<not markup & stuff>"));
    // Comments and PIs are preserved in the serialized form.
    let xml = to_xml(&doc);
    assert!(xml.contains("<!-- note -->"));
    assert!(xml.contains("<?php echo 1;?>"));
}

#[test]
fn parses_declaration_and_doctype() {
    let doc = parse(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><!DOCTYPE note SYSTEM \"note.dtd\"><note/>",
    )
    .unwrap();
    let decl = doc.declaration().unwrap();
    assert_eq!(decl.version, "1.0");
    assert_eq!(decl.encoding.as_deref(), Some("UTF-8"));
    assert_eq!(decl.standalone, Some(true));
    assert_eq!(
        doc.doctype().unwrap(),
        "<!DOCTYPE note SYSTEM \"note.dtd\">"
    );
}

#[test]
fn declaration_must_be_first() {
    let err = parse("<r/><?xml version=\"1.0\"?>").unwrap_err();
    assert!(matches!(
        err.kind,
        ErrorKind::InvalidDeclaration { .. } | ErrorKind::ReservedPiTarget
    ));
}

#[test]
fn newline_normalization() {
    // CRLF and CR in text become LF.
    let doc = parse("<r>a\r\nb\rc</r>").unwrap();
    assert_eq!(doc.text(doc.root_id().unwrap()), "a\nb\nc");
}

// ---------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------

#[test]
fn rejects_malformed_documents() {
    type Check = fn(&ErrorKind) -> bool;
    let cases: &[(&str, Check)] = &[
        ("<r></s>", |k| {
            matches!(k, ErrorKind::MismatchedEndTag { .. })
        }),
        ("<r><c></r></c>", |k| {
            matches!(k, ErrorKind::MismatchedEndTag { .. })
        }),
        ("<r>", |k| matches!(k, ErrorKind::UnclosedElement { .. })),
        ("<r a=\"1\" a=\"2\"/>", |k| {
            matches!(k, ErrorKind::DuplicateAttribute { .. })
        }),
        ("<r>&nbsp;</r>", |k| {
            matches!(k, ErrorKind::UndefinedEntity { .. })
        }),
        ("<r>&#0;</r>", |k| {
            matches!(k, ErrorKind::InvalidCharRef { .. })
        }),
        ("<r>&#x110000;</r>", |k| {
            matches!(k, ErrorKind::InvalidCharRef { .. })
        }),
        ("<r a=\"<\"/>", |k| {
            matches!(k, ErrorKind::LessThanInAttributeValue)
        }),
        ("<r><!-- -- --></r>", |k| {
            matches!(k, ErrorKind::DoubleHyphenInComment)
        }),
        ("<r>]]></r>", |k| {
            matches!(k, ErrorKind::CdataTerminatorInText)
        }),
        ("<r/><r/>", |k| matches!(k, ErrorKind::ContentAfterRoot)),
        ("text", |k| matches!(k, ErrorKind::NoRootElement)),
        ("<r/>junk", |k| matches!(k, ErrorKind::ContentAfterRoot)),
        ("<1bad/>", |k| matches!(k, ErrorKind::Expected { .. })),
        ("<?xml version=\"1.0\"?><!DOCTYPE a><!DOCTYPE b><r/>", |k| {
            matches!(k, ErrorKind::Expected { .. })
        }),
    ];
    for (input, check) in cases {
        let err = parse(input).unwrap_err();
        assert!(check(&err.kind), "for {input:?} got {:?}", err.kind);
        assert!(err.line >= 1);
        assert!(
            err.offset > 0
                || matches!(
                    err.kind,
                    ErrorKind::NoRootElement | ErrorKind::UnclosedElement { .. }
                ),
            "for {input:?} offset={} kind={:?}",
            err.offset,
            err.kind
        );
    }
}

#[test]
fn error_position_points_at_the_problem() {
    let err = parse("<root>\n  <a></b>\n</root>").unwrap_err();
    assert_eq!(err.line, 2);
    match &err.kind {
        ErrorKind::MismatchedEndTag { open, close } => {
            assert_eq!((open.as_str(), close.as_str()), ("a", "b"));
        }
        other => panic!("unexpected kind {other:?}"),
    }
}

// ---------------------------------------------------------------------
// Byte input / encodings
// ---------------------------------------------------------------------

#[test]
fn parse_bytes_handles_boms_and_utf16() {
    let text = "<?xml version=\"1.0\"?><r>中文</r>";
    // UTF-8 with BOM.
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend_from_slice(text.as_bytes());
    assert_eq!(
        parse_bytes(&bytes)
            .unwrap()
            .text(parse_bytes(&bytes).unwrap().root_id().unwrap()),
        "中文"
    );
    // UTF-16LE and BE with BOM.
    for (bom, le) in [([0xFFu8, 0xFEu8], true), ([0xFEu8, 0xFFu8], false)] {
        let mut bytes = bom.to_vec();
        for unit in text.encode_utf16() {
            if le {
                bytes.extend_from_slice(&unit.to_le_bytes());
            } else {
                bytes.extend_from_slice(&unit.to_be_bytes());
            }
        }
        let doc = parse_bytes(&bytes).unwrap();
        assert_eq!(doc.text(doc.root_id().unwrap()), "中文");
    }
    // UTF-16BE without BOM, detected via the "<?" byte pattern.
    let mut bytes = Vec::new();
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_be_bytes());
    }
    let doc = parse_bytes(&bytes).unwrap();
    assert_eq!(doc.text(doc.root_id().unwrap()), "中文");
    // Invalid UTF-8 is an error.
    assert!(parse_bytes(&[0x3C, 0x72, 0xFF, 0x3E]).is_err());
}

// ---------------------------------------------------------------------
// DOM navigation and mutation
// ---------------------------------------------------------------------

#[test]
fn navigation_over_catalog() {
    let doc = parse(CATALOG).unwrap();
    let books = doc.find_all("catalog/book");
    assert_eq!(books.len(), 2);
    assert_eq!(doc.attribute(books[0], "id"), Some("bk101"));
    let titles: Vec<String> = doc
        .find_all("catalog/book/title")
        .iter()
        .map(|&n| doc.text(n))
        .collect();
    assert_eq!(
        titles,
        vec!["XML Developer's Guide".to_string(), "Midnight Rain".into()]
    );
    // Wildcards.
    assert_eq!(doc.find_all("catalog/*/author").len(), 2);
    assert_eq!(doc.find_all("catalog/*/price").len(), 2);
    // Deep text collects across the subtree.
    assert!(doc.text(books[0]).contains("Gambardella"));
    assert!(doc.text(books[0]).contains("44.95"));
}

#[test]
fn mutation_builds_documents() {
    let mut doc = rust_xml::Document::new();
    let root = doc.create_element("config").unwrap();
    doc.set_root(root).unwrap();
    let editor = doc.create_element("editor").unwrap();
    doc.append_child(root, editor).unwrap();
    doc.set_attribute(editor, "tabsize", "4").unwrap();
    let name = doc.create_text("Notepad++++");
    doc.append_child(editor, name).unwrap();
    let comment = doc.create_comment(" generated ");
    doc.append_child(root, comment).unwrap();
    let xml = to_xml(&doc);
    assert_eq!(
        xml,
        "<config><editor tabsize=\"4\">Notepad++++</editor><!-- generated --></config>\n"
    );
    // Round trip.
    let reparsed = parse(&xml).unwrap();
    assert_eq!(reparsed.to_xml_string(), xml);
}

#[test]
fn mutation_rejects_cycles_and_bad_names() {
    let mut doc = rust_xml::Document::new();
    let root = doc.create_element("r").unwrap();
    let child = doc.create_element("c").unwrap();
    doc.append_child(root, child).unwrap();
    assert!(doc.append_child(child, root).is_err()); // cycle
    assert!(doc.create_element("1bad").is_err());
    assert!(doc.create_element("good").is_ok());
    // Detach moves the node.
    doc.remove_child(child);
    assert!(doc.children(root).is_empty());
    assert!(doc.parent(child).is_none());
}

// ---------------------------------------------------------------------
// Serialization
// ---------------------------------------------------------------------

#[test]
fn serializes_with_escaping() {
    let doc = parse("<r a=\"&lt;&quot;&gt;\">&lt;script&gt; &amp; &gt;</r>").unwrap();
    let xml = to_xml(&doc);
    assert_eq!(
        xml,
        "<r a=\"&lt;&quot;&gt;\">&lt;script&gt; &amp; &gt;</r>\n"
    );
}

#[test]
fn serializes_pretty() {
    let doc = parse("<a><b>1</b><c><d/></c></a>").unwrap();
    let pretty = to_xml_pretty(&doc);
    assert_eq!(pretty, "<a>\n  <b>1</b>\n  <c>\n    <d/>\n  </c>\n</a>\n");
    // Mixed content stays inline.
    let doc = parse("<p>hello <b>world</b>!</p>").unwrap();
    let pretty = to_xml_pretty(&doc);
    assert!(pretty.contains("hello <b>world</b>!"));
}

#[test]
fn round_trips_catalog() {
    let doc = parse(CATALOG).unwrap();
    let xml = to_xml(&doc);
    let doc2 = parse(&xml).unwrap();
    assert_eq!(to_xml(&doc2), xml);
    assert_eq!(doc2.find_all("catalog/book").len(), 2);
}

// ---------------------------------------------------------------------
// XPath
// ---------------------------------------------------------------------

#[test]
fn xpath_absolute_and_children() {
    let doc = parse(CATALOG).unwrap();
    let v = xpath(&doc, "/catalog").unwrap();
    assert_eq!(v.as_nodes().map(<[rust_xml::NodeId]>::len), Some(1));
    let v = xpath(&doc, "/catalog/book/title").unwrap();
    let titles: Vec<String> = v.as_nodes().unwrap().iter().map(|&n| doc.text(n)).collect();
    assert_eq!(titles.len(), 2);
    assert_eq!(titles[1], "Midnight Rain");
    assert_eq!(
        xpath(&doc, "/catalog/nope")
            .unwrap()
            .as_nodes()
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn xpath_descendants_and_wildcard() {
    let doc = parse(CATALOG).unwrap();
    assert_eq!(xpath(&doc, "//title").unwrap().as_nodes().unwrap().len(), 2);
    assert_eq!(
        xpath(&doc, "//book/*").unwrap().as_nodes().unwrap().len(),
        6
    );
    assert_eq!(
        xpath(&doc, "catalog/book")
            .unwrap()
            .as_nodes()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn xpath_predicates() {
    let doc = parse(CATALOG).unwrap();
    let v = xpath(&doc, "/catalog/book[1]/title").unwrap();
    assert_eq!(v.as_nodes().unwrap().len(), 1);
    let v = xpath(&doc, "/catalog/book[last()]/@id").unwrap();
    assert_eq!(v.as_str(), Some("bk102"));
    let v = xpath(&doc, "/catalog/book[@lang='fr']/title/text()").unwrap();
    assert_eq!(v.as_str(), Some("Midnight Rain"));
    let v = xpath(&doc, "/catalog/book[not(@lang='en')]/@id").unwrap();
    assert_eq!(v.as_str(), Some("bk102"));
}

#[test]
fn xpath_functions() {
    let doc = parse(CATALOG).unwrap();
    // contains / starts-with over attributes; string results concatenate
    // over the node set.
    let v = xpath(&doc, "/catalog/book[contains(@id,'2')]/@id").unwrap();
    assert_eq!(v.as_str(), Some("bk102"));
    let v = xpath(&doc, "/catalog/book[starts-with(@id,'bk10')]/@id").unwrap();
    assert_eq!(v.as_str(), Some("bk101bk102"));
}

#[test]
fn xpath_rejects_unsupported_syntax() {
    let doc = parse(CATALOG).unwrap();
    for bad in [
        "/catalog/book[price>10]",
        "//book/ancestor::*",
        "count(//book)",
        "/catalog/book[@id=@lang]",
        "",
    ] {
        let err: Error = xpath(&doc, bad).unwrap_err();
        assert!(
            matches!(err.kind, ErrorKind::InvalidXPath { .. }),
            "for {bad:?}"
        );
    }
}

#[test]
fn xpath_value_variants() {
    let doc = parse(CATALOG).unwrap();
    let v = xpath(&doc, "//book").unwrap();
    assert!(v.as_str().is_none());
    assert!(v.as_bool().is_none());
    let v = xpath(&doc, "//book/@lang").unwrap();
    assert_eq!(v.as_str(), Some("enfr")); // concatenated over the node set
    let v: XPathValue = xpath(&doc, "//book[1]").unwrap();
    assert_eq!(v.as_nodes().unwrap().len(), 1);
}
