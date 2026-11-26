//! EXIF comparison between a DNG and its same-named JPG.
//!
//! "Same EXIF" means: it is the same capture. We compare a curated set of
//! capture-defining fields, tolerate a configurable time offset, and require the
//! capture time and camera model to be present and equal on both sides.

use exif::{In, Reader, Tag, Value};
use serde::Serialize;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldCmp {
    pub name: String,
    pub dng: Option<String>,
    pub jpg: Option<String>,
    pub status: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExifCompare {
    #[serde(rename = "match")]
    pub is_match: bool,
    pub matched: u32,
    pub compared: u32,
    pub model: Option<String>,
    pub shot_at: Option<String>,
    pub fields: Vec<FieldCmp>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    DateTime,
    Text,
    Number,
}

struct Spec {
    name: &'static str,
    tag: Tag,
    kind: Kind,
    required: bool,
}

const SPECS: &[Spec] = &[
    Spec { name: "拍摄时间", tag: Tag::DateTimeOriginal, kind: Kind::DateTime, required: true },
    Spec { name: "次秒时间", tag: Tag::SubSecTimeOriginal, kind: Kind::Text, required: false },
    Spec { name: "相机厂商", tag: Tag::Make, kind: Kind::Text, required: false },
    Spec { name: "相机型号", tag: Tag::Model, kind: Kind::Text, required: true },
    Spec { name: "镜头", tag: Tag::LensModel, kind: Kind::Text, required: false },
    Spec { name: "曝光时间", tag: Tag::ExposureTime, kind: Kind::Number, required: false },
    Spec { name: "光圈", tag: Tag::FNumber, kind: Kind::Number, required: false },
    Spec { name: "ISO", tag: Tag::PhotographicSensitivity, kind: Kind::Number, required: false },
    Spec { name: "焦距", tag: Tag::FocalLength, kind: Kind::Number, required: false },
    Spec { name: "等效焦距", tag: Tag::FocalLengthIn35mmFilm, kind: Kind::Number, required: false },
];

fn read_exif(path: &Path) -> Result<exif::Exif, String> {
    let file = File::open(path).map_err(|e| format!("无法打开文件：{e}"))?;
    let mut reader = BufReader::new(file);
    Reader::new()
        .read_from_container(&mut reader)
        .map_err(|e| format!("读取 EXIF 失败：{e}"))
}

fn find<'a>(exif: &'a exif::Exif, tag: Tag) -> Option<&'a exif::Field> {
    // Prefer the primary IFD, fall back to any IFD that carries the tag.
    exif.get_field(tag, In::PRIMARY)
        .or_else(|| exif.fields().find(|f| f.tag == tag))
}

fn display(field: &exif::Field, exif: &exif::Exif) -> String {
    match &field.value {
        Value::Ascii(_) => {
            let raw = field.display_value().to_string();
            raw.trim().trim_matches('"').to_string()
        }
        _ => field.display_value().with_unit(exif).to_string(),
    }
}

fn numeric(field: &exif::Field) -> Option<f64> {
    // Some writers (and some cameras) encode RATIONAL values as a pair of
    // LONG/SHORT components; treat a two-element integer array as a fraction.
    match &field.value {
        Value::Rational(v) => v.first().map(|r| r.to_f64()),
        Value::SRational(v) => v.first().map(|r| r.to_f64()),
        Value::Short(v) => pair_or_one_u64(v.iter().map(|x| *x as f64)),
        Value::Long(v) => pair_or_one_u64(v.iter().map(|x| *x as f64)),
        Value::SShort(v) => pair_or_one_u64(v.iter().map(|x| *x as f64)),
        Value::SLong(v) => pair_or_one_u64(v.iter().map(|x| *x as f64)),
        Value::Byte(v) => pair_or_one_u64(v.iter().map(|x| *x as f64)),
        Value::Float(v) => v.first().map(|x| *x as f64),
        Value::Double(v) => v.first().copied(),
        _ => None,
    }
}

fn pair_or_one_u64(mut it: impl Iterator<Item = f64>) -> Option<f64> {
    let first = it.next()?;
    let second = it.next();
    match second {
        Some(d) if d != 0.0 => Some(first / d),
        _ => Some(first),
    }
}

fn display_number(name: &str, v: f64) -> String {
    match name {
        "曝光时间" => {
            if v > 0.0 && v < 1.0 {
                format!("1/{}", (1.0 / v).round() as i64)
            } else if v >= 1.0 {
                format!("{} s", trim_zeros(v))
            } else {
                format!("{v}")
            }
        }
        "光圈" => format!("f/{}", trim_zeros(v)),
        "焦距" | "等效焦距" => format!("{} mm", trim_zeros(v)),
        "ISO" => format!("{}", v.round() as i64),
        _ => trim_zeros(v),
    }
}

