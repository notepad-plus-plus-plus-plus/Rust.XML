//! Positioned error types for XML parsing and XPath evaluation.

use std::fmt;

/// A parse or evaluation error with its source position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// What went wrong.
    pub kind: ErrorKind,
    /// Byte offset into the (newline-normalized) input.
    pub offset: usize,
    /// 1-based line number.
    pub line: usize,
    /// 1-based column (in characters).
    pub column: usize,
}

/// The kind of failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// The input ended before the construct was complete.
    UnexpectedEof,
    /// A character that cannot appear where it was found.
    UnexpectedChar { found: char },
    /// A syntactic token was expected.
    Expected { expected: &'static str },
    /// An invalid XML name.
    InvalidName { name: String },
    /// Two attributes with the same name on one element.
    DuplicateAttribute { name: String },
    /// The end tag does not match the innermost open element.
    MismatchedEndTag { open: String, close: String },
    /// An element was left open at end of input.
    UnclosedElement { name: String },
    /// An entity reference that is not predefined and has no DTD
    /// declaration (this parser performs no DTD entity expansion).
    UndefinedEntity { name: String },
    /// `&#N;` with an out-of-range or forbidden value.
    InvalidCharRef { value: String },
    /// A literal `<` inside an attribute value.
    LessThanInAttributeValue,
    /// `--` inside a comment.
    DoubleHyphenInComment,
    /// The literal `]]>` inside character data.
    CdataTerminatorInText,
    /// Text or a second root element after the document element.
    ContentAfterRoot,
    /// No root element in the document.
    NoRootElement,
    /// `<?xml ...?>` not at the very beginning.
    MisplacedDeclaration,
    /// A PI target using the reserved `xml` name outside the declaration.
    ReservedPiTarget,
    /// A malformed `<?xml ...?>` declaration.
    InvalidDeclaration { reason: &'static str },
    /// The byte input uses an encoding this parser does not support.
    UnsupportedEncoding { encoding: String },
    /// Invalid UTF-8 or UTF-16 in byte input.
    InvalidUnicode { reason: &'static str },
    /// An XPath expression outside the supported subset or malformed.
    InvalidXPath { reason: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "XML error at line {} column {} (offset {}): {}",
            self.line, self.column, self.offset, self.kind
        )
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorKind::UnexpectedEof => write!(f, "unexpected end of input"),
            ErrorKind::UnexpectedChar { found } => write!(f, "unexpected character {found:?}"),
            ErrorKind::Expected { expected } => write!(f, "expected {expected}"),
            ErrorKind::InvalidName { name } => write!(f, "invalid XML name {name:?}"),
            ErrorKind::DuplicateAttribute { name } => {
                write!(f, "duplicate attribute {name:?}")
            }
            ErrorKind::MismatchedEndTag { open, close } => {
                write!(
                    f,
                    "mismatched end tag: expected </{open}>, found </{close}>"
                )
            }
            ErrorKind::UnclosedElement { name } => write!(f, "unclosed element <{name}>"),
            ErrorKind::UndefinedEntity { name } => {
                write!(f, "undefined entity &{name};")
            }
            ErrorKind::InvalidCharRef { value } => {
                write!(f, "invalid character reference &#{value};")
            }
            ErrorKind::LessThanInAttributeValue => {
                write!(f, "'<' is not allowed in an attribute value")
            }
            ErrorKind::DoubleHyphenInComment => {
                write!(f, "'--' is not allowed inside a comment")
            }
            ErrorKind::CdataTerminatorInText => {
                write!(f, "']]>' is not allowed inside character data")
            }
            ErrorKind::ContentAfterRoot => {
                write!(f, "content is not allowed after the root element")
            }
            ErrorKind::NoRootElement => write!(f, "no root element"),
            ErrorKind::MisplacedDeclaration => {
                write!(
                    f,
                    "the XML declaration must be the first thing in the document"
                )
            }
            ErrorKind::ReservedPiTarget => {
                write!(f, "the PI target 'xml' is reserved")
            }
            ErrorKind::InvalidDeclaration { reason } => {
                write!(f, "invalid XML declaration: {reason}")
            }
            ErrorKind::UnsupportedEncoding { encoding } => {
                write!(
                    f,
                    "unsupported source encoding {encoding:?} (supported: UTF-8, UTF-16, UTF-32)"
                )
            }
            ErrorKind::InvalidUnicode { reason } => write!(f, "invalid unicode input: {reason}"),
            ErrorKind::InvalidXPath { reason } => write!(f, "invalid XPath: {reason}"),
        }
    }
}

impl std::error::Error for Error {}
