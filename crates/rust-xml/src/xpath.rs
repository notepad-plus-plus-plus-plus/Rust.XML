//! A deliberately small XPath subset.
//!
//! Supported expressions (documented as the whole surface — anything else
//! is an error, never a silent wrong answer):
//!
//! ```text
//! path    := ('/' | '//')? step ('/' | '//' step)*
//! step    := ('*' | name) predicate*
//!          | '@' name                      (final step only)
//!          | 'text()'                      (final step only)
//! predicate := '[' pred ']'
//! pred    := number | 'last()'
//!          | '@' name
//!          | '@' name '=' quoted
//!          | 'contains(@' name ',' quoted ')'
//!          | 'starts-with(@' name ',' quoted ')'
//!          | 'not(' pred ')'
//! quoted  := '"' ... '"' | "'" ... "'"
//! ```
//!
//! Positional predicates are 1-based and count forward over the node set, as
//! XPath defines for the child and descendant axes.

use crate::dom::{Document, NodeId};
use crate::error::{Error, ErrorKind};

/// The result of evaluating an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XPathValue {
    /// A set of nodes (elements, when the last step is a name test).
    Nodes(Vec<NodeId>),
    /// A string, from `@name` or `text()` final steps.
    Str(String),
    /// Not produced by the current subset, reserved for comparisons.
    Bool(bool),
}

#[derive(Debug, Clone)]
enum Step {
    /// `name` or `*`
    Name { name: String, descendant: bool },
    /// `@name`
    Attribute(String),
    /// `text()`
    Text,
}

#[derive(Debug, Clone)]
enum Pred {
    Position(u32),
    Last,
    HasAttr(String),
    AttrEq(String, String),
    Contains(String, String),
    StartsWith(String, String),
    Not(Box<Pred>),
}

/// Evaluates `path` against `doc`.
pub(crate) fn evaluate(doc: &Document, path: &str) -> Result<XPathValue, Error> {
    let expr = parse_path(path)?;
    let invalid = |reason: String| Error {
        kind: ErrorKind::InvalidXPath { reason },
        offset: 0,
        line: 1,
        column: 1,
    };

    // Context: the document node. The root element is its only element
    // child; a leading `//` selects every element in the document.
    let Some(root) = doc.root_id() else {
        return Ok(XPathValue::Nodes(Vec::new()));
    };
    let mut nodes: Vec<NodeId> = Vec::new();
    let mut from_document = true;

    for (i, step) in expr.steps.iter().enumerate() {
        let final_step = i + 1 == expr.steps.len();
        match step {
            Step::Attribute(name) => {
                if !final_step {
                    return Err(invalid(format!(
                        "'@{name}' is only supported as the final step"
                    )));
                }
                let mut out = String::new();
                for &n in &nodes {
                    if let Some(v) = doc.attribute(n, name) {
                        out.push_str(v);
                    }
                }
                return Ok(XPathValue::Str(out));
            }
            Step::Text => {
                if !final_step {
                    return Err(invalid(
                        "'text()' is only supported as the final step".into(),
                    ));
                }
                let mut out = String::new();
                for &n in &nodes {
                    out.push_str(&doc.text(n));
                }
                return Ok(XPathValue::Str(out));
            }
            Step::Name { name, descendant } => {
                let mut next: Vec<NodeId> = Vec::new();
                if from_document {
                    if *descendant {
                        // Every element in the document, root included.
                        next.push(root);
                        next.extend(
                            doc.descendants(root)
                                .into_iter()
                                .filter(|&d| d != root && doc.element_name(d).is_some()),
                        );
                    } else {
                        // The root element is the document's only child.
                        next.push(root);
                    }
                } else {
                    for &n in &nodes {
                        if *descendant {
                            next.extend(
                                doc.descendants(n)
                                    .into_iter()
                                    .filter(|&d| d != n && doc.element_name(d).is_some()),
                            );
                        } else {
                            next.extend(doc.child_elements(n));
                        }
                    }
                }
                next.retain(|&n| {
                    doc.element_name(n).is_some()
                        && (name == "*" || doc.element_name(n) == Some(name.as_str()))
                });
                for pred in &expr.preds[i] {
                    next = apply_pred(doc, &next, pred);
                }
                nodes = next;
                from_document = false;
            }
        }
    }
    Ok(XPathValue::Nodes(nodes))
}

fn apply_pred(doc: &Document, nodes: &[NodeId], pred: &Pred) -> Vec<NodeId> {
    let total = nodes.len() as u32;
    nodes
        .iter()
        .enumerate()
        .filter(|&(index, &n)| {
            let position = index as u32 + 1;
            match pred {
                Pred::Position(p) => position == *p,
                Pred::Last => position == total,
                Pred::HasAttr(name) => doc.attribute(n, name).is_some(),
                Pred::AttrEq(name, value) => doc.attribute(n, name) == Some(value.as_str()),
                Pred::Contains(name, value) => doc
                    .attribute(n, name)
                    .is_some_and(|v| v.contains(value.as_str())),
                Pred::StartsWith(name, value) => doc
                    .attribute(n, name)
                    .is_some_and(|v| v.starts_with(value.as_str())),
                Pred::Not(inner) => {
                    let keep = apply_pred(doc, std::slice::from_ref(&n), inner);
                    keep.is_empty()
                }
            }
        })
        .map(|(_, &n)| n)
        .collect()
}

