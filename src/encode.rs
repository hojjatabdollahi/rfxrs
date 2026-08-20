//! Tile orchestration. Each component runs the full `rfx_encode_rgb` pipeline:
//! RGB to YCbCr, 2D DWT, quantize, differential, RLGR1. Byte-exact with
//! FreeRDP.
//!
//! Derived from FreeRDP (Apache-2.0); see `NOTICE`.

use rayon::prelude::*;

use crate::color::{format_rgb_bgrx, rgb_to_ycbcr};
use crate::dwt::dwt_2d_encode;
use crate::quant::{quantization_encode, RfxQuant};
use crate::rlgr::rlgr1_encode;
use crate::TILE_SAMPLES;

/// `rfx_differential_encode`: in-place first-difference over `buffer`.
fn differential_encode(buffer: &mut [i16]) {
    if buffer.is_empty() {
        return;
    }
    let mut n1 = buffer[0];
    for x in 0..buffer.len() - 1 {
        let n2 = buffer[x + 1];
        buffer[x + 1] = (n2 as i32 - n1 as i32) as i16;
        n1 = n2;
    }
}

/// One encoded 64×64 tile: compressed component buffers and quant indices,
/// ready to drop into IronRDP's progressive `TileSimple`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedTile {
    /// Tile column (pixels / 64).
    pub x_idx: u16,
    /// Tile row (pixels / 64).
    pub y_idx: u16,
    /// Index of the `Y` quant set in the region's quant table.
    pub quant_idx_y: u8,
    /// Index of the `Cb` quant set in the region's quant table.
    pub quant_idx_cb: u8,
    /// Index of the `Cr` quant set in the region's quant table.
    pub quant_idx_cr: u8,
    /// RLGR1-compressed `Y` component.
    pub y_data: Vec<u8>,
    /// RLGR1-compressed `Cb` component.
    pub cb_data: Vec<u8>,
    /// RLGR1-compressed `Cr` component.
    pub cr_data: Vec<u8>,
}

/// Per-tile scratch, reused across tiles encoded on one thread so that a tile
/// allocates nothing beyond its compressed output vectors.
struct Scratch {
    /// Holds `r`/`g`/`b`, then `Y`/`Cb`/`Cr` after conversion. 4096 each.
    plane_r: Vec<i16>,
    plane_g: Vec<i16>,
    plane_b: Vec<i16>,
    /// DWT scratch, 4096 samples.
    dwt: Vec<i16>,
    /// RLGR output, 4096 bytes per component to match FreeRDP.
    out: Vec<u8>,
}

impl Scratch {
    fn new() -> Self {
        Scratch {
            plane_r: vec![0; TILE_SAMPLES],
            plane_g: vec![0; TILE_SAMPLES],
            plane_b: vec![0; TILE_SAMPLES],
            dwt: vec![0; TILE_SAMPLES],
            out: vec![0; TILE_SAMPLES],
        }
    }

    /// Encode one tile's BGRX pixels into compressed `Y`/`Cb`/`Cr` buffers.
    /// Mirrors `rfx_encode_rgb`.
    #[allow(clippy::too_many_arguments)]
    fn encode_rgb(
        &mut self,
        data: &[u8],
        width: usize,
        height: usize,
        stride: usize,
        y_quant: &RfxQuant,
        cb_quant: &RfxQuant,
        cr_quant: &RfxQuant,
    ) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let Scratch {
            plane_r,
            plane_g,
            plane_b,
            dwt,
            out,
        } = self;

        format_rgb_bgrx(data, width, height, stride, plane_r, plane_g, plane_b);
        rgb_to_ycbcr(plane_r, plane_g, plane_b);

        let y = encode_component(plane_r, dwt, out, y_quant);
        let cb = encode_component(plane_g, dwt, out, cb_quant);
        let cr = encode_component(plane_b, dwt, out, cr_quant);
        (y, cb, cr)
    }
}

/// Reusable RemoteFX tile encoder.
pub struct Encoder {
    scratch: Scratch,
}

impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Encoder {
    /// Create an encoder with pre-allocated scratch buffers.
    pub fn new() -> Self {
        Encoder {
            scratch: Scratch::new(),
        }
    }

    /// Encode one tile's BGRX pixels into compressed `Y`/`Cb`/`Cr` buffers.
    ///
    /// `width` and `height` may be under 64 for partial edge tiles, in which
    /// case the content is edge-extended to a full 64×64 tile. Mirrors
    /// `rfx_encode_rgb`.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_rgb(
        &mut self,
        data: &[u8],
        width: usize,
        height: usize,
        stride: usize,
        y_quant: &RfxQuant,
        cb_quant: &RfxQuant,
        cr_quant: &RfxQuant,
    ) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        self.scratch
            .encode_rgb(data, width, height, stride, y_quant, cb_quant, cr_quant)
    }

    /// Encode the given `(x_idx, y_idx)` tiles of a BGRX framebuffer against
    /// one shared quant set, placed at quant table index 0, so every returned
    /// tile carries `quant_idx_* = 0`.
    ///
    /// Tiles are independent, so this spreads them across the rayon thread
    /// pool with one reused scratch per worker. Tiles outside the framebuffer
    /// are skipped and edge tiles are edge-extended. Each [`EncodedTile`] is
    /// ready to wrap into a progressive `TileSimple`. Output order is
    /// unspecified, which is harmless: the progressive region carries each
    /// tile's `x_idx` and `y_idx`.
    pub fn encode_tiles(
        &self,
        data: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        tiles: &[(u16, u16)],
        quant: &RfxQuant,
    ) -> Vec<EncodedTile> {
        tiles
            .par_iter()
            .filter_map(|&(x_idx, y_idx)| {
                crate::tile::resolve(x_idx, y_idx, width, height).map(|rect| (x_idx, y_idx, rect))
            })
            .map_init(Scratch::new, |scratch, (x_idx, y_idx, rect)| {
                let offset = rect.byte_offset(stride);
                let (y_data, cb_data, cr_data) = scratch.encode_rgb(
                    &data[offset..],
                    rect.width as usize,
                    rect.height as usize,
                    stride as usize,
                    quant,
                    quant,
                    quant,
                );
                EncodedTile {
                    x_idx,
                    y_idx,
                    quant_idx_y: 0,
                    quant_idx_cb: 0,
                    quant_idx_cr: 0,
                    y_data,
                    cb_data,
                    cr_data,
                }
            })
            .collect()
    }
}

/// Encode one YCbCr component plane through DWT, quantization, differential
/// coding and RLGR1, returning the compressed bytes. Mirrors
/// `rfx_encode_component`.
fn encode_component(
    data: &mut [i16],
    dwt: &mut [i16],
    out: &mut [u8],
    quant: &RfxQuant,
) -> Vec<u8> {
    dwt_2d_encode(data, dwt);
    // A value below 6 leaves the buffer half-quantized, matching FreeRDP.
    let _ = quantization_encode(data, quant);
    differential_encode(&mut data[4032..TILE_SAMPLES]);

    for byte in out.iter_mut() {
        *byte = 0;
    }
    let len = rlgr1_encode(data, out);
    out[..len].to_vec()
}
