use std::fs;
use std::path::{Path, PathBuf};

use crate::decoder::{find_paired_raw, is_supported_image};

#[derive(Debug, Clone)]
pub struct ImportCandidate {
    pub path: PathBuf,
    pub filename: String,
    pub file_size: u64,
    pub selected: bool,
    pub already_in_dest: bool,
}

#[derive(Debug, Clone)]
pub struct ImportSummary {
    pub copied: usize,
    pub failed: usize,
    pub dest_dir: PathBuf,
}

/// Recursively scan an SD card, camera volume, or folder for supported images.
/// Handles standard camera `DCIM/100_FUJI/`, `DCIM/101NCZ_6/`, etc. while skipping
/// hidden directories and macOS `._*` AppleDouble metadata files.
pub fn scan_import_source(root: &Path) -> Vec<ImportCandidate> {
    let mut results = Vec::new();
    walk_dir_recursive(root, 0, &mut results);

    results.sort_by(|a, b| {
        a.filename
            .to_ascii_lowercase()
            .cmp(&b.filename.to_ascii_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    results
}

fn walk_dir_recursive(dir: &Path, depth: usize, out: &mut Vec<ImportCandidate>) {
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
        // Skip hidden files/folders and macOS AppleDouble files
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            // Skip common OS/trash/system directories on external drives
            if matches!(
                name,
                "$RECYCLE.BIN" | "System Volume Information" | ".Trashes" | "lost+found"
            ) {
                continue;
            }
            walk_dir_recursive(&path, depth + 1, out);
        } else if path.is_file() && is_supported_image(&path) {
            let filename = name.to_string();
            let file_size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(ImportCandidate {
                path,
                filename,
                file_size,
                selected: true,
                already_in_dest: false,
            });
        }
    }
}

/// Mark candidates that already exist in `target_dir` (same filename & size).
/// When `reset_selection` is true (initial scan), automatically deselects duplicates;
/// when false (destination/subfolder changed), preserves the user's manual selection.
pub fn refresh_duplicate_flags(
    candidates: &mut [ImportCandidate],
    target_dir: &Path,
    reset_selection: bool,
) {
    for c in candidates.iter_mut() {
        let dest_path = target_dir.join(&c.filename);
        let exists = if let Ok(meta) = fs::metadata(&dest_path) {
            meta.is_file() && (meta.len() == c.file_size || c.file_size == 0)
        } else {
            false
        };
        c.already_in_dest = exists;
        if reset_selection {
            c.selected = !exists;
        } else if exists {
            // If it already exists at the new destination (e.g. just imported), don't leave it checked
            c.selected = false;
        }
    }
}

/// Copy selected photos safely into `dest_dir`, creating `dest_dir` if needed.
/// Never modifies or deletes originals on the source camera / SD card.
pub fn execute_import(
    sources: Vec<PathBuf>,
    dest_dir: PathBuf,
    include_raw: bool,
) -> Result<ImportSummary, String> {
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Could not create destination folder {}: {}", dest_dir.display(), e))?;

    let mut copied = 0usize;
    let mut failed = 0usize;

    for src in sources {
        let Some(fname) = src.file_name().and_then(|n| n.to_str()) else {
            failed += 1;
            continue;
        };

        let target = unique_dest_path(&dest_dir, fname);
        match fs::copy(&src, &target) {
            Ok(_) => {
                copied += 1;
                // Also copy accompanying .xmp sidecar if one exists next to the source photo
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
    }

    Ok(ImportSummary {
        copied,
        failed,
        dest_dir,
    })
}

fn unique_dest_path(dest_dir: &Path, filename: &str) -> PathBuf {
    let candidate = dest_dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }

    let p = Path::new(filename);
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("photo");
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");

    for n in 1..10_000 {
        let alt_name = if ext.is_empty() {
            format!("{}_{}", stem, n)
        } else {
            format!("{}_{}.{}", stem, n, ext)
        };
        let alt = dest_dir.join(alt_name);
        if !alt.exists() {
            return alt;
        }
    }

    candidate
}
