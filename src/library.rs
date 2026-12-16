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
    Edited,
    Unflagged,
    Rejected,
}

impl GridFilter {
    pub const ALL: [GridFilter; 6] = [
        GridFilter::All,
        GridFilter::Picks,
        GridFilter::Rated,
        GridFilter::Edited,
        GridFilter::Unflagged,
        GridFilter::Rejected,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GridFilter::All => "All",
            GridFilter::Picks => "Picks",
            GridFilter::Rated => "Rated ★",
            GridFilter::Edited => "Edited",
            GridFilter::Unflagged => "Unflagged",
            GridFilter::Rejected => "Rejected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridSort {
    #[default]
    DateNewest,
    DateOldest,
    Filename,
    Rating,
    Camera,
}

impl GridSort {
    pub const ALL: [GridSort; 5] = [
        GridSort::DateNewest,
        GridSort::DateOldest,
        GridSort::Filename,
        GridSort::Rating,
        GridSort::Camera,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GridSort::DateNewest => "Date: Newest",
            GridSort::DateOldest => "Date: Oldest",
            GridSort::Filename => "Filename A–Z",
            GridSort::Rating => "Rating ★",
            GridSort::Camera => "Camera",
        }
    }

    pub fn is_date_sort(self) -> bool {
        matches!(self, GridSort::DateNewest | GridSort::DateOldest)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryScope {
    AllIndexed,
    Picks,
    Rated,
    Tag(String),
    Month(String), // "YYYY-MM"
}

impl LibraryScope {
    pub fn title(&self) -> String {
        match self {
            LibraryScope::AllIndexed => "Library · All Photos".to_string(),
            LibraryScope::Picks => "Library · Picks".to_string(),
            LibraryScope::Rated => "Library · Rated ★".to_string(),
            LibraryScope::Tag(t) => format!("Tag · {}", t),
            LibraryScope::Month(m) => format!("Timeline · {}", format_month_label(m)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CropAspect {
    #[default]
    Original,
    Ratio3x2,
    Ratio4x5,
    Ratio16x9,
    Ratio1x1,
}

impl CropAspect {
    pub const ALL: [CropAspect; 5] = [
        CropAspect::Original,
        CropAspect::Ratio3x2,
        CropAspect::Ratio4x5,
        CropAspect::Ratio16x9,
        CropAspect::Ratio1x1,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CropAspect::Original => "Orig",
            CropAspect::Ratio3x2 => "3:2",
            CropAspect::Ratio4x5 => "4:5",
            CropAspect::Ratio16x9 => "16:9",
            CropAspect::Ratio1x1 => "1:1",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            CropAspect::Original => "orig",
            CropAspect::Ratio3x2 => "3:2",
            CropAspect::Ratio4x5 => "4:5",
            CropAspect::Ratio16x9 => "16:9",
            CropAspect::Ratio1x1 => "1:1",
        }
    }

    pub fn from_code(s: &str) -> Self {
        match s {
            "3:2" => CropAspect::Ratio3x2,
            "4:5" => CropAspect::Ratio4x5,
            "16:9" => CropAspect::Ratio16x9,
            "1:1" => CropAspect::Ratio1x1,
            _ => CropAspect::Original,
        }
    }

    /// Target width/height aspect ratio (for portrait photos, flips 3:2/16:9 automatically if needed).
    pub fn target_ratio(self, img_w: f32, img_h: f32) -> Option<f32> {
        let is_portrait = img_h > img_w;
        match self {
            CropAspect::Original => None,
            CropAspect::Ratio3x2 => Some(if is_portrait { 2.0 / 3.0 } else { 3.0 / 2.0 }),
            CropAspect::Ratio4x5 => Some(4.0 / 5.0),
            CropAspect::Ratio16x9 => Some(if is_portrait { 9.0 / 16.0 } else { 16.0 / 9.0 }),
            CropAspect::Ratio1x1 => Some(1.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhotoEdits {
    /// Quarter turns clockwise: 0 = 0°, 1 = 90°, 2 = 180°, 3 = 270°
    pub rotate_steps: u8,
    /// Fine horizon straighten in degrees (-15.0 .. +15.0)
    pub straighten_deg: f32,
    pub crop_aspect: CropAspect,
    /// Crop zoom scale (1.0 = full frame, 0.4 = tightly cropped to 40% width/height)
    pub crop_scale: f32,
    /// Normalized crop center offset (-0.5 .. +0.5)
    pub crop_offset_x: f32,
    pub crop_offset_y: f32,
    /// Tone
    pub exposure: f32,   // -2.0 .. +2.0 EV
    pub contrast: f32,   // -1.0 .. +1.0
    pub highlights: f32, // -1.0 .. +1.0
    pub shadows: f32,    // -1.0 .. +1.0
    /// Color
    pub temperature: f32, // -1.0 .. +1.0
    pub tint: f32,        // -1.0 .. +1.0
    pub saturation: f32,  // -1.0 .. +1.0
    /// 3-point Tone Curve
    pub curve_shadows: f32,    // -0.5 .. +0.5
    pub curve_midtones: f32,   // -0.5 .. +0.5
    pub curve_highlights: f32, // -0.5 .. +0.5
    /// Radial Vignette (-1.0 darken .. +1.0 lighten)
    pub vignette: f32,
}

impl Default for PhotoEdits {
    fn default() -> Self {
        Self {
            rotate_steps: 0,
            straighten_deg: 0.0,
            crop_aspect: CropAspect::Original,
            crop_scale: 1.0,
            crop_offset_x: 0.0,
            crop_offset_y: 0.0,
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            temperature: 0.0,
            tint: 0.0,
            saturation: 0.0,
            curve_shadows: 0.0,
            curve_midtones: 0.0,
            curve_highlights: 0.0,
            vignette: 0.0,
        }
    }
}

impl PhotoEdits {
    pub fn is_default(&self) -> bool {
        self.rotate_steps % 4 == 0
            && self.straighten_deg.abs() < 0.01
            && self.crop_aspect == CropAspect::Original
            && (self.crop_scale - 1.0).abs() < 0.005
            && self.crop_offset_x.abs() < 0.005
            && self.crop_offset_y.abs() < 0.005
            && self.exposure.abs() < 0.005
            && self.contrast.abs() < 0.005
            && self.highlights.abs() < 0.005
            && self.shadows.abs() < 0.005
            && self.temperature.abs() < 0.005
            && self.tint.abs() < 0.005
            && self.saturation.abs() < 0.005
            && self.curve_shadows.abs() < 0.005
            && self.curve_midtones.abs() < 0.005
            && self.curve_highlights.abs() < 0.005
            && self.vignette.abs() < 0.005
    }

    /// Compute the normalized crop rectangle `[x, y, w, h]` in `0.0..=1.0` image UV space
    /// for an image with display dimensions `(img_w, img_h)`.
    pub fn normalized_crop_rect(&self, img_w: f32, img_h: f32) -> [f32; 4] {
        let img_ar = (img_w / img_h.max(1.0)).max(0.1);
        let (mut w, mut h) = if let Some(target_ar) = self.crop_aspect.target_ratio(img_w, img_h) {
            if target_ar > img_ar {
                // Wider than image -> full width, trimmed height
                (1.0_f32, (img_ar / target_ar).clamp(0.1, 1.0))
            } else {
                // Taller than image -> full height, trimmed width
                ((target_ar / img_ar).clamp(0.1, 1.0), 1.0_f32)
            }
        } else {
            (1.0_f32, 1.0_f32)
        };

        let scale = self.crop_scale.clamp(0.35, 1.0);
        w *= scale;
        h *= scale;

        let max_dx = ((1.0 - w) * 0.5).max(0.0);
        let max_dy = ((1.0 - h) * 0.5).max(0.0);
        let cx = 0.5 + self.crop_offset_x.clamp(-0.5, 0.5) * 2.0 * max_dx;
        let cy = 0.5 + self.crop_offset_y.clamp(-0.5, 0.5) * 2.0 * max_dy;
        let x = (cx - w * 0.5).clamp(0.0, 1.0 - w);
        let y = (cy - h * 0.5).clamp(0.0, 1.0 - h);
        [x, y, w, h]
    }

    /// Compact `key=val;...` serialization for `library_index.tsv`.
    pub fn encode(&self) -> String {
        if self.is_default() {
            return String::new();
        }
        let mut parts = Vec::new();
        if self.rotate_steps % 4 != 0 {
            parts.push(format!("rot={}", self.rotate_steps % 4));
        }
        if self.straighten_deg.abs() >= 0.01 {
            parts.push(format!("str={:.2}", self.straighten_deg));
        }
        if self.crop_aspect != CropAspect::Original {
            parts.push(format!("asp={}", self.crop_aspect.code()));
        }
        if (self.crop_scale - 1.0).abs() >= 0.005 {
            parts.push(format!("csc={:.3}", self.crop_scale));
        }
        if self.crop_offset_x.abs() >= 0.005 {
            parts.push(format!("cox={:.3}", self.crop_offset_x));
        }
        if self.crop_offset_y.abs() >= 0.005 {
            parts.push(format!("coy={:.3}", self.crop_offset_y));
        }
        if self.exposure.abs() >= 0.005 {
            parts.push(format!("exp={:.3}", self.exposure));
        }
        if self.contrast.abs() >= 0.005 {
            parts.push(format!("con={:.3}", self.contrast));
        }
        if self.highlights.abs() >= 0.005 {
            parts.push(format!("hi={:.3}", self.highlights));
        }
        if self.shadows.abs() >= 0.005 {
            parts.push(format!("sh={:.3}", self.shadows));
        }
        if self.temperature.abs() >= 0.005 {
            parts.push(format!("tmp={:.3}", self.temperature));
        }
        if self.tint.abs() >= 0.005 {
            parts.push(format!("tnt={:.3}", self.tint));
        }
        if self.saturation.abs() >= 0.005 {
            parts.push(format!("sat={:.3}", self.saturation));
        }
        if self.curve_shadows.abs() >= 0.005 {
            parts.push(format!("cs={:.3}", self.curve_shadows));
        }
        if self.curve_midtones.abs() >= 0.005 {
            parts.push(format!("cm={:.3}", self.curve_midtones));
        }
        if self.curve_highlights.abs() >= 0.005 {
            parts.push(format!("ch={:.3}", self.curve_highlights));
        }
        if self.vignette.abs() >= 0.005 {
            parts.push(format!("vig={:.3}", self.vignette));
        }
        parts.join(";")
    }

    pub fn decode(s: &str) -> Self {
        let mut e = Self::default();
        for pair in s.split(';') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            match k {
                "rot" => e.rotate_steps = v.parse::<u8>().unwrap_or(0) % 4,
                "str" => e.straighten_deg = v.parse::<f32>().unwrap_or(0.0).clamp(-15.0, 15.0),
                "asp" => e.crop_aspect = CropAspect::from_code(v),
                "csc" => e.crop_scale = v.parse::<f32>().unwrap_or(1.0).clamp(0.35, 1.0),
                "cox" => e.crop_offset_x = v.parse::<f32>().unwrap_or(0.0).clamp(-0.5, 0.5),
                "coy" => e.crop_offset_y = v.parse::<f32>().unwrap_or(0.0).clamp(-0.5, 0.5),
                "exp" => e.exposure = v.parse::<f32>().unwrap_or(0.0).clamp(-2.0, 2.0),
                "con" => e.contrast = v.parse::<f32>().unwrap_or(0.0).clamp(-1.0, 1.0),
                "hi" => e.highlights = v.parse::<f32>().unwrap_or(0.0).clamp(-1.0, 1.0),
                "sh" => e.shadows = v.parse::<f32>().unwrap_or(0.0).clamp(-1.0, 1.0),
                "tmp" => e.temperature = v.parse::<f32>().unwrap_or(0.0).clamp(-1.0, 1.0),
                "tnt" => e.tint = v.parse::<f32>().unwrap_or(0.0).clamp(-1.0, 1.0),
                "sat" => e.saturation = v.parse::<f32>().unwrap_or(0.0).clamp(-1.0, 1.0),
                "cs" => e.curve_shadows = v.parse::<f32>().unwrap_or(0.0).clamp(-0.5, 0.5),
                "cm" => e.curve_midtones = v.parse::<f32>().unwrap_or(0.0).clamp(-0.5, 0.5),
                "ch" => e.curve_highlights = v.parse::<f32>().unwrap_or(0.0).clamp(-0.5, 0.5),
                "vig" => e.vignette = v.parse::<f32>().unwrap_or(0.0).clamp(-1.0, 1.0),
                _ => {}
            }
        }
        e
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
    pub edits: PhotoEdits,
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
            GridFilter::Edited => !self.edits.is_default(),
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
                let edits = if cols.len() >= 9 && !cols[8].is_empty() {
                    PhotoEdits::decode(&unescape_field(cols[8]))
                } else {
                    PhotoEdits::default()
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
                        edits,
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

    pub fn set_edits(&mut self, path: &Path, edits: PhotoEdits) {
        let entry = self.entries.entry(path.to_path_buf()).or_default();
        if entry.edits != edits {
            entry.edits = edits;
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
            let edits_encoded = escape_field(&meta.edits.encode());
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                p_str,
                meta.flag.to_code(),
                meta.rating,
                meta.width,
                meta.height,
                cam,
                date,
                tags_joined,
                edits_encoded
            ));
        }

        let tmp = self.index_path.with_extension("tsv.tmp");
        if fs::write(&tmp, out).is_ok() {
            let _ = fs::rename(&tmp, &self.index_path);
        }
    }

    pub fn total_count(&self) -> usize {
        self.entries.len()
    }

    pub fn picks_count(&self) -> usize {
        self.entries
            .values()
            .filter(|m| m.flag == CullFlag::Pick)
            .count()
    }

    pub fn rated_count(&self) -> usize {
        self.entries.values().filter(|m| m.rating > 0).count()
    }

    /// Return all `(YYYY-MM, count)` buckets present in the library index, sorted newest first.
    pub fn timeline_months(&self) -> Vec<(String, usize)> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for meta in self.entries.values() {
            if let Some(m) = date_month_key(meta.date_taken.as_deref()) {
                *counts.entry(m).or_insert(0) += 1;
            }
        }
        let mut list: Vec<(String, usize)> = counts.into_iter().collect();
        list.sort_by(|a, b| b.0.cmp(&a.0));
        list
    }

    /// Return all indexed photo paths matching a cross-folder LibraryScope that still exist on disk.
    pub fn query_scope(&self, scope: &LibraryScope) -> Vec<PathBuf> {
        let mut results: Vec<PathBuf> = self
            .entries
            .iter()
            .filter(|(path, meta)| {
                let matches = match scope {
                    LibraryScope::AllIndexed => true,
                    LibraryScope::Picks => meta.flag == CullFlag::Pick,
                    LibraryScope::Rated => meta.rating > 0,
                    LibraryScope::Tag(tag) => {
                        let tl = tag.to_ascii_lowercase();
                        meta.tags.iter().any(|t| t.to_ascii_lowercase() == tl)
                    }
                    LibraryScope::Month(ym) => {
                        date_month_key(meta.date_taken.as_deref()).as_deref() == Some(ym.as_str())
                    }
                };
                matches && path.exists()
            })
            .map(|(p, _)| p.clone())
            .collect();

        results.sort_by(|a, b| {
            let a_key = a.to_string_lossy().to_ascii_lowercase();
            let b_key = b.to_string_lossy().to_ascii_lowercase();
            a_key.cmp(&b_key)
        });
        results
    }
}

/// Extract normalized `"YYYY-MM-DD"` calendar day key from an EXIF date string
/// (e.g. `"2026:05:25 07:08:17"` -> `Some("2026-05-25")`).
pub fn date_day_key(date_taken: Option<&str>) -> Option<String> {
    let raw = date_taken?.trim();
    if raw.len() < 10 {
        return None;
    }
    let prefix = &raw[..10];
    let bytes = prefix.as_bytes();
    if bytes.len() == 10
        && bytes[0..4].iter().all(|b| b.is_ascii_digit())
        && (bytes[4] == b':' || bytes[4] == b'-')
        && bytes[5..7].iter().all(|b| b.is_ascii_digit())
        && (bytes[7] == b':' || bytes[7] == b'-')
        && bytes[8..10].iter().all(|b| b.is_ascii_digit())
    {
        Some(format!("{}-{}-{}", &prefix[0..4], &prefix[5..7], &prefix[8..10]))
    } else {
        None
    }
}

/// Extract `"YYYY-MM"` month key from an EXIF date string.
pub fn date_month_key(date_taken: Option<&str>) -> Option<String> {
    let day = date_day_key(date_taken)?;
    Some(day[..7].to_string())
}

/// Extract sortable timestamp key `"YYYY-MM-DD HH:MM:SS"` from an EXIF date string.
pub fn date_sort_key(date_taken: Option<&str>) -> Option<String> {
    let raw = date_taken?.trim();
    let day = date_day_key(Some(raw))?;
    if raw.len() >= 19 {
        Some(format!("{} {}", day, &raw[11..19]))
    } else {
        Some(format!("{} 00:00:00", day))
    }
}

fn month_name(mm: &str) -> &'static str {
    match mm {
        "01" => "January",
        "02" => "February",
        "03" => "March",
        "04" => "April",
        "05" => "May",
        "06" => "June",
        "07" => "July",
        "08" => "August",
        "09" => "September",
        "10" => "October",
        "11" => "November",
        "12" => "December",
        _ => "Unknown",
    }
}

/// Format `"2026-05-25"` -> `"May 25, 2026"`.
pub fn format_day_label(day_key: &str) -> String {
    if day_key.len() == 10 {
        let year = &day_key[0..4];
        let month = month_name(&day_key[5..7]);
        let day: u32 = day_key[8..10].parse().unwrap_or(0);
        if day > 0 {
            return format!("{} {}, {}", month, day, year);
        }
    }
    day_key.to_string()
}

/// Format `"2026-05"` -> `"May 2026"`.
pub fn format_month_label(month_key: &str) -> String {
    if month_key.len() == 7 {
        let year = &month_key[0..4];
        let month = month_name(&month_key[5..7]);
        return format!("{} {}", month, year);
    }
    month_key.to_string()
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
