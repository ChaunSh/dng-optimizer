//! Core of DNG Optimizer: TIFF/DNG parsing, embedded-preview rewriting,
//! EXIF matching and the scan/execute pipeline. No GUI dependencies.

pub mod dng;
pub mod exifcmp;
pub mod jpeg;
pub mod model;
pub mod pipeline;
pub mod tiff;

#[cfg(test)]
mod tests;
