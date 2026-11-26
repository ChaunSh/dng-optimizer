//! Minimal but strict TIFF/DNG reader.
//!
//! Only what this tool needs: the IFD tree (IFD0 → next, IFD0 → SubIFDs),
//! typed tag values, and byte ranges. DNG files are ordinary classic TIFF
//! containers, so no BigTIFF support is required.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

pub const TAG_NEW_SUBFILE_TYPE: u16 = 254;
pub const TAG_IMAGE_WIDTH: u16 = 256;
pub const TAG_IMAGE_LENGTH: u16 = 257;
pub const TAG_BITS_PER_SAMPLE: u16 = 258;
pub const TAG_COMPRESSION: u16 = 259;
pub const TAG_PHOTOMETRIC: u16 = 262;
pub const TAG_STRIP_OFFSETS: u16 = 273;
pub const TAG_ORIENTATION: u16 = 274;
pub const TAG_SAMPLES_PER_PIXEL: u16 = 277;
pub const TAG_ROWS_PER_STRIP: u16 = 278;
pub const TAG_STRIP_BYTE_COUNTS: u16 = 279;
pub const TAG_SUB_IFDS: u16 = 330;
pub const TAG_X_RESOLUTION: u16 = 282;
pub const TAG_Y_RESOLUTION: u16 = 283;
pub const TAG_PLANAR_CONFIG: u16 = 284;
pub const TAG_RESOLUTION_UNIT: u16 = 296;
pub const TAG_JPEG_IF_OFFSET: u16 = 513;
pub const TAG_JPEG_IF_LENGTH: u16 = 514;
pub const TAG_YCBCR_COEFFICIENTS: u16 = 529;
pub const TAG_YCBCR_SUBSAMPLING: u16 = 530;
pub const TAG_YCBCR_POSITIONING: u16 = 531;
pub const TAG_REFERENCE_BLACK_WHITE: u16 = 532;
pub const TAG_INTERCOLOR_PROFILE: u16 = 34675;
pub const TAG_DEFAULT_CROP_SIZE: u16 = 50719;
pub const TAG_ACTIVE_AREA: u16 = 50829;

