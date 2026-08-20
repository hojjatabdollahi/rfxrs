//! RLGR1 entropy coder: a byte-exact port of FreeRDP's `rfx_rlgr_encode` in
//! RLGR1 mode, plus the bit-writer from `rfx_bitstream.h`.
//!
//! See `[MS-RDPRFX] 3.1.8.1.7.3 RLGR1/RLGR3 Pseudocode`. Only the RLGR1 encode
//! path is here; the progressive fallback needs neither RLGR3 nor the decoder.
//!
//! Derived from FreeRDP (Apache-2.0); see `NOTICE`.

/// Ceiling for `kp` and `krp`.
const KPMAX: u32 = 80;
/// Shift count converting `kp` to `k`.
const LSGR: u32 = 3;
/// `kp` increase after a zero run in run-length mode.
const UP_GR: i32 = 4;
/// `kp` decrease after a nonzero symbol in run-length mode.
const DN_GR: i32 = 6;
/// `kp` increase after a nonzero symbol in Golomb-Rice mode.
const UQ_GR: i32 = 3;
/// `kp` decrease after a zero symbol in Golomb-Rice mode.
const DQ_GR: i32 = 3;

/// MSB-first bit writer matching FreeRDP's `RFX_BITSTREAM`.
struct BitStream<'a> {
    buffer: &'a mut [u8],
    nbytes: usize,
    byte_pos: usize,
    bits_left: u32,
}

impl<'a> BitStream<'a> {
    fn new(buffer: &'a mut [u8]) -> Self {
        let nbytes = buffer.len();
        BitStream {
            buffer,
            nbytes,
            byte_pos: 0,
            bits_left: 8,
        }
    }

    /// `rfx_bitstream_put_bits`
    fn put_bits(&mut self, bits: u32, nbits: u32) {
        let bits = bits & 0xFFFF; // FreeRDP casts to UINT16 here
        let mut nbits = nbits;
        while self.byte_pos < self.nbytes && nbits > 0 {
            let mut b = nbits;
            if b > self.bits_left {
                b = self.bits_left;
            }
            self.buffer[self.byte_pos] |=
                (((bits >> (nbits - b)) & ((1u32 << b) - 1)) << (self.bits_left - b)) as u8;
            self.bits_left -= b;
            nbits -= b;
            if self.bits_left == 0 {
                self.bits_left = 8;
                self.byte_pos += 1;
            }
        }
    }

    /// `rfx_bitstream_flush`
    fn flush(&mut self) {
        if self.bits_left != 8 {
            let nbits = 8 - self.bits_left;
            self.put_bits(0, nbits);
        }
    }

    /// `rfx_bitstream_get_processed_bytes`
    fn processed_bytes(&self) -> usize {
        if self.bits_left < 8 {
            self.byte_pos + 1
        } else {
            self.byte_pos
        }
    }

    /// `OutputBit`: emit `count` copies of `bit`, in 16-bit chunks.
    fn output_bit(&mut self, count: u32, bit: bool) {
        let b: u32 = if bit { 0xFFFF } else { 0 };
        let rem = count % 16;
        let mut x = 0;
        while x < count - rem {
            self.put_bits(b, 16);
            x += 16;
        }
        if rem > 0 {
            self.put_bits(b, rem);
        }
    }
}

/// `UpdateParam`: shift `*param` by `delta`, clamp it to `[0, KPMAX]`, and
/// return the result right-shifted by `LSGR`.
fn update_param(param: &mut u32, delta: i32) -> u32 {
    if delta < 0 {
        let udelta = (-delta) as u32;
        if udelta > *param {
            *param = 0;
        } else {
            *param -= udelta;
        }
    } else {
        *param += delta as u32;
    }
    if *param > KPMAX {
        *param = KPMAX;
    }
    *param >> LSGR
}

/// Convert input to `2 * abs(input) - sign(input)`.
fn get2_mag_sign(input: i32) -> u32 {
    if input >= 0 {
        (2 * input) as u32
    } else {
        (-2 * input - 1) as u32
    }
}

/// `CodeGR`: Golomb-Rice encoding of a non-negative integer.
fn code_gr(bs: &mut BitStream, krp: &mut u32, val: u32) {
    let kr = *krp >> LSGR;

    // Unary part.
    let vk = val >> kr;
    bs.output_bit(vk, true);
    bs.output_bit(1, false);

    // Remainder part.
    if kr != 0 {
        bs.put_bits(val & ((1u32 << kr) - 1), kr);
    }

    if vk == 0 {
        update_param(krp, -2);
    } else if vk > 1 {
        update_param(krp, vk as i32);
    }
}

/// RLGR1-encode `data` into `buffer` and return the number of bytes written.
///
/// Mirrors `rfx_rlgr_encode(RLGR1, data, data.len(), buffer, buffer.len())`.
pub fn rlgr1_encode(data: &[i16], buffer: &mut [u8]) -> usize {
    let mut bs = BitStream::new(buffer);

    let mut k: u32 = 1;
    let mut kp: u32 = 1 << LSGR;
    let mut krp: u32 = 1 << LSGR;

    let mut pos: usize = 0;
    let mut remaining = data.len();

    // `GetNextInput`: the next coefficient, or 0 past the end.
    macro_rules! next_input {
        () => {{
            let v;
            if remaining > 0 {
                v = data[pos] as i32;
                pos += 1;
                remaining -= 1;
            } else {
                v = 0;
            }
            v
        }};
    }

    while remaining > 0 {
        if k != 0 {
            // Run-length mode.
            let mut num_zeros: u32 = 0;
            let mut input = next_input!();
            while input == 0 && remaining > 0 {
                num_zeros += 1;
                input = next_input!();
            }

            let mut runmax = 1u32 << k;
            while num_zeros >= runmax {
                bs.output_bit(1, false);
                num_zeros -= runmax;
                k = update_param(&mut kp, UP_GR);
                runmax = 1u32 << k;
            }

            // A 1 terminates the run, then the remainder in k bits.
            bs.output_bit(1, true);
            bs.put_bits(num_zeros, k);

            let mag = input.unsigned_abs();
            let sign = input < 0;

            bs.output_bit(1, sign);
            code_gr(&mut bs, &mut krp, if mag != 0 { mag - 1 } else { 0 });

            k = update_param(&mut kp, -DN_GR);
        } else {
            // Golomb-Rice mode, RLGR1 variant.
            let input = next_input!();
            let two_ms = get2_mag_sign(input);
            code_gr(&mut bs, &mut krp, two_ms);

            if two_ms != 0 {
                k = update_param(&mut kp, -DQ_GR);
            } else {
                k = update_param(&mut kp, UQ_GR);
            }
        }
    }

    bs.flush();
    bs.processed_bytes()
}
