//! Well-formedness parser: reads a normalized character stream into a
//! [`Document`].

use crate::dom::{Declaration, Document, Node, NodeId, NodeKind};
use crate::error::{Error, ErrorKind};
use crate::names::{is_name_char, is_name_start_char, is_reserved_xml_name};

/// Parses a complete document from a string that has already had its byte
/// order mark removed and its line endings normalized to `'\n'`.
pub(crate) fn parse(input: &str) -> Result<Document, Error> {
    let mut p = Parser {
        chars: input.chars().collect(),
        pos: 0,
    };
    p.parse_document()
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn error(&self, kind: ErrorKind) -> Error {
        let mut line = 1;
        let mut column = 1;
        let mut offset = 0;
        for &c in &self.chars[..self.pos.min(self.chars.len())] {
            if c == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
            offset += c.len_utf8();
        }
        Error {
            kind,
            offset,
            line,
            column,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn starts_with(&self, s: &str) -> bool {
        s.chars()
            .enumerate()
            .all(|(i, c)| self.peek_at(i) == Some(c))
    }

    fn skip_whitespace(&mut self) -> bool {
        let start = self.pos;
        while matches!(
            self.peek(),
            Some(' ') | Some('\t') | Some('\n') | Some('\r')
        ) {
            self.pos += 1;
        }
        self.pos != start
    }

    fn is_whitespace(c: char) -> bool {
        matches!(c, ' ' | '\t' | '\n' | '\r')
    }

    // ------------------------------------------------------------------
    // Document
    // ------------------------------------------------------------------

    fn parse_document(&mut self) -> Result<Document, Error> {
        let mut doc = Document::new();
        self.skip_whitespace();

        // XML declaration: only allowed at the very beginning (after the
        // BOM, which was consumed by the byte layer).
        if self.starts_with("<?xml") && self.next_char_after_target_is_name_boundary() {
            let decl = self.parse_declaration()?;
            doc.declaration = Some(decl);
        }

        // Prolog: whitespace, comments, PIs, and one optional DOCTYPE.
        loop {
            self.skip_whitespace();
            if self.starts_with("<!--") {
                let comment = self.parse_comment()?;
                let node = doc.push_node(Node {
                    parent: None,
                    children: Vec::new(),
                    kind: NodeKind::Comment(comment),
                });
                doc.prolog_nodes.push(node);
            } else if self.starts_with("<?") {
                let (target, data) = self.parse_pi()?;
                let node = doc.push_node(Node {
                    parent: None,
                    children: Vec::new(),
                    kind: NodeKind::Pi { target, data },
                });
                doc.prolog_nodes.push(node);
            } else if self.starts_with("<!DOCTYPE") {
                if doc.doctype.is_some() {
                    return Err(self.error(ErrorKind::Expected {
                        expected: "at most one DOCTYPE",
                    }));
                }
                doc.doctype = Some(self.parse_doctype()?);
            } else {
                break;
            }
        }

        // Root element.
        self.skip_whitespace();
        if self.peek() != Some('<') {
            return Err(self.error(ErrorKind::NoRootElement));
        }
        let root = self.parse_element(&mut doc)?;
        doc.root = Some(root);

        // Epilog: only misc content.
        loop {
            self.skip_whitespace();
            match self.peek() {
                None => break,
                Some('<') if self.starts_with("<!--") => {
                    let comment = self.parse_comment()?;
                    let node = doc.push_node(Node {
                        parent: None,
                        children: Vec::new(),
                        kind: NodeKind::Comment(comment),
                    });
                    doc.epilog_nodes.push(node);
                }
                Some('<') if self.starts_with("<?") => {
                    let (target, data) = self.parse_pi()?;
                    let node = doc.push_node(Node {
                        parent: None,
                        children: Vec::new(),
                        kind: NodeKind::Pi { target, data },
                    });
                    doc.epilog_nodes.push(node);
                }
                Some(_) => return Err(self.error(ErrorKind::ContentAfterRoot)),
            }
        }
        Ok(doc)
    }

    /// Distinguishes `<?xml ... ?>` (declaration) from a PI whose target
    /// merely starts with `xml` such as `<?xmlite ...?>`.
    fn next_char_after_target_is_name_boundary(&self) -> bool {
        match self.peek_at(5) {
            None => true,
            Some(c) => !is_name_char(c) && c != ':',
        }
    }

    fn parse_declaration(&mut self) -> Result<Declaration, Error> {
        let decl_start = self.pos;
        self.pos += 5; // "<?xml"
        let mut version: Option<String> = None;
        let mut encoding: Option<String> = None;
        let mut standalone: Option<bool> = None;
        loop {
            self.skip_whitespace();
            if self.eat('?') {
                if !self.eat('>') {
                    return Err(self.error(ErrorKind::InvalidDeclaration {
                        reason: "expected '?>' to close the declaration",
                    }));
                }
                break;
            }
            let name = self.parse_name().map_err(|_| {
                self.error(ErrorKind::InvalidDeclaration {
                    reason: "expected a pseudo-attribute name",
                })
            })?;
            self.skip_whitespace();
            if !self.eat('=') {
                return Err(self.error(ErrorKind::InvalidDeclaration {
                    reason: "expected '=' after the pseudo-attribute name",
                }));
            }
            self.skip_whitespace();
            let value = self.parse_quoted_value()?;
            match name.as_str() {
                "version" => {
                    if version.is_some() || encoding.is_some() || standalone.is_some() {
                        return Err(self.decl_error(decl_start, "version must come first"));
                    }
                    if value != "1.0" && value != "1.1" {
                        return Err(self.decl_error(decl_start, "unsupported XML version"));
                    }
                    version = Some(value);
                }
                "encoding" => {
                    if version.is_none() || encoding.is_some() || standalone.is_some() {
                        return Err(self.decl_error(decl_start, "encoding must follow version"));
                    }
                    encoding = Some(value);
                }
                "standalone" => {
                    if version.is_none() || standalone.is_some() {
                        return Err(self.decl_error(decl_start, "standalone must come last"));
                    }
                    match value.as_str() {
                        "yes" => standalone = Some(true),
                        "no" => standalone = Some(false),
                        _ => {
                            return Err(
                                self.decl_error(decl_start, "standalone must be 'yes' or 'no'")
                            );
                        }
                    }
                }
                _ => {
                    return Err(self.decl_error(decl_start, "unknown declaration attribute"));
                }
            }
        }
        if version.is_none() {
            return Err(self.decl_error(decl_start, "missing version"));
        }
        Ok(Declaration {
            version: version.unwrap_or_default(),
            encoding,
            standalone,
        })
    }

    fn decl_error(&self, decl_start: usize, reason: &'static str) -> Error {
        let mut err = self.error(ErrorKind::InvalidDeclaration { reason });
        err.offset = decl_start;
        err
    }

    fn parse_doctype(&mut self) -> Result<String, Error> {
        let start = self.pos;
        self.pos += 9; // "<!DOCTYPE"
        let mut bracket_depth = 0usize;
        loop {
            match self.bump() {
                None => return Err(self.error(ErrorKind::UnexpectedEof)),
                Some('[') => bracket_depth += 1,
                Some(']') => bracket_depth = bracket_depth.saturating_sub(1),
                Some('>') if bracket_depth == 0 => {
                    let raw: String = self.chars[start..self.pos].iter().collect();
                    return Ok(raw);
                }
                Some(_) => {}
            }
        }
    }

    fn parse_comment(&mut self) -> Result<String, Error> {
        self.pos += 4; // "<!--"
        let mut content = String::new();
        loop {
            match self.peek() {
                None => return Err(self.error(ErrorKind::UnexpectedEof)),
                Some('-') if self.peek_at(1) == Some('-') => {
                    if self.peek_at(2) == Some('>') {
                        self.pos += 3;
                        return Ok(content);
                    }
                    return Err(self.error(ErrorKind::DoubleHyphenInComment));
                }
                Some(c) => {
                    content.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    fn parse_pi(&mut self) -> Result<(String, String), Error> {
        self.pos += 2; // "<?"
        let target = self.parse_name()?;
        if is_reserved_xml_name(&target) {
            return Err(self.error(ErrorKind::ReservedPiTarget));
        }
        let mut data = String::new();
        if !Self::is_whitespace(self.peek().unwrap_or('?')) && self.peek() != Some('?') {
            return Err(self.error(ErrorKind::Expected {
                expected: "whitespace after the PI target",
            }));
        }
        loop {
            match self.bump() {
                None => return Err(self.error(ErrorKind::UnexpectedEof)),
                Some('?') if self.peek() == Some('>') => {
                    self.pos += 1;
                    return Ok((target, data.trim().to_string()));
                }
                Some(c) => {
                    data.push(c);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Elements
    // ------------------------------------------------------------------

    fn parse_element(&mut self, doc: &mut Document) -> Result<NodeId, Error> {
        let open = self.pos;
        if !self.eat('<') {
            return Err(self.error(ErrorKind::Expected { expected: "'<'" }));
        }
        let name = self.parse_name()?;
        let mut attributes: Vec<(String, String)> = Vec::new();
        loop {
            let had_ws = self.skip_whitespace();
            match self.peek() {
                None => return Err(self.error(ErrorKind::UnexpectedEof)),
                Some('>') => {
                    self.pos += 1;
                    break;
                }
                Some('/') => {
                    self.pos += 1;
                    if !self.eat('>') {
                        return Err(self.error(ErrorKind::Expected {
                            expected: "'/>' to close the empty element",
                        }));
                    }
                    return Ok(doc.push_node(Node {
                        parent: None,
                        children: Vec::new(),
                        kind: NodeKind::Element { name, attributes },
                    }));
                }
                Some(c) if is_name_start_char(c) => {
                    if !had_ws {
                        return Err(self.error(ErrorKind::Expected {
                            expected: "whitespace before an attribute",
                        }));
                    }
                    let attr_name = self.parse_name()?;
                    self.skip_whitespace();
                    if !self.eat('=') {
                        return Err(self.error(ErrorKind::Expected {
                            expected: "'=' after the attribute name",
                        }));
                    }
                    self.skip_whitespace();
                    let value = self.parse_attr_value()?;
                    if attributes.iter().any(|(k, _)| *k == attr_name) {
                        return Err(self.error(ErrorKind::DuplicateAttribute { name: attr_name }));
                    }
                    attributes.push((attr_name, value));
                }
                Some(found) => {
                    return Err(self.error(ErrorKind::UnexpectedChar { found }));
                }
            }
        }

        // Content.
        let node = doc.push_node(Node {
            parent: None,
            children: Vec::new(),
            kind: NodeKind::Element {
                name: name.clone(),
                attributes,
            },
        });
        let mut text_run = String::new();
        loop {
            match self.peek() {
                None => {
                    let mut err = self.error(ErrorKind::UnclosedElement { name });
                    err.offset = open;
                    return Err(err);
                }
                Some('<') => {
                    if self.starts_with("</") {
                        if !text_run.is_empty() {
                            let text = doc.push_node(Node {
                                parent: None,
                                children: Vec::new(),
                                kind: NodeKind::Text(std::mem::take(&mut text_run)),
                            });
                            doc.nodes[node.0].children.push(text);
                            doc.nodes[text.0].parent = Some(node);
                        }
                        self.pos += 2;
                        let close = self.parse_name()?;
                        self.skip_whitespace();
                        if !self.eat('>') {
                            return Err(self.error(ErrorKind::Expected {
                                expected: "'>' to close the end tag",
                            }));
                        }
                        if close != name {
                            return Err(self.error(ErrorKind::MismatchedEndTag {
                                open: name.clone(),
                                close,
                            }));
                        }
                        return Ok(node);
                    } else if self.starts_with("<!--") {
                        self.flush_text(doc, node, &mut text_run);
                        let comment = self.parse_comment()?;
                        let child = doc.push_node(Node {
                            parent: None,
                            children: Vec::new(),
                            kind: NodeKind::Comment(comment),
                        });
                        doc.nodes[node.0].children.push(child);
                        doc.nodes[child.0].parent = Some(node);
                    } else if self.starts_with("<![CDATA[") {
                        self.flush_text(doc, node, &mut text_run);
                        let text = self.parse_cdata()?;
                        let child = doc.push_node(Node {
                            parent: None,
                            children: Vec::new(),
                            kind: NodeKind::CData(text),
                        });
                        doc.nodes[node.0].children.push(child);
                        doc.nodes[child.0].parent = Some(node);
                    } else if self.starts_with("<?") {
                        self.flush_text(doc, node, &mut text_run);
                        let (target, data) = self.parse_pi()?;
                        let child = doc.push_node(Node {
                            parent: None,
                            children: Vec::new(),
                            kind: NodeKind::Pi { target, data },
                        });
                        doc.nodes[node.0].children.push(child);
                        doc.nodes[child.0].parent = Some(node);
                    } else {
                        self.flush_text(doc, node, &mut text_run);
                        let child = self.parse_element(doc)?;
                        doc.nodes[node.0].children.push(child);
                        doc.nodes[child.0].parent = Some(node);
                    }
                }
                Some('&') => {
                    self.pos += 1;
                    let c = self.parse_entity()?;
                    text_run.push(c);
                }
                Some(']') if self.starts_with("]]>") => {
                    return Err(self.error(ErrorKind::CdataTerminatorInText));
                }
                Some(c) => {
                    text_run.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    fn flush_text(&mut self, doc: &mut Document, parent: NodeId, run: &mut String) {
        if run.is_empty() {
            return;
        }
        let text = doc.push_node(Node {
            parent: None,
            children: Vec::new(),
            kind: NodeKind::Text(std::mem::take(run)),
        });
        doc.nodes[parent.0].children.push(text);
        doc.nodes[text.0].parent = Some(parent);
    }

    fn parse_cdata(&mut self) -> Result<String, Error> {
        self.pos += 9; // "<![CDATA["
        let mut out = String::new();
        loop {
            if self.peek() == Some(']') && self.starts_with("]]>") {
                self.pos += 3;
                return Ok(out);
            }
            match self.bump() {
                None => return Err(self.error(ErrorKind::UnexpectedEof)),
                Some(c) => out.push(c),
            }
        }
    }

    // ------------------------------------------------------------------
    // Names, values, entities
    // ------------------------------------------------------------------

    fn parse_name(&mut self) -> Result<String, Error> {
        let start = self.pos;
        match self.peek() {
            Some(c) if is_name_start_char(c) => {
                self.pos += 1;
            }
            _ => {
                return Err(self.error(ErrorKind::Expected { expected: "a name" }));
            }
        }
        while matches!(self.peek(), Some(c) if is_name_char(c)) {
            self.pos += 1;
        }
        Ok(self.chars[start..self.pos].iter().collect())
    }

    fn parse_quoted_value(&mut self) -> Result<String, Error> {
        let quote = match self.peek() {
            Some(q @ ('"' | '\'')) => {
                self.pos += 1;
                q
            }
            _ => {
                return Err(self.error(ErrorKind::Expected {
                    expected: "a quoted value",
                }));
            }
        };
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err(self.error(ErrorKind::UnexpectedEof)),
                Some(c) if c == quote => return Ok(out),
                Some('<') => return Err(self.error(ErrorKind::LessThanInAttributeValue)),
                Some('&') => {
                    let decoded = self.parse_entity()?;
                    out.push(decoded);
                }
                // Attribute-value normalization: literal whitespace
                // becomes a space; character references do not.
                Some('\n' | '\r' | '\t') => out.push(' '),
                Some(c) => out.push(c),
            }
        }
    }

    fn parse_attr_value(&mut self) -> Result<String, Error> {
        self.parse_quoted_value()
    }

    /// Parses an entity after the `&`. Handles the five predefined entities
    /// and character references; anything else is undefined in the absence
    /// of DTD processing.
    fn parse_entity(&mut self) -> Result<char, Error> {
        if self.eat('#') {
            let hex = self.eat('x');
            let start = self.pos;
            while matches!(self.peek(), Some(c) if c.is_ascii_hexdigit()) {
                self.pos += 1;
            }
            let digits: String = self.chars[start..self.pos].iter().collect();
            if digits.is_empty() || !self.eat(';') {
                return Err(self.error(ErrorKind::InvalidCharRef { value: digits }));
            }
            let radix = if hex { 16 } else { 10 };
            let value = u32::from_str_radix(&digits, radix).map_err(|_| {
                self.error(ErrorKind::InvalidCharRef {
                    value: digits.clone(),
                })
            })?;
            let c = char::from_u32(value)
                .filter(|&c| is_allowed_xml_char(c))
                .ok_or_else(|| self.error(ErrorKind::InvalidCharRef { value: digits }))?;
            Ok(c)
        } else {
            let name = self.parse_name()?;
            if !self.eat(';') {
                return Err(self.error(ErrorKind::UndefinedEntity { name }));
            }
            match name.as_str() {
                "lt" => Ok('<'),
                "gt" => Ok('>'),
                "amp" => Ok('&'),
                "apos" => Ok('\''),
                "quot" => Ok('"'),
                _ => Err(self.error(ErrorKind::UndefinedEntity { name })),
            }
        }
    }
}

/// XML 1.0 `Char` production: the characters allowed anywhere in a document.
fn is_allowed_xml_char(c: char) -> bool {
    matches!(c,
        '\u{9}' | '\u{A}' | '\u{D}'
        | '\u{20}'..='\u{D7FF}'
        | '\u{E000}'..='\u{FFFD}'
        | '\u{10000}'..='\u{10FFFF}')
}
