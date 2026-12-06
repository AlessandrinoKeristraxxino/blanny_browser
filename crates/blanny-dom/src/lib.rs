//! Arena-based DOM representation for Blanny Browser.
//!
//! Designed so both the rendering pipeline and the LampScript VM can inspect
//! and mutate nodes in O(1) via [`NodeId`] handles without pointer chasing or
//! JS-style marshaling.

use std::collections::{HashMap, HashSet};

pub type AttrMap = HashMap<String, String>;

/// Opaque handle referencing a node inside a [`Document`] arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

impl NodeId {
    #[inline]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementData {
    pub tag_name: String,
    pub attributes: AttrMap,
}

impl ElementData {
    pub fn id(&self) -> Option<&str> {
        self.attributes.get("id").map(String::as_str)
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    pub fn classes(&self) -> HashSet<&str> {
        match self.attributes.get("class") {
            Some(list) => list.split_whitespace().collect(),
            None => HashSet::new(),
        }
    }

    pub fn has_class(&self, class_name: &str) -> bool {
        self.attributes
            .get("class")
            .is_some_and(|list| list.split_whitespace().any(|c| c == class_name))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    Document,
    Element(ElementData),
    Text(String),
    Comment(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub kind: NodeKind,
}

impl Node {
    pub fn as_element(&self) -> Option<&ElementData> {
        match &self.kind {
            NodeKind::Element(el) => Some(el),
            _ => None,
        }
    }

    pub fn as_element_mut(&mut self) -> Option<&mut ElementData> {
        match &mut self.kind {
            NodeKind::Element(el) => Some(el),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Text(t) => Some(t.as_str()),
            _ => None,
        }
    }
}

/// Metadata extracted from `<script>` tags so the runtime can dispatch
/// LampScript bytecode modules or inline scripts when supported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptBlock {
    pub node_id: NodeId,
    pub script_type: Option<String>,
    pub src: Option<String>,
    pub body: String,
}

/// Arena owning all DOM nodes of a loaded page.
#[derive(Debug, Clone)]
pub struct Document {
    nodes: Vec<Node>,
    root: NodeId,
    id_index: HashMap<String, NodeId>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        let root = NodeId(0);
        let root_node = Node {
            id: root,
            parent: None,
            children: Vec::new(),
            kind: NodeKind::Document,
        };
        Self {
            nodes: vec![root_node],
            root,
            id_index: HashMap::new(),
        }
    }

    #[inline]
    pub fn root(&self) -> NodeId {
        self.root
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    #[inline]
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index())
    }

