# rfxrs

[![crates.io](https://img.shields.io/crates/v/rfxrs.svg)](https://crates.io/crates/rfxrs)
[![docs.rs](https://docs.rs/rfxrs/badge.svg)](https://docs.rs/rfxrs)

A pure-Rust RemoteFX tile encoder (RLGR1) for the RemoteFX-Progressive
(`RDPGFX_CODECID_CAPROGRESSIVE`) EGFX path of an RDP server.

It is a byte-exact Rust port of FreeRDP's plain RemoteFX encoder. The output
matches FreeRDP's `rfx_encode_rgb` bit for bit, so real RDP clients can decode
it, including the mobile Microsoft Windows App, which declines H.264. That
makes this the missing compressor for a non-AVC EGFX fallback. The wire framing
already exists in [IronRDP](https://github.com/Devolutions/IronRDP).

## Install

```toml
[dependencies]
rfxrs = "0.1"
```

The optional `ironrdp` feature adds the `progressive` module, which assembles
encoded tiles into IronRDP's progressive wire structures:

```toml
rfxrs = { version = "0.1", features = ["ironrdp"] }
```

## Usage

```rust
use rfxrs::{tile, Encoder, RfxQuant};

// `frame` is a BGRX (AR24) framebuffer with `stride` bytes per row.
let mut enc = Encoder::new();
let quant = RfxQuant::DEFAULT;

// Every tile covering the frame. Pass only your dirty tiles instead if you
// track damage.
let coords: Vec<(u16, u16)> = tile::all_tiles(width, height)
    .iter()
    .map(|r| (r.x_idx, r.y_idx))
    .collect();
let tiles = enc.encode_tiles(&frame, width, height, stride, &coords, &quant);

for t in &tiles {
    // t.x_idx, t.y_idx, t.quant_idx_{y,cb,cr}, t.y_data, t.cb_data, t.cr_data
    // go straight into an IronRDP progressive `TileSimple`.
}

// The region's quant table entry, in RDPEGFX wire order:
let quant_bytes: [u8; 5] = quant.to_rdpegfx_bytes();
```

`DamageTracker` diffs consecutive framebuffers at tile granularity, so you can
re-encode only what moved:

```rust
let mut damage = rfxrs::DamageTracker::new();
let dirty = damage.dirty_tiles(&frame, width, height, stride);
let tiles = enc.encode_tiles(&frame, width, height, stride, &dirty, &quant);
```

## Integration in the RDP server

IronRDP provides everything past the compressed tile bytes
(`ironrdp_pdu::codecs::rfx::progressive` and `GraphicsPipelineServer`). The flow
follows gnome-remote-desktop:

1. Build progressive blocks: `Sync`, then `Context(flags = 0, tile_size = 64)`,
   then `FrameBegin`, once per codec context. Each frame after that gets a
   `Region` whose `quant_vals` is `quant.to_rdpegfx_bytes()` and whose tiles are
   `TileSimple`s built from each `EncodedTile`.
2. `encode_progressive_stream(...)` returns the bytes.
3. Hand them to `send_remotefx_progressive_frame(surface_id, ctx_id, bytes, ts)`.

With the `ironrdp` feature, `rfxrs::progressive::build_frame` does steps 1 and 2
for you.

Route to this path when the client advertises no AVC: V10.x with
`AVC_DISABLED`, or V8.1 without `AVC420_ENABLED`. Read the client's advertised
flags rather than the AND-intersected negotiated cap.

## License

Apache-2.0. Contains a port of FreeRDP's RemoteFX codec (Apache-2.0); see
[`NOTICE`](NOTICE).
