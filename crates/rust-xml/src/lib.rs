//! A first-party XML library for Notepad++++.
//!
//! `rust-xml` is the Notepad++++ project's own XML implementation,
//! intended as a long-term replacement for the pugixml functionality the
//! editor uses today: well-formedness checking, DOM construction and
//! manipulation, serialization, and an XPath query subset.
//!
//! # Example
//!
//! ```
//! use rust_xml::{parse, xpath};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let doc = parse(r#"
//!     <config version="2">
//!         <editor tabsize="4"/>
//!         <files>
//!             <file lang="rust">main.rs</file>
//!             <file lang="toml">Cargo.toml</file>
//!         </files>
//!     </config>
//! "#)?;
//!
//! assert_eq!(doc.attribute(doc.root_id().unwrap(), "version"), Some("2"));
//! let names: Vec<String> = doc
//!     .find_all("config/files/file")
//!     .iter()
//!     .map(|&n| doc.text(n))
//!     .collect();
//! assert_eq!(names, vec!["main.rs".to_string(), "Cargo.toml".to_string()]);
//!
//! let title = xpath(&doc, "/config/files/file[@lang='rust']/text()")?;
//! assert_eq!(title.as_str(), Some("main.rs"));
//! # Ok(())
//! # }
//! ```
//!
//! # Scope
//!
//! | Area | Status |
//! | --- | --- |
//! | Well-formedness parsing (elements, attributes, entities, CDATA, comments, PIs, declaration, DOCTYPE capture) | Implemented, tested |
//! | Namespace-wellformedness (`xmlns` handling, QName resolution) | Names parsed as written; prefix semantics not resolved yet |
//! | DTD validation / internal-subset expansion / custom entities | Not supported (undefined entities are errors) |
//! | DOM mutation (create/append/remove, attributes) | Implemented, tested |
//! | Serialization (compact + pretty) with correct escaping | Implemented, tested |
//! | Byte input: UTF-8/16/32 with or without BOM | Implemented, tested; other encodings deferred to Rust.CED |
//! | XPath subset (see [`xpath`]) | Implemented, tested; full XPath is out of scope for now |
//!
//! Text content preserves whitespace exactly; attribute values follow XML
//! normalization rules (literal whitespace becomes spaces, character
//! references do not). Line endings are normalized to `'\n'` on input, as
//! the XML specification requires.
//!
//! The crate has no dependencies and forbids `unsafe` code.

#![forbid(unsafe_code)]

mod bytes;
mod dom;
mod error;
mod names;
mod parser;
mod ser;
mod xpath;

pub use dom::{Declaration, Document, NodeId, NodeKind};
pub use error::{Error, ErrorKind};

/// Parses a document from a string. A leading U+FEFF is ignored; line
/// endings are normalized to `'\n'`.
///
/// # Errors
///
/// Returns [`Error`] with byte offset, line, and column for any
/// well-formedness violation.
pub fn parse(input: &str) -> Result<Document, Error> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    parser::parse(&bytes::normalize_lines(input))
}

/// Parses a document from raw bytes. UTF-8, UTF-16, and UTF-32 are handled
/// with or without a byte order mark; anything else is an error.
///
/// # Errors
///
/// Returns [`Error`] for unsupported encodings, invalid unicode, or
/// well-formedness violations.
pub fn parse_bytes(input: &[u8]) -> Result<Document, Error> {
    let (_encoding, text) = bytes::decode(input)?;
    parser::parse(&text)
}

/// Serializes to compact XML, preserving the parsed structure.
pub fn to_xml(doc: &Document) -> String {
    ser::to_xml(doc)
}

/// Serializes with two-space indentation. Mixed content (elements
/// containing text) is kept inline so no text is altered.
pub fn to_xml_pretty(doc: &Document) -> String {
    ser::to_xml_pretty(doc)
}

/// The result of an XPath evaluation.
pub use xpath::XPathValue;

/// Evaluates an XPath-subset expression against the document.
///
/// Supported: `/` and `//` steps, `name` and `*` tests, `@attr` and
/// `text()` final steps, and the predicates `[N]`, `[last()]`, `[@a]`,
/// `[@a='v']`, `[contains(@a,'v')]`, `[starts-with(@a,'v')]`, and
/// `[not(...)]`. Anything else is an [`ErrorKind::InvalidXPath`] error —
/// never a silent wrong answer.
///
/// # Errors
///
/// Returns an error for expressions outside the supported subset.
pub fn xpath(doc: &Document, path: &str) -> Result<XPathValue, Error> {
    xpath::evaluate(doc, path)
}

impl XPathValue {
    /// The node ids, when the result is a node set.
    pub fn as_nodes(&self) -> Option<&[NodeId]> {
        match self {
            XPathValue::Nodes(n) => Some(n),
            _ => None,
        }
    }

    /// The string value, when the result is a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            XPathValue::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The boolean value, when the result is a boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            XPathValue::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

impl Document {
    /// Compact XML serialization (same as [`to_xml`]).
    pub fn to_xml_string(&self) -> String {
        ser::to_xml(self)
    }

    /// Pretty XML serialization (same as [`to_xml_pretty`]).
    pub fn to_xml_string_pretty(&self) -> String {
        ser::to_xml_pretty(self)
    }

    /// The text of a node when it is a text or CDATA node.
    pub fn node_text(&self, node: NodeId) -> Option<&str> {
        match self.kind(node) {
            NodeKind::Text(t) | NodeKind::CData(t) => Some(t),
            _ => None,
        }
    }
}
