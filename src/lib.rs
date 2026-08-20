//! A pure-Rust RemoteFX tile encoder for the RemoteFX-Progressive
//! (`RDPGFX_CODECID_CAPROGRESSIVE`) EGFX path.
//!
//! `rfxrs` is a byte-exact port of FreeRDP's plain RemoteFX encoder in RLGR1
//! mode. Per 64×64 tile it produces one full-quality `TILE_SIMPLE` worth of
//! compressed `Y`/`Cb`/`Cr` data, which you wrap into IronRDP's progressive
//! wire structures. gnome-remote-desktop takes the same route to serve clients
//! that decline H.264, such as the mobile Microsoft Windows App.
//!
//! Each component runs the `rfx_encode_rgb` pipeline:
//!
//! ```text
//! BGRX tile -> YCbCr -> 2D DWT (standard) -> quantize -> differential -> RLGR1 -> bytes
//! ```
//!
//! Every stage reproduces FreeRDP's scalar reference path, so the output
//! matches `rfx_encode_rgb` bit for bit.
//!
//! Derived from FreeRDP (Apache-2.0); see `NOTICE`.

pub mod color;
pub mod damage;
pub mod dwt;
pub mod encode;
#[cfg(feature = "ironrdp")]
pub mod progressive;
pub mod quant;
pub mod rlgr;
pub mod tile;

pub use damage::DamageTracker;
pub use encode::{EncodedTile, Encoder};
pub use quant::RfxQuant;

/// Number of samples per component in a tile (64×64).
pub const TILE_SAMPLES: usize = 4096;

/// Tile edge length in pixels.
pub const TILE_SIZE: usize = 64;

/// Number of quantization band values per `RFX_COMPONENT_CODEC_QUANT`.
pub const NR_QUANT_VALUES: usize = 10;
