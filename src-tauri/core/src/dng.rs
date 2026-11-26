//! DNG (TIFF) structure understanding and embedded-preview rewriting.
//!
//! Strategy: never touch the raw image data. A brand new preview IFD (full
//! resolution JPEG, single strip) is appended to the file and the pointer that
//! referenced the old preview is patched in place. Nothing is relocated, so all
//! existing offsets — raw strips, EXIF, GPS, XMP, maker notes — stay valid.

use crate::jpeg;
use crate::tiff::*;
use image::{imageops, RgbImage};
use std::path::Path;

const TAG_CFA: u16 = 32803;
const IFD0_REPLACE: &[u16] = &[
    254, 256, 257, 258, 259, 262, 273, 274, 277, 278, 279, 282, 283, 284, 296, 317, 322, 323, 324,
    325, 339, 513, 514, 529, 530, 531, 532, 34675,
];

#[derive(Clone, Debug)]
pub struct ImageDesc {
    pub ifd: Ifd,
    pub width: u32,
    pub height: u32,
    pub compression: u16,
    pub photometric: u16,
    pub samples: u16,
    pub bits: u16,
    pub new_subfile: u32,
}

impl ImageDesc {
    pub fn area(&self) -> u64 {
        self.width as u64 * self.height as u64
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Slot {
    /// Pointer to patch: absolute file offset of the 4-byte SubIFD array element.
    SubIfd { ptr_pos: usize },
    /// The preview is IFD0 itself, so the header's IFD0 offset is patched.
    Ifd0,
}

#[derive(Clone, Debug)]
pub struct PreviewRef {
    pub desc: ImageDesc,
    pub slot: Slot,
    pub sub_index: Option<usize>,
}

pub struct DngFile {
    pub tiff: Tiff,
    pub ifd0: Ifd,
    pub raw: ImageDesc,
    pub preview: Option<PreviewRef>,
    pub target_w: u32,
    pub target_h: u32,
    pub orientation: u16,
}

pub struct NewPreview<'a> {
    pub jpeg: &'a [u8],
    pub width: u32,
    pub height: u32,
    pub subsampling: (u16, u16),
    pub orientation: u16,
    /// ICC profile of the *pixels* being embedded, kept as a TIFF tag.
    pub icc: Option<&'a [u8]>,
}

fn describe(tiff: &Tiff, ifd: &Ifd) -> ImageDesc {
    let width = tiff
        .entry(ifd, TAG_IMAGE_WIDTH)
        .and_then(|e| tiff.u32_value(e))
        .unwrap_or(0);
    let height = tiff
        .entry(ifd, TAG_IMAGE_LENGTH)
        .and_then(|e| tiff.u32_value(e))
        .unwrap_or(0);
    let compression = tiff
        .entry(ifd, TAG_COMPRESSION)
        .and_then(|e| tiff.u16_values(e).ok())
        .and_then(|v| v.first().copied())
        .unwrap_or(1);
    let photometric = tiff
        .entry(ifd, TAG_PHOTOMETRIC)
        .and_then(|e| tiff.u16_values(e).ok())
        .and_then(|v| v.first().copied())
        .unwrap_or(0);
    let samples = tiff
        .entry(ifd, TAG_SAMPLES_PER_PIXEL)
        .and_then(|e| tiff.u16_values(e).ok())
        .and_then(|v| v.first().copied())
        .unwrap_or(1);
    let bits = tiff
        .entry(ifd, TAG_BITS_PER_SAMPLE)
        .and_then(|e| tiff.u16_values(e).ok())
        .and_then(|v| v.first().copied())
        .unwrap_or(8);
    let new_subfile = tiff
        .entry(ifd, TAG_NEW_SUBFILE_TYPE)
        .and_then(|e| tiff.u32_value(e))
        .unwrap_or(0);
    ImageDesc {
        ifd: ifd.clone(),
        width,
        height,
        compression,
        photometric,
        samples,
        bits,
        new_subfile,
    }
}

fn is_preview(d: &ImageDesc) -> bool {
    matches!(d.compression, 1 | 6 | 7)
        && d.photometric != TAG_CFA
        && d.width > 0
        && d.height > 0
        && d.area() >= 120 * 160
}

fn read_pair(tiff: &Tiff, ifd: &Ifd, tag: u16) -> Option<(u32, u32)> {
    let e = tiff.entry(ifd, tag)?;
    if let Ok(v) = tiff.u32_values(e) {
        if v.len() >= 2 {
            return Some((v[0], v[1]));
        }
    }
    if let Ok(v) = tiff.f64_values(e) {
        if v.len() >= 2 {
            return Some((v[0].round() as u32, v[1].round() as u32));
        }
    }
    None
}

impl DngFile {
    pub fn open(path: &Path) -> Result<DngFile, String> {
        DngFile::from_tiff(Tiff::open(path)?)
    }

