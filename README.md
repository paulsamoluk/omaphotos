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
- **2-Up Side-by-Side Compare (`V`):** Compare two photos side-by-side with synchronized zoom & pan to pick the sharper shot.
- **1:1 Physical-Pixel Loupe (`Z`):** Circular sensor-pixel magnifier under the cursor to check critical focus without leaving Fit view.
- **Draggable Split-Screen A/B Wipe (`W`) & Baseline Compare (`C`):** Compare the 2-pass linear-light pipeline side-by-side against a standard bilinear sRGB viewer.
- **Focus / Immersion Mode (`Tab` / `H`):** Hides all chrome for an edge-to-edge darkroom view.
- **Live RGB + Luminance Histogram & Exposure Card:** Displays camera, lens, focal length (with 35mm equivalent), aperture (`ƒ/`), shutter, ISO, exposure bias, white balance, and metering.

### Gallery, Culling, Tagging & SD Card Import
- **Full-Width Justified Grid View (`G`):** Respects every photo's true aspect ratio with a live thumbnail size slider, compact Filter / Camera / Tag dropdowns, instant Search (`/`), unbounded streaming disk-cached thumbnails, and `Shift+Click` / `Ctrl+Click` multi-selection.
- **Fast Culling, Export & Safe Trash (`P` / `X` / `U`, `1–5`, `A`):** Pick/Reject flags, star ratings, single-photo and batch mass tagging with comma-separated entry and duplicate-preventing canonical suggestions (`clouds` / `Clouds` / `Cloud` collapse to one tag), plus a compact **Actions** menu to **Export Picks** or move **Rejects to OS Trash**.
- **Optional Standard `.xmp` Sidecars:** Opt-in via **Settings (`,`)** to read and write standard `xmp:Rating`, `digiKam:PickLabel`, and `dc:subject` sidecars compatible with Lightroom, Darktable, and DigiKam. Originals are never modified.
- **Camera / SD Card Import (`I`):** Recursively scans connected SD cards and external drives (`DCIM/...`), visually reviews thumbnails with `Shift+Click` / `Ctrl+Click` selection, skips duplicates, creates optional subfolders, and safely copies photos (and `.xmp` sidecars) without touching originals.
- **Expandable Folder Tree, Subfolders & Favorites (`B`):** Left sidebar with pinned Favorites, hot-plug External Drives discovery, inline expandable folder tree, one-click **Subfolders** recursive toggle, and automatic last-folder restore on launch.

---

## Installation

### Prerequisites
- **Rust toolchain** (1.85+ / Edition 2024): install via [rustup.rs](https://rustup.rs/)
- **Linux:** A Vulkan-capable GPU driver (e.g., `vulkan-radeon`, `vulkan-intel`, or `nvidia-utils`) and standard Wayland/X11 + `xdg-desktop-portal` libraries (pre-installed on Omarchy / Arch / Fedora / Ubuntu).

### Install on Linux / Omarchy (Binary + App Launcher + Icon)

```bash
git clone https://github.com/paulsamoluk/omaphotos.git
cd omaphotos
cargo build --release

# Install binary, desktop launcher entry, and SVG icon
install -Dm755 target/release/omaphotos ~/.local/bin/omaphotos
install -Dm644 share/omaphotos.desktop ~/.local/share/applications/omaphotos.desktop
install -Dm644 share/omaphotos.svg ~/.local/share/icons/hicolor/scalable/apps/omaphotos.svg

# Refresh desktop launcher & icon caches (optional)
update-desktop-database ~/.local/share/applications 2>/dev/null || true
gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor 2>/dev/null || true
```

Make sure `~/.local/bin` is in your `PATH`. You can then launch **Omaphotos** directly from your app launcher (Walker / Fuzzel / Rofi / GNOME / KDE) or from the terminal:

```bash
omaphotos
omaphotos ~/Pictures
```

### Build & Run (macOS / Windows / Without Installing)

```bash
git clone https://github.com/paulsamoluk/omaphotos.git
cd omaphotos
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
| `V` | Toggle **2-Up Side-by-Side Compare** |
| `/` | Instant **Search** (filename, tag, camera) |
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
| `,` | Open **Settings & About** |
