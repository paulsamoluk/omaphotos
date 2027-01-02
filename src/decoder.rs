use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::library;

#[derive(Debug, Clone)]
pub struct HistogramData {
    pub r: [f32; 256],
    pub g: [f32; 256],
    pub b: [f32; 256],
    pub luma: [f32; 256],
}

impl HistogramData {
    pub fn compute(rgba: &[u8]) -> Self {
        let mut r = [0u32; 256];
        let mut g = [0u32; 256];
        let mut b = [0u32; 256];
        let mut luma = [0u32; 256];

        // Subsample every 4th pixel for ~1ms computation even on 60MP JPEGs
        let step = 4 * 4;
        let mut i = 0;
        let len = rgba.len();
        while i + 3 < len {
            let rv = rgba[i];
            let gv = rgba[i + 1];
            let bv = rgba[i + 2];
            r[rv as usize] += 1;
            g[gv as usize] += 1;
            b[bv as usize] += 1;
            let y = ((54u32 * rv as u32 + 183u32 * gv as u32 + 19u32 * bv as u32) >> 8).min(255);
            luma[y as usize] += 1;
            i += step;
        }

        // Normalize against 99th-percentile-like peak (ignoring pure 0 and 255 spikes)
        let mut peak = 1u32;
        for idx in 2..254 {
            peak = peak
                .max(r[idx])
                .max(g[idx])
                .max(b[idx])
                .max(luma[idx]);
        }
        let inv = 1.0 / peak as f32;

        let mut rf = [0.0f32; 256];
        let mut gf = [0.0f32; 256];
        let mut bf = [0.0f32; 256];
        let mut lf = [0.0f32; 256];
        for idx in 0..256 {
            rf[idx] = (r[idx] as f32 * inv).min(1.0);
            gf[idx] = (g[idx] as f32 * inv).min(1.0);
            bf[idx] = (b[idx] as f32 * inv).min(1.0);
            lf[idx] = (luma[idx] as f32 * inv).min(1.0);
        }

        Self {
            r: rf,
            g: gf,
            b: bf,
            luma: lf,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ExifSummary {
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub focal_length: Option<String>,
    pub focal_length_35mm: Option<String>,
    pub aperture: Option<String>,
    pub shutter: Option<String>,
    pub iso: Option<String>,
    pub exposure_bias: Option<String>,
    pub white_balance: Option<String>,
    pub metering_mode: Option<String>,
    pub date_taken: Option<String>,
    pub orientation: u32,
}

#[derive(Debug, Clone)]
pub struct DecodedPhoto {
    pub id: u64,
    pub path: PathBuf,
    /// Display dimensions (after EXIF orientation)
    pub width: u32,
    pub height: u32,
    /// Raw decoded pixel buffer dimensions (uploaded directly to GPU without CPU rotation copy)
    pub raw_width: u32,
    pub raw_height: u32,
    /// EXIF orientation (1..=8), applied zero-copy in the GPU shader
    pub orientation: u32,
    /// RGBA8 pixels (color-managed to sRGB if ICC was present and enabled)
    pub pixels: Arc<Vec<u8>>,
    pub histogram: Arc<HistogramData>,
    pub icc_profile_name: String,
    pub has_embedded_icc: bool,
    pub icc_applied: bool,
    pub decode_ms: f32,
    pub file_size_bytes: u64,
    pub exif: ExifSummary,
}

#[derive(Debug, Clone)]
pub struct ThumbnailData {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub orig_width: u32,
    pub orig_height: u32,
    pub camera: Option<String>,
    pub date_taken: Option<String>,
    pub rgba: Vec<u8>,
}

pub fn is_supported_image(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "jpe" | "png" | "webp" | "bmp" | "tif" | "tiff"
    )
}

pub fn is_jpeg(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "jpe")
}

const RAW_EXTENSIONS: &[&str] = &[
    "RAF", "raf", "NEF", "nef", "ARW", "arw", "CR3", "cr3", "CR2", "cr2", "DNG", "dng", "ORF",
    "orf", "RW2", "rw2", "PEF", "pef",
];

/// Find a paired camera RAW file in the same directory sharing the same file stem
/// (e.g., `DSCF4414.JPG` -> `DSCF4414.RAF`, `DSC_1234.JPG` -> `DSC_1234.NEF`).
pub fn find_paired_raw(path: &Path) -> Option<PathBuf> {
    for ext in RAW_EXTENSIONS {
        let candidate = path.with_extension(ext);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Return uppercase RAW extension label (e.g. `"RAF"`, `"NEF"`) if a paired RAW exists.
pub fn paired_raw_ext(path: &Path) -> Option<String> {
    find_paired_raw(path)?
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_uppercase())
}

pub fn scan_folder_with_options(dir: &Path, include_subfolders: bool) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_images_recursive(dir, include_subfolders, 0, &mut files);

    files.sort_by(|a, b| {
        let a_key = a.to_string_lossy().to_ascii_lowercase();
        let b_key = b.to_string_lossy().to_ascii_lowercase();
        a_key.cmp(&b_key)
    });
    files
}

fn collect_images_recursive(
    dir: &Path,
    recursive: bool,
    depth: usize,
    out: &mut Vec<PathBuf>,
) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            if recursive
                && !matches!(
                    name,
                    "$RECYCLE.BIN" | "System Volume Information" | "Recovery" | "lost+found"
                )
            {
                collect_images_recursive(&path, true, depth + 1, out);
            }
        } else if path.is_file() && is_supported_image(&path) {
            out.push(path);
        }
    }
}

