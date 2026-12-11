//! `mod.rs` without the `images` feature: no diagram is drawn as a picture, and vt-mermaid's edges are counted on a
//! scan of the source.
use crate::document::{CellSize, Picture, Settings};
use crate::mermaid::DiagramError;
use crate::mermaid::budget::scanned_edges;

pub(super) struct Plan {
    pub cost: Option<usize>,
    pub text_edges: Option<usize>,
}

impl Plan {
    pub fn new(cleaned: &str) -> Self {
        Self { cost: None, text_edges: scanned_edges(cleaned) }
    }
}

pub(super) fn render(_source: &str, _plan: &Plan, _cell: CellSize, _settings: &Settings) -> Option<Result<Picture, DiagramError>> {
    None
}
