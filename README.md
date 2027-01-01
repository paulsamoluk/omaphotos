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

### Photographer's Inspection & Non-Destructive Edit Tools
- **2-Up Side-by-Side Compare (`V`):** Compare two photos side-by-side with synchronized zoom & pan to pick the sharper shot.
- **GPU Focus Peaking (`E`) & Highlight/Shadow Clipping (`L`):** Real-time sensor-resolution sharpness peaking and blown-highlight / crushed-shadow "blinkies" across Photo View, 2-Up Compare, and 1:1 Loupe.
- **1:1 Physical-Pixel Loupe (`Z`), Split-Screen A/B Wipe (`W`) & Baseline Compare (`C`):** Inspect sensor pixels and A/B compare your edits or rendering pipeline against the untouched original.
- **Non-Destructive Edit Studio (`Edit` tab):** Real-time 120fps GPU adjustments — 90° Rotate (`[` / `]`), Crop & Aspect Presets (`3:2`, `4:5`, `16:9`, `1:1`), Straighten with rule-of-thirds guides, Exposure, Contrast, Highlights, Shadows, Temperature, Tint, Saturation, directly draggable 3-point Tone Curve, Vignette, Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z`), and Copy/Paste Edits (`Ctrl+Shift+C` / `Ctrl+Shift+V`) including Grid batch sync. Double-click any slider or curve to reset.
- **Focus Mode (`Tab` / `H`) & Fullscreen Immersive View (`F11` / `Shift+F`):** Hide side panels inside the window with `Tab` / `H`, or go true OS fullscreen on a pure black darkroom canvas with an auto-hiding floating HUD using `F11` / `Shift+F` (`Esc` exits).
- **Live RGB + Luminance Histogram & Exposure Card:** Displays camera, lens, focal length (with 35mm equivalent), aperture (`ƒ/`), shutter, ISO, exposure bias, white balance, metering, and paired RAW badges (`+RAF`, `+NEF`, `+DNG`, etc.).

### Cross-Folder Library, Culling, Smart Export & SD Card Import
- **Cross-Folder `LIBRARY` & Timeline (`B`):** Browse **All Photos**, **All Picks**, **Rated ★**, expandable **Tags**, and **Timeline (Year/Month)** across every indexed folder, plus Favorites, External Drives, expandable folder tree, and one-click **Subfolders** toggle.
- **Full-Width Justified Grid View (`G`):** Respects true aspect ratios with a thumbnail size slider, **Date Group Headers**, Sort (`Date`, `Filename`, `Rating`, `Camera`), Filter (`All`, `Picks`, `Rated`, `Edited`, `Unflagged`, `Rejected`), Camera & Tag dropdowns, instant Search (`/`), flag/edited vector badges, unbounded streaming disk-cached thumbnails, and `Shift+Click` / `Ctrl+Click` multi-selection.
- **Smart Export & Safe Trash:** Export Picks or the current photo as **Original / Full-Res**, **Web / Share (2048px)**, or **Mobile / Social (1440px)** with multi-threaded edit baking and Lanczos-3 downscaling — originals are never modified. Move Rejects safely to the OS Trash.
- **RAW+JPEG Sidecar Pairing & Optional `.xmp` Sidecars:** Keep matching `.RAF`/`.NEF`/`.ARW`/`.CR3`/`.DNG` files paired across Import, Export, and Trash, and opt in to standard `.xmp` sidecars (`xmp:Rating`, `digiKam:PickLabel`, `dc:subject`) via **Settings (`,`)**.
- **Camera / SD Card Import (`I`):** Recursively scans connected SD cards and external drives (`DCIM/...`), visually reviews thumbnails with `Shift+Click` / `Ctrl+Click` selection, skips duplicates, creates optional subfolders, and safely copies photos (plus paired RAW & `.xmp` sidecars) without touching originals.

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
| `M` / `Ctrl+J` | Toggle **Grid View Info** / **Grid View Options** |
| `V` | Toggle **2-Up Side-by-Side Compare** |
| `/` | Instant **Search** (filename, tag, camera) |
| `I` | Open **Camera / SD Card Import** |
| `O` | Open folder dialog |
| `←` / `→` (or `K` / `J`) | Previous / Next photo |
| `Z` | Toggle **1:1 Physical-Pixel Loupe** |
| `E` / `L` | Toggle GPU **Focus Peaking** / **Highlight-Shadow Clipping** |
| `W` | Toggle **Draggable Split-Screen A/B Wipe** |
| `C` | Toggle full-frame **Baseline / Original Compare** |
| `[` / `]` | Rotate **90° CCW / CW** (non-destructive) |
| `Ctrl+Z` / `Ctrl+Shift+Z` | **Undo / Redo** edits |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | **Copy / Paste Edits** (single photo or Grid batch) |
| `Tab` / `H` | Toggle **Focus Mode** — hide panels inside window (`Esc` exits) |
| `F11` / `Shift+F` | Toggle **Fullscreen Immersive View** — true OS fullscreen (`Esc` exits) |
| `F` / `0` | Fit to window |
| `1` / `2` | `100%` (1:1 physical pixels) / `200%` |
| `P` / `X` / `U` | **Pick** / **Reject** / **Unflag** |
| `1–5` (Grid) / `Shift+1–5` (Photo) | Set **1–5 Star Rating** (`0` / `Shift+0` clears) |
| `A` | Add comma-separated **Tags** (or batch-tag selected photos in Grid) |
| `R` / `T` | Toggle **Inspector** / **Filmstrip** |
| `,` | Open **Settings & About** |
