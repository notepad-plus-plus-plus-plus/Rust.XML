//! The document object model: an arena of nodes owned by [`Document`].

use crate::error::{Error, ErrorKind};
use crate::names::validate_name;

/// A handle to a node inside a [`Document`]. Ids stay valid for the life of
/// the document; removed nodes keep their ids but leave the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(pub(crate) usize);

/// The `<?xml ...?>` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// The `version` pseudo-attribute, for example `"1.0"`.
    pub version: String,
    /// The `encoding` pseudo-attribute, if present.
    pub encoding: Option<String>,
    /// The `standalone` pseudo-attribute, if present.
    pub standalone: Option<bool>,
}

/// What a node contains.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    Element {
        name: String,
        attributes: Vec<(String, String)>,
    },
    Text(String),
    CData(String),
    Comment(String),
    Pi {
        target: String,
        data: String,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub(crate) parent: Option<NodeId>,
    pub(crate) children: Vec<NodeId>,
    pub(crate) kind: NodeKind,
}

/// A parsed XML document.
#[derive(Debug, Clone, Default)]
pub struct Document {
    pub(crate) nodes: Vec<Node>,
    pub(crate) root: Option<NodeId>,
    pub(crate) declaration: Option<Declaration>,
    pub(crate) doctype: Option<String>,
    pub(crate) prolog_nodes: Vec<NodeId>,
    pub(crate) epilog_nodes: Vec<NodeId>,
}

impl Document {
    /// An empty document with no root.
    pub fn new() -> Document {
        Document::default()
    }

    /// The root element id, if a document has been parsed or built.
    pub fn root_id(&self) -> Option<NodeId> {
        self.root
    }

    /// The parsed `<?xml ...?>` declaration.
    pub fn declaration(&self) -> Option<&Declaration> {
        self.declaration.as_ref()
    }

    /// The raw `<!DOCTYPE ...>` declaration, if present. The internal subset
    /// is kept verbatim; no DTD processing is performed.
    pub fn doctype(&self) -> Option<&str> {
        self.doctype.as_deref()
    }

    /// The kind of a node.
    ///
    /// # Panics
    ///
    /// Panics if the id does not belong to this document.
    pub fn kind(&self, node: NodeId) -> &NodeKind {
        &self.nodes[node.0].kind
    }

    /// The element name, if the node is an element.
    pub fn element_name(&self, node: NodeId) -> Option<&str> {
        match self.kind(node) {
            NodeKind::Element { name, .. } => Some(name),
            _ => None,
        }
    }

    /// The attributes of an element (empty slice otherwise), in document
    /// order.
    pub fn attributes(&self, node: NodeId) -> &[(String, String)] {
        match self.kind(node) {
            NodeKind::Element { attributes, .. } => attributes,
            _ => &[],
        }
    }

    /// An attribute value by name.
    pub fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        self.attributes(node)
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Sets or replaces an attribute on an element.
    ///
    /// # Errors
    ///
    /// Returns an error when the node is not an element or the attribute
    /// name is invalid.
    pub fn set_attribute(&mut self, node: NodeId, name: &str, value: &str) -> Result<(), Error> {
        if validate_name(name).is_err() {
            return Err(dom_error(ErrorKind::InvalidName { name: name.into() }));
        }
        if let NodeKind::Element { attributes, .. } = &mut self.nodes[node.0].kind {
            if let Some(slot) = attributes.iter_mut().find(|(k, _)| k == name) {
                slot.1 = value.to_string();
            } else {
                attributes.push((name.to_string(), value.to_string()));
            }
            Ok(())
        } else {
            Err(dom_error(ErrorKind::InvalidName {
                name: "attributes belong to elements".into(),
            }))
        }
    }

    /// Removes an attribute from an element.
    pub fn remove_attribute(&mut self, node: NodeId, name: &str) -> Option<String> {
        if let NodeKind::Element { attributes, .. } = &mut self.nodes[node.0].kind {
            let index = attributes.iter().position(|(k, _)| k == name)?;
            return Some(attributes.remove(index).1);
        }
        None
    }

