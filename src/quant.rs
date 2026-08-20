//! Scalar quantization: a byte-exact port of FreeRDP's
//! `rfx_quantization_encode`.
//!
//! Derived from FreeRDP (Apache-2.0); see `NOTICE`.

use crate::NR_QUANT_VALUES;

/// The ten band quantization values of an `RFX_COMPONENT_CODEC_QUANT`, in
/// **RDPRFX** order:
///
/// ```text
/// idx:  0    1    2    3    4    5    6    7    8    9
///      LL3, LH3, HL3, HH3, LH2, HL2, HH2, LH1, HL1, HH1
/// ```
///
/// The on-the-wire RDPEGFX progressive structure orders the bands differently.
/// [`RfxQuant::to_rdpegfx_bytes`] does that remap at serialization time.
///
/// Encoding requires each value to be `>= 6`, since it becomes a right-shift
/// amount of `value - 6`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RfxQuant {
    /// Band values in RDPRFX order (see type docs).
    pub values: [u32; NR_QUANT_VALUES],
}

impl RfxQuant {
    /// FreeRDP's default quantization values (`rfx_default_quantization_values`).
    pub const DEFAULT: RfxQuant = RfxQuant {
        values: [6, 6, 6, 6, 7, 7, 8, 8, 8, 9],
    };

    /// Construct from the ten RDPRFX-ordered band values.
    pub const fn new(values: [u32; NR_QUANT_VALUES]) -> Self {
        RfxQuant { values }
    }

    /// Pack into the 5-byte `RFX_COMPONENT_CODEC_QUANT` that the RDPEGFX
    /// progressive structure carries: two 4-bit values per byte in RDPEGFX
    /// band order, which differs from the RDPRFX order used for storage.
    ///
    /// Mirrors gnome-remote-desktop's repacking in
    /// `grd-rdp-dvc-graphics-pipeline.c`:
    ///
    /// ```text
    /// idx:       0    1    2    3    4    5    6    7    8    9
    /// RDPRFX:   LL3, LH3, HL3, HH3, LH2, HL2, HH2, LH1, HL1, HH1   (self.values)
    /// RDPEGFX:  LL3, HL3, LH3, HH3, HL2, LH2, HH2, HL1, LH1, HH1   (wire order)
    /// ```
    ///
    /// IronRDP's `ComponentCodecQuant` (5 bytes) consumes exactly these bytes.
    pub fn to_rdpegfx_bytes(&self) -> [u8; 5] {
        let q = &self.values;
        [
            (q[0] + (q[2] << 4)) as u8, // LL3, HL3
            (q[1] + (q[3] << 4)) as u8, // LH3, HH3
            (q[5] + (q[4] << 4)) as u8, // HL2, LH2
            (q[6] + (q[8] << 4)) as u8, // HH2, HL1
            (q[7] + (q[9] << 4)) as u8, // LH1, HH1
        ]
    }
}

impl Default for RfxQuant {
    fn default() -> Self {
        RfxQuant::DEFAULT
    }
}

/// `rfx_quantization_encode_block`: in-place rounding right-shift by `factor`.
fn encode_block(buffer: &mut [i16], factor: u32) {
    if factor == 0 {
        return;
    }
    let half = (1u32 << (factor - 1)) as i16;
    for dst in buffer.iter_mut() {
        *dst = ((*dst as i32 + half as i32) >> factor) as i16;
    }
}

/// `rfx_quantization_encode`: quantize a 4096-sample component buffer in place.
///
/// Returns `false` when any quantization value is `< 6`, leaving `buffer`
/// partially modified the way FreeRDP does. `buffer` must be 4096 samples.
#[must_use]
pub fn quantization_encode(buffer: &mut [i16], quant: &RfxQuant) -> bool {
    assert_eq!(
        buffer.len(),
        4096,
        "quantization buffer must be 4096 samples"
    );
    let q = &quant.values;
    for &val in q.iter() {
        if val < 6 {
            return false;
        }
    }

    encode_block(&mut buffer[0..1024], q[8] - 6); // HL1
    encode_block(&mut buffer[1024..2048], q[7] - 6); // LH1
    encode_block(&mut buffer[2048..3072], q[9] - 6); // HH1
    encode_block(&mut buffer[3072..3328], q[5] - 6); // HL2
    encode_block(&mut buffer[3328..3584], q[4] - 6); // LH2
    encode_block(&mut buffer[3584..3840], q[6] - 6); // HH2
    encode_block(&mut buffer[3840..3904], q[2] - 6); // HL3
    encode_block(&mut buffer[3904..3968], q[1] - 6); // LH3
    encode_block(&mut buffer[3968..4032], q[3] - 6); // HH3
    encode_block(&mut buffer[4032..4096], q[0] - 6); // LL3

    // Undo the << 5 scaling applied during RGB->YCbCr.
    encode_block(buffer, 5);
    true
}
