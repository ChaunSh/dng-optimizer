//! Folder scanning, planning and execution.

use crate::dng::{DngFile, NewPreview};
use crate::exifcmp;
use crate::jpeg;
use crate::model::*;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use image::imageops::{self, FilterType};
use image::RgbImage;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/* ------------------------------------------------------------------ */
/* small helpers                                                       */
/* ------------------------------------------------------------------ */
fn now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

fn ext_lower(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

fn collect_files(folder: &Path, recursive: bool) -> Result<Vec<PathBuf>, String> {
    if !folder.is_dir() {
        return Err("所选路径不是文件夹".to_string());
    }
    let mut files = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir)
            .map_err(|e| format!("无法读取目录 {}：{e}", dir.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                if recursive {
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string());
                    if let Some(name) = name {
                        if name == ".dngopt-backup" {
                            continue;
                        }
                    }
                    stack.push(path);
                }
            } else if ft.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn jpg_probe(path: &Path) -> Option<jpeg::JpegMeta> {
    let len = fs::metadata(path).ok()?.len();
    let mut f = File::open(path).ok()?;
    let mut buf = vec![0u8; (len.min(384 * 1024)) as usize];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    jpeg::inspect(&buf).ok()
}

/* ------------------------------------------------------------------ */
/* image geometry                                                      */
/* ------------------------------------------------------------------ */
fn apply_orientation(img: RgbImage, o: u16) -> RgbImage {
    match o {
        2 => imageops::flip_horizontal(&img),
        3 => imageops::rotate180(&img),
        4 => imageops::flip_vertical(&img),
        5 => imageops::rotate90(&imageops::flip_horizontal(&img)),
        6 => imageops::rotate90(&img),
        7 => imageops::rotate270(&imageops::flip_horizontal(&img)),
        8 => imageops::rotate270(&img),
        _ => img,
    }
}

/// Inverse of `apply_orientation` (used to store pixels in the same frame as
/// the preview that is being replaced).
fn apply_orientation_inverse(img: RgbImage, o: u16) -> RgbImage {
    match o {
        2 => imageops::flip_horizontal(&img),
        3 => imageops::rotate180(&img),
        4 => imageops::flip_vertical(&img),
        5 => imageops::rotate270(&imageops::flip_horizontal(&img)),
        6 => imageops::rotate270(&img),
        7 => imageops::rotate90(&imageops::flip_horizontal(&img)),
        8 => imageops::rotate90(&img),
        _ => img,
    }
}

/// Scale-to-cover plus a centered crop so the preview matches the DNG frame
/// exactly (Adobe readers expect the preview to agree with DefaultCrop*).
fn fit_to_target(img: RgbImage, tw: u32, th: u32) -> RgbImage {
    if tw == 0 || th == 0 {
        return img;
    }
    let (iw, ih) = (img.width(), img.height());
    if iw == tw && ih == th {
        return img;
    }
    if iw == 0 || ih == 0 {
        return image::ImageBuffer::new(tw, th);
    }
    let scale = (tw as f64 / iw as f64).max(th as f64 / ih as f64);
    let nw = ((iw as f64 * scale).round() as u32).max(tw);
    let nh = ((ih as f64 * scale).round() as u32).max(th);
    let resized = imageops::resize(&img, nw, nh, FilterType::Lanczos3);
    let x = ((nw - tw) / 2) as u32;
    let y = ((nh - th) / 2) as u32;
    imageops::crop_imm(&resized, x, y, tw, th).to_image()
}

/* ------------------------------------------------------------------ */
/* analysis                                                            */
/* ------------------------------------------------------------------ */
pub fn analyze<F>(
    folder: &Path,
    opts: &Options,
    cancel: &AtomicBool,
    mut progress: F,
) -> Result<Analysis, String>
where
    F: FnMut(ScanProgress),
{
    let files = collect_files(folder, opts.recursive)?;
    let mut dngs: Vec<PathBuf> = Vec::new();
    let mut jpgs: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for path in files {
        let ext = ext_lower(&path);
        // Pair strictly inside the same directory: same-stem files in different
        // folders are different shots.
        let key = format!(
            "{}\u{0}{}",
            path.parent()
                .map(|p| p.to_string_lossy().to_lowercase())
                .unwrap_or_default(),
            file_stem(&path).to_lowercase()
        );
        match ext.as_str() {
            "dng" => dngs.push(path),
            "jpg" | "jpeg" => jpgs.entry(key).or_default().push(path),
            _ => {}
        }
    }

    let total = dngs.len();
    let mut items: Vec<PlanItem> = Vec::with_capacity(total);
    let mut matched = 0usize;
    let mut rebuild = 0usize;
    let mut skip = 0usize;
    let mut bytes_freed = 0u64;

    for (index, dng_path) in dngs.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return Err("已取消分析".to_string());
        }
        let name = dng_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        progress(ScanProgress {
            done: index,
            total,
            current: name.clone(),
        });

        let stem = file_stem(dng_path);
        let size = fs::metadata(dng_path).map(|m| m.len()).unwrap_or(0);

        let mut warnings: Vec<String> = Vec::new();
        let mut jpg_entry: Option<(PathBuf, u64, Option<jpeg::JpegMeta>)> = None;
        {
            let dir_key = format!(
                "{}\u{0}{}",
                dng_path
                    .parent()
                    .map(|p| p.to_string_lossy().to_lowercase())
                    .unwrap_or_default(),
                stem.to_lowercase()
            );
            if let Some(list) = jpgs.get(&dir_key) {
                let mut best: Option<(PathBuf, u64)> = None;
                for p in list {
                    let len = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                    if best.as_ref().map(|(_, l)| len > *l).unwrap_or(true) {
                        best = Some((p.clone(), len));
                    }
                }
                if let Some((p, len)) = best {
                    let meta = jpg_probe(&p);
                    jpg_entry = Some((p, len, meta));
                }
            }
        }

        let dng = match DngFile::open(dng_path) {
            Ok(d) => d,
            Err(e) => {
                items.push(PlanItem {
                    id: path_string(dng_path),
                    stem,
                    dng_path: path_string(dng_path),
                    dng_name: name,
                    dng_bytes: size,
                    jpg_path: jpg_entry.as_ref().map(|(p, _, _)| path_string(p)),
                    jpg_name: jpg_entry
                        .as_ref()
                        .and_then(|(p, _, _)| p.file_name().map(|n| n.to_string_lossy().to_string())),
                    jpg_bytes: jpg_entry.as_ref().map(|(_, l, _)| *l),
                    raw: Dims::new(0, 0),
                    preview: None,
                    target: Dims::new(0, 0),
                    action: "skip".to_string(),
                    skip_reason: Some(format!("无法解析 DNG：{e}")),
                    warnings,
                    exif: None,
                });
                skip += 1;
                continue;
            }
        };

        let target = (dng.target_w, dng.target_h);
        let preview_dims = dng.preview_dims();
        let preview_needs_work = match preview_dims {
            Some((pw, ph)) => opts.force_rebuild || pw < target.0 || ph < target.1,
            None => false,
        };

        let mut exif_cmp = None;
        let mut jpg_match = false;
        if let Some((jpath, _, meta)) = jpg_entry.as_ref() {
            match exifcmp::compare(dng_path, jpath, opts.time_tolerance_sec) {
                Ok(cmp) => {
                    jpg_match = cmp.is_match;
                    if !cmp.is_match {
                        warnings.push("同名 JPG 的 EXIF 与 DNG 不一致，将保留该 JPG".to_string());
                    }
                    exif_cmp = Some(cmp);
                }
                Err(e) => {
                    warnings.push(format!("无法读取 EXIF：{e}"));
                }
            }
            if let Some(m) = meta {
                if m.width < target.0 || m.height < target.1 {
                    warnings.push(format!(
                        "同名 JPG 分辨率低于原始尺寸（{}×{}），将放大后写入",
                        m.width, m.height
                    ));
                }
                let jpg_aspect = m.width as f64 / m.height.max(1) as f64;
                let target_aspect = target.0 as f64 / target.1.max(1) as f64;
                if (jpg_aspect - target_aspect).abs() / target_aspect > 0.08 {
                    warnings.push(format!(
                        "同名 JPG 画幅比例（{:.2}:1）与 DNG（{:.2}:1）差异较大，预览会被裁切",
                        jpg_aspect, target_aspect
                    ));
                }
            } else {
                warnings.push("无法读取同名 JPG 的尺寸".to_string());
            }
        }
        if dng.orientation != 1 {
            warnings.push(format!(
                "DNG 声明了非默认方向（Orientation={}），部分查看器可能旋转预览",
                dng.orientation
            ));
        }

        let (action, skip_reason): (&str, Option<String>) = if target.0 == 0 || target.1 == 0 {
            ("skip", Some("无法确定原始分辨率".to_string()))
        } else if preview_dims.is_none() {
            (
                "skip",
                Some("未找到可写入的内嵌预览（SubIFD）".to_string()),
            )
        } else if jpg_match {
            if !preview_needs_work {
                warnings.push("内嵌预览已是原始分辨率，仅清理 JPG".to_string());
                ("delete", None)
            } else {
                ("embed", None)
            }
        } else if preview_needs_work {
            ("upscale", None)
        } else {
            (
                "skip",
                Some("内嵌预览已是原始分辨率，无需处理".to_string()),
            )
        };

        if action == "embed" || action == "upscale" {
            rebuild += 1;
        }
        if action == "skip" {
            skip += 1;
        }
        if jpg_match {
            matched += 1;
        }
        if (action == "embed" || action == "delete")
            && opts.delete_mode != "keep"
            && jpg_entry.is_some()
        {
            bytes_freed += jpg_entry.as_ref().map(|(_, l, _)| *l).unwrap_or(0);
        }

        let preview_info = preview_dims.map(|(w, h)| PreviewInfo {
            w,
            h,
            format: if dng.preview_is_jpeg() {
                "jpeg".to_string()
            } else {
                "raw".to_string()
            },
        });

        items.push(PlanItem {
            id: path_string(dng_path),
            stem,
            dng_path: path_string(dng_path),
            dng_name: name,
            dng_bytes: size,
            jpg_path: jpg_entry.as_ref().map(|(p, _, _)| path_string(p)),
            jpg_name: jpg_entry
                .as_ref()
                .and_then(|(p, _, _)| p.file_name().map(|n| n.to_string_lossy().to_string())),
            jpg_bytes: jpg_entry.as_ref().map(|(_, l, _)| *l),
            raw: Dims::new(dng.raw.width, dng.raw.height),
            preview: preview_info,
            target: Dims::new(target.0, target.1),
            action: action.to_string(),
            skip_reason,
            warnings,
            exif: exif_cmp,
        });
    }

    progress(ScanProgress {
        done: total,
        total,
        current: String::new(),
    });

    Ok(Analysis {
        folder: path_string(folder),
        scanned_at: now_iso(),
        items,
        summary: Summary {
            dng_count: total,
            matched,
            rebuild,
            skip,
            bytes_freed,
        },
    })
}