    pub fn from_bytes(data: Vec<u8>) -> Result<DngFile, String> {
        DngFile::from_tiff(Tiff::from_blob(Blob::from_vec(data))?)
    }

    pub fn from_tiff(tiff: Tiff) -> Result<DngFile, String> {
        let ifd0 = tiff.ifd(tiff.ifd0_offset)?;

        let mut chain: Vec<Ifd> = Vec::new();
        let mut next = ifd0.next;
        let mut guard = 0;
        while next != 0 && guard < 16 {
            let ifd = tiff.ifd(next)?;
            next = ifd.next;
            chain.push(ifd);
            guard += 1;
        }

        let mut subs: Vec<(Ifd, usize, usize)> = Vec::new();
        if let Some(entry) = tiff.entry(&ifd0, TAG_SUB_IFDS) {
            let base = tiff.entry_value_pos(entry)?;
            let offsets = tiff.u32_values(entry)?;
            for (i, off) in offsets.iter().enumerate() {
                if *off == 0 {
                    continue;
                }
                let ifd = tiff.ifd(*off)?;
                subs.push((ifd, base + i * 4, i));
            }
        }

        let mut all: Vec<ImageDesc> = Vec::new();
        all.push(describe(&tiff, &ifd0));
        for ifd in &chain {
            all.push(describe(&tiff, ifd));
        }
        for (ifd, _, _) in &subs {
            all.push(describe(&tiff, ifd));
        }

        let raw = all
            .iter()
            .filter(|d| d.new_subfile == 0 && d.photometric == TAG_CFA && d.area() > 0)
            .max_by_key(|d| d.area())
            .or_else(|| {
                all.iter()
                    .filter(|d| d.new_subfile == 0 && d.area() > 0)
                    .max_by_key(|d| d.area())
            })
            .or_else(|| all.iter().filter(|d| d.area() > 0).max_by_key(|d| d.area()))
            .ok_or_else(|| "未找到有效的图像数据".to_string())?
            .clone();

        let mut preview: Option<PreviewRef> = None;
        for (ifd, base, idx) in &subs {
            let d = describe(&tiff, ifd);
            if d.ifd.offset == raw.ifd.offset || !is_preview(&d) {
                continue;
            }
            let better = preview
                .as_ref()
                .map(|p| d.area() > p.desc.area())
                .unwrap_or(true);
            if better {
                preview = Some(PreviewRef {
                    desc: d,
                    slot: Slot::SubIfd { ptr_pos: *base + idx * 4 },
                    sub_index: Some(*idx),
                });
            }
        }
        if preview.is_none() {
            let d = describe(&tiff, &ifd0);
            if d.ifd.offset != raw.ifd.offset && is_preview(&d) {
                preview = Some(PreviewRef {
                    desc: d,
                    slot: Slot::Ifd0,
                    sub_index: None,
                });
            }
        }

        // Target size: crop size is the photo, not the sensor margin.
        let mut tw = 0u32;
        let mut th = 0u32;
        if let Some((w, h)) = read_pair(&tiff, &raw.ifd, TAG_DEFAULT_CROP_SIZE)
            .or_else(|| read_pair(&tiff, &ifd0, TAG_DEFAULT_CROP_SIZE))
        {
            tw = w;
            th = h;
        }
        if tw == 0 || th == 0 {
            let area = tiff
                .entry(&raw.ifd, TAG_ACTIVE_AREA)
                .or_else(|| tiff.entry(&ifd0, TAG_ACTIVE_AREA));
            if let Some(e) = area {
                if let Ok(v) = tiff.u32_values(e) {
                    if v.len() == 4 && v[3] > v[1] && v[2] > v[0] {
                        tw = v[3] - v[1];
                        th = v[2] - v[0];
                    }
                }
            }
        }
        if tw == 0 || th == 0 {
            tw = raw.width;
            th = raw.height;
        }
        // Guard against nonsense crop values.
        if tw == 0
            || th == 0
            || tw > raw.width.saturating_mul(2).max(1)
            || th > raw.height.saturating_mul(2).max(1)
        {
            tw = raw.width;
            th = raw.height;
        }

        let orientation = tiff
            .entry(&ifd0, TAG_ORIENTATION)
            .and_then(|e| tiff.u16_values(e).ok())
            .and_then(|v| v.first().copied())
            .unwrap_or(1);

        Ok(DngFile {
            tiff,
            ifd0,
            raw,
            preview,
            target_w: tw,
            target_h: th,
            orientation,
        })
    }

