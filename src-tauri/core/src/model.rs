//! Data contract shared with the webview (camelCase JSON).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dims {
    pub w: u32,
    pub h: u32,
}

impl Dims {
    pub fn new(w: u32, h: u32) -> Dims {
        Dims { w, h }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewInfo {
    pub w: u32,
    pub h: u32,
    pub format: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub id: String,
    pub stem: String,
    pub dng_path: String,
    pub dng_name: String,
    pub dng_bytes: u64,
    pub jpg_path: Option<String>,
    pub jpg_name: Option<String>,
    pub jpg_bytes: Option<u64>,
    pub raw: Dims,
    pub preview: Option<PreviewInfo>,
    pub target: Dims,
    pub action: String,
    pub skip_reason: Option<String>,
    pub warnings: Vec<String>,
    pub exif: Option<crate::exifcmp::ExifCompare>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub dng_count: usize,
    pub matched: usize,
    pub rebuild: usize,
    pub skip: usize,
    pub bytes_freed: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub folder: String,
    pub scanned_at: String,
    pub items: Vec<PlanItem>,
    pub summary: Summary,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    pub time_tolerance_sec: u32,
    pub delete_mode: String,
    pub backup: bool,
    pub force_rebuild: bool,
    pub recursive: bool,
    pub jpeg_quality: u8,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            time_tolerance_sec: 0,
            delete_mode: "trash".to_string(),
            backup: true,
            force_rebuild: false,
            recursive: false,
            jpeg_quality: 92,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
    pub current: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub done: usize,
    pub total: usize,
    pub current: String,
    pub stage: String,
    pub item_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedItem {
    pub id: String,
    pub dng_path: String,
    pub jpg_path: Option<String>,
    pub action: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemResult {
    pub id: String,
    pub ok: bool,
    pub message: String,
    pub freed: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub ok: usize,
    pub failed: usize,
    pub skipped: usize,
    pub freed: u64,
    pub duration_ms: u64,
    pub items: Vec<ItemResult>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Thumbs {
    pub dng: Option<String>,
    pub jpg: Option<String>,
}