pub fn decode_photo(path: &Path, id: u64, apply_icc: bool) -> Result<DecodedPhoto, String> {
    let start = Instant::now();
    let bytes = fs::read(path).map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
    let file_size_bytes = bytes.len() as u64;
    let exif = parse_exif(&bytes);

    let (raw_width, raw_height, mut rgba, icc_bytes) = if is_jpeg(path) {
        decode_jpeg_high_precision(&bytes)?
    } else {
        decode_generic_image(&bytes)?
    };

    let orientation = if (1..=8).contains(&exif.orientation) {
        exif.orientation
    } else {
        1
    };

    // Zero-copy EXIF orientation: swap logical display width/height for 90/270 rotations
    // and let the GPU shader transform coordinates at 0ms cost instead of rotating 100MB+ on CPU.
    let (width, height) = if matches!(orientation, 5 | 6 | 7 | 8) {
        (raw_height, raw_width)
    } else {
        (raw_width, raw_height)
    };

    let (has_embedded_icc, icc_profile_name, icc_applied) = match icc_bytes {
        Some(ref icc) if !icc.is_empty() => {
            let name = describe_icc_profile(icc);
            let applied = if apply_icc {
                apply_icc_to_srgb_parallel(&mut rgba, icc)
            } else {
                false
            };
            (true, name, applied)
        }
        _ => (false, "sRGB (Untagged)".to_string(), false),
    };

    let histogram = Arc::new(HistogramData::compute(&rgba));
    let decode_ms = start.elapsed().as_secs_f32() * 1000.0;

    Ok(DecodedPhoto {
        id,
        path: path.to_path_buf(),
        width,
        height,
        raw_width,
        raw_height,
        orientation,
        pixels: Arc::new(rgba),
        histogram,
        icc_profile_name,
        has_embedded_icc,
        icc_applied,
        decode_ms,
        file_size_bytes,
        exif,
    })
}