struct PathExpr {
    steps: Vec<Step>,
    preds: Vec<Vec<Pred>>,
}

fn parse_path(path: &str) -> Result<PathExpr, Error> {
    let invalid = |reason: &str| Error {
        kind: ErrorKind::InvalidXPath {
            reason: reason.to_string(),
        },
        offset: 0,
        line: 1,
        column: 1,
    };
    let chars: Vec<char> = path.chars().collect();
    let mut pos = 0usize;
    let mut steps: Vec<Step> = Vec::new();
    let mut preds: Vec<Vec<Pred>> = Vec::new();

    let peek = |pos: usize| chars.get(pos).copied();

    // Leading slashes.
    let mut first = true;
    loop {
        let descendant = if peek(pos) == Some('/') && peek(pos + 1) == Some('/') {
            pos += 2;
            true
        } else if peek(pos) == Some('/') {
            pos += 1;
            false
        } else if first {
            // Relative path: allowed, evaluated from the document like an
            // absolute one (the context node is the document).
            false
        } else {
            break;
        };
        first = false;

        // Parse one step.
        let start = pos;
        while matches!(peek(pos), Some(c) if c != '/' && c != '[') {
            pos += 1;
        }
        let token: String = chars[start..pos].iter().collect();
        let step = if token == "text()" {
            Step::Text
        } else if let Some(name) = token.strip_prefix('@') {
            Step::Attribute(name.to_string())
        } else if token == "*" || is_qname(&token) {
            Step::Name {
                name: token,
                descendant,
            }
        } else {
            return Err(invalid(&format!("unsupported step {token:?}")));
        };
        steps.push(step);
        preds.push(Vec::new());

        // Predicates.
        while peek(pos) == Some('[') {
            pos += 1;
            let pred_start = pos;
            let mut depth = 1usize;
            while depth > 0 {
                match peek(pos) {
                    None => return Err(invalid("unterminated '[' predicate")),
                    Some('[') => depth += 1,
                    Some(']') => depth -= 1,
                    Some(_) => {}
                }
                pos += 1;
            }
            let body: String = chars[pred_start..pos - 1].iter().collect();
            preds
                .last_mut()
                .unwrap_or(&mut Vec::new())
                .push(parse_pred(&body)?);
        }
    }
    if steps.is_empty() {
        return Err(invalid("empty path"));
    }
    Ok(PathExpr { steps, preds })
}

fn parse_pred(body: &str) -> Result<Pred, Error> {
    let invalid = |reason: &str| Error {
        kind: ErrorKind::InvalidXPath {
            reason: reason.to_string(),
        },
        offset: 0,
        line: 1,
        column: 1,
    };
    let body = body.trim();
    if body == "last()" {
        return Ok(Pred::Last);
    }
    if let Ok(n) = body.parse::<u32>() {
        return Ok(Pred::Position(n));
    }
    if let Some(inner) = body.strip_prefix("not(").and_then(|r| r.strip_suffix(')')) {
        return Ok(Pred::Not(Box::new(parse_pred(inner.trim())?)));
    }
    if let Some(rest) = body.strip_prefix("contains(@") {
        let Some((name, value)) = split_args(rest) else {
            return Err(invalid("contains(@name, \"value\") expected"));
        };
        return Ok(Pred::Contains(name, value));
    }
    if let Some(rest) = body.strip_prefix("starts-with(@") {
        let Some((name, value)) = split_args(rest) else {
            return Err(invalid("starts-with(@name, \"value\") expected"));
        };
        return Ok(Pred::StartsWith(name, value));
    }
    if let Some(rest) = body.strip_prefix('@') {
        if let Some((name, value)) = rest.split_once('=') {
            let value = unquote(value.trim()).ok_or_else(|| invalid("quoted value expected"))?;
            return Ok(Pred::AttrEq(name.trim().to_string(), value));
        }
        return Ok(Pred::HasAttr(rest.trim().to_string()));
    }
    Err(invalid(&format!(
        "unsupported predicate {body:?} (supported: [N], [last()], [@a], [@a='v'], [contains(@a,'v')], [starts-with(@a,'v')], [not(...)])"
    )))
}

/// Splits `name, "value")` (the tail of a function call) into parts.
fn split_args(rest: &str) -> Option<(String, String)> {
    let rest = rest.strip_suffix(')')?;
    let (name, value) = rest.split_once(',')?;
    let name = name.trim().to_string();
    let value = unquote(value.trim())?;
    Some((name, value))
}

fn unquote(s: &str) -> Option<String> {
    let mut chars = s.chars();
    match chars.next()? {
        '"' => {
            let mut out = String::new();
            for c in chars.by_ref() {
                if c == '"' {
                    return Some(out);
                }
                out.push(c);
            }
            None
        }
        '\'' => {
            let mut out = String::new();
            for c in chars.by_ref() {
                if c == '\'' {
                    return Some(out);
                }
                out.push(c);
            }
            None
        }
        _ => None,
    }
}

fn is_qname(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let (prefix, local) = match token.split_once(':') {
        Some((p, l)) => (p, l),
        None => ("", token),
    };
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .next()
                .is_some_and(crate::names::is_name_start_char)
            && s.chars().all(crate::names::is_name_char)
    };
    (prefix.is_empty() || valid(prefix)) && valid(local)
}