    pub fn preview_dims(&self) -> Option<(u32, u32)> {
        self.preview.as_ref().map(|p| (p.desc.width, p.desc.height))
    }

    /// Orientation convention used by the embedded preview (falls back to IFD0).
    pub fn preview_orientation(&self) -> u16 {
        let own = self
            .preview
            .as_ref()
            .and_then(|p| self.tiff.entry(&p.desc.ifd, TAG_ORIENTATION))
            .and_then(|e| self.tiff.u16_values(e).ok())
            .and_then(|v| v.first().copied())
            .filter(|v| (1..=8).contains(v));
        own.unwrap_or(self.orientation)
    }

    /// ICC profile attached to the embedded preview, if any.
    pub fn preview_icc(&self) -> Option<Vec<u8>> {
        let pr = self.preview.as_ref()?;
        let entry = self.tiff.entry(&pr.desc.ifd, TAG_INTERCOLOR_PROFILE)?;
        self.tiff
            .entry_value(entry)
            .ok()
            .filter(|v| v.len() > 32)
    }

    /// Raw bytes of the preview (single concatenated stream for the writer's
    /// single-strip layout; used for verification).
    pub fn read_preview_stream(&self) -> Result<Vec<u8>, String> {
        let pr = self
            .preview
            .as_ref()
            .ok_or_else(|| "该 DNG 没有可用的内嵌预览".to_string())?;
        let strips = self.preview_strips(pr)?;
        let mut out = Vec::new();
        for s in strips {
            out.extend_from_slice(&s);
        }
        Ok(out)
    }

    pub fn preview_is_jpeg(&self) -> bool {
        self.preview
            .as_ref()
            .map(|p| matches!(p.desc.compression, 6 | 7))
            .unwrap_or(false)
    }

    fn preview_strips(&self, pr: &PreviewRef) -> Result<Vec<Vec<u8>>, String> {
        let ifd = &pr.desc.ifd;
        if let Some(off_e) = self.tiff.entry(ifd, TAG_JPEG_IF_OFFSET) {
            let off = self
                .tiff
                .u32_value(off_e)
                .ok_or_else(|| "JPEGInterchangeFormat 无效".to_string())?;
            let len = self
                .tiff
                .entry(ifd, TAG_JPEG_IF_LENGTH)
                .and_then(|e| self.tiff.u32_value(e))
                .ok_or_else(|| "JPEGInterchangeFormatLength 缺失".to_string())?;
            return Ok(vec![self
                .tiff
                .blob
                .read(off as usize, len as usize)?]);
        }
        let offsets = self
            .tiff
            .entry(ifd, TAG_STRIP_OFFSETS)
            .map(|e| self.tiff.u32_values(e))
            .transpose()?
            .unwrap_or_default();
        let counts = self
            .tiff
            .entry(ifd, TAG_STRIP_BYTE_COUNTS)
            .map(|e| self.tiff.u32_values(e))
            .transpose()?
            .unwrap_or_default();
        if offsets.is_empty() {
            return Err("预览缺少 StripOffsets".to_string());
        }
        let mut strips = Vec::with_capacity(offsets.len());
        for (i, off) in offsets.iter().enumerate() {
            let len = counts
                .get(i)
                .copied()
                .or_else(|| counts.last().copied())
                .unwrap_or(0);
            strips.push(self.tiff.blob.read(*off as usize, len as usize)?);
        }
        Ok(strips)
    }