fn decode_jpeg_high_precision(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>, Option<Vec<u8>>), String> {
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGBA)
        .set_max_width(32768)
        .set_max_height(32768);

    let mut decoder = JpegDecoder::new_with_options(bytes, options);
    decoder
        .decode_headers()
        .map_err(|e| format!("JPEG header error: {:?}", e))?;

    let icc = decoder.icc_profile();
    let (w, h) = decoder
        .dimensions()
        .ok_or_else(|| "JPEG missing dimensions".to_string())?;

    let pixels = decoder
        .decode()
        .map_err(|e| format!("JPEG decode error: {:?}", e))?;

    Ok((w as u32, h as u32, pixels, icc))
}

fn decode_generic_image(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>, Option<Vec<u8>>), String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("Image decode error: {}", e))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((w, h, rgba.into_raw(), None))
}

/// Multi-threaded ICC-to-sRGB color conversion using `std::thread::scope`.
/// Splits large 24-60MP RGBA buffers across CPU cores for a 5-8x speedup.
fn apply_icc_to_srgb_parallel(rgba: &mut [u8], icc_bytes: &[u8]) -> bool {
    let Some(src_profile) = qcms::Profile::new_from_slice(icc_bytes, false) else {
        return false;
    };
    let dst_profile = qcms::Profile::new_sRGB();
    let Some(transform) = qcms::Transform::new(
        &src_profile,
        &dst_profile,
        qcms::DataType::RGBA8,
        qcms::Intent::Perceptual,
    ) else {
        return false;
    };

    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(4);

    // Only parallelize when the image is large enough (> 1MP = 4MB) to beat thread overhead
    if threads <= 1 || rgba.len() < 4 * 1024 * 1024 {
        transform.apply(rgba);
        return true;
    }

    // Align chunk size to 4-byte RGBA pixel boundaries
    let pixels = rgba.len() / 4;
    let pixels_per_chunk = (pixels + threads - 1) / threads;
    let bytes_per_chunk = (pixels_per_chunk * 4).max(4);

    std::thread::scope(|s| {
        for chunk in rgba.chunks_mut(bytes_per_chunk) {
            let t = &transform;
            s.spawn(move || {
                t.apply(chunk);
            });
        }
    });
    true
}

fn apply_icc_to_srgb(rgba: &mut [u8], icc_bytes: &[u8]) -> bool {
    apply_icc_to_srgb_parallel(rgba, icc_bytes)
}

fn describe_icc_profile(icc: &[u8]) -> String {
    let hay = String::from_utf8_lossy(icc);
    if hay.contains("Display P3") || hay.contains("Apple Display P3") {
        "Display P3".to_string()
    } else if hay.contains("Adobe RGB") || hay.contains("AdobeRGB") {
        "Adobe RGB (1998)".to_string()
    } else if hay.contains("ProPhoto") {
        "ProPhoto RGB".to_string()
    } else if hay.contains("sRGB") || hay.contains("IEC61966") {
        "sRGB (Embedded)".to_string()
    } else {
        format!("Custom ICC ({} KB)", (icc.len() + 512) / 1024)
    }
}

