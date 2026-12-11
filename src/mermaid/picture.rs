use std::sync::Arc;

use super::budget::Diagram;
use super::cache::Recent;
use super::catch::caught;
use super::{DiagramError, frame, is_worth_keeping, kind, svg, worker};
use crate::document::{CellSize, Line, Picture, Settings};
use crate::raster::{RasterError, Svg};

pub(super) static DRAWINGS: Recent<Drawing> = Recent::new();

type Drawing = Result<Arc<Svg>, DiagramError>;

impl From<RasterError> for DiagramError {
    fn from(error: RasterError) -> Self {
        match error {
            RasterError::UnreadableSvg(message) => Self::UnreadableSvg(message),
            RasterError::NoCanvas => Self::Empty,
            RasterError::PngEncoding(message) => Self::PngEncoding(message),
        }
    }
}

/// Laid out and turned into a tree once per source and palette, a timeout included: only the fit and the raster
/// depend on the width.
pub(super) fn render(source: &str, diagram: &Diagram, cell: CellSize, settings: &Settings) -> Result<Picture, DiagramError> {
    let drawing = DRAWINGS.find(source, &settings.theme.palette).unwrap_or_else(|| drawing_kept(source, diagram, settings))?;
    let (width, height) = drawing.size();
    let frame = frame::fit(width, height, svg::FONT_SIZE_PX, cell, settings.width).ok_or(DiagramError::TooLarge)?;
    let png = caught(|| drawing.draw(frame.scale, frame.width_px, frame.height_px))??;
    let alt = kind::describe(source).to_owned();
    Ok(Picture { png, cols: frame.cols, rows: frame.rows, alt, indent: Line::blank(), concealed_text: None })
}

fn drawing_kept(source: &str, diagram: &Diagram, settings: &Settings) -> Drawing {
    let drawing = drawing(diagram, settings);
    if is_worth_keeping(&drawing) {
        DRAWINGS.keep(source, &settings.theme.palette, drawing.clone());
    }
    drawing
}

/// Only the layout runs against the deadline, so the fonts the tree loads on first use are never left to a thread
/// given up on.
fn drawing(diagram: &Diagram, settings: &Settings) -> Drawing {
    let (graph, palette) = (diagram.picture_graph()?, settings.theme.palette);
    let svg = worker::run(settings.diagram_deadline, move || Ok(svg::render(&graph, &palette)))?;
    Ok(Arc::new(caught(|| Svg::parse(&svg))??))
}