    /// Decode the embedded preview to a full RGB image.
    pub fn read_preview_rgb(&self) -> Result<RgbImage, String> {
        let pr = self
            .preview
            .as_ref()
            .ok_or_else(|| "该 DNG 没有可用的内嵌预览".to_string())?;
        match pr.desc.compression {
            6 | 7 => {
                let strips = self.preview_strips(pr)?;
                if strips.is_empty() {
                    return Err("内嵌预览数据为空".to_string());
                }
                if strips.len() == 1 {
                    return jpeg::decode(&strips[0]);
                }
                let w = pr.desc.width;
                let h = pr.desc.height;
                let rows = self
                    .tiff
                    .entry(&pr.desc.ifd, TAG_ROWS_PER_STRIP)
                    .and_then(|e| self.tiff.u32_value(e))
                    .unwrap_or(h)
                    .max(1);
                let mut canvas: RgbImage = image::ImageBuffer::new(w, h);
                for (i, strip) in strips.iter().enumerate() {
                    let img = jpeg::decode(strip)?;
                    let y = (i as u32).saturating_mul(rows);
                    if y >= h {
                        break;
                    }
                    imageops::replace(&mut canvas, &img, 0, y as i64);
                }
                Ok(canvas)
            }
            1 => self.read_uncompressed_preview(pr),
            other => Err(format!("不支持的内嵌预览压缩方式（{other}）")),
        }
    }

    fn read_uncompressed_preview(&self, pr: &PreviewRef) -> Result<RgbImage, String> {
        let d = &pr.desc;
        if d.samples != 1 && d.samples != 3 {
            return Err(format!("不支持的预览采样数（{}）", d.samples));
        }
        if !matches!(d.photometric, 1 | 2 | 6) {
            return Err(format!("不支持的预览色彩空间（{}）", d.photometric));
        }
        let planar = self
            .tiff
            .entry(&d.ifd, TAG_PLANAR_CONFIG)
            .and_then(|e| self.tiff.u16_values(e).ok())
            .and_then(|v| v.first().copied())
            .unwrap_or(1);
        if planar != 1 {
            return Err("不支持的平面式预览存储".to_string());
        }
        let bits = d.bits.max(8) as usize;
        let bytes_per_sample = (bits + 7) / 8;
        let strips = self.preview_strips(pr)?;
        let row_bytes = d.width as usize * d.samples as usize * bytes_per_sample;
        let rows_per_strip = self
            .tiff
            .entry(&d.ifd, TAG_ROWS_PER_STRIP)
            .and_then(|e| self.tiff.u32_value(e))
            .map(|v| v as usize)
            .filter(|v| *v > 0)
            .unwrap_or(d.height as usize);

        let mut out: RgbImage = image::ImageBuffer::new(d.width, d.height);
        let mut rows_done = 0usize;
        let endian = self.tiff.endian;
        for strip in &strips {
            let rows_avail = strip.len() / row_bytes.max(1);
            let rows_this = rows_avail.min(rows_per_strip).min(d.height as usize - rows_done);
            for r in 0..rows_this {
                let row = &strip[r * row_bytes..(r + 1) * row_bytes];
                let y = (rows_done + r) as u32;
                for x in 0..d.width {
                    let base = x as usize * d.samples as usize * bytes_per_sample;
                    let read = |i: usize| -> u8 {
                        let p = base + i * bytes_per_sample;
                        if bytes_per_sample == 1 {
                            row[p]
                        } else {
                            let hi = if endian == Endian::Big { row[p] } else { row[p + 1] };
                            hi
                        }
                    };
                    let (r8, g8, b8) = match d.photometric {
                        1 => {
                            let v = read(0);
                            (v, v, v)
                        }
                        2 => (read(0), read(1), read(2)),
                        _ => {
                            let yy = read(0) as f32;
                            let cb = read(1) as f32 - 128.0;
                            let cr = read(2) as f32 - 128.0;
                            let r = yy + 1.402 * cr;
                            let g = yy - 0.344136 * cb - 0.714136 * cr;
                            let b = yy + 1.772 * cb;
                            (
                                r.round().clamp(0.0, 255.0) as u8,
                                g.round().clamp(0.0, 255.0) as u8,
                                b.round().clamp(0.0, 255.0) as u8,
                            )
                        }
                    };
                    out.put_pixel(x, y, image::Rgb([r8, g8, b8]));
                }
            }
            rows_done += rows_this;
            if rows_done >= d.height as usize {
                break;
            }
        }
        Ok(out)
    }

