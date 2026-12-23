//! Data packs, ZIP files with a `.pak` extension and a `manifest.toml` at the root, and enemy cards.

#[cfg(feature = "pak")]
pub mod browser;
pub mod card;
#[cfg(feature = "pak")]
mod layer;
#[cfg(feature = "pak")]
mod pak;
pub mod prop;

#[cfg(feature = "pak")]
pub use layer::{LAYER_MAX, read_layer};
#[cfg(feature = "pak")]
pub use pak::*;

/// Where a pack keeps hand-made maps and players' props.
pub const MAPS: &str = "maps/";
pub const PROPS: &str = "props/";
