//! Byte-input handling: BOM recognition, UTF-16/UTF-32 transcoding, and
//! line-ending normalization.

use crate::error::{Error, ErrorKind};

/// The encodings this parser can read from bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceEncoding {
    /// UTF-8.
    Utf8,
    /// UTF-16, little endian.
    Utf16Le,
    /// UTF-16, big endian.
    Utf16Be,
    /// UTF-32, little endian.
    Utf32Le,
    /// UTF-32, big endian.
    Utf32Be,
}

/// Decodes `bytes` into a normalized `String`: BOM removed, `CRLF`/`CR`
/// line endings folded to `LF`.
pub(crate) fn decode(bytes: &[u8]) -> Result<(SourceEncoding, String), Error> {
    let invalid = |reason: &'static str| Error {
        kind: ErrorKind::InvalidUnicode { reason },
        offset: 0,
        line: 1,
        column: 1,
    };

    let (encoding, body) = detect(bytes);
    let text = match encoding {
        SourceEncoding::Utf8 => {
            let s = std::str::from_utf8(body).map_err(|_| invalid("invalid UTF-8"))?;
            s.to_string()
        }
        SourceEncoding::Utf16Le => decode_utf16(body, true)
            .ok_or_else(|| invalid("invalid UTF-16 (unpaired surrogate)"))?,
        SourceEncoding::Utf16Be => decode_utf16(body, false)
            .ok_or_else(|| invalid("invalid UTF-16 (unpaired surrogate)"))?,
        SourceEncoding::Utf32Le => {
            decode_utf32(body, true).ok_or_else(|| invalid("invalid UTF-32"))?
        }
        SourceEncoding::Utf32Be => {
            decode_utf32(body, false).ok_or_else(|| invalid("invalid UTF-32"))?
        }
    };
    Ok((encoding, normalize_lines(&text)))
}

/// Detects the source encoding from the BOM, falling back to the XML
/// specification's UTF-16 auto-detection patterns. Returns the encoding and
/// the body with the BOM stripped.
fn detect(bytes: &[u8]) -> (SourceEncoding, &[u8]) {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        (SourceEncoding::Utf8, &bytes[3..])
    } else if bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) {
        (SourceEncoding::Utf32Le, &bytes[4..])
    } else if bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF]) {
        (SourceEncoding::Utf32Be, &bytes[4..])
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        (SourceEncoding::Utf16Le, &bytes[2..])
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        (SourceEncoding::Utf16Be, &bytes[2..])
    } else if bytes.starts_with(&[0x00, 0x3C, 0x00, 0x3F]) {
        // "<?" in UTF-16BE without a BOM.
        (SourceEncoding::Utf16Be, bytes)
    } else if bytes.starts_with(&[0x3C, 0x00, 0x3F, 0x00]) {
        // "<?" in UTF-16LE without a BOM.
        (SourceEncoding::Utf16Le, bytes)
    } else {
        (SourceEncoding::Utf8, bytes)
    }
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Option<String> {
    let (chunks, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return None; // odd trailing byte: not valid UTF-16
    }
    let units: Vec<u16> = chunks
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            }
        })
        .collect();
    let mut out = String::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        let scalar = match u {
            0xD800..=0xDBFF => {
                let lo = *units.get(i + 1)?;
                if !(0xDC00..=0xDFFF).contains(&lo) {
                    return None;
                }
                i += 1;
                0x10000 + ((u as u32 - 0xD800) << 10) + (lo as u32 - 0xDC00)
            }
            0xDC00..=0xDFFF => return None,
            _ => u as u32,
        };
        out.push(char::from_u32(scalar)?);
        i += 1;
    }
    Some(out)
}

fn decode_utf32(bytes: &[u8], little_endian: bool) -> Option<String> {
    let (chunks, rest) = bytes.as_chunks::<4>();
    if !rest.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(chunks.len());
    for chunk in chunks {
        let scalar = if little_endian {
            u32::from_le_bytes(*chunk)
        } else {
            u32::from_be_bytes(*chunk)
        };
        out.push(char::from_u32(scalar)?);
    }
    Some(out)
}

/// Folds `CRLF` and `CR` line endings to `LF`, as XML 1.0 requires for
/// input processing.
pub(crate) fn normalize_lines(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}
