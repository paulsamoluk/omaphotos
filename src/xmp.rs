use std::fs;
use std::path::{Path, PathBuf};

use crate::library::CullFlag;

/// Standard Adobe/Lightroom sidecar path: `photo.jpg` -> `photo.xmp`.
pub fn standard_xmp_path(photo_path: &Path) -> PathBuf {
    photo_path.with_extension("xmp")
}

/// Alternate Darktable sidecar path: `photo.jpg` -> `photo.jpg.xmp`.
fn alternate_xmp_path(photo_path: &Path) -> PathBuf {
    let mut os = photo_path.as_os_str().to_os_string();
    os.push(".xmp");
    PathBuf::from(os)
}

#[derive(Debug, Clone, Default)]
pub struct XmpMetadata {
    pub flag: Option<CullFlag>,
    pub rating: Option<u8>,
    pub tags: Vec<String>,
}

/// Read standard `xmp:Rating` and `digiKam:PickLabel` from an existing `.xmp` sidecar.
pub fn read_xmp_sidecar(photo_path: &Path) -> Option<XmpMetadata> {
    let path = if standard_xmp_path(photo_path).exists() {
        standard_xmp_path(photo_path)
    } else if alternate_xmp_path(photo_path).exists() {
        alternate_xmp_path(photo_path)
    } else {
        return None;
    };

    let content = fs::read_to_string(path).ok()?;
    let mut meta = XmpMetadata::default();

    if let Some(raw_rating) = extract_xmp_value(&content, "xmp:Rating") {
        if let Ok(v) = raw_rating.trim().parse::<i32>() {
            if v < 0 {
                // Lightroom / Adobe convention: Rating="-1" indicates Rejected
                meta.flag = Some(CullFlag::Reject);
                meta.rating = Some(0);
            } else {
                meta.rating = Some((v as u8).min(5));
            }
        }
    }

    if let Some(raw_pick) = extract_xmp_value(&content, "digiKam:PickLabel") {
        if let Ok(v) = raw_pick.trim().parse::<u32>() {
            match v {
                1 => meta.flag = Some(CullFlag::Reject),
                3 => meta.flag = Some(CullFlag::Pick),
                0 => {
                    if meta.flag.is_none() {
                        meta.flag = Some(CullFlag::Unflagged);
                    }
                }
                _ => {}
            }
        }
    }

    meta.tags = extract_dc_subject(&content);

    if meta.flag.is_some() || meta.rating.is_some() || !meta.tags.is_empty() {
        Some(meta)
    } else {
        None
    }
}

/// Write or update a standard `.xmp` sidecar next to the photo atomically.
/// Preserves existing XMP tags if a sidecar already exists.
pub fn write_xmp_sidecar(
    photo_path: &Path,
    flag: CullFlag,
    rating: u8,
    tags: &[String],
) -> Result<(), String> {
    let xmp_path = standard_xmp_path(photo_path);
    let pick_label = match flag {
        CullFlag::Unflagged => 0,
        CullFlag::Reject => 1,
        CullFlag::Pick => 3,
    };
    let rating_val: i32 = if flag == CullFlag::Reject && rating == 0 {
        -1
    } else {
        rating.min(5) as i32
    };

    let xml = if let Ok(existing) = fs::read_to_string(&xmp_path) {
        update_existing_xmp(&existing, rating_val, pick_label, tags)
    } else {
        build_fresh_xmp(rating_val, pick_label, tags)
    };

    let tmp_path = xmp_path.with_extension("xmp.tmp");
    fs::write(&tmp_path, xml).map_err(|e| format!("Failed to write XMP temp file: {}", e))?;
    fs::rename(&tmp_path, &xmp_path)
        .map_err(|e| format!("Failed to commit XMP sidecar: {}", e))?;
    Ok(())
}

fn build_dc_subject_block(tags: &[String]) -> String {
    if tags.is_empty() {
        return String::new();
    }
    let mut block = String::from("   <dc:subject>\n    <rdf:Bag>\n");
    for t in tags {
        block.push_str(&format!("     <rdf:li>{}</rdf:li>\n", xml_escape(t)));
    }
    block.push_str("    </rdf:Bag>\n   </dc:subject>\n");
    block
}

fn build_fresh_xmp(rating: i32, pick_label: u32, tags: &[String]) -> String {
    let subject_block = build_dc_subject_block(tags);
    if subject_block.is_empty() {
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Omaphotos">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:digiKam="http://www.digikam.org/ns/1.0/"
    xmlns:dc="http://purl.org/dc/elements/1.1/"
    xmp:Rating="{rating}"
    digiKam:PickLabel="{pick_label}"/>
 </rdf:RDF>
</x:xmpmeta>
"#
        )
    } else {
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Omaphotos">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:digiKam="http://www.digikam.org/ns/1.0/"
    xmlns:dc="http://purl.org/dc/elements/1.1/"
    xmp:Rating="{rating}"
    digiKam:PickLabel="{pick_label}">
{subject_block}  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#
        )
    }
}

fn update_existing_xmp(existing: &str, rating: i32, pick_label: u32, tags: &[String]) -> String {
    let mut out = existing.to_string();

    out = upsert_xmp_attr(
        &out,
        "xmp:Rating",
        &rating.to_string(),
        Some(("xmlns:xmp", "http://ns.adobe.com/xap/1.0/")),
    );
    out = upsert_xmp_attr(
        &out,
        "digiKam:PickLabel",
        &pick_label.to_string(),
        Some(("xmlns:digiKam", "http://www.digikam.org/ns/1.0/")),
    );
    out = upsert_dc_subject(&out, tags);

    out
}