    /// Append a new full-resolution preview IFD and patch the reference.
    pub fn build_with_preview(&self, p: &NewPreview) -> Result<Vec<u8>, String> {
        let pr = self
            .preview
            .as_ref()
            .ok_or_else(|| "该 DNG 没有可替换的内嵌预览".to_string())?;
        if p.jpeg.len() < 256 {
            return Err("预览 JPEG 数据异常".to_string());
        }
        if p.width == 0 || p.height == 0 {
            return Err("预览尺寸为零".to_string());
        }
        let mut data = self.tiff.blob.read_all()?;
        if data.len() % 2 == 1 {
            data.push(0);
        }
        let ifd_off = data.len() as u32;
        if ifd_off as usize >= u32::MAX as usize - 1024 {
            return Err("文件过大，无法写入新的预览结构".to_string());
        }

        let mut entries: Vec<OutEntry> = Vec::new();
        let next_ifd: u32;
        match pr.slot {
            Slot::Ifd0 => {
                for e in &self.ifd0.entries {
                    if IFD0_REPLACE.contains(&e.tag) {
                        continue;
                    }
                    let vlen = self.tiff.entry_value_len(e);
                    if vlen <= 4 {
                        let b = self.tiff.blob.read(e.pos + 8, 4)?;
                        entries.push(OutEntry {
                            tag: e.tag,
                            typ: e.typ,
                            count: e.count,
                            val: Val::Inline([b[0], b[1], b[2], b[3]]),
                        });
                    } else {
                        let off = self.tiff.read_u32(e.pos + 8)?;
                        entries.push(OutEntry {
                            tag: e.tag,
                            typ: e.typ,
                            count: e.count,
                            val: Val::Offset(off),
                        });
                    }
                }
                next_ifd = self.ifd0.next;
            }
            Slot::SubIfd { .. } => next_ifd = 0,
        }

        entries.extend(preview_entries(p, self.tiff.endian));
        let blob = serialize_ifd(entries, ifd_off, self.tiff.endian, p.jpeg, next_ifd)?;

        match pr.slot {
            Slot::SubIfd { ptr_pos } => {
                if ptr_pos + 4 > data.len() {
                    return Err("SubIFD 指针位置超出文件范围".to_string());
                }
                let bytes = u32_bytes(self.tiff.endian, ifd_off);
                data[ptr_pos..ptr_pos + 4].copy_from_slice(&bytes);
            }
            Slot::Ifd0 => {
                let bytes = u32_bytes(self.tiff.endian, ifd_off);
                data[4..8].copy_from_slice(&bytes);
            }
        }
        data.extend_from_slice(&blob);
        Ok(data)
    }
}

/* ------------------------------------------------------------------ */
/* TIFF preview IFD writer                                             */
/* ------------------------------------------------------------------ */

enum Val {
    Inline([u8; 4]),
    Owned(Vec<u8>),
    Offset(u32),
}

struct OutEntry {
    tag: u16,
    typ: u16,
    count: u32,
    val: Val,
}

fn u32_bytes(e: Endian, v: u32) -> [u8; 4] {
    match e {
        Endian::Little => v.to_le_bytes(),
        Endian::Big => v.to_be_bytes(),
    }
}

fn u16_bytes(e: Endian, v: u16) -> [u8; 2] {
    match e {
        Endian::Little => v.to_le_bytes(),
        Endian::Big => v.to_be_bytes(),
    }
}

fn shorts(e: Endian, vals: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vals.len() * 2);
    for v in vals {
        out.extend_from_slice(&u16_bytes(e, *v));
    }
    out
}

