use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage, imageops};

use crate::decoder::{decode_photo, find_paired_raw};
use crate::library::PhotoEdits;
use crate::photo_shader::compose_orientation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportPreset {
    #[default]
    Original,
    Web2048,
    Mobile1440,
}

impl ExportPreset {
    pub const ALL: [ExportPreset; 3] = [
        ExportPreset::Original,
        ExportPreset::Web2048,
        ExportPreset::Mobile1440,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ExportPreset::Original => "Original / Full-Res",
            ExportPreset::Web2048 => "Web / Share (2048px)",
            ExportPreset::Mobile1440 => "Mobile / Social (1440px)",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ExportPreset::Original => {
                "Bit-exact copy if unedited; full-resolution JPEG (Q95) when edits are applied"
            }
            ExportPreset::Web2048 => "Resizes long edge to 2048px (Lanczos-3) · JPEG Q92 · bakes all edits",
            ExportPreset::Mobile1440 => "Resizes long edge to 1440px (Lanczos-3) · JPEG Q90 · bakes all edits",
        }
    }

    pub fn max_edge(self) -> Option<u32> {
        match self {
            ExportPreset::Original => None,
            ExportPreset::Web2048 => Some(2048),
            ExportPreset::Mobile1440 => Some(1440),
        }
    }

    pub fn jpeg_quality(self) -> u8 {
        match self {
            ExportPreset::Original => 95,
            ExportPreset::Web2048 => 92,
            ExportPreset::Mobile1440 => 90,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportSummary {
    pub exported: usize,
    pub failed: usize,
    pub dest_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct TrashSummary {
    pub trashed: usize,
    pub failed: usize,
    pub trashed_paths: Vec<PathBuf>,
}

/// Export photos to `dest_dir` with optional non-destructive edit baking & resize presets.
/// Original files are never modified.
pub fn export_photos(
    sources: Vec<(PathBuf, PhotoEdits)>,
    dest_dir: PathBuf,
    preset: ExportPreset,
    include_raw: bool,
) -> Result<ExportSummary, String> {
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Could not create export folder {}: {}", dest_dir.display(), e))?;

    let mut exported = 0usize;
    let mut failed = 0usize;

    for (src, edits) in sources {
        let Some(fname) = src.file_name().and_then(|n| n.to_str()) else {
            failed += 1;
            continue;
        };

        let needs_render = preset != ExportPreset::Original || !edits.is_default();

        if !needs_render {
            let target = unique_dest_path(&dest_dir, fname);
            match fs::copy(&src, &target) {
                Ok(_) => {
                    exported += 1;
                    let src_xmp = src.with_extension("xmp");
                    if src_xmp.is_file() {
                        let dst_xmp = target.with_extension("xmp");
                        let _ = fs::copy(&src_xmp, &dst_xmp);
                    }
                    if include_raw {
                        if let Some(src_raw) = find_paired_raw(&src) {
                            if let Some(raw_ext) = src_raw.extension() {
                                let dst_raw = target.with_extension(raw_ext);
                                let _ = fs::copy(&src_raw, &dst_raw);
                            }
                        }
                    }
                }
                Err(_) => {
                    failed += 1;
                }
            }
        } else {
            let stem = src
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("photo");
            let out_name = format!("{}.jpg", stem);
            let target = unique_dest_path(&dest_dir, &out_name);
            match render_and_save_edited(&src, &target, edits, preset) {
                Ok(()) => {
                    exported += 1;
                }
                Err(_) => {
                    failed += 1;
                }
            }
        }
    }

    Ok(ExportSummary {
        exported,
        failed,
        dest_dir,
    })
}

fn render_and_save_edited(
    src: &Path,
    dest: &Path,
    edits: PhotoEdits,
    preset: ExportPreset,
) -> Result<(), String> {
    let decoded = decode_photo(src, 0, true)?;
    let orientation = compose_orientation(decoded.orientation, edits.rotate_steps);
    let raw_w = decoded.raw_width as usize;
    let raw_h = decoded.raw_height as usize;

    let (disp_w, disp_h) = if matches!(orientation, 5 | 6 | 7 | 8) {
        (raw_h, raw_w)
    } else {
        (raw_w, raw_h)
    };

    // Crop bounds in display pixel coordinates
    let crop = edits.normalized_crop_rect(disp_w as f32, disp_h as f32);
    let x0 = (crop[0] * disp_w as f32).floor().max(0.0) as usize;
    let y0 = (crop[1] * disp_h as f32).floor().max(0.0) as usize;
    let cw = ((crop[2] * disp_w as f32).round() as usize)
        .max(1)
        .min(disp_w.saturating_sub(x0).max(1));
    let ch = ((crop[3] * disp_h as f32).round() as usize)
        .max(1)
        .min(disp_h.saturating_sub(y0).max(1));

    let angle = edits.straighten_deg.to_radians();
    let cos_a = angle.cos();
    let sin_a = angle.sin();
    let ar = disp_w as f32 / (disp_h as f32).max(1.0);
    let str_scale = (cos_a.abs() + sin_a.abs() * ar).max(cos_a.abs() + sin_a.abs() / ar.max(0.01));
    let has_straighten = angle.abs() >= 0.0005;

    let pixels = &decoded.pixels;
    let mut rgb_buf = vec![0u8; cw * ch * 3];

    let sample_oriented = |dx: f32, dy: f32| -> [f32; 3] {
        let sx_f = dx.clamp(0.0, (disp_w - 1) as f32);
        let sy_f = dy.clamp(0.0, (disp_h - 1) as f32);
        let x0i = sx_f.floor() as usize;
        let y0i = sy_f.floor() as usize;
        let x1i = (x0i + 1).min(disp_w - 1);
        let y1i = (y0i + 1).min(disp_h - 1);
        let fx = sx_f - x0i as f32;
        let fy = sy_f - y0i as f32;

        let fetch = |ox: usize, oy: usize| -> [f32; 3] {
            let (rx, ry) = match orientation {
                2 => (raw_w - 1 - ox, oy),
                3 => (raw_w - 1 - ox, raw_h - 1 - oy),
                4 => (ox, raw_h - 1 - oy),
                5 => (oy, ox),
                6 => (oy, raw_h - 1 - ox),
                7 => (raw_w - 1 - oy, raw_h - 1 - ox),
                8 => (raw_w - 1 - oy, ox),
                _ => (ox, oy),
            };
            let idx = (ry * raw_w + rx) * 4;
            [
                pixels[idx] as f32 / 255.0,
                pixels[idx + 1] as f32 / 255.0,
                pixels[idx + 2] as f32 / 255.0,
            ]
        };

        let c00 = fetch(x0i, y0i);
        let c10 = fetch(x1i, y0i);
        let c01 = fetch(x0i, y1i);
        let c11 = fetch(x1i, y1i);

        let mut out = [0.0f32; 3];
        for c in 0..3 {
            let top = c00[c] + (c10[c] - c00[c]) * fx;
            let bot = c01[c] + (c11[c] - c01[c]) * fx;
            out[c] = top + (bot - top) * fy;
        }
        out
    };

    // Process rows in parallel across CPU cores
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(4);
    let rows_per_chunk = ch.div_ceil(threads).max(1);

    std::thread::scope(|scope| {
        for (chunk_idx, chunk) in rgb_buf.chunks_mut(rows_per_chunk * cw * 3).enumerate() {
            let start_row = chunk_idx * rows_per_chunk;
            scope.spawn(move || {
                let cx = disp_w as f32 * 0.5;
                let cy = disp_h as f32 * 0.5;
                for (local_y, row_bytes) in chunk.chunks_exact_mut(cw * 3).enumerate() {
                    let py = y0 + start_row + local_y;
                    let img_v = (py as f32 + 0.5) / disp_h as f32;
                    for px_local in 0..cw {
                        let px = x0 + px_local;
                        let img_u = (px as f32 + 0.5) / disp_w as f32;

                        let (sx, sy) = if has_straighten {
                            let rx = (px as f32 + 0.5 - cx) / str_scale;
                            let ry = (py as f32 + 0.5 - cy) / str_scale;
                            (rx * cos_a + ry * sin_a + cx, -rx * sin_a + ry * cos_a + cy)
                        } else {
                            (px as f32, py as f32)
                        };

                        let mut rgb = sample_oriented(sx, sy);
                        rgb = apply_edits_cpu(rgb, edits, img_u, img_v, crop);

                        let o = px_local * 3;
                        row_bytes[o] = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                        row_bytes[o + 1] = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                        row_bytes[o + 2] = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                }
            });
        }
    });

    let mut img = RgbImage::from_raw(cw as u32, ch as u32, rgb_buf)
        .ok_or_else(|| "Failed to build export image buffer".to_string())?;

    if let Some(max_edge) = preset.max_edge() {
        let cur_max = img.width().max(img.height());
        if cur_max > max_edge {
            let scale = max_edge as f32 / cur_max as f32;
            let nw = ((img.width() as f32 * scale).round() as u32).max(1);
            let nh = ((img.height() as f32 * scale).round() as u32).max(1);
            img = imageops::resize(&img, nw, nh, imageops::FilterType::Lanczos3);
        }
    }

    let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut enc = JpegEncoder::new_with_quality(&mut file, preset.jpeg_quality());
    enc.encode(
        img.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgb8,
    )
    .map_err(|e| e.to_string())?;

    let _ = Rgb([0u8, 0, 0]);
    Ok(())
}

#[inline]
fn srgb_to_lin(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn lin_to_srgb(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn apply_curve_ch(v_in: f32, cs: f32, cm: f32, ch: f32) -> f32 {
    let v = v_in.clamp(0.0, 1.0);
    let w_s = ((v * 2.0).clamp(0.0, 1.0) * std::f32::consts::PI).sin();
    let w_m = (v * std::f32::consts::PI).sin();
    let w_h = (((v - 0.5) * 2.0).clamp(0.0, 1.0) * std::f32::consts::PI).sin();
    (v + cs * 0.35 * w_s + cm * 0.35 * w_m + ch * 0.35 * w_h).clamp(0.0, 1.0)
}

fn apply_edits_cpu(
    rgb: [f32; 3],
    e: PhotoEdits,
    img_u: f32,
    img_v: f32,
    crop: [f32; 4],
) -> [f32; 3] {
    let mut lin = [srgb_to_lin(rgb[0]), srgb_to_lin(rgb[1]), srgb_to_lin(rgb[2])];

    if e.exposure.abs() > 0.001 {
        let gain = e.exposure.exp2();
        lin[0] *= gain;
        lin[1] *= gain;
        lin[2] *= gain;
    }
    if e.temperature.abs() > 0.001 || e.tint.abs() > 0.001 {
        lin[0] *= (1.0 + e.temperature * 0.22 + e.tint * 0.06).max(0.2);
        lin[1] *= (1.0 - e.tint * 0.14).max(0.2);
        lin[2] *= (1.0 - e.temperature * 0.22 + e.tint * 0.06).max(0.2);
    }

    let mut s = [
        lin_to_srgb(lin[0].max(0.0)),
        lin_to_srgb(lin[1].max(0.0)),
        lin_to_srgb(lin[2].max(0.0)),
    ];

    if e.highlights.abs() > 0.001 || e.shadows.abs() > 0.001 {
        let luma = s[0] * 0.2126 + s[1] * 0.7152 + s[2] * 0.0722;
        let hi_mask = smoothstep(0.45, 0.98, luma);
        let sh_mask = 1.0 - smoothstep(0.02, 0.55, luma);
        let delta = hi_mask * e.highlights * 0.35 + sh_mask * e.shadows * 0.35;
        s[0] = (s[0] + delta).clamp(0.0, 1.0);
        s[1] = (s[1] + delta).clamp(0.0, 1.0);
        s[2] = (s[2] + delta).clamp(0.0, 1.0);
    }

    if e.contrast.abs() > 0.001 {
        let k = 1.0 + e.contrast * 0.65;
        for c in &mut s {
            *c = ((*c - 0.5) * k + 0.5).clamp(0.0, 1.0);
        }
    }

    if e.curve_shadows.abs() > 0.001
        || e.curve_midtones.abs() > 0.001
        || e.curve_highlights.abs() > 0.001
    {
        for c in &mut s {
            *c = apply_curve_ch(*c, e.curve_shadows, e.curve_midtones, e.curve_highlights);
        }
    }

    if e.saturation.abs() > 0.001 {
        let l = s[0] * 0.2126 + s[1] * 0.7152 + s[2] * 0.0722;
        let sat = 1.0 + e.saturation;
        for c in &mut s {
            *c = (l + (*c - l) * sat).clamp(0.0, 1.0);
        }
    }

    if e.vignette.abs() > 0.001 {
        let cu = (img_u - crop[0]) / crop[2].max(0.001);
        let cv = (img_v - crop[1]) / crop[3].max(0.001);
        let dx = (cu - 0.5) * std::f32::consts::SQRT_2;
        let dy = (cv - 0.5) * std::f32::consts::SQRT_2;
        let dist = (dx * dx + dy * dy).sqrt();
        let vmask = smoothstep(0.35, 1.15, dist);
        let mult = (1.0 + e.vignette * 0.65 * vmask).clamp(0.12, 1.65);
        for c in &mut s {
            *c = (*c * mult).clamp(0.0, 1.0);
        }
    }

    s
}

/// Safely move rejected photos (and any accompanying .xmp / paired RAW sidecars) to the OS Trash.
/// Never permanently deletes files.
pub fn move_to_trash(paths: Vec<PathBuf>, include_raw: bool) -> Result<TrashSummary, String> {
    let mut trashed = 0usize;
    let mut failed = 0usize;
    let mut trashed_paths = Vec::new();

    for path in paths {
        if trash_single_file(&path) {
            trashed += 1;
            trashed_paths.push(path.clone());
            // Also trash accompanying .xmp sidecar if present
            let xmp = path.with_extension("xmp");
            if xmp.is_file() {
                let _ = trash_single_file(&xmp);
            }
            if include_raw {
                if let Some(raw) = find_paired_raw(&path) {
                    let _ = trash_single_file(&raw);
                }
            }
        } else {
            failed += 1;
        }
    }

    Ok(TrashSummary {
        trashed,
        failed,
        trashed_paths,
    })
}

fn trash_single_file(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        // Prefer `gio trash` (handles external USB drives & FreeDesktop .trashinfo cleanly)
        if let Ok(status) = Command::new("gio").arg("trash").arg(path).status() {
            if status.success() {
                return true;
            }
        }

        // Fallback: FreeDesktop Trash in ~/.local/share/Trash/files
        if let Ok(home) = std::env::var("HOME") {
            let trash_files = PathBuf::from(&home).join(".local/share/Trash/files");
            if fs::create_dir_all(&trash_files).is_ok() {
                if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                    let dst = unique_dest_path(&trash_files, fname);
                    if fs::rename(path, &dst).is_ok() {
                        return true;
                    }
                    // Cross-filesystem move fallback (copy then remove)
                    if fs::copy(path, &dst).is_ok() && fs::remove_file(path).is_ok() {
                        return true;
                    }
                }
            }
        }
        false
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            let trash_dir = PathBuf::from(home).join(".Trash");
            if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                let dst = unique_dest_path(&trash_dir, fname);
                if fs::rename(path, &dst).is_ok() {
                    return true;
                }
            }
        }
        false
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = path;
        false
    }
}

fn unique_dest_path(dest_dir: &Path, filename: &str) -> PathBuf {
    let base = dest_dir.join(filename);
    if !base.exists() {
        return base;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("photo");
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg");
    for n in 1..10000 {
        let candidate = dest_dir.join(format!("{}_{}.{}", stem, n, ext));
        if !candidate.exists() {
            return candidate;
        }
    }
    base
}
