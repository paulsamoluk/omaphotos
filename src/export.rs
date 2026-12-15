use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

/// Losslessly export selected/picked photos (and accompanying .xmp sidecars) to `dest_dir`.
/// Original files are never modified.
pub fn export_photos(sources: Vec<PathBuf>, dest_dir: PathBuf) -> Result<ExportSummary, String> {
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Could not create export folder {}: {}", dest_dir.display(), e))?;

    let mut exported = 0usize;
    let mut failed = 0usize;

    for src in sources {
        let Some(fname) = src.file_name().and_then(|n| n.to_str()) else {
            failed += 1;
            continue;
        };
        let target = unique_dest_path(&dest_dir, fname);
        match fs::copy(&src, &target) {
            Ok(_) => {
                exported += 1;
                let src_xmp = src.with_extension("xmp");
                if src_xmp.is_file() {
                    let dst_xmp = target.with_extension("xmp");
                    let _ = fs::copy(&src_xmp, &dst_xmp);
                }
            }
            Err(_) => {
                failed += 1;
            }
        }
    }

    Ok(ExportSummary {
        exported,
        failed,
        dest_dir,
    })
}

/// Safely move rejected photos (and any accompanying .xmp sidecars) to the OS Trash.
/// Never permanently deletes files.
pub fn move_to_trash(paths: Vec<PathBuf>) -> Result<TrashSummary, String> {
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
    let candidate = dest_dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }

    let p = Path::new(filename);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("photo");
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
