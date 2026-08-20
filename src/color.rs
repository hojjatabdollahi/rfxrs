//! Colour conversion: byte-exact ports of FreeRDP's `rfx_encode_format_rgb`
//! (BGRX deinterleave plus edge extension) and the scalar
//! `general_RGBToYCbCr_16s16s_P3P3` primitive.
//!
//! Derived from FreeRDP (Apache-2.0); see `NOTICE`.

use crate::{TILE_SAMPLES, TILE_SIZE};

#[inline]
fn minmax(v: i32, lo: i32, hi: i32) -> i32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// `rfx_encode_format_rgb` for `PIXEL_FORMAT_BGRX32` input.
///
/// Deinterleaves a `width`×`height` BGRX tile (`stride` bytes per row) into the
/// three 4096-sample `r`/`g`/`b` planes. To fill out a full 64×64 tile it
/// repeats the right-most pixel of each row and then the last row, which is the
/// best-quality padding FreeRDP uses.
pub fn format_rgb_bgrx(
    data: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    r: &mut [i16],
    g: &mut [i16],
    b: &mut [i16],
) {
    assert!((1..=TILE_SIZE).contains(&width));
    assert!((1..=TILE_SIZE).contains(&height));
    debug_assert_eq!(r.len(), TILE_SAMPLES);
    debug_assert_eq!(g.len(), TILE_SAMPLES);
    debug_assert_eq!(b.len(), TILE_SAMPLES);

    let x_exceed = TILE_SIZE - width;
    let y_exceed = TILE_SIZE - height;
    let mut wi = 0usize;

    for y in 0..height {
        let mut src = y * stride;
        for _x in 0..width {
            b[wi] = data[src] as i16;
            g[wi] = data[src + 1] as i16;
            r[wi] = data[src + 2] as i16;
            src += 4;
            wi += 1;
        }

        if x_exceed > 0 {
            let (rl, gl, bl) = (r[wi - 1], g[wi - 1], b[wi - 1]);
            for _ in 0..x_exceed {
                r[wi] = rl;
                g[wi] = gl;
                b[wi] = bl;
                wi += 1;
            }
        }
    }

    if y_exceed > 0 {
        let last = wi - TILE_SIZE;
        for _ in 0..y_exceed {
            r.copy_within(last..last + TILE_SIZE, wi);
            g.copy_within(last..last + TILE_SIZE, wi);
            b.copy_within(last..last + TILE_SIZE, wi);
            wi += TILE_SIZE;
        }
    }
}

/// `general_RGBToYCbCr_16s16s_P3P3` over the full contiguous 4096-sample planes
/// (FreeRDP calls it with `srcStep == dstStep == 64*2`, i.e. no row padding).
///
/// Runs in place: on return `r` holds `Y`, `g` holds `Cb`, `b` holds `Cr`. The
/// coefficients are 11.5 fixed-point (scaled by `<< 5`) and the `Y` plane
/// carries the `-4096` level shift.
pub fn rgb_to_ycbcr(r: &mut [i16], g: &mut [i16], b: &mut [i16]) {
    debug_assert_eq!(r.len(), TILE_SAMPLES);
    debug_assert_eq!(g.len(), TILE_SAMPLES);
    debug_assert_eq!(b.len(), TILE_SAMPLES);

    for i in 0..TILE_SAMPLES {
        let rr = r[i] as i32;
        let gg = g[i] as i32;
        let bb = b[i] as i32;

        let cy = (rr * 9798 + gg * 19235 + bb * 3735) >> 10;
        let cb = (rr * -5535 + gg * -10868 + bb * 16403) >> 10;
        let cr = (rr * 16377 + gg * -13714 + bb * -2663) >> 10;

        r[i] = minmax(cy - 4096, -4096, 4095) as i16;
        g[i] = minmax(cb, -4096, 4095) as i16;
        b[i] = minmax(cr, -4096, 4095) as i16;
    }
}