const TYPE_SIZE: [usize; 14] = [0, 1, 1, 2, 4, 8, 1, 1, 2, 4, 8, 4, 8, 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endian {
    Little,
    Big,
}

impl Endian {
    pub fn u16(self, b: &[u8]) -> u16 {
        let a = [b[0], b[1]];
        match self {
            Endian::Little => u16::from_le_bytes(a),
            Endian::Big => u16::from_be_bytes(a),
        }
    }

    pub fn u32(self, b: &[u8]) -> u32 {
        let a = [b[0], b[1], b[2], b[3]];
        match self {
            Endian::Little => u32::from_le_bytes(a),
            Endian::Big => u32::from_be_bytes(a),
        }
    }

    pub fn put_u16(self, out: &mut [u8], v: u16) {
        let b = match self {
            Endian::Little => v.to_le_bytes(),
            Endian::Big => v.to_be_bytes(),
        };
        out[..2].copy_from_slice(&b);
    }

    pub fn put_u32(self, out: &mut [u8], v: u32) {
        let b = match self {
            Endian::Little => v.to_le_bytes(),
            Endian::Big => v.to_be_bytes(),
        };
        out[..4].copy_from_slice(&b);
    }
}

/// Random access over either an in-memory buffer or an open file.
pub struct Blob {
    mem: Option<Vec<u8>>,
    file: Option<Mutex<File>>,
    len: usize,
}

impl Blob {
    pub fn from_path(path: &Path) -> Result<Blob, String> {
        let file = File::open(path).map_err(|e| format!("无法打开文件：{e}"))?;
        let len = file
            .metadata()
            .map_err(|e| format!("无法读取文件大小：{e}"))?
            .len() as usize;
        Ok(Blob {
            mem: None,
            file: Some(Mutex::new(file)),
            len,
        })
    }

    pub fn from_vec(data: Vec<u8>) -> Blob {
        let len = data.len();
        Blob {
            mem: Some(data),
            file: None,
            len,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn read(&self, offset: usize, len: usize) -> Result<Vec<u8>, String> {
        let end = offset
            .checked_add(len)
            .ok_or_else(|| "偏移量溢出不合法".to_string())?;
        if end > self.len {
            return Err(format!(
                "数据越界：读取 {offset}+{len} 超出文件大小 {}",
                self.len
            ));
        }
        if let Some(mem) = &self.mem {
            return Ok(mem[offset..end].to_vec());
        }
        let mut guard = self
            .file
            .as_ref()
            .expect("blob 必须有数据来源")
            .lock()
            .map_err(|_| "文件句柄锁失败".to_string())?;
        guard
            .seek(SeekFrom::Start(offset as u64))
            .map_err(|e| format!("定位读取失败：{e}"))?;
        let mut buf = vec![0u8; len];
        guard
            .read_exact(&mut buf)
            .map_err(|e| format!("读取失败：{e}"))?;
        Ok(buf)
    }

    pub fn read_all(&self) -> Result<Vec<u8>, String> {
        self.read(0, self.len)
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub tag: u16,
    pub typ: u16,
    pub count: u32,
    /// absolute offset of the 12-byte entry inside the file
    pub pos: usize,
}

#[derive(Clone, Debug)]
pub struct Ifd {
    pub offset: u32,
    pub entries: Vec<Entry>,
    pub next: u32,
}

pub struct Tiff {
    pub blob: Blob,
    pub endian: Endian,
    pub ifd0_offset: u32,
}

impl Tiff {
    pub fn open(path: &Path) -> Result<Tiff, String> {
        Tiff::from_blob(Blob::from_path(path)?)
    }

    pub fn from_blob(blob: Blob) -> Result<Tiff, String> {
        if blob.len() < 8 {
            return Err("文件太小，不是有效的 TIFF/DNG".to_string());
        }
        let head = blob.read(0, 8)?;
        let endian = match &head[0..2] {
            b"II" => Endian::Little,
            b"MM" => Endian::Big,
            _ => return Err("不是 TIFF 文件（字节序标记无效）".to_string()),
        };
        let magic = endian.u16(&head[2..4]);
        if magic == 43 {
            return Err("暂不支持 BigTIFF 格式".to_string());
        }
        if magic != 42 {
            return Err(format!("TIFF 版本标记异常（{magic}）"));
        }
        let ifd0_offset = endian.u32(&head[4..8]);
        if ifd0_offset as usize >= blob.len() {
            return Err("IFD0 偏移超出文件范围".to_string());
        }
        Ok(Tiff {
            blob,
            endian,
            ifd0_offset,
        })
    }

    pub fn read_u16(&self, pos: usize) -> Result<u16, String> {
        let b = self.blob.read(pos, 2)?;
        Ok(self.endian.u16(&b))
    }

    pub fn read_u32(&self, pos: usize) -> Result<u32, String> {
        let b = self.blob.read(pos, 4)?;
        Ok(self.endian.u32(&b))
    }

    pub fn ifd(&self, offset: u32) -> Result<Ifd, String> {
        let base = offset as usize;
        let count = self.read_u16(base)? as usize;
        if count == 0 || count > 4096 {
            return Err(format!("IFD 条目数量异常（{count}）"));
        }
        let entries_end = base + 2 + count * 12;
        if entries_end + 4 > self.blob.len() {
            return Err("IFD 超出文件范围".to_string());
        }
        let raw = self.blob.read(base + 2, count * 12 + 4)?;
        let mut entries = Vec::with_capacity(count);
        for i in 0..count {
            let p = i * 12;
            let tag = self.endian.u16(&raw[p..p + 2]);
            let typ = self.endian.u16(&raw[p + 2..p + 4]);
            let cnt = self.endian.u32(&raw[p + 4..p + 8]);
            entries.push(Entry {
                tag,
                typ,
                count: cnt,
                pos: base + 2 + p,
            });
        }
        let next = self.endian.u32(&raw[count * 12..count * 12 + 4]);
        Ok(Ifd {
            offset,
            entries,
            next,
        })
    }

    pub fn entry<'a>(&'a self, ifd: &'a Ifd, tag: u16) -> Option<&'a Entry> {
        ifd.entries.iter().find(|e| e.tag == tag)
    }

    pub fn entry_value_len(&self, entry: &Entry) -> usize {
        let size = *TYPE_SIZE.get(entry.typ as usize).unwrap_or(&1);
        (size * entry.count as usize).min(self.blob.len())
    }

    /// Absolute position of the value bytes (inline slot or pointed-to area).
    pub fn entry_value_pos(&self, entry: &Entry) -> Result<usize, String> {
        let len = self.entry_value_len(entry);
        if len <= 4 {
            Ok(entry.pos + 8)
        } else {
            let off = self.read_u32(entry.pos + 8)?;
            let pos = off as usize;
            if pos + len > self.blob.len() {
                return Err("标签数据越界".to_string());
            }
            Ok(pos)
        }
    }

    pub fn entry_value(&self, entry: &Entry) -> Result<Vec<u8>, String> {
        let len = self.entry_value_len(entry);
        let pos = self.entry_value_pos(entry)?;
        if len == 0 {
            return Ok(Vec::new());
        }
        self.blob.read(pos, len)
    }

    pub fn u32_values(&self, entry: &Entry) -> Result<Vec<u32>, String> {
        let bytes = self.entry_value(entry)?;
        let mut out = Vec::with_capacity(entry.count as usize);
        if entry.typ == 3 {
            for chunk in bytes.chunks_exact(2) {
                out.push(self.endian.u16(chunk) as u32);
            }
        } else if entry.typ == 4 || entry.typ == 13 {
            for chunk in bytes.chunks_exact(4) {
                out.push(self.endian.u32(chunk));
            }
        } else if entry.typ == 1 {
            out.extend(bytes.iter().take(entry.count as usize).map(|b| *b as u32));
        } else {
            return Err(format!("标签 {} 的类型 {} 不是整数", entry.tag, entry.typ));
        }
        Ok(out)
    }

    pub fn u16_values(&self, entry: &Entry) -> Result<Vec<u16>, String> {
        let bytes = self.entry_value(entry)?;
        let mut out = Vec::with_capacity(entry.count as usize);
        if entry.typ == 3 || entry.typ == 8 {
            for chunk in bytes.chunks_exact(2) {
                out.push(self.endian.u16(chunk));
            }
        } else if entry.typ == 4 {
            for chunk in bytes.chunks_exact(4) {
                out.push(self.endian.u32(chunk) as u16);
            }
        } else if entry.typ == 1 {
            out.extend(bytes.iter().map(|b| *b as u16));
        }
        Ok(out)
    }

    pub fn u32_value(&self, entry: &Entry) -> Option<u32> {
        self.u32_values(entry).ok().and_then(|v| v.first().copied())
    }

    pub fn f64_values(&self, entry: &Entry) -> Result<Vec<f64>, String> {
        let bytes = self.entry_value(entry)?;
        let mut out: Vec<f64> = Vec::new();
        match entry.typ {
            1 => out.extend(bytes.iter().map(|b| *b as f64)),
            3 => {
                for c in bytes.chunks_exact(2) {
                    out.push(self.endian.u16(c) as f64);
                }
            }
            4 => {
                for c in bytes.chunks_exact(4) {
                    out.push(self.endian.u32(c) as f64);
                }
            }
            6 => out.extend(bytes.iter().map(|b| *b as i8 as f64)),
            8 => {
                for c in bytes.chunks_exact(2) {
                    out.push(self.endian.u16(c) as i16 as f64);
                }
            }
            9 => {
                for c in bytes.chunks_exact(4) {
                    out.push(self.endian.u32(c) as i32 as f64);
                }
            }
            5 => {
                for c in bytes.chunks_exact(8) {
                    let n = self.endian.u32(&c[0..4]) as f64;
                    let d = self.endian.u32(&c[4..8]) as f64;
                    out.push(if d == 0.0 { 0.0 } else { n / d });
                }
            }
            10 => {
                for c in bytes.chunks_exact(8) {
                    let n = self.endian.u32(&c[0..4]) as i32 as f64;
                    let d = self.endian.u32(&c[4..8]) as i32 as f64;
                    out.push(if d == 0.0 { 0.0 } else { n / d });
                }
            }
            11 => {
                for c in bytes.chunks_exact(4) {
                    out.push(f32::from_bits(self.endian.u32(c)) as f64);
                }
            }
            12 => {
                for c in bytes.chunks_exact(8) {
                    let bits =
                        self.endian.u32(&c[0..4]) as u64 | ((self.endian.u32(&c[4..8]) as u64) << 32);
                    out.push(f64::from_bits(bits));
                }
            }
            _ => {}
        }
        out.truncate(entry.count as usize);
        Ok(out)
    }

    pub fn ascii(&self, entry: &Entry) -> String {
        let Ok(bytes) = self.entry_value(entry) else {
            return String::new();
        };
        let s = String::from_utf8_lossy(&bytes);
        s.trim_end_matches('\0').trim().to_string()
    }
}
