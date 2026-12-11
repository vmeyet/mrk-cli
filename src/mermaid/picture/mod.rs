//! Diagrams as pictures: mermaid-rs-renderer's layout drawn by `raster`, behind the `images` feature; `off.rs` stands
//! in without it.
mod frame;
mod graph;
mod kind;
mod svg;

use std::sync::Arc;

use self::graph::Graph;
use crate::document::{CellSize, Line, Picture, Settings};
use crate::mermaid::budget::scanned_edges;
use crate::mermaid::cache::Recent;
use crate::mermaid::catch::caught;
use crate::mermaid::{DiagramError, is_worth_keeping, worker};
use crate::raster::{RasterError, Svg};

pub(super) static DRAWINGS: Recent<Drawing> = Recent::new();

type Drawing = Result<Arc<Svg>, DiagramError>;

/// What a picture costs on top of its layout: fitting and drawing it.
pub(super) const PICTURE_COST_MS: usize = 20;

/// A diagram parsed once by mermaid-rs-renderer, with what each engine's count reads of it.
pub(super) struct Plan {
    /// The graph to lay out, or why the picture is refused.
    graph: Result<Arc<Graph>, DiagramError>,
    /// What drawing the picture costs its document, `None` when refused.
    pub cost: Option<usize>,
    /// The edges vt-mermaid routes, counted on the graph when mermaid-rs-renderer parses the diagram, else on a scan of
    /// the source, since vt-mermaid reads syntax mermaid-rs-renderer refuses; `None` for a kind it does not draw.
    pub text_edges: Option<usize>,
}

impl Plan {
    pub fn new(cleaned: &str) -> Self {
        let parsed = graph::parsed(cleaned);
        let text_edges = parsed.as_ref().map_or_else(|_| scanned_edges(cleaned), graph::text_edges);
        let counted = parsed.and_then(|graph| graph::picture_cost(&graph).map(|cost| (Arc::new(graph), cost + PICTURE_COST_MS)));
        let cost = counted.as_ref().ok().map(|&(_, cost)| cost);
        Self { graph: counted.map(|(graph, _)| graph), cost, text_edges }
    }

    /// The graph to lay out as a picture, unless its count refuses one.
    pub fn graph(&self) -> Result<Arc<Graph>, DiagramError> {
        self.graph.clone()
    }
}

impl From<RasterError> for DiagramError {
    fn from(error: RasterError) -> Self {
        match error {
            RasterError::UnreadableSvg(message) => Self::UnreadableSvg(message),
            RasterError::NoCanvas => Self::Empty,
            RasterError::PngEncoding(message) => Self::PngEncoding(message),
        }
    }
}

/// The diagram as a picture `cell` sized, laid out and turned into a tree once per source and palette, a timeout
/// included: only the fit and the raster depend on the width.
#[expect(clippy::unnecessary_wraps, reason = "the signature `off.rs` shares, whose `None` draws no picture")]
pub(super) fn render(source: &str, plan: &Plan, cell: CellSize, settings: &Settings) -> Option<Result<Picture, DiagramError>> {
    Some(picture(source, plan, cell, settings))
}

fn picture(source: &str, plan: &Plan, cell: CellSize, settings: &Settings) -> Result<Picture, DiagramError> {
    let drawing = DRAWINGS.find(source, &settings.theme.palette).unwrap_or_else(|| drawing_kept(source, plan, settings))?;
    let (width, height) = drawing.size();
    let frame = frame::fit(width, height, svg::FONT_SIZE_PX, cell, settings.width).ok_or(DiagramError::TooLarge)?;
    let png = caught(|| drawing.draw(frame.scale, frame.width_px, frame.height_px))??;
    let alt = kind::describe(source).to_owned();
    Ok(Picture { png, cols: frame.cols, rows: frame.rows, alt, indent: Line::blank(), concealed_text: None })
}

fn drawing_kept(source: &str, plan: &Plan, settings: &Settings) -> Drawing {
    let drawing = drawing(plan, settings);
    if is_worth_keeping(&drawing) {
        DRAWINGS.keep(source, &settings.theme.palette, drawing.clone());
    }
    drawing
}

/// Only the layout runs against the deadline, so the fonts the tree loads on first use are never left to a thread
/// given up on.
fn drawing(plan: &Plan, settings: &Settings) -> Drawing {
    let (graph, palette) = (plan.graph()?, settings.theme.palette);
    let svg = worker::run(settings.deadline, move || Ok(svg::render(&graph, &palette)))?;
    Ok(Arc::new(caught(|| Svg::parse(&svg))??))
}
