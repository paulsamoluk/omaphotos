use std::fs;
use std::path::{Path, PathBuf};

use crate::photo_shader::FilterMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridViewOptions {
    pub show_info: bool,
    pub show_filename: bool,
    pub show_rating: bool,
    pub show_flag: bool,
    pub show_dimensions: bool,
    pub show_camera: bool,
    pub show_date: bool,
}

impl Default for GridViewOptions {
    fn default() -> Self {
        Self {
            show_info: false,
            show_filename: true,
            show_rating: true,
            show_flag: true,
            show_dimensions: false,
            show_camera: false,
            show_date: false,
        }
    }
}

impl GridViewOptions {
    pub fn any_field_enabled(self) -> bool {
        self.show_filename
            || self.show_flag
            || self.show_rating
            || self.show_dimensions
            || self.show_camera
            || self.show_date
    }

    pub fn show_primary_row(self) -> bool {
        self.show_info && (self.show_filename || self.show_flag || self.show_rating)
    }

    pub fn show_secondary_row(self) -> bool {
        self.show_info && (self.show_dimensions || self.show_camera || self.show_date)
    }

    pub fn footer_height(self) -> f32 {
        match (self.show_primary_row(), self.show_secondary_row()) {
            (true, true) => 40.0,
            (true, false) => 24.0,
            (false, true) => 22.0,
            (false, false) => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppSettings {
    pub xmp_sidecars: bool,
    pub pair_raw_files: bool,
    pub favorites: Vec<PathBuf>,
    pub last_folder: Option<PathBuf>,
    pub last_tree_root: Option<PathBuf>,
    pub show_sidebar: bool,
    pub include_subfolders: bool,
    pub default_filter: FilterMode,
    pub default_linear_light: bool,
    pub default_icc: bool,
    pub default_sharpen: f32,
    pub grid_view: GridViewOptions,
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut favorites = Vec::new();
        if let Some(pics) = default_pictures_dir() {
            if pics.is_dir() {
                favorites.push(pics);
            }
        }
        Self {
            xmp_sidecars: false,
            pair_raw_files: true,
            favorites,
            last_folder: None,
            last_tree_root: None,
            show_sidebar: true,
            include_subfolders: false,
            default_filter: FilterMode::Lanczos3,
            default_linear_light: true,
            default_icc: true,
            default_sharpen: 0.12,
            grid_view: GridViewOptions::default(),
        }
    }
}

impl AppSettings {
    pub fn load() -> Self {
        let path = settings_path();
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };

        let mut cfg = Self {
            favorites: Vec::new(),
            ..Self::default()
        };
        let mut saw_favorites_key = false;

        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, val)) = line.split_once('\t') else {
                continue;
            };
            match key {
                "xmp_sidecars" => cfg.xmp_sidecars = val == "1" || val == "true",
                "pair_raw_files" => cfg.pair_raw_files = val == "1" || val == "true",
                "show_sidebar" => cfg.show_sidebar = val == "1" || val == "true",
                "include_subfolders" => cfg.include_subfolders = val == "1" || val == "true",
                "default_linear_light" => cfg.default_linear_light = val == "1" || val == "true",
                "default_icc" => cfg.default_icc = val == "1" || val == "true",
                "grid_show_info" => cfg.grid_view.show_info = val == "1" || val == "true",
                "grid_show_filename" => {
                    cfg.grid_view.show_filename = val == "1" || val == "true"
                }
                "grid_show_rating" => cfg.grid_view.show_rating = val == "1" || val == "true",
                "grid_show_flag" => cfg.grid_view.show_flag = val == "1" || val == "true",
                "grid_show_dimensions" => {
                    cfg.grid_view.show_dimensions = val == "1" || val == "true"
                }
                "grid_show_camera" => cfg.grid_view.show_camera = val == "1" || val == "true",
                "grid_show_date" => cfg.grid_view.show_date = val == "1" || val == "true",
                "default_sharpen" => {
                    if let Ok(v) = val.parse::<f32>() {
                        cfg.default_sharpen = v.clamp(0.0, 1.0);
                    }
                }
                "default_filter" => {
                    cfg.default_filter = match val {
                        "bilinear" => FilterMode::Bilinear,
                        "catmull_rom" => FilterMode::CatmullRom,
                        "mitchell" => FilterMode::Mitchell,
                        _ => FilterMode::Lanczos3,
                    };
                }
                "last_folder" => {
                    if !val.is_empty() {
                        cfg.last_folder = Some(PathBuf::from(val));
                    }
                }
                "last_tree_root" => {
                    if !val.is_empty() {
                        cfg.last_tree_root = Some(PathBuf::from(val));
                    }
                }
                "favorites_present" => {
                    saw_favorites_key = true;
                }
                "favorite" => {
                    saw_favorites_key = true;
                    if !val.is_empty() {
                        let p = PathBuf::from(val);
                        if !cfg.favorites.contains(&p) {
                            cfg.favorites.push(p);
                        }
                    }
                }
                _ => {}
            }
        }

        if !saw_favorites_key {
            if let Some(pics) = default_pictures_dir() {
                if pics.is_dir() {
                    cfg.favorites.push(pics);
                }
            }
        }

        cfg
    }

    pub fn save(&self) {
        let path = settings_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let filter_str = match self.default_filter {
            FilterMode::Bilinear => "bilinear",
            FilterMode::CatmullRom => "catmull_rom",
            FilterMode::Lanczos3 => "lanczos3",
            FilterMode::Mitchell => "mitchell",
        };

        let mut out = String::from("# omaphotos-settings-v1\n");
        out.push_str(&format!("xmp_sidecars\t{}\n", u8::from(self.xmp_sidecars)));
        out.push_str(&format!(
            "pair_raw_files\t{}\n",
            u8::from(self.pair_raw_files)
        ));
        out.push_str(&format!("show_sidebar\t{}\n", u8::from(self.show_sidebar)));
        out.push_str(&format!(
            "include_subfolders\t{}\n",
            u8::from(self.include_subfolders)
        ));
        out.push_str(&format!("default_filter\t{}\n", filter_str));
        out.push_str(&format!(
            "default_linear_light\t{}\n",
            u8::from(self.default_linear_light)
        ));
        out.push_str(&format!("default_icc\t{}\n", u8::from(self.default_icc)));
        out.push_str(&format!("default_sharpen\t{:.3}\n", self.default_sharpen));
        out.push_str(&format!(
            "grid_show_info\t{}\n",
            u8::from(self.grid_view.show_info)
        ));
        out.push_str(&format!(
            "grid_show_filename\t{}\n",
            u8::from(self.grid_view.show_filename)
        ));
        out.push_str(&format!(
            "grid_show_rating\t{}\n",
            u8::from(self.grid_view.show_rating)
        ));
        out.push_str(&format!(
            "grid_show_flag\t{}\n",
            u8::from(self.grid_view.show_flag)
        ));
        out.push_str(&format!(
            "grid_show_dimensions\t{}\n",
            u8::from(self.grid_view.show_dimensions)
        ));
        out.push_str(&format!(
            "grid_show_camera\t{}\n",
            u8::from(self.grid_view.show_camera)
        ));
        out.push_str(&format!(
            "grid_show_date\t{}\n",
            u8::from(self.grid_view.show_date)
        ));
        if let Some(last) = &self.last_folder {
            out.push_str(&format!("last_folder\t{}\n", last.to_string_lossy()));
        }
        if let Some(root) = &self.last_tree_root {
            out.push_str(&format!("last_tree_root\t{}\n", root.to_string_lossy()));
        }
        out.push_str("favorites_present\t1\n");
        for fav in &self.favorites {
            out.push_str(&format!("favorite\t{}\n", fav.to_string_lossy()));
        }

        let tmp = path.with_extension("tsv.tmp");
        if fs::write(&tmp, out).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }

    pub fn is_favorite(&self, dir: &Path) -> bool {
        self.favorites.iter().any(|f| f == dir)
    }

    pub fn toggle_favorite(&mut self, dir: PathBuf) {
        if let Some(pos) = self.favorites.iter().position(|f| f == &dir) {
            self.favorites.remove(pos);
        } else {
            self.favorites.push(dir);
        }
        self.save();
    }

    pub fn remove_favorite(&mut self, dir: &Path) {
        if let Some(pos) = self.favorites.iter().position(|f| f == dir) {
            self.favorites.remove(pos);
            self.save();
        }
    }
}

