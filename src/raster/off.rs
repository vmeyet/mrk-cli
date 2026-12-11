//! `mod.rs` without the `images` feature: no picture is drawn and no font is read.
use crate::document::{CellSize, Picture, Rgb};

/// Why no picture was drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RasterError {
    /// The build leaves pictures out.
    NotBuilt,
}

pub fn line(_text: &str, _color: Rgb, _cell: CellSize, _rows: u16, _max_cols: usize) -> Result<Picture, RasterError> {
    Err(RasterError::NotBuilt)
}
