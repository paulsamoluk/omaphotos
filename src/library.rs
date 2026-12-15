use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CullFlag {
    #[default]
    Unflagged,
    Pick,
    Reject,
}

impl CullFlag {
    fn to_code(self) -> &'static str {
        match self {
            CullFlag::Unflagged => "0",
            CullFlag::Pick => "P",
            CullFlag::Reject => "X",
        }
    }

    fn from_code(s: &str) -> Self {
        match s {
            "P" => CullFlag::Pick,
            "X" => CullFlag::Reject,
            _ => CullFlag::Unflagged,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridFilter {
    #[default]
    All,
    Picks,
    Rated,
    Unflagged,
    Rejected,
}

impl GridFilter {
    pub const ALL: [GridFilter; 5] = [
        GridFilter::All,
        GridFilter::Picks,
        GridFilter::Rated,
        GridFilter::Unflagged,
        GridFilter::Rejected,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GridFilter::All => "All",
            GridFilter::Picks => "Picks",
            GridFilter::Rated => "Rated ★",
            GridFilter::Unflagged => "Unflagged",
            GridFilter::Rejected => "Rejected",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PhotoMeta {
    pub flag: CullFlag,
    pub rating: u8, // 0..=5
    pub width: u32,
    pub height: u32,
    pub camera: Option<String>,
    pub date_taken: Option<String>,
    pub tags: Vec<String>,
}

impl PhotoMeta {
    pub fn aspect_ratio(&self) -> f32 {
        if self.width > 0 && self.height > 0 {
            (self.width as f32 / self.height as f32).clamp(0.45, 2.6)
        } else {
            1.5 // Default 3:2 aspect ratio until dimensions are known
        }
    }

    pub fn matches_filter(
        &self,
        filter: GridFilter,
        camera_filter: Option<&str>,
        tag_filter: Option<&str>,
        search_query: &str,
        path: &Path,
    ) -> bool {
        let flag_ok = match filter {
            GridFilter::All => true,
            GridFilter::Picks => self.flag == CullFlag::Pick,
            GridFilter::Rated => self.rating > 0,
            GridFilter::Unflagged => self.flag == CullFlag::Unflagged,
            GridFilter::Rejected => self.flag == CullFlag::Reject,
        };
        if !flag_ok {
            return false;
        }
        if let Some(cam) = camera_filter {
            if self.camera.as_deref() != Some(cam) {
                return false;
            }
        }
        if let Some(tag) = tag_filter {
            let tl = tag.to_ascii_lowercase();
            if !self.tags.iter().any(|t| t.to_ascii_lowercase() == tl) {
                return false;
            }
        }
        let q = search_query.trim().to_ascii_lowercase();
        if !q.is_empty() {
            let fname_match = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().contains(&q));
            let tag_match = self
                .tags
                .iter()
                .any(|t| t.to_ascii_lowercase().contains(&q));
            let cam_match = self
                .camera
                .as_deref()
                .is_some_and(|c| c.to_ascii_lowercase().contains(&q));
            if !(fname_match || tag_match || cam_match) {
                return false;
            }
        }
        true
    }
}

#[derive(Debug, Default)]
pub struct LibraryIndex {
    entries: HashMap<PathBuf, PhotoMeta>,
    index_path: PathBuf,
}

impl LibraryIndex {
    pub fn load() -> Self {
        let index_path = data_dir().join("library_index.tsv");
        let mut entries = HashMap::new();

        if let Ok(text) = fs::read_to_string(&index_path) {
            for line in text.lines() {
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let cols: Vec<&str> = line.split('\t').collect();
                if cols.len() < 7 {
                    continue;
                }
                let path = PathBuf::from(unescape_field(cols[0]));
                let flag = CullFlag::from_code(cols[1]);
                let rating = cols[2].parse::<u8>().unwrap_or(0).min(5);
                let width = cols[3].parse::<u32>().unwrap_or(0);
                let height = cols[4].parse::<u32>().unwrap_or(0);
                let camera = if cols[5].is_empty() {
                    None
                } else {
                    Some(normalize_camera_name(&unescape_field(cols[5])))
                };
                let date_taken = if cols[6].is_empty() {
                    None
                } else {
                    Some(unescape_field(cols[6]))
                };
                let tags = if cols.len() >= 8 && !cols[7].is_empty() {
                    unescape_field(cols[7])
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                } else {
                    Vec::new()
                };
                entries.insert(
                    path,
                    PhotoMeta {
                        flag,
                        rating,
                        width,
                        height,
                        camera,
                        date_taken,
                        tags,
                    },
                );
            }
        }

        Self {
            entries,
            index_path,
        }
    }

    pub fn get(&self, path: &Path) -> PhotoMeta {
        self.entries.get(path).cloned().unwrap_or_default()
    }

    pub fn set_flag(&mut self, path: &Path, flag: CullFlag) {
        let entry = self.entries.entry(path.to_path_buf()).or_default();
        if entry.flag != flag {
            entry.flag = flag;
            self.save();
        }
    }

    pub fn set_rating(&mut self, path: &Path, rating: u8) {
        let clamped = rating.min(5);
        let entry = self.entries.entry(path.to_path_buf()).or_default();
        if entry.rating != clamped {
            entry.rating = clamped;
            self.save();
        }
    }

    /// Return all tags ever used in the library along with their photo count,
    /// sorted by most-used first, then alphabetically.
    pub fn all_tag_counts(&self) -> Vec<(String, usize)> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for meta in self.entries.values() {
            for t in &meta.tags {
                *counts.entry(t.clone()).or_insert(0) += 1;
            }
        }
        let mut list: Vec<(String, usize)> = counts.into_iter().collect();
        list.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()))
        });
        list
    }

    /// Resolve a user-entered tag against existing library tags so near-duplicates
    /// like `clouds`, `Clouds`, and `Cloud` collapse into a single canonical tag.
    pub fn canonicalize_tag(&self, raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let query_lower = trimmed.to_ascii_lowercase();
        let query_stem = tag_stem(&query_lower);

        let vocab = self.all_tag_counts();

        // 1. Exact case-insensitive match -> reuse existing canonical casing
        if let Some((existing, _)) = vocab
            .iter()
            .find(|(t, _)| t.to_ascii_lowercase() == query_lower)
        {
            return Some(existing.clone());
        }

        // 2. Singular/plural stem match (e.g. "Cloud" <-> "clouds", "city" <-> "cities")
        if let Some((existing, _)) = vocab
            .iter()
            .find(|(t, _)| tag_stem(&t.to_ascii_lowercase()) == query_stem)
        {
            return Some(existing.clone());
        }

        Some(trimmed.to_string())
    }

    /// Suggest existing tags matching the partial token currently being typed,
    /// catching prefix, substring, singular/plural stem, and 1-typo near matches.
    pub fn suggest_tags(&self, query: &str, exclude: &[String]) -> Vec<(String, usize)> {
        let q = query.trim().to_ascii_lowercase();
        let q_stem = tag_stem(&q);
        let vocab = self.all_tag_counts();

        let is_excluded = |candidate: &str| -> bool {
            let cl = candidate.to_ascii_lowercase();
            let cs = tag_stem(&cl);
            exclude.iter().any(|e| {
                let el = e.to_ascii_lowercase();
                el == cl || tag_stem(&el) == cs
            })
        };

        if q.is_empty() {
            // Show top recent/popular tags when the input is empty
            return vocab
                .into_iter()
                .filter(|(t, _)| !is_excluded(t))
                .take(6)
                .collect();
        }

        let mut scored: Vec<(u8, usize, String)> = Vec::new();
        for (tag, count) in vocab {
            if is_excluded(&tag) {
                continue;
            }
            let tl = tag.to_ascii_lowercase();
            let ts = tag_stem(&tl);

            let rank = if tl == q || ts == q_stem {
                0 // Exact / singular-plural match
            } else if tl.starts_with(&q) || ts.starts_with(&q_stem) {
                1 // Prefix match
            } else if tl.contains(&q) {
                2 // Substring match
            } else if q.len() >= 3 && levenshtein(&tl, &q) <= 1 {
                3 // 1-character typo match
            } else if q_stem.len() >= 3 && levenshtein(&ts, &q_stem) <= 1 {
                4 // 1-character stem typo match
            } else {
                continue;
            };

            scored.push((rank, count, tag));
        }

        scored.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.to_ascii_lowercase().cmp(&b.2.to_ascii_lowercase()))
        });

        scored
            .into_iter()
            .take(6)
            .map(|(_, count, tag)| (tag, count))
            .collect()
    }

    pub fn add_tags(&mut self, path: &Path, raw_tags: &[String]) -> bool {
        let canonical: Vec<String> = raw_tags
            .iter()
            .filter_map(|r| self.canonicalize_tag(r))
            .collect();
        if canonical.is_empty() {
            return false;
        }
        let entry = self.entries.entry(path.to_path_buf()).or_default();
        let mut changed = false;
        for tag in canonical {
            let tl = tag.to_ascii_lowercase();
            let ts = tag_stem(&tl);
            let already = entry.tags.iter().any(|existing| {
                let el = existing.to_ascii_lowercase();
                el == tl || tag_stem(&el) == ts
            });
            if !already {
                entry.tags.push(tag);
                changed = true;
            }
        }
        if changed {
            self.save();
        }
        changed
    }

    pub fn remove_tag(&mut self, path: &Path, tag: &str) -> bool {
        let Some(entry) = self.entries.get_mut(path) else {
            return false;
        };
        let before = entry.tags.len();
        entry.tags.retain(|t| t != tag);
        if entry.tags.len() != before {
            self.save();
            true
        } else {
            false
        }
    }

    pub fn merge_xmp_tags(&mut self, path: &Path, xmp_tags: &[String]) {
        let _ = self.add_tags(path, xmp_tags);
    }

    pub fn remove_entry(&mut self, path: &Path) {
        if self.entries.remove(path).is_some() {
            self.save();
        }
    }

    pub fn update_photo_info(
        &mut self,
        path: &Path,
        width: u32,
        height: u32,
        camera: Option<String>,
        date_taken: Option<String>,
    ) {
        let entry = self.entries.entry(path.to_path_buf()).or_default();
        let mut changed = false;
        if width > 0 && height > 0 && (entry.width != width || entry.height != height) {
            entry.width = width;
            entry.height = height;
            changed = true;
        }
        if camera.is_some() && entry.camera != camera {
            entry.camera = camera;
            changed = true;
        }
        if date_taken.is_some() && entry.date_taken != date_taken {
            entry.date_taken = date_taken;
            changed = true;
        }
        if changed {
            self.save();
        }
    }

    pub fn save(&self) {
        if let Some(parent) = self.index_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut out = String::from("# omaphotos-index-v1\n");
        for (path, meta) in &self.entries {
            let p_str = escape_field(&path.to_string_lossy());
            let cam = meta
                .camera
                .as_deref()
                .map(escape_field)
                .unwrap_or_default();
            let date = meta
                .date_taken
                .as_deref()
                .map(escape_field)
                .unwrap_or_default();
            let tags_joined = escape_field(&meta.tags.join(","));
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                p_str,
                meta.flag.to_code(),
                meta.rating,
                meta.width,
                meta.height,
                cam,
                date,
                tags_joined
            ));
        }

        let tmp = self.index_path.with_extension("tsv.tmp");
        if fs::write(&tmp, out).is_ok() {
            let _ = fs::rename(&tmp, &self.index_path);
        }
    }
}