    #[inline]
    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(id.index())
    }

    fn alloc_node(&mut self, kind: NodeKind) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node {
            id,
            parent: None,
            children: Vec::new(),
            kind,
        });
        id
    }

    pub fn create_element(&mut self, tag_name: impl Into<String>, attributes: AttrMap) -> NodeId {
        let tag = tag_name.into().to_ascii_lowercase();
        let elem_id = attributes.get("id").cloned();
        let node_id = self.alloc_node(NodeKind::Element(ElementData {
            tag_name: tag,
            attributes,
        }));
        if let Some(id_attr) = elem_id
            && !id_attr.is_empty()
        {
            self.id_index.entry(id_attr).or_insert(node_id);
        }
        node_id
    }

    pub fn create_text(&mut self, text: impl Into<String>) -> NodeId {
        self.alloc_node(NodeKind::Text(text.into()))
    }

    pub fn create_comment(&mut self, text: impl Into<String>) -> NodeId {
        self.alloc_node(NodeKind::Comment(text.into()))
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> bool {
        if parent == child || parent.index() >= self.nodes.len() || child.index() >= self.nodes.len() {
            return false;
        }
        if !matches!(
            self.nodes[parent.index()].kind,
            NodeKind::Document | NodeKind::Element(_)
        ) {
            return false;
        }
        self.remove_from_parent(child);
        self.nodes[child.index()].parent = Some(parent);
        self.nodes[parent.index()].children.push(child);
        true
    }

    pub fn remove_from_parent(&mut self, child: NodeId) -> bool {
        let Some(old_parent) = self.nodes.get(child.index()).and_then(|n| n.parent) else {
            return false;
        };
        if let Some(parent_node) = self.nodes.get_mut(old_parent.index()) {
            parent_node.children.retain(|&c| c != child);
        }
        self.nodes[child.index()].parent = None;
        true
    }

    pub fn set_attribute(
        &mut self,
        node_id: NodeId,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> bool {
        let key = name.into().to_ascii_lowercase();
        let val = value.into();
        let Some(node) = self.nodes.get_mut(node_id.index()) else {
            return false;
        };
        let NodeKind::Element(elem) = &mut node.kind else {
            return false;
        };
        if key == "id" {
            if let Some(prev) = elem.attributes.get("id")
                && self.id_index.get(prev) == Some(&node_id)
            {
                self.id_index.remove(prev);
            }
            if !val.is_empty() {
                self.id_index.insert(val.clone(), node_id);
            }
        }
        elem.attributes.insert(key, val);
        true
    }

    pub fn get_attribute(&self, node_id: NodeId, name: &str) -> Option<&str> {
        let key = name.to_ascii_lowercase();
        self.get(node_id)
            .and_then(Node::as_element)
            .and_then(|el| el.attributes.get(&key).map(String::as_str))
    }

    /// Updates text on a Text node, or replaces all children of an Element with a single Text node.
    pub fn set_text(&mut self, node_id: NodeId, text: impl Into<String>) -> bool {
        let text = text.into();
        let Some(node) = self.nodes.get_mut(node_id.index()) else {
            return false;
        };
        match &mut node.kind {
            NodeKind::Text(existing) => {
                *existing = text;
                true
            }
            NodeKind::Element(_) => {
                let old_children = std::mem::take(&mut node.children);
                for child_id in old_children {
                    if let Some(child) = self.nodes.get_mut(child_id.index()) {
                        child.parent = None;
                    }
                }
                let text_node = self.create_text(text);
                self.append_child(node_id, text_node)
            }
            _ => false,
        }
    }

    pub fn text_content(&self, node_id: NodeId) -> String {
        let mut out = String::new();
        self.collect_text(node_id, &mut out);
        out
    }

    fn collect_text(&self, node_id: NodeId, out: &mut String) {
        let Some(node) = self.get(node_id) else {
            return;
        };
        match &node.kind {
            NodeKind::Text(t) => out.push_str(t),
            NodeKind::Document | NodeKind::Element(_) => {
                for &child in &node.children {
                    self.collect_text(child, out);
                }
            }
            NodeKind::Comment(_) => {}
        }
    }

    pub fn get_element_by_id(&self, id: &str) -> Option<NodeId> {
        self.id_index.get(id).copied()
    }

    pub fn query_elements_by_tag(&self, tag: &str) -> Vec<NodeId> {
        let needle = tag.to_ascii_lowercase();
        let mut out = Vec::new();
        self.walk_preorder(self.root, &mut |node| {
            if let Some(el) = node.as_element()
                && el.tag_name == needle
            {
                out.push(node.id);
            }
        });
        out
    }

    pub fn query_elements_by_class(&self, class_name: &str) -> Vec<NodeId> {
        let mut out = Vec::new();
        self.walk_preorder(self.root, &mut |node| {
            if let Some(el) = node.as_element()
                && el.has_class(class_name)
            {
                out.push(node.id);
            }
        });
        out
    }

    pub fn title(&self) -> Option<String> {
        let titles = self.query_elements_by_tag("title");
        titles
            .first()
            .map(|&id| self.text_content(id).trim().to_string())
            .filter(|t| !t.is_empty())
    }

    pub fn collect_style_blocks(&self) -> Vec<String> {
        self.query_elements_by_tag("style")
            .into_iter()
            .map(|id| self.text_content(id))
            .filter(|css| !css.trim().is_empty())
            .collect()
    }

    pub fn collect_script_blocks(&self) -> Vec<ScriptBlock> {
        self.query_elements_by_tag("script")
            .into_iter()
            .filter_map(|id| {
                let el = self.get(id)?.as_element()?;
                Some(ScriptBlock {
                    node_id: id,
                    script_type: el.attr("type").map(str::to_string),
                    src: el.attr("src").map(str::to_string),
                    body: self.text_content(id),
                })
            })
            .collect()
    }

    pub fn walk_preorder(&self, start: NodeId, visitor: &mut impl FnMut(&Node)) {
        let Some(node) = self.get(start) else {
            return;
        };
        visitor(node);
        for &child in &node.children {
            self.walk_preorder(child, visitor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arena_dom_mutations_and_id_lookup() {
        let mut doc = Document::new();
        let mut attrs = AttrMap::new();
        attrs.insert("id".into(), "hero".into());
        attrs.insert("class".into(), "card primary".into());

        let div = doc.create_element("DIV", attrs);
        assert!(doc.append_child(doc.root(), div));
        assert_eq!(doc.get_element_by_id("hero"), Some(div));
        assert_eq!(doc.query_elements_by_class("primary"), vec![div]);

        assert!(doc.set_text(div, "Hello LampScript"));
        assert_eq!(doc.text_content(div), "Hello LampScript");

        assert!(doc.set_attribute(div, "id", "updated"));
        assert_eq!(doc.get_element_by_id("hero"), None);
        assert_eq!(doc.get_element_by_id("updated"), Some(div));
    }
}
