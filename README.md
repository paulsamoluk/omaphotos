# Omaphotos

**A fast, photo-centric JPEG viewer, culler, and importer built in Rust + `wgpu` for Omarchy and cross-platform desktops (Linux, macOS, Windows).**

![Omaphotos Screenshot](assets/screenshot.jpg)

Most desktop image viewers downscale high-resolution camera JPEGs using quick sRGB bilinear/mipmap filtering or let the compositor apply fractional scaling — leaving finished camera JPEGs looking subtly soft or muddy. **Omaphotos** is designed from the ground up for photographers who shoot JPEG (Fujifilm, Nikon, Leica, Ricoh, Sony, Canon) and want razor-sharp, color-accurate viewing, effortless culling, and clean organization without RAW-editor bloat.

---

## Key Features

### High-Precision GPU Rendering (`wgpu` / Vulkan / Metal / DX12)
- **2-Pass Separable GPU Resampling:** Downscales high-MP JPEGs through a cached 16-bit float (`Rgba16Float`) horizontal pass and a direct physical-pixel vertical pass using **Lanczos-3**, **Catmull-Rom**, or **Mitchell-Netravali** kernels in **linear light** (`sRGB → Linear → Filter → sRGB`).
- **Physical Pixel Precision:** Maps directly to physical framebuffer pixels (zero Wayland/Windows fractional-scaling blur, integer-snapped at 1:1).
- **CAS Micro-Sharpening:** Subtle Contrast-Adaptive Sharpening in physical viewport space for fine detail without edge halos.
- **Zero-Copy GPU EXIF Orientation & Parallel ICC:** SIMD JPEG decoding (`zune-jpeg`), multi-threaded embedded ICC color management (`qcms`), and 0 ms GPU-side EXIF rotation.

### Photographer's Inspection Tools
- **1:1 Physical-Pixel Loupe (`Z`):** Circular sensor-pixel magnifier under the cursor to check critical focus without leaving Fit view.
- **Draggable Split-Screen A/B Wipe (`W`) & Baseline Compare (`C`):** Compare the 2-pass linear-light pipeline side-by-side against a standard bilinear sRGB viewer.
- **Focus / Immersion Mode (`Tab` / `H`):** Hides all chrome for an edge-to-edge darkroom view.
- **Live RGB + Luminance Histogram & Exposure Card:** Displays camera, lens, focal length (with 35mm equivalent), aperture (`ƒ/`), shutter, ISO, exposure bias, white balance, and metering.

### Gallery, Culling, Tagging & SD Card Import
- **Full-Width Justified Grid View (`G`):** Respects every photo's true aspect ratio with a live thumbnail size slider, compact Filter & Camera dropdowns, persistent disk thumbnail cache, and `Shift+Click` / `Ctrl+Click` multi-selection.
- **Fast Culling & Smart Tagging (`P` / `X` / `U`, `1–5`, `A`):** Pick/Reject flags, star ratings, single-photo and batch mass tagging with comma-separated entry and duplicate-preventing canonical suggestions (`clouds` / `Clouds` / `Cloud` collapse to one tag).
- **Optional Standard `.xmp` Sidecars:** Opt-in via **Settings (`,`)** to read and write standard `xmp:Rating`, `digiKam:PickLabel`, and `dc:subject` sidecars compatible with Lightroom, Darktable, and DigiKam. Originals are never modified.
- **Camera / SD Card Import (`I`):** Recursively scans connected SD cards and external drives (`DCIM/...`), visually reviews thumbnails with `Shift+Click` / `Ctrl+Click` selection, skips duplicates, creates optional subfolders, and safely copies photos (and `.xmp` sidecars) without touching originals.
- **Expandable Folder Tree & Persistent Favorites (`B`):** Left sidebar with pinned Favorites, hot-plug External Drives discovery, inline expandable folder tree, and automatic last-folder restore on launch.

---

## Build & Run

```bash
cargo build --release
./target/release/omaphotos
```

You can also pass a folder or image path directly:

```bash
./target/release/omaphotos ~/Pictures
```

---

## Keyboard Shortcuts

| Key | Action |
|---|---|
| `B` | Toggle left **Folders / Favorites / Drives** sidebar |
| `G` | Toggle **Grid View** ↔ **Photo View** |
| `I` | Open **Camera / SD Card Import** |
| `O` | Open folder dialog |
| `←` / `→` (or `K` / `J`) | Previous / Next photo |
| `Z` | Toggle **1:1 Physical-Pixel Loupe** |
| `W` | Toggle **Draggable Split-Screen A/B Wipe** |
| `C` | Toggle full-frame **Baseline Compare** |
| `Tab` / `H` | Toggle **Focus / Immersion Mode** (`Esc` exits) |
| `F` / `0` | Fit to window |
| `1` / `2` | `100%` (1:1 physical pixels) / `200%` |
| `P` / `X` / `U` | **Pick** / **Reject** / **Unflag** |
| `1–5` (Grid) / `Shift+1–5` (Photo) | Set **1–5 Star Rating** (`0` / `Shift+0` clears) |
| `A` | Add comma-separated **Tags** (or batch-tag selected photos in Grid) |
| `R` / `T` | Toggle **Inspector** / **Filmstrip** |
| `,` | Open **Settings** |