fn longs(e: Endian, vals: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vals.len() * 4);
    for v in vals {
        out.extend_from_slice(&u32_bytes(e, *v));
    }
    out
}

fn rationals(e: Endian, vals: &[(u32, u32)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vals.len() * 8);
    for (n, d) in vals {
        out.extend_from_slice(&u32_bytes(e, *n));
        out.extend_from_slice(&u32_bytes(e, *d));
    }
    out
}

fn preview_entries(p: &NewPreview, e: Endian) -> Vec<OutEntry> {
    let (sh, sv) = p.subsampling;
    let mut entries = vec![
        OutEntry { tag: TAG_NEW_SUBFILE_TYPE, typ: 4, count: 1, val: Val::Owned(longs(e, &[1])) },
        OutEntry { tag: TAG_IMAGE_WIDTH, typ: 4, count: 1, val: Val::Owned(longs(e, &[p.width])) },
        OutEntry { tag: TAG_IMAGE_LENGTH, typ: 4, count: 1, val: Val::Owned(longs(e, &[p.height])) },
        OutEntry { tag: TAG_BITS_PER_SAMPLE, typ: 3, count: 3, val: Val::Owned(shorts(e, &[8, 8, 8])) },
        OutEntry { tag: TAG_COMPRESSION, typ: 3, count: 1, val: Val::Owned(shorts(e, &[7])) },
        OutEntry { tag: TAG_PHOTOMETRIC, typ: 3, count: 1, val: Val::Owned(shorts(e, &[6])) },
        OutEntry { tag: TAG_STRIP_OFFSETS, typ: 4, count: 1, val: Val::Owned(longs(e, &[0])) },
        OutEntry { tag: TAG_ORIENTATION, typ: 3, count: 1, val: Val::Owned(shorts(e, &[p.orientation.clamp(1, 8)])) },
        OutEntry { tag: TAG_SAMPLES_PER_PIXEL, typ: 3, count: 1, val: Val::Owned(shorts(e, &[3])) },
        OutEntry { tag: TAG_ROWS_PER_STRIP, typ: 4, count: 1, val: Val::Owned(longs(e, &[p.height])) },
        OutEntry { tag: TAG_STRIP_BYTE_COUNTS, typ: 4, count: 1, val: Val::Owned(longs(e, &[p.jpeg.len() as u32])) },
        OutEntry { tag: TAG_X_RESOLUTION, typ: 5, count: 1, val: Val::Owned(rationals(e, &[(72, 1)])) },
        OutEntry { tag: TAG_Y_RESOLUTION, typ: 5, count: 1, val: Val::Owned(rationals(e, &[(72, 1)])) },
        OutEntry { tag: TAG_PLANAR_CONFIG, typ: 3, count: 1, val: Val::Owned(shorts(e, &[1])) },
        OutEntry { tag: TAG_RESOLUTION_UNIT, typ: 3, count: 1, val: Val::Owned(shorts(e, &[2])) },
        OutEntry { tag: TAG_YCBCR_COEFFICIENTS, typ: 5, count: 3, val: Val::Owned(rationals(e, &[(299, 1000), (587, 1000), (114, 1000)])) },
        OutEntry { tag: TAG_YCBCR_SUBSAMPLING, typ: 3, count: 2, val: Val::Owned(shorts(e, &[sh, sv])) },
        OutEntry { tag: TAG_YCBCR_POSITIONING, typ: 3, count: 1, val: Val::Owned(shorts(e, &[1])) },
        OutEntry { tag: TAG_REFERENCE_BLACK_WHITE, typ: 5, count: 6, val: Val::Owned(rationals(e, &[(0, 255), (0, 255), (0, 255), (0, 255), (0, 255), (0, 255)])) },
    ];
    if let Some(icc) = p.icc {
        if icc.len() > 32 {
            entries.push(OutEntry {
                tag: TAG_INTERCOLOR_PROFILE,
                typ: 7,
                count: icc.len() as u32,
                val: Val::Owned(icc.to_vec()),
            });
        }
    }
    entries
}