pub fn generate_thumbnail(path: &Path, target_height: u32) -> Result<ThumbnailData, String> {
    // Fast path: check persistent disk thumbnail cache
    if let Some(cache_path) = library::thumb_cache_path(path, target_height) {
        if cache_path.exists() {
            if let Ok(cached_bytes) = fs::read(&cache_path) {
                if let Ok((tw, th, rgba, _)) = decode_jpeg_high_precision(&cached_bytes) {
                    return Ok(ThumbnailData {
                        path: path.to_path_buf(),
                        width: tw,
                        height: th,
                        orig_width: 0,
                        orig_height: 0,
                        camera: None,
                        date_taken: None,
                        rgba,
                    });
                }
            }
        }
    }

    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let exif = parse_exif(&bytes);

    let (mut w, mut h, mut rgba, icc_bytes) = if is_jpeg(path) {
        decode_jpeg_high_precision(&bytes)?
    } else {
        decode_generic_image(&bytes)?
    };

    if exif.orientation >= 2 && exif.orientation <= 8 {
        let (nw, nh, oriented) = apply_orientation(&rgba, w, h, exif.orientation);
        w = nw;
        h = nh;
        rgba = oriented;
    }

    if let Some(ref icc) = icc_bytes {
        if !icc.is_empty() {
            apply_icc_to_srgb(&mut rgba, icc);
        }
    }

    let orig_width = w;
    let orig_height = h;

    let img = image::RgbaImage::from_raw(w, h, rgba)
        .ok_or_else(|| "Invalid thumbnail buffer".to_string())?;
    let scale = (target_height as f32 / h.max(1) as f32).min(1.0);
    let tw = ((w as f32 * scale).round() as u32).max(1);
    let th = ((h as f32 * scale).round() as u32).max(1);

    let resized = image::imageops::resize(&img, tw, th, image::imageops::FilterType::CatmullRom);

    // Persist thumbnail to disk cache (best-effort)
    if let Some(cache_path) = library::thumb_cache_path(path, target_height) {
        let rgb_img = image::DynamicImage::ImageRgba8(resized.clone()).to_rgb8();
        let mut out_buf = Vec::new();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out_buf, 86);
        if enc.encode_image(&rgb_img).is_ok() {
            let _ = fs::write(&cache_path, out_buf);
        }
    }

    Ok(ThumbnailData {
        path: path.to_path_buf(),
        width: tw,
        height: th,
        orig_width,
        orig_height,
        camera: exif.camera,
        date_taken: exif.date_taken,
        rgba: resized.into_raw(),
    })
}

fn parse_exif(bytes: &[u8]) -> ExifSummary {
    let mut summary = ExifSummary {
        orientation: 1,
        ..Default::default()
    };

    let mut cursor = Cursor::new(bytes);
    let Ok(exif) = exif::Reader::new().read_from_container(&mut cursor) else {
        return summary;
    };

    if let Some(field) = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY) {
        if let Some(v) = field.value.get_uint(0) {
            summary.orientation = v;
        }
    }

    let model = exif
        .get_field(exif::Tag::Model, exif::In::PRIMARY)
        .and_then(exif_ascii_string);
    let make = exif
        .get_field(exif::Tag::Make, exif::In::PRIMARY)
        .and_then(exif_ascii_string);

    summary.camera = match (make, model) {
        (Some(mk), Some(md)) if !md.is_empty() => {
            let brand = mk.split_whitespace().next().unwrap_or(&mk);
            if md.to_ascii_lowercase().starts_with(&brand.to_ascii_lowercase()) {
                Some(md)
            } else if !mk.is_empty() {
                Some(format!("{} {}", mk, md))
            } else {
                Some(md)
            }
        }
        (_, Some(md)) if !md.is_empty() => Some(md),
        (Some(mk), _) if !mk.is_empty() => Some(mk),
        _ => None,
    };

    if let Some(field) = exif.get_field(exif::Tag::LensModel, exif::In::PRIMARY) {
        summary.lens = exif_ascii_string(field);
    }

    if let Some(field) = exif.get_field(exif::Tag::FocalLength, exif::In::PRIMARY) {
        if let exif::Value::Rational(ref v) = field.value {
            if let Some(r) = v.first() {
                if r.denom != 0 {
                    let mm = r.num as f64 / r.denom as f64;
                    if (mm - mm.round()).abs() < 0.05 {
                        summary.focal_length = Some(format!("{}mm", mm.round() as i32));
                    } else {
                        summary.focal_length = Some(format!("{:.1}mm", mm));
                    }
                }
            }
        }
    }

    if let Some(field) = exif.get_field(exif::Tag::FocalLengthIn35mmFilm, exif::In::PRIMARY) {
        if let Some(v) = field.value.get_uint(0) {
            if v > 0 {
                summary.focal_length_35mm = Some(format!("{}mm eq", v));
            }
        }
    }

    if let Some(field) = exif.get_field(exif::Tag::FNumber, exif::In::PRIMARY) {
        if let exif::Value::Rational(ref v) = field.value {
            if let Some(r) = v.first() {
                if r.denom != 0 {
                    let f = r.num as f64 / r.denom as f64;
                    summary.aperture = Some(format!("ƒ/{:.1}", f));
                }
            }
        }
    }

    if let Some(field) = exif.get_field(exif::Tag::ExposureTime, exif::In::PRIMARY) {
        if let exif::Value::Rational(ref v) = field.value {
            if let Some(r) = v.first() {
                if r.denom != 0 && r.num != 0 {
                    let secs = r.num as f64 / r.denom as f64;
                    if secs < 1.0 {
                        let inv = (1.0 / secs).round() as u32;
                        summary.shutter = Some(format!("1/{}s", inv));
                    } else {
                        summary.shutter = Some(format!("{:.1}s", secs));
                    }
                }
            }
        }
    }

    if let Some(field) = exif.get_field(exif::Tag::PhotographicSensitivity, exif::In::PRIMARY) {
        if let Some(iso) = field.value.get_uint(0) {
            summary.iso = Some(format!("ISO {}", iso));
        }
    }

    if let Some(field) = exif.get_field(exif::Tag::ExposureBiasValue, exif::In::PRIMARY) {
        if let exif::Value::SRational(ref v) = field.value {
            if let Some(r) = v.first() {
                if r.denom != 0 {
                    let ev = r.num as f64 / r.denom as f64;
                    if ev.abs() < 0.01 {
                        summary.exposure_bias = Some("0.0 EV".to_string());
                    } else {
                        summary.exposure_bias = Some(format!("{:+.1} EV", ev));
                    }
                }
            }
        }
    }

    if let Some(field) = exif.get_field(exif::Tag::WhiteBalance, exif::In::PRIMARY) {
        let s = field.display_value().to_string();
        if !s.is_empty() {
            summary.white_balance = Some(s);
        }
    }

    if let Some(field) = exif.get_field(exif::Tag::MeteringMode, exif::In::PRIMARY) {
        let s = field.display_value().to_string();
        if !s.is_empty() {
            summary.metering_mode = Some(s);
        }
    }

    if let Some(field) = exif.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY) {
        summary.date_taken = exif_ascii_string(field);
    }

    summary
}

