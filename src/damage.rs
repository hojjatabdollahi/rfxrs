//! Tile-grid damage detection by frame-to-frame comparison.
//!
//! RemoteFX Progressive carries no inter-frame compression: every tile sent is
//! a full intra tile. Rather than re-encode the whole screen each frame, this
//! tracker diffs the current framebuffer against the previous one at 64×64
//! granularity so the caller encodes only the tiles that changed. It follows
//! the memcmp backend of gnome-remote-desktop's `GrdRdpDamageDetector`. The
//! progressive surface persists under its codec context id, so the client
//! keeps the tiles you leave out.

use crate::tile::{self, TileRect};

/// Tracks the previous framebuffer and reports which 64×64 tiles changed.
#[derive(Default)]
pub struct DamageTracker {
    prev: Vec<u8>,
    width: u32,
    height: u32,
    stride: u32,
}

impl DamageTracker {
    /// A tracker with no history. The first `dirty_tiles` call reports every
    /// tile.
    pub fn new() -> Self {
        Self::default()
    }

    /// Force the next `dirty_tiles` call to report every tile, which you want
    /// after a surface reset or a client reconnect.
    pub fn invalidate(&mut self) {
        self.prev.clear();
    }

    /// Return the `(x_idx, y_idx)` of every tile that differs from the
    /// previous frame, and store this frame as the new baseline. The first
    /// call reports every tile, as does any call where the geometry changed.
    ///
    /// `data` is BGRX or BGRA with `stride` bytes per row. The comparison
    /// covers only the visible `width * 4` bytes of each row, so row padding
    /// stays out of the result.
    pub fn dirty_tiles(
        &mut self,
        data: &[u8],
        width: u32,
        height: u32,
        stride: u32,
    ) -> Vec<(u16, u16)> {
        let all = tile::all_tiles(width, height);
        let geometry_changed = self.width != width
            || self.height != height
            || self.stride != stride
            || self.prev.is_empty();

        let dirty: Vec<(u16, u16)> = if geometry_changed {
            all.iter().map(|t| (t.x_idx, t.y_idx)).collect()
        } else {
            all.iter()
                .filter(|t| tile_differs(data, &self.prev, t, stride))
                .map(|t| (t.x_idx, t.y_idx))
                .collect()
        };

        // Keep an owned copy: the caller's buffer may be a dmabuf that gets
        // released right after encoding.
        self.prev.clear();
        self.prev.extend_from_slice(data);
        self.width = width;
        self.height = height;
        self.stride = stride;

        dirty
    }
}

/// True if any visible pixel in `tile` differs between `cur` and `prev`.
fn tile_differs(cur: &[u8], prev: &[u8], tile: &TileRect, stride: u32) -> bool {
    let row_bytes = (tile.width as usize) * 4;
    let stride = stride as usize;
    for row in 0..tile.height as usize {
        let off = (tile.py as usize + row) * stride + (tile.px as usize) * 4;
        let (Some(c), Some(p)) = (
            cur.get(off..off + row_bytes),
            prev.get(off..off + row_bytes),
        ) else {
            return true; // Out of range, so treat the tile as changed.
        };
        if c != p {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_frame_all_dirty_then_clean() {
        let w = 128u32;
        let h = 64u32;
        let stride = w * 4;
        let frame = vec![0u8; (stride * h) as usize];

        let mut d = DamageTracker::new();
        // 128x64 is a 2x1 grid; both tiles are dirty on first submit.
        assert_eq!(d.dirty_tiles(&frame, w, h, stride).len(), 2);
        // An identical frame yields nothing dirty.
        assert_eq!(d.dirty_tiles(&frame, w, h, stride).len(), 0);
    }

    #[test]
    fn only_changed_tile_is_dirty() {
        let w = 128u32;
        let h = 64u32;
        let stride = w * 4;
        let mut frame = vec![0u8; (stride * h) as usize];

        let mut d = DamageTracker::new();
        let _ = d.dirty_tiles(&frame, w, h, stride);

        // Change one pixel inside the right-hand tile, x_idx = 1.
        let off = (10 * stride + 70 * 4) as usize;
        frame[off] = 0xff;

        let dirty = d.dirty_tiles(&frame, w, h, stride);
        assert_eq!(dirty, vec![(1, 0)]);
    }
}