fn serialize_ifd(
    mut entries: Vec<OutEntry>,
    ifd_off: u32,
    e: Endian,
    jpeg: &[u8],
    next_ifd: u32,
) -> Result<Vec<u8>, String> {
    entries.sort_by_key(|x| x.tag);
    // Keep the freshly written tag when an old one was copied along.
    let mut deduped: Vec<OutEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        if let Some(last) = deduped.last_mut() {
            if last.tag == entry.tag {
                *last = entry;
                continue;
            }
        }
        deduped.push(entry);
    }
    let entries = deduped;
    let n = entries.len();
    if n == 0 || n > 4096 {
        return Err("预览 IFD 条目数量异常".to_string());
    }

    let entries_bytes = 2 + n * 12 + 4;
    let mut cursor = ifd_off as usize + entries_bytes;
    if cursor % 2 == 1 {
        cursor += 1;
    }
    let mut placed: Vec<Option<usize>> = vec![None; n];
    for (i, entry) in entries.iter().enumerate() {
        if let Val::Owned(v) = &entry.val {
            if v.len() > 4 {
                if cursor % 2 == 1 {
                    cursor += 1;
                }
                placed[i] = Some(cursor);
                cursor += v.len();
            }
        }
    }
    if cursor % 2 == 1 {
        cursor += 1;
    }
    let jpeg_off = cursor;
    if jpeg_off > u32::MAX as usize {
        return Err("文件超出 4 GiB 限制".to_string());
    }

    let mut entries = entries;
    for entry in entries.iter_mut() {
        if entry.tag == TAG_STRIP_OFFSETS {
            entry.val = Val::Owned(longs(e, &[jpeg_off as u32]));
        }
    }

    let total = jpeg_off + jpeg.len();
    let mut out = vec![0u8; total - ifd_off as usize];
    e.put_u16(&mut out[0..2], n as u16);
    for (i, entry) in entries.iter().enumerate() {
        let b = 2 + i * 12;
        e.put_u16(&mut out[b..b + 2], entry.tag);
        e.put_u16(&mut out[b + 2..b + 4], entry.typ);
        e.put_u32(&mut out[b + 4..b + 8], entry.count);
        match &entry.val {
            Val::Inline(v) => out[b + 8..b + 12].copy_from_slice(v),
            Val::Offset(off) => e.put_u32(&mut out[b + 8..b + 12], *off),
            Val::Owned(v) if v.len() <= 4 => {
                for slot in out[b + 8..b + 12].iter_mut() {
                    *slot = 0;
                }
                out[b + 8..b + 8 + v.len()].copy_from_slice(v);
            }
            Val::Owned(v) => {
                let off = placed[i].ok_or_else(|| "预览值布局缺失".to_string())?;
                e.put_u32(&mut out[b + 8..b + 12], off as u32);
                let rel = off - ifd_off as usize;
                out[rel..rel + v.len()].copy_from_slice(v);
            }
        }
    }
    let next_pos = 2 + n * 12;
    e.put_u32(&mut out[next_pos..next_pos + 4], next_ifd);
    let rel_jpeg = jpeg_off - ifd_off as usize;
    out[rel_jpeg..rel_jpeg + jpeg.len()].copy_from_slice(jpeg);
    Ok(out)
}