pub fn thumb_cache_path(photo_path: &Path, target_height: u32) -> Option<PathBuf> {
    let meta = fs::metadata(photo_path).ok()?;
    let size = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let key = format!(
        "{}|{}|{}|{}",
        photo_path.to_string_lossy(),
        size,
        mtime,
        target_height
    );
    let hash = fnv1a_64(key.as_bytes());
    let dir = cache_dir().join("thumbs");
    let _ = fs::create_dir_all(&dir);
    Some(dir.join(format!("{:016x}.jpg", hash)))
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn cache_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("omaphotos");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".cache/omaphotos");
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("omaphotos/cache");
    }
    std::env::temp_dir().join("omaphotos-cache")
}

fn data_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("omaphotos");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/omaphotos");
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("omaphotos/data");
    }
    std::env::temp_dir().join("omaphotos-data")
}

fn escape_field(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

fn unescape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn normalize_camera_name(s: &str) -> String {
    let trimmed = s.trim();
    if let Some(rest) = trimmed.strip_prefix("NIKON CORPORATION ") {
        if rest.to_ascii_uppercase().starts_with("NIKON") {
            return rest.to_string();
        }
    }
    trimmed.to_string()
}

/// Lightweight singular/plural normalizer for tag deduplication
/// (e.g. "clouds" -> "cloud", "cities" -> "city", "beaches" -> "beach").
pub fn tag_stem(lower: &str) -> String {
    if lower.len() > 4 && lower.ends_with("ies") {
        format!("{}y", &lower[..lower.len() - 3])
    } else if lower.len() > 4
        && (lower.ends_with("ches")
            || lower.ends_with("shes")
            || lower.ends_with("xes")
            || lower.ends_with("zes")
            || lower.ends_with("sses"))
    {
        lower[..lower.len() - 2].to_string()
    } else if lower.len() > 3 && lower.ends_with('s') && !lower.ends_with("ss") {
        lower[..lower.len() - 1].to_string()
    } else {
        lower.to_string()
    }
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0; n + 1];
    for (i, &ca) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b_chars.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1)
                .min(curr[j] + 1)
                .min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}