/* ------------------------------------------------------------------ */
/* execution                                                           */
/* ------------------------------------------------------------------ */
pub fn execute<F>(
    items: &[SelectedItem],
    opts: &Options,
    cancel: &AtomicBool,
    mut progress: F,
) -> Report
where
    F: FnMut(JobProgress),
{
    let started = Instant::now();
    let total = items.len();
    let mut results: Vec<ItemResult> = Vec::with_capacity(total);
    let mut ok = 0usize;
    let mut failed = 0usize;
    let mut freed = 0u64;
    let mut processed = 0usize;

    for (index, item) in items.iter().enumerate() {
        let name = Path::new(&item.dng_path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if cancel.load(Ordering::SeqCst) {
            results.push(ItemResult {
                id: item.id.clone(),
                ok: false,
                message: "已取消".to_string(),
                freed: 0,
            });
            failed += 1;
            processed += 1;
            continue;
        }
        let stage = match item.action.as_str() {
            "embed" => "写入 JPG 预览",
            "upscale" => "放大内嵌预览",
            "delete" => "清理 JPG",
            _ => "处理中",
        };
        progress(JobProgress {
            done: index,
            total,
            current: name,
            stage: stage.to_string(),
            item_id: Some(item.id.clone()),
        });

        match process_item(item, opts, cancel) {
            Ok((message, bytes)) => {
                ok += 1;
                freed += bytes;
                results.push(ItemResult {
                    id: item.id.clone(),
                    ok: true,
                    message,
                    freed: bytes,
                });
            }
            Err(e) => {
                failed += 1;
                results.push(ItemResult {
                    id: item.id.clone(),
                    ok: false,
                    message: e,
                    freed: 0,
                });
            }
        }
        processed += 1;
        progress(JobProgress {
            done: processed,
            total,
            current: String::new(),
            stage: "处理中".to_string(),
            item_id: None,
        });
    }

    progress(JobProgress {
        done: total,
        total,
        current: String::new(),
        stage: "完成".to_string(),
        item_id: None,
    });

    Report {
        ok,
        failed,
        skipped: total.saturating_sub(processed),
        freed,
        duration_ms: started.elapsed().as_millis() as u64,
        items: results,
    }
}

fn process_item(
    item: &SelectedItem,
    opts: &Options,
    cancel: &AtomicBool,
) -> Result<(String, u64), String> {
    let dng_path = PathBuf::from(&item.dng_path);
    if !dng_path.is_file() {
        return Err("DNG 文件不存在".to_string());
    }
    let dng = DngFile::open(&dng_path)?;
    let target = (dng.target_w, dng.target_h);
    if target.0 == 0 || target.1 == 0 {
        return Err("无法确定原始分辨率".to_string());
    }
    if dng.preview.is_none() {
        return Err("该 DNG 没有可写入的内嵌预览".to_string());
    }

    match item.action.as_str() {
        "delete" => {
            let Some(jpg) = item.jpg_path.as_ref() else {
                return Ok(("无需处理".to_string(), 0));
            };
            if opts.delete_mode == "keep" {
                return Ok(("已保留 JPG".to_string(), 0));
            }
            let freed = delete_file(Path::new(jpg), &opts.delete_mode)?;
            Ok(("已清理同名 JPG".to_string(), freed))
        }
        "embed" => {
            let jpg_path = item
                .jpg_path
                .as_ref()
                .ok_or_else(|| "缺少同名 JPG".to_string())?;
            let jpg_path = Path::new(jpg_path);
            if !jpg_path.is_file() {
                return Err("同名 JPG 不存在".to_string());
            }
            let o_preview = dng.preview_orientation();
            let jpg_orientation = exifcmp::orientation(jpg_path);
            let bytes = fs::read(jpg_path).map_err(|e| format!("读取 JPG 失败：{e}"))?;
            let meta = jpeg::inspect(&bytes)?;

            let fast = meta.width == target.0
                && meta.height == target.1
                && meta.components == 3
                && jpg_orientation == 1
                && o_preview == 1;

            let (jpeg_bytes, subsampling) = if fast {
                (jpeg::strip_app1(&bytes), meta.sampling)
            } else {
                if cancel.load(Ordering::SeqCst) {
                    return Err("已取消".to_string());
                }
                let img = jpeg::decode(&bytes)?;
                let upright = apply_orientation(img, jpg_orientation);
                let stored = apply_orientation_inverse(upright, o_preview);
                let fitted = fit_to_target(stored, target.0, target.1);
                (jpeg::encode(&fitted, opts.jpeg_quality)?, (2u16, 2u16))
            };

            write_dng(
                &dng,
                &dng_path,
                &jpeg_bytes,
                target.0,
                target.1,
                subsampling,
                o_preview,
                None,
                opts,
            )?;

            let mut freed = 0u64;
            let mut note = String::new();
            if opts.delete_mode != "keep" {
                match delete_file(jpg_path, &opts.delete_mode) {
                    Ok(n) => freed = n,
                    Err(e) => note = format!("，但删除 JPG 失败：{e}"),
                }
            }
            Ok((
                format!(
                    "已写入 {}×{} 预览{}{}",
                    target.0,
                    target.1,
                    if freed > 0 { "，并清理 JPG" } else { "" },
                    note
                ),
                freed,
            ))
        }
        "upscale" => {
            if cancel.load(Ordering::SeqCst) {
                return Err("已取消".to_string());
            }
            let o_preview = dng.preview_orientation();
            let icc = dng.preview_icc();
            let img = dng.read_preview_rgb()?;
            let fitted = fit_to_target(img, target.0, target.1);
            let jpeg_bytes = jpeg::encode(&fitted, opts.jpeg_quality)?;
            write_dng(
                &dng,
                &dng_path,
                &jpeg_bytes,
                target.0,
                target.1,
                (2, 2),
                o_preview,
                icc.as_deref(),
                opts,
            )?;
            Ok((format!("已重建 {}×{} 预览", target.0, target.1), 0))
        }
        other => Err(format!("未知的操作类型：{other}")),
    }
}

fn backup_file(path: &Path) -> Result<(), String> {
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    let dir = folder.join(".dngopt-backup");
    fs::create_dir_all(&dir).map_err(|e| format!("创建备份目录失败：{e}"))?;
    let name = path
        .file_name()
        .ok_or_else(|| "无法读取文件名".to_string())?;
    let dest = dir.join(name);
    if !dest.exists() {
        fs::copy(path, &dest).map_err(|e| format!("备份失败：{e}"))?;
    }
    Ok(())
}

fn write_dng(
    dng: &DngFile,
    path: &Path,
    jpeg_bytes: &[u8],
    w: u32,
    h: u32,
    subsampling: (u16, u16),
    orientation: u16,
    icc: Option<&[u8]>,
    opts: &Options,
) -> Result<(), String> {
    let payload = NewPreview {
        jpeg: jpeg_bytes,
        width: w,
        height: h,
        subsampling,
        orientation,
        icc,
    };
    let bytes = dng.build_with_preview(&payload)?;

    if opts.backup {
        backup_file(path)?;
    }

    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "preview".to_string());
    let tmp = path.with_file_name(format!("{stem}.dngopt-{}.tmp", std::process::id()));
    if tmp.exists() {
        let _ = fs::remove_file(&tmp);
    }
    fs::write(&tmp, &bytes).map_err(|e| format!("写入临时文件失败：{e}"))?;

    // Verify the written file before replacing the original.
    let verified = (|| -> Result<(), String> {
        let check = DngFile::open(&tmp)?;
        let dims = check
            .preview_dims()
            .ok_or_else(|| "校验失败：新文件缺少预览".to_string())?;
        if dims != (w, h) {
            return Err(format!(
                "校验失败：预览尺寸 {}×{} 与目标 {}×{} 不符",
                dims.0, dims.1, w, h
            ));
        }
        if check.raw.ifd.offset != dng.raw.ifd.offset {
            return Err("校验失败：RAW 结构被移动".to_string());
        }
        let stream = check.read_preview_stream()?;
        if stream != jpeg_bytes {
            return Err("校验失败：预览数据不一致".to_string());
        }
        Ok(())
    })();

    if let Err(e) = verified {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }

    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("替换原文件失败（可能被其他程序占用）：{e}")
    })?;
    Ok(())
}

fn delete_file(path: &Path, mode: &str) -> Result<u64, String> {
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if mode == "permanent" {
        fs::remove_file(path).map_err(|e| format!("删除失败：{e}"))?;
    } else {
        trash::delete(path).map_err(|e| format!("移入回收站失败：{e}"))?;
    }
    Ok(size)
}

/* ------------------------------------------------------------------ */
/* thumbnails                                                          */
/* ------------------------------------------------------------------ */
fn encode_thumb(img: RgbImage, max: u32) -> Option<String> {
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    let t = imageops::thumbnail(&img, max, max);
    let bytes = jpeg::encode(&t, 78).ok()?;
    Some(format!("data:image/jpeg;base64,{}", BASE64.encode(bytes)))
}

pub fn thumbnails(dng_path: &Path, jpg_path: Option<&Path>) -> Thumbs {
    let dng = DngFile::open(dng_path)
        .ok()
        .and_then(|d| d.read_preview_rgb().ok())
        .and_then(|img| encode_thumb(img, 520));
    let jpg = jpg_path.and_then(|p| {
        fs::read(p)
            .ok()
            .and_then(|b| jpeg::decode(&b).ok())
            .and_then(|img| encode_thumb(img, 520))
    });
    Thumbs { dng, jpg }
}
