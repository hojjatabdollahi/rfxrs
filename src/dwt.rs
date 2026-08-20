//! Standard RemoteFX 2D DWT (forward/encode): a byte-exact port of FreeRDP's
//! `rfx_dwt_2d_encode`, the standard 3-level transform.
//!
//! The reduce-extrapolate variant is out of scope. The progressive fallback
//! uses a `flags = 0` context, which means standard DWT only.
//!
//! Derived from FreeRDP (Apache-2.0); see `NOTICE`.

/// `rfx_dwt_2d_encode_block`.
///
/// `buffer` is the block's 4*sw*sw samples (caller slices it to the block base).
/// `dwt` is scratch of at least `(2*sw)*(2*sw)` samples.
fn dwt_2d_encode_block(buffer: &mut [i16], dwt: &mut [i16], subband_width: usize) {
    let sw = subband_width;
    let total_width = sw << 1;

    // Vertical pass: 2 sub-bands (L, H) into the scratch buffer.
    for x in 0..total_width {
        for n in 0..sw {
            let y = n << 1;
            let l_idx = n * total_width + x;
            let h_idx = l_idx + sw * total_width;
            let src = y * total_width + x;

            let src0 = buffer[src] as i32;
            let src_tw = buffer[src + total_width] as i32;
            let src_next = buffer[src + if n < sw - 1 { 2 * total_width } else { 0 }] as i32;

            let hv = (src_tw - ((src0 + src_next) >> 1)) >> 1;
            dwt[h_idx] = hv as i16;

            let lv = if n == 0 {
                src0 + hv
            } else {
                src0 + ((dwt[h_idx - total_width] as i32 + hv) >> 1)
            };
            dwt[l_idx] = lv as i16;
        }
    }

    // Horizontal pass: 4 sub-bands HL(0), LH(1), HH(2), LL(3) back into
    // `buffer`. L feeds LL and HL, H feeds LH and HH.
    let mut ll = 3 * sw * sw;
    let mut hl = 0usize;
    let mut l_src = 0usize;
    let mut lh = sw * sw;
    let mut hh = 2 * sw * sw;
    let mut h_src = 2 * sw * sw;

    for _y in 0..sw {
        for n in 0..sw {
            let x = n << 1;
            let next = if n < sw - 1 { x + 2 } else { x };
            let hl_n = (dwt[l_src + x + 1] as i32
                - ((dwt[l_src + x] as i32 + dwt[l_src + next] as i32) >> 1))
                >> 1;
            buffer[hl + n] = hl_n as i16;
            let ll_n = if n == 0 {
                dwt[l_src + x] as i32 + hl_n
            } else {
                dwt[l_src + x] as i32 + ((buffer[hl + n - 1] as i32 + hl_n) >> 1)
            };
            buffer[ll + n] = ll_n as i16;
        }

        for n in 0..sw {
            let x = n << 1;
            let next = if n < sw - 1 { x + 2 } else { x };
            let hh_n = (dwt[h_src + x + 1] as i32
                - ((dwt[h_src + x] as i32 + dwt[h_src + next] as i32) >> 1))
                >> 1;
            buffer[hh + n] = hh_n as i16;
            let lh_n = if n == 0 {
                dwt[h_src + x] as i32 + hh_n
            } else {
                dwt[h_src + x] as i32 + ((buffer[hh + n - 1] as i32 + hh_n) >> 1)
            };
            buffer[lh + n] = lh_n as i16;
        }

        ll += sw;
        hl += sw;
        l_src += total_width;
        lh += sw;
        hh += sw;
        h_src += total_width;
    }
}

/// `rfx_dwt_2d_encode`: standard 3-level forward DWT over a 64×64
/// (4096-sample) component buffer, in place. `dwt_buffer` is reusable
/// 4096-sample scratch.
pub fn dwt_2d_encode(buffer: &mut [i16], dwt_buffer: &mut [i16]) {
    assert_eq!(buffer.len(), 4096, "dwt buffer must be 4096 samples");
    assert!(
        dwt_buffer.len() >= 4096,
        "dwt scratch must be >= 4096 samples"
    );

    dwt_2d_encode_block(&mut buffer[0..], dwt_buffer, 32);
    dwt_2d_encode_block(&mut buffer[3072..], dwt_buffer, 16);
    dwt_2d_encode_block(&mut buffer[3840..], dwt_buffer, 8);
}