/// Extract the first clean, non-empty string from an EXIF ASCII field.
/// Cameras (especially Fujifilm) often zero-pad fixed-size ASCII tags with many
/// trailing NUL bytes, which `kamadak-exif`'s `display_value()` formats as `", "", "", ...`.
fn exif_ascii_string(field: &exif::Field) -> Option<String> {
    match &field.value {
        exif::Value::Ascii(slices) => slices.iter().find_map(|bytes| {
            let s = String::from_utf8_lossy(bytes)
                .trim_matches('\0')
                .trim()
                .to_string();
            if s.is_empty() { None } else { Some(s) }
        }),
        _ => {
            let s = field
                .display_value()
                .to_string()
                .trim_matches('"')
                .trim()
                .to_string();
            if s.is_empty() { None } else { Some(s) }
        }
    }
}

fn apply_orientation(rgba: &[u8], w: u32, h: u32, orientation: u32) -> (u32, u32, Vec<u8>) {
    let Some(img) = image::RgbaImage::from_raw(w, h, rgba.to_vec()) else {
        return (w, h, rgba.to_vec());
    };
    let transformed = match orientation {
        2 => image::imageops::flip_horizontal(&img),
        3 => image::imageops::rotate180(&img),
        4 => image::imageops::flip_vertical(&img),
        5 => image::imageops::flip_horizontal(&image::imageops::rotate90(&img)),
        6 => image::imageops::rotate90(&img),
        7 => image::imageops::flip_horizontal(&image::imageops::rotate270(&img)),
        8 => image::imageops::rotate270(&img),
        _ => img,
    };
    let (nw, nh) = transformed.dimensions();
    (nw, nh, transformed.into_raw())
}
