//! Reflowable books that are one document instead of a file per chapter.

use crate::css::StyleSheet;
use crate::model::*;
use crate::xml::{Element, Node};
use crate::{Error, Result, content, path};
use std::collections::HashMap;
use std::sync::Arc;

/// Content is cut into chapters of at most about this many bytes, so that
/// opening a place never means laying out the whole book. Part of the
/// normalizer: changing it moves saved positions.
pub const CHAPTER: usize = 128 * 1024;

#[derive(Default)]
pub struct Flow {
    chapters: Vec<(Element, u64)>,
    /// Chapter of every element that has an id.
    ids: HashMap<String, usize>,
    sheets: Vec<Arc<StyleSheet>>,
    pub toc: Vec<TocEntry>,
}

impl Flow {
    pub fn new(css: &str) -> Self {
        Self { sheets: vec![Arc::new(StyleSheet::parse(css))], ..Default::default() }
    }

    /// Adds the nodes as one or more chapters.
    pub fn push(&mut self, nodes: Vec<Node>) {
        let mut root = Element::new("body");
        let mut size = 0;
        for node in nodes {
            let next = weight(&node);
            if size > 0 && size + next > CHAPTER {
                self.push_chapter(std::mem::replace(&mut root, Element::new("body")), size);
                size = 0;
            }
            size += next;
            root.children.push(node);
        }
        if !root.children.is_empty() {
            self.push_chapter(root, size);
        }
    }

    fn push_chapter(&mut self, root: Element, size: usize) {
        fn collect(element: &Element, chapter: usize, ids: &mut HashMap<String, usize>) {
            if let Some(id) = element.attr("id") {
                ids.entry(id.to_owned()).or_insert(chapter);
            }
            element.elements().for_each(|e| collect(e, chapter, ids));
        }
        collect(&root, self.chapters.len(), &mut self.ids);
        self.chapters.push((root, size as u64));
    }

    /// Lists a heading whose element has this id and was already added.
    pub fn push_entry(&mut self, title: String, depth: u32, id: &str) {
        if let Some(&chapter) = self.ids.get(id).filter(|_| !title.is_empty()) {
            self.toc.push(TocEntry { title, depth, chapter, anchor: Some(id.to_owned()) });
        }
    }

    pub fn chapter_count(&self) -> usize {
        self.chapters.len()
    }

    pub fn chapter_weights(&self) -> Vec<u64> {
        self.chapters.iter().map(|(_, size)| *size).collect()
    }

    pub fn chapter(&self, index: usize) -> Result<Chapter> {
        let (root, _) = self.chapters.get(index).ok_or(Error::NotFound)?;
        Ok(content::to_chapter(root, "", &self.sheets))
    }

    pub fn resolve_link(&self, link: &str) -> Option<(usize, Option<String>)> {
        let (file, id) = path::split_fragment(link);
        let id = id.filter(|_| file.is_empty())?;
        Some((*self.ids.get(id)?, Some(id.to_owned())))
    }
}

/// Rough size of the text and markup.
pub fn weight(node: &Node) -> usize {
    match node {
        Node::Text(text) => text.len(),
        Node::Element(e) => 16 + e.children.iter().map(weight).sum::<usize>(),
    }
}