fn trim_zeros(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s.is_empty() {
        "0".to_string()
    } else {
        s
    }
}

fn text(field: &exif::Field) -> Option<String> {
    match &field.value {
        Value::Ascii(chunks) => {
            let bytes = chunks.first()?;
            Some(
                String::from_utf8_lossy(bytes)
                    .trim_end_matches('\0')
                    .trim()
                    .to_string(),
            )
        }
        _ => Some(field.display_value().to_string()),
    }
}

/// Parse `YYYY:MM:DD HH:MM:SS` (optionally with sub-second / offset suffix).
fn parse_datetime(s: &str) -> Option<i64> {
    let s = s.trim();
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = std::str::from_utf8(&b[range]).ok()?;
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        part.parse::<i64>().ok()
    };
    if b[4] != b':' && b[4] != b'-' {
        return None;
    }
    let year = num(0..4)?;
    let month = num(5..7)?;
    let day = num(8..10)?;
    let hour = num(11..13)?;
    let min = num(14..16)?;
    let sec = num(17..19)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    // days_from_civil (Howard Hinnant)
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + hour * 3600 + min * 60 + sec)
}

fn eq_text(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn eq_number(a: f64, b: f64) -> bool {
    if a == b {
        return true;
    }
    let scale = a.abs().max(b.abs()).max(1.0);
    (a - b).abs() / scale < 1e-5
}

pub fn compare(dng: &Path, jpg: &Path, tolerance_sec: u32) -> Result<ExifCompare, String> {
    let a = read_exif(dng)?;
    let b = read_exif(jpg)?;

    let mut fields = Vec::new();
    let mut matched = 0u32;
    let mut compared = 0u32;
    let mut differ = false;
    let mut required_ok = true;
    let mut required_seen = 0;

    for spec in SPECS {
        let fa = find(&a, spec.tag);
        let fb = find(&b, spec.tag);
        let show = |field: Option<&exif::Field>, exif: &exif::Exif| -> Option<String> {
            let field = field?;
            if spec.kind == Kind::Number {
                if let Some(v) = numeric(field) {
                    return Some(display_number(spec.name, v));
                }
            }
            Some(display(field, exif))
        };
        let da = show(fa, &a);
        let db = show(fb, &b);

        let status;
        match (fa, fb) {
            (Some(fa), Some(fb)) => {
                compared += 1;
                let same = match spec.kind {
                    Kind::DateTime => {
                        let ta = text(fa).as_deref().and_then(parse_datetime);
                        let tb = text(fb).as_deref().and_then(parse_datetime);
                        match (ta, tb) {
                            (Some(x), Some(y)) => (x - y).abs() <= tolerance_sec as i64,
                            _ => text(fa).map(|v| eq_text(&v, &text(fb).unwrap_or_default())).unwrap_or(false),
                        }
                    }
                    Kind::Text => {
                        let ta = text(fa).unwrap_or_default();
                        let tb = text(fb).unwrap_or_default();
                        eq_text(&ta, &tb)
                    }
                    Kind::Number => match (numeric(fa), numeric(fb)) {
                        (Some(x), Some(y)) => eq_number(x, y),
                        _ => eq_text(
                            &da.clone().unwrap_or_default(),
                            &db.clone().unwrap_or_default(),
                        ),
                    },
                };
                if same {
                    matched += 1;
                    status = "match";
                } else {
                    differ = true;
                    status = "differ";
                }
                if spec.required {
                    required_seen += 1;
                    if !same {
                        required_ok = false;
                    }
                }
            }
            (Some(_), None) => status = "missing",
            (None, Some(_)) => status = "missing",
            (None, None) => status = "missing",
        }

        fields.push(FieldCmp {
            name: spec.name.to_string(),
            dng: da,
            jpg: db,
            status: status.to_string(),
        });
    }

    // Two required anchors (capture time + camera model) must both be present.
    let is_match = required_seen >= 2 && required_ok && !differ;

    let model = fields
        .iter()
        .find(|f| f.name == "相机型号")
        .and_then(|f| f.dng.clone().or_else(|| f.jpg.clone()));
    let shot_at = fields
        .iter()
        .find(|f| f.name == "拍摄时间")
        .and_then(|f| f.dng.clone().or_else(|| f.jpg.clone()));

    Ok(ExifCompare {
        is_match,
        matched,
        compared,
        model,
        shot_at,
        fields,
    })
}

/// EXIF orientation of a JPEG/DNG file (1..8), defaulting to 1.
pub fn orientation(path: &Path) -> u16 {
    let Ok(exif) = read_exif(path) else {
        return 1;
    };
    find(&exif, Tag::Orientation)
        .and_then(numeric)
        .map(|v| v as u16)
        .filter(|v| (1..=8).contains(v))
        .unwrap_or(1)
}