    /// The parent of a node, if it is attached.
    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.nodes[node.0].parent
    }

    /// The child ids of a node, in document order.
    pub fn children(&self, node: NodeId) -> &[NodeId] {
        &self.nodes[node.0].children
    }

    /// The element children of a node, in document order.
    pub fn child_elements(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.children(node)
            .iter()
            .copied()
            .filter(|&c| self.element_name(c).is_some())
    }

    /// All text content of a node's subtree: character data and CDATA
    /// concatenated in document order.
    pub fn text(&self, node: NodeId) -> String {
        let mut out = String::new();
        self.collect_text(node, &mut out);
        out
    }

    fn collect_text(&self, node: NodeId, out: &mut String) {
        match self.kind(node) {
            NodeKind::Text(t) => out.push_str(t),
            NodeKind::CData(t) => out.push_str(t),
            _ => {
                for &child in self.children(node) {
                    self.collect_text(child, out);
                }
            }
        }
    }

    /// Depth-first pre-order iteration over every node in the subtree
    /// (elements, text, comments, ...).
    pub fn descendants(&self, node: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        self.walk(node, &mut out);
        out
    }

    fn walk(&self, node: NodeId, out: &mut Vec<NodeId>) {
        out.push(node);
        for &child in self.children(node) {
            self.walk(child, out);
        }
    }

    /// Creates a detached element node.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid element name.
    pub fn create_element(&mut self, name: &str) -> Result<NodeId, Error> {
        if validate_name(name).is_err() {
            return Err(dom_error(ErrorKind::InvalidName { name: name.into() }));
        }
        Ok(self.push_node(Node {
            parent: None,
            children: Vec::new(),
            kind: NodeKind::Element {
                name: name.to_string(),
                attributes: Vec::new(),
            },
        }))
    }

    /// Creates a detached text node.
    pub fn create_text(&mut self, text: &str) -> NodeId {
        self.push_node(Node {
            parent: None,
            children: Vec::new(),
            kind: NodeKind::Text(text.to_string()),
        })
    }

    /// Creates a detached CDATA node.
    pub fn create_cdata(&mut self, text: &str) -> NodeId {
        self.push_node(Node {
            parent: None,
            children: Vec::new(),
            kind: NodeKind::CData(text.to_string()),
        })
    }

    /// Creates a detached comment node.
    pub fn create_comment(&mut self, text: &str) -> NodeId {
        self.push_node(Node {
            parent: None,
            children: Vec::new(),
            kind: NodeKind::Comment(text.to_string()),
        })
    }

    /// Creates a detached processing-instruction node.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid target name.
    pub fn create_pi(&mut self, target: &str, data: &str) -> Result<NodeId, Error> {
        if validate_name(target).is_err() {
            return Err(dom_error(ErrorKind::InvalidName {
                name: target.into(),
            }));
        }
        Ok(self.push_node(Node {
            parent: None,
            children: Vec::new(),
            kind: NodeKind::Pi {
                target: target.to_string(),
                data: data.to_string(),
            },
        }))
    }

    /// Appends a child to a parent node, detaching it from any previous
    /// parent.
    ///
    /// # Errors
    ///
    /// Returns an error when appending a node under its own subtree.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), Error> {
        let mut ancestor = Some(parent);
        while let Some(a) = ancestor {
            if a == child {
                return Err(dom_error(ErrorKind::InvalidName {
                    name: "cannot append a node under its own subtree".into(),
                }));
            }
            ancestor = self.nodes[a.0].parent;
        }
        if let Some(old) = self.nodes[child.0].parent {
            self.nodes[old.0].children.retain(|&c| c != child);
        }
        self.nodes[child.0].parent = Some(parent);
        self.nodes[parent.0].children.push(child);
        Ok(())
    }

    /// Detaches a child from its parent (the node and its subtree stay in
    /// the document's arena).
    pub fn remove_child(&mut self, child: NodeId) {
        if let Some(old) = self.nodes[child.0].parent {
            self.nodes[old.0].children.retain(|&c| c != child);
            self.nodes[child.0].parent = None;
        }
    }

    /// Sets the document's root element.
    ///
    /// # Errors
    ///
    /// Returns an error if the node is not an element or a root is already
    /// set.
    pub fn set_root(&mut self, node: NodeId) -> Result<(), Error> {
        if self.element_name(node).is_none() {
            return Err(dom_error(ErrorKind::InvalidName {
                name: "root must be an element".into(),
            }));
        }
        if self.root.is_some() {
            return Err(dom_error(ErrorKind::InvalidName {
                name: "root already set".into(),
            }));
        }
        self.root = Some(node);
        Ok(())
    }

    /// Finds elements by tag path from the root, for example
    /// `"settings/item"` or `"catalog/*/price"`. `*` matches any element.
    pub fn find_all(&self, path: &str) -> Vec<NodeId> {
        let Some(root) = self.root else {
            return Vec::new();
        };
        let steps: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        if steps.is_empty() {
            return Vec::new();
        }
        // The first step must match the root element itself.
        if !self.step_matches(root, steps[0]) {
            return Vec::new();
        }
        let mut current = vec![root];
        for step in &steps[1..] {
            let mut next = Vec::new();
            for &node in &current {
                next.extend(
                    self.child_elements(node)
                        .filter(|&c| self.step_matches(c, step)),
                );
            }
            current = next;
        }
        current
    }

    pub(crate) fn step_matches(&self, node: NodeId, step: &str) -> bool {
        step == "*" || self.element_name(node) == Some(step)
    }

    pub(crate) fn push_node(&mut self, node: Node) -> NodeId {
        self.nodes.push(node);
        NodeId(self.nodes.len() - 1)
    }
}

/// An error for DOM operations, which have no meaningful source position.
fn dom_error(kind: ErrorKind) -> Error {
    Error {
        kind,
        offset: 0,
        line: 1,
        column: 1,
    }
}
