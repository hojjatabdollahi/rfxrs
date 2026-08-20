//! 64×64 tiling of a BGRX framebuffer.
//!
//! RemoteFX works on 64×64 tiles. When the framebuffer dimensions are not
//! multiples of 64, the tiles along the right and bottom edges are partial and
//! the encoder edge-extends them to a full tile.

use crate::TILE_SIZE;

/// A single 64×64 tile's placement within a framebuffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileRect {
    /// Tile column index (`x_pixel / 64`).
    pub x_idx: u16,
    /// Tile row index (`y_pixel / 64`).
    pub y_idx: u16,
    /// Left pixel coordinate (`x_idx * 64`).
    pub px: u32,
    /// Top pixel coordinate (`y_idx * 64`).
    pub py: u32,
    /// Visible width of this tile (`<= 64`; `< 64` only on the right edge).
    pub width: u32,
    /// Visible height of this tile (`<= 64`; `< 64` only on the bottom edge).
    pub height: u32,
}

impl TileRect {
    /// Byte offset of this tile's top-left pixel into a BGRX buffer of the given
    /// `stride` (bytes per row).
    pub fn byte_offset(&self, stride: u32) -> usize {
        (self.py as usize) * (stride as usize) + (self.px as usize) * 4
    }
}

/// Number of tile columns / rows needed to cover `width` × `height` pixels.
pub fn grid_dims(width: u32, height: u32) -> (u16, u16) {
    let cols = width.div_ceil(TILE_SIZE as u32) as u16;
    let rows = height.div_ceil(TILE_SIZE as u32) as u16;
    (cols, rows)
}

/// Resolve a `(x_idx, y_idx)` tile coordinate against the framebuffer size,
/// clamping the visible extent at the right and bottom edges. Returns `None`
/// when the tile falls outside the framebuffer.
pub fn resolve(x_idx: u16, y_idx: u16, width: u32, height: u32) -> Option<TileRect> {
    let px = x_idx as u32 * TILE_SIZE as u32;
    let py = y_idx as u32 * TILE_SIZE as u32;
    if px >= width || py >= height {
        return None;
    }
    let tw = (width - px).min(TILE_SIZE as u32);
    let th = (height - py).min(TILE_SIZE as u32);
    Some(TileRect {
        x_idx,
        y_idx,
        px,
        py,
        width: tw,
        height: th,
    })
}

/// Enumerate every tile covering a `width` × `height` framebuffer, row-major.
pub fn all_tiles(width: u32, height: u32) -> Vec<TileRect> {
    let (cols, rows) = grid_dims(width, height);
    let mut out = Vec::with_capacity(cols as usize * rows as usize);
    for y_idx in 0..rows {
        for x_idx in 0..cols {
            if let Some(r) = resolve(x_idx, y_idx, width, height) {
                out.push(r);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_and_resolve() {
        assert_eq!(grid_dims(128, 64), (2, 1));
        assert_eq!(grid_dims(100, 70), (2, 2));
        assert_eq!(grid_dims(64, 64), (1, 1));

        let r = resolve(1, 1, 100, 70).unwrap();
        assert_eq!((r.px, r.py, r.width, r.height), (64, 64, 36, 6));
        assert_eq!(r.byte_offset(100 * 4), (64 * 100 + 64) * 4);

        assert!(resolve(2, 0, 100, 70).is_none());
    }

    #[test]
    fn all_tiles_count() {
        assert_eq!(all_tiles(100, 70).len(), 4);
        assert_eq!(all_tiles(1920, 1080).len(), 30 * 17);
    }
}
