//! XML 1.0 name production helpers.

/// Whether `c` may start a name (XML 1.0 `NameStartChar`).
pub(crate) fn is_name_start_char(c: char) -> bool {
    matches!(c,
        ':' | 'A'..='Z' | '_' | 'a'..='z'
        | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
        | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}'
        | '\u{200C}'..='\u{200D}' | '\u{2070}'..='\u{218F}'
        | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}'
        | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}'
        | '\u{10000}'..='\u{EFFFF}')
}

/// Whether `c` may continue a name (XML 1.0 `NameChar`).
pub(crate) fn is_name_char(c: char) -> bool {
    is_name_start_char(c)
        || matches!(c,
            '-' | '.' | '0'..='9' | '\u{B7}'
            | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

/// Validates a complete name and returns it.
pub(crate) fn validate_name(name: &str) -> Result<(), &'static str> {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if is_name_start_char(c) => {}
        _ => return Err("a name must not be empty and must start with a name character"),
    }
    if chars.any(|c| !is_name_char(c)) {
        return Err("invalid character in name");
    }
    Ok(())
}

/// Whether the name is the reserved `xml` target (case-insensitive forms
/// `xml`, `xMl`, ... per XML 1.0 §2.6).
pub(crate) fn is_reserved_xml_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "xml"
}