fn upsert_dc_subject(xml: &str, tags: &[String]) -> String {
    let block = build_dc_subject_block(tags);

    // Replace existing <dc:subject>...</dc:subject>
    if let (Some(start), Some(end_tag)) = (xml.find("<dc:subject>"), xml.find("</dc:subject>")) {
        let end = end_tag + "</dc:subject>".len();
        let mut updated = String::with_capacity(xml.len() + block.len());
        updated.push_str(&xml[..start]);
        updated.push_str(block.trim_end_matches('\n'));
        updated.push_str(&xml[end..]);
        return updated;
    }

    if block.is_empty() {
        return xml.to_string();
    }

    // Ensure xmlns:dc is declared
    let mut out = xml.to_string();
    if !out.contains("xmlns:dc") {
        if let Some(desc_pos) = out.find("<rdf:Description") {
            let insert_at = desc_pos + "<rdf:Description".len();
            out.insert_str(
                insert_at,
                "\n    xmlns:dc=\"http://purl.org/dc/elements/1.1/\"",
            );
        }
    }

    // Insert before </rdf:Description> or expand self-closing <rdf:Description ... />
    if let Some(close_pos) = out.find("</rdf:Description>") {
        out.insert_str(close_pos, &block);
        return out;
    }

    if let Some(desc_start) = out.find("<rdf:Description") {
        if let Some(rel_self_close) = out[desc_start..].find("/>") {
            let sc_pos = desc_start + rel_self_close;
            let replacement = format!(">\n{}  </rdf:Description>", block);
            out.replace_range(sc_pos..sc_pos + 2, &replacement);
            return out;
        }
    }

    out
}

fn extract_dc_subject(xml: &str) -> Vec<String> {
    let Some(start) = xml.find("<dc:subject>") else {
        return Vec::new();
    };
    let Some(rel_end) = xml[start..].find("</dc:subject>") else {
        return Vec::new();
    };
    let slice = &xml[start..start + rel_end];
    let mut tags = Vec::new();
    let mut rest = slice;
    while let Some(li_start) = rest.find("<rdf:li>") {
        let after = &rest[li_start + "<rdf:li>".len()..];
        let Some(li_end) = after.find("</rdf:li>") else {
            break;
        };
        let raw = xml_unescape(after[..li_end].trim());
        if !raw.is_empty() {
            tags.push(raw);
        }
        rest = &after[li_end + "</rdf:li>".len()..];
    }
    tags
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

fn upsert_xmp_attr(
    xml: &str,
    attr: &str,
    value: &str,
    ns_decl: Option<(&str, &str)>,
) -> String {
    // 1. Replace attribute form: attr="..."
    let needle = format!("{}=\"", attr);
    if let Some(start) = xml.find(&needle) {
        let val_start = start + needle.len();
        if let Some(rel_end) = xml[val_start..].find('"') {
            let mut updated = String::with_capacity(xml.len() + 16);
            updated.push_str(&xml[..val_start]);
            updated.push_str(value);
            updated.push_str(&xml[val_start + rel_end..]);
            return updated;
        }
    }

    // 2. Replace element form: <attr>...</attr>
    let open_tag = format!("<{}>", attr);
    let close_tag = format!("</{}>", attr);
    if let Some(start) = xml.find(&open_tag) {
        let val_start = start + open_tag.len();
        if let Some(rel_end) = xml[val_start..].find(&close_tag) {
            let mut updated = String::with_capacity(xml.len() + 16);
            updated.push_str(&xml[..val_start]);
            updated.push_str(value);
            updated.push_str(&xml[val_start + rel_end..]);
            return updated;
        }
    }

    // 3. Insert attribute into `<rdf:Description` opening tag
    if let Some(desc_pos) = xml.find("<rdf:Description") {
        let insert_at = desc_pos + "<rdf:Description".len();
        let mut insert_str = String::new();
        if let Some((ns_key, ns_uri)) = ns_decl {
            if !xml.contains(ns_key) {
                insert_str.push_str(&format!("\n    {}=\"{}\"", ns_key, ns_uri));
            }
        }
        insert_str.push_str(&format!("\n    {}=\"{}\"", attr, value));

        let mut updated = String::with_capacity(xml.len() + insert_str.len());
        updated.push_str(&xml[..insert_at]);
        updated.push_str(&insert_str);
        updated.push_str(&xml[insert_at..]);
        return updated;
    }

    build_fresh_xmp(
        value.parse::<i32>().unwrap_or(0),
        if attr == "digiKam:PickLabel" {
            value.parse::<u32>().unwrap_or(0)
        } else {
            0
        },
        &[],
    )
}

fn extract_xmp_value<'a>(xml: &'a str, key: &str) -> Option<&'a str> {
    // Attribute form: key="value"
    let attr_needle = format!("{}=\"", key);
    if let Some(idx) = xml.find(&attr_needle) {
        let start = idx + attr_needle.len();
        if let Some(end) = xml[start..].find('"') {
            return Some(&xml[start..start + end]);
        }
    }
    // Element form: <key>value</key>
    let open = format!("<{}>", key);
    let close = format!("</{}>", key);
    if let Some(idx) = xml.find(&open) {
        let start = idx + open.len();
        if let Some(end) = xml[start..].find(&close) {
            return Some(&xml[start..start + end]);
        }
    }
    None
}