pub fn settings_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("omaphotos/settings.tsv");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/omaphotos/settings.tsv");
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("omaphotos/data/settings.tsv");
    }
    std::env::temp_dir().join("omaphotos-settings.tsv")
}

pub fn default_pictures_dir() -> Option<PathBuf> {
    if let Ok(home) = std::env::var("HOME") {
        let p = PathBuf::from(home).join("Pictures");
        if p.is_dir() {
            return Some(p);
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = PathBuf::from(profile).join("Pictures");
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

pub fn list_subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    !n.starts_with('.')
                        && !matches!(
                            n,
                            "$RECYCLE.BIN"
                                | "System Volume Information"
                                | "Recovery"
                                | "lost+found"
                        )
                })
        })
        .collect();

    dirs.sort_by(|a, b| {
        let an = a
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let bn = b
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        an.cmp(&bn)
    });
    dirs
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveEntry {
    pub label: String,
    pub path: PathBuf,
}

/// Discover externally connected / removable drives and mounted media volumes.
pub fn list_external_drives() -> Vec<DriveEntry> {
    let mut drives: Vec<DriveEntry> = Vec::new();

    #[cfg(target_os = "linux")]
    {
        if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
            // Identify the root / home block device so OS btrfs subvolumes
            // (e.g. /var/log, /var/cache/pacman/pkg on Omarchy) are never listed as external drives.
            let mut root_devices = std::collections::HashSet::new();
            for line in mounts.lines() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 2 && matches!(parts[1], "/" | "/home" | "/usr") {
                    root_devices.insert(parts[0].to_string());
                }
            }

            let mut seen = std::collections::HashSet::new();
            for line in mounts.lines() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() < 3 {
                    continue;
                }
                let device = parts[0];
                let mount_raw = unescape_mount_path(parts[1]);
                let fstype = parts[2];

                let mount_path = PathBuf::from(&mount_raw);
                if !mount_path.is_dir() {
                    continue;
                }

                // Skip virtual / system filesystems
                if matches!(
                    fstype,
                    "proc"
                        | "sysfs"
                        | "devtmpfs"
                        | "devpts"
                        | "tmpfs"
                        | "cgroup"
                        | "cgroup2"
                        | "pstore"
                        | "efivarfs"
                        | "bpf"
                        | "tracefs"
                        | "debugfs"
                        | "securityfs"
                        | "configfs"
                        | "fusectl"
                        | "mqueue"
                        | "hugetlbfs"
                        | "autofs"
                        | "ramfs"
                        | "overlay"
                        | "squashfs"
                        | "fuse.portal"
                        | "fuse.gvfsd-fuse"
                        | "nsfs"
                ) {
                    continue;
                }

                let is_media_mount = mount_raw.starts_with("/run/media/")
                    || mount_raw.starts_with("/media/")
                    || mount_raw.starts_with("/mnt/");

                // Skip any subvolume belonging to the OS root device unless under media/mnt
                if !is_media_mount && root_devices.contains(device) {
                    continue;
                }

                // Skip core OS mount points
                if matches!(
                    mount_raw.as_str(),
                    "/" | "/boot" | "/boot/efi" | "/efi" | "/home" | "/var" | "/usr" | "/tmp" | "/nix"
                        | "/bin" | "/sbin" | "/lib" | "/lib64" | "/etc" | "/opt" | "/srv" | "/root"
                ) || mount_raw.starts_with("/snap/")
                    || mount_raw.starts_with("/var/")
                    || mount_raw.starts_with("/sys/")
                    || mount_raw.starts_with("/proc/")
                    || mount_raw.starts_with("/dev/")
                {
                    continue;
                }

                let is_external_fs = matches!(
                    fstype,
                    "exfat" | "vfat" | "ntfs" | "ntfs3" | "fuseblk" | "cifs" | "nfs" | "nfs4" | "fuse.sshfs"
                );
                let is_block_dev = device.starts_with("/dev/sd")
                    || device.starts_with("/dev/mmcblk")
                    || device.starts_with("/dev/nvme")
                    || device.starts_with("/dev/mapper/");

                if (is_media_mount || is_external_fs || is_block_dev) && seen.insert(mount_path.clone())
                {
                    let label = mount_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| mount_raw.clone());
                    drives.push(DriveEntry {
                        label,
                        path: mount_path,
                    });
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(entries) = fs::read_dir("/Volumes") {
            for entry in entries.filter_map(|e| e.ok()) {
                let p = entry.path();
                if p.is_dir() && fs::read_link(&p).map(|t| t != Path::new("/")).unwrap_or(true) {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        drives.push(DriveEntry {
                            label: name.to_string(),
                            path: p,
                        });
                    }
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        for letter in b'A'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if root.is_dir() {
                drives.push(DriveEntry {
                    label: format!("Drive ({}:)", letter as char),
                    path: root,
                });
            }
        }
    }

    drives.sort_by(|a, b| {
        a.label
            .to_ascii_lowercase()
            .cmp(&b.label.to_ascii_lowercase())
    });
    drives
}

#[cfg(target_os = "linux")]
fn unescape_mount_path(s: &str) -> String {
    s.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

#[cfg(test)]
mod tests {
    use super::GridViewOptions;

    #[test]
    fn grid_view_options_defaults_and_footer_heights() {
        let mut opts = GridViewOptions::default();
        assert!(!opts.show_info);
        assert!(opts.show_filename);
        assert!(opts.show_flag);
        assert!(opts.show_rating);
        assert!(!opts.show_dimensions);
        assert!(!opts.show_camera);
        assert!(!opts.show_date);
        assert_eq!(opts.footer_height(), 0.0);

        opts.show_info = true;
        assert_eq!(opts.footer_height(), 24.0);

        opts.show_dimensions = true;
        assert_eq!(opts.footer_height(), 40.0);

        opts.show_filename = false;
        opts.show_flag = false;
        opts.show_rating = false;
        assert_eq!(opts.footer_height(), 22.0);

        opts.show_dimensions = false;
        assert!(!opts.any_field_enabled());
        assert_eq!(opts.footer_height(), 0.0);
    }
}
