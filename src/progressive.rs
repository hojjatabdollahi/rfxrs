//! IronRDP integration: wrap encoded tiles into a RemoteFX Progressive bitmap
//! stream, the `bitmapData` payload for `WireToSurface2` and
//! `GraphicsPipelineServer::send_remotefx_progressive_frame`.
//!
//! The layout follows what gnome-remote-desktop hand-writes in
//! `rfx_progressive_write_message`: plain-RFX tiles in a single full-quality
//! `TILE_SIMPLE` pass, standard DWT under context `flags = 0`, and no
//! progressive upgrade passes. IronRDP does the serialization; this module
//! only assembles the block list.
//!
//! Requires the `ironrdp` feature.

use ironrdp_pdu::codecs::rfx::progressive::{
    encode_progressive_stream, ComponentCodecQuant, ProgressiveBlock, ProgressiveContextPdu,
    ProgressiveFrameBeginPdu, ProgressiveFrameEndPdu, ProgressiveRegion, ProgressiveSyncPdu,
    ProgressiveTile, TileSimple,
};
use ironrdp_pdu::codecs::rfx::RfxRectangle;
use ironrdp_pdu::EncodeResult;

use crate::encode::EncodedTile;
use crate::quant::RfxQuant;
use crate::tile;

/// The shared codec context id backing the one persistent surface.
pub const CONTEXT_ID: u8 = 0;

/// Convert RDPRFX-ordered quant values into IronRDP's `ComponentCodecQuant`,
/// which stores the bands by name and serializes them in RDPEGFX nibble order.
///
/// `RfxQuant.values` is `[LL3, LH3, HL3, HH3, LH2, HL2, HH2, LH1, HL1, HH1]`.
pub fn component_quant(q: &RfxQuant) -> ComponentCodecQuant {
    let v = &q.values;
    ComponentCodecQuant {
        ll3: v[0] as u8,
        lh3: v[1] as u8,
        hl3: v[2] as u8,
        hh3: v[3] as u8,
        lh2: v[4] as u8,
        hl2: v[5] as u8,
        hh2: v[6] as u8,
        lh1: v[7] as u8,
        hl1: v[8] as u8,
        hh1: v[9] as u8,
    }
}

/// Build one frame's progressive bitmap stream from already-encoded tiles.
///
/// - `width`/`height` are the surface dimensions (used to resolve each tile's
///   pixel rectangle for the region's `rects`).
/// - `quant` is the shared quant set. It goes at table index 0 and every tile
///   references it, matching [`crate::Encoder::encode_tiles`].
/// - `frame_index` increments per sent frame.
/// - `include_header` must be `true` for the first frame on a fresh codec
///   context, which emits `SYNC` and `CONTEXT`, and `false` afterwards.
///
/// Each tile contributes one `RfxRectangle` covering its visible pixel extent,
/// so the region's rects cover the tiles being sent and nothing more. That
/// holds for a full first frame and for a damage-only update alike.
pub fn build_frame(
    encoded: &[EncodedTile],
    width: u32,
    height: u32,
    quant: &RfxQuant,
    frame_index: u32,
    include_header: bool,
) -> EncodeResult<Vec<u8>> {
    let mut rects = Vec::with_capacity(encoded.len());
    let mut tiles = Vec::with_capacity(encoded.len());
    for t in encoded {
        if let Some(r) = tile::resolve(t.x_idx, t.y_idx, width, height) {
            rects.push(RfxRectangle {
                x: r.px as u16,
                y: r.py as u16,
                width: r.width as u16,
                height: r.height as u16,
            });
        }
        tiles.push(ProgressiveTile::Simple(TileSimple {
            quant_idx_y: t.quant_idx_y,
            quant_idx_cb: t.quant_idx_cb,
            quant_idx_cr: t.quant_idx_cr,
            x_idx: t.x_idx,
            y_idx: t.y_idx,
            flags: 0,
            y_data: &t.y_data,
            cb_data: &t.cb_data,
            cr_data: &t.cr_data,
            tail_data: &[],
        }));
    }

    let region = ProgressiveRegion {
        tile_size: 64,
        rects,
        quant_vals: vec![component_quant(quant)],
        quant_prog_vals: vec![],
        flags: 0, // Standard DWT, no reduce-extrapolate, matching the encoder.
        tiles,
    };

    let mut blocks = Vec::with_capacity(5);
    if include_header {
        blocks.push(ProgressiveBlock::Sync(ProgressiveSyncPdu));
        blocks.push(ProgressiveBlock::Context(ProgressiveContextPdu {
            context_id: CONTEXT_ID,
            tile_size: 64,
            flags: 0,
        }));
    }
    blocks.push(ProgressiveBlock::FrameBegin(ProgressiveFrameBeginPdu {
        frame_index,
        region_count: 1,
    }));
    blocks.push(ProgressiveBlock::Region(region));
    blocks.push(ProgressiveBlock::FrameEnd(ProgressiveFrameEndPdu));

    encode_progressive_stream(&blocks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_frame_roundtrips_through_ironrdp_decoder() {
        // A 64x64 single-tile frame. The component data is arbitrary because
        // this checks block framing rather than pixels.
        let encoded = vec![EncodedTile {
            x_idx: 0,
            y_idx: 0,
            quant_idx_y: 0,
            quant_idx_cb: 0,
            quant_idx_cr: 0,
            y_data: vec![1, 2, 3],
            cb_data: vec![4, 5],
            cr_data: vec![6],
        }];
        let bytes = build_frame(&encoded, 64, 64, &RfxQuant::DEFAULT, 0, true).unwrap();
        let blocks =
            ironrdp_pdu::codecs::rfx::progressive::decode_progressive_stream(&bytes).unwrap();
        // SYNC, CONTEXT, FRAME_BEGIN, REGION, FRAME_END.
        assert_eq!(blocks.len(), 5);
    }
}
