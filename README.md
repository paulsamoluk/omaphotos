# Omaphotos

A fast, photo-centric JPEG viewer and culling app built in **Rust** with **Iced** and a custom **2-pass `wgpu` GPU rendering pipeline**, designed for Omarchy and cross-platform desktop use (Linux, macOS, Windows).

Built specifically for photographers who shoot JPEG and want crisp, accurate rendering without the subtle softness of typical image viewers.

## Highlights

- **2-Pass Separable GPU Resampling (`wgpu` / Vulkan / Metal / DX12):**
  - Renders directly at **physical framebuffer pixels** (no HiDPI / fractional-scaling softness, integer-snapped at 1:1).
  - Separable horizontal (`Rgba16Float`) + vertical passes for **Lanczos-3**, **Catmull-Rom**, and **Mitchell-Netravali** resampling in **linear light** (`sRGB → Linear → Filter → sRGB`).
  - **CAS Micro-Sharpening** (Contrast-Adaptive Sharpening) in physical viewport space for fine clarity without edge halos.
- **Zero-Copy GPU EXIF Orientation & Parallel ICC Color Management:**
  - High-precision SIMD JPEG decoding (`zune-jpeg`) with multi-threaded embedded ICC profile conversion (`qcms`) and 0 ms GPU-side EXIF orientation.
- **Photographer's Inspection Tools:**
  - **1:1 Physical-Pixel Loupe (`Z`)**, **Draggable Split-Screen A/B Wipe (`W`)**, **Full-Frame Baseline Compare (`C`)**, **Focus / Immersion Mode (`Tab`)**, and a live **RGB + Luminance Histogram**.
- **Gallery, Culling & Organization:**
  - **Full-width justified aspect-ratio Grid View (`G`)** with a thumbnail size slider, camera & flag filters, and persistent disk thumbnail cache.
  - **Fast Culling & Star Ratings (`P` / `X` / `U`, `1–5`)** with optional standard **`.xmp` sidecar** read/write (`xmp:Rating`, `digiKam:PickLabel`, `dc:subject`) in Settings.
  - **Smart Tagging (`A`)** with comma-separated entry and duplicate-preventing canonical suggestions (`clouds` / `Clouds` / `Cloud` collapse to one tag).
  - **Left Folder Browser** with persistent **Favorites** and mounted **External Drives** discovery.

## Build & Run

```bash
cargo build --release
./target/release/omaphotos ~/Pictures
```

## Keyboard Shortcuts

| Key | Action |
|---|---|
| `O` | Open folder dialog |
| `B` | Toggle left **Folders / Favorites / Drives** sidebar |
| `G` | Toggle **Grid View** ↔ **Photo View** |
| `←` / `→` (or `K` / `J`) | Previous / Next photo |
| `Z` | Toggle **1:1 Physical-Pixel Loupe** |
| `W` | Toggle **Draggable Split-Screen A/B Wipe** |
| `C` | Toggle full-frame **Baseline Compare** |
| `Tab` / `H` | Toggle **Focus / Immersion Mode** (`Esc` exits) |
| `F` / `0` | Fit to window |
| `1` / `2` | `100%` (1:1 physical pixels) / `200%` |
| `P` / `X` / `U` | **Pick** / **Reject** / **Unflag** |
| `1–5` (Grid) / `Shift+1–5` (Photo) | Set **1–5 Star Rating** (`0` / `Shift+0` clears) |
| `A` | Add comma-separated **Tags** (`Esc` finishes) |
| `R` / `T` | Toggle **Inspector** / **Filmstrip** |
| `,` | Open **Settings** |
