//! JPEG helpers: header inspection, EXIF/XMP stripping, decode and encode.

use image::{ImageFormat, RgbImage};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};

#[derive(Clone, Copy, Debug)]
pub struct JpegMeta {
    pub width: u32,
    pub height: u32,
    pub components: u8,
    pub sampling: (u16, u16),
}

/// Parse SOI/SOF segments without decoding pixels.
pub fn inspect(buf: &[u8]) -> Result<JpegMeta, String> {
    if buf.len() < 4 || buf[0] != 0xFF || buf[1] != 0xD8 {
        return Err("不是 JPEG 数据".to_string());
    }
    let mut i = 2usize;
    while i + 1 < buf.len() {
        if buf[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = buf[i + 1];
        if marker == 0x00 || marker == 0xFF {
            i += 1;
            continue;
        }
        if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            i += 2;
            continue;
        }
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if i + 4 > buf.len() {
            break;
        }
        let len = u16::from_be_bytes([buf[i + 2], buf[i + 3]]) as usize;
        if len < 2 || i + 2 + len > buf.len() {
            return Err("JPEG 段长度异常".to_string());
        }
        let is_sof = matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        );
        if is_sof {
            let seg = &buf[i + 4..i + 2 + len];
            if seg.len() < 6 {
                return Err("JPEG SOF 段过短".to_string());
            }
            let height = u16::from_be_bytes([seg[1], seg[2]]) as u32;
            let width = u16::from_be_bytes([seg[3], seg[4]]) as u32;
            let components = seg[5];
            let mut sampling = (1u16, 1u16);
            if components >= 1 && seg.len() >= 8 {
                let s = seg[7];
                sampling = ((s >> 4) as u16, (s & 0x0F) as u16);
                if sampling.0 == 0 {
                    sampling = (1, 1);
                }
            }
            if width == 0 || height == 0 {
                return Err("JPEG 尺寸为零".to_string());
            }
            return Ok(JpegMeta {
                width,
                height,
                components,
                sampling,
            });
        }
        i += 2 + len;
    }
    Err("未在 JPEG 中找到 SOF 段".to_string())
}

/// Drop APP1 (EXIF / XMP) segments so the embedded preview does not carry a
/// second, possibly conflicting orientation. ICC (APP2) and Adobe (APP14) stay.
pub fn strip_app1(buf: &[u8]) -> Vec<u8> {
    if buf.len() < 4 || buf[0] != 0xFF || buf[1] != 0xD8 {
        return buf.to_vec();
    }
    let mut out = Vec::with_capacity(buf.len());
    out.extend_from_slice(&buf[..2]);
    let mut i = 2usize;
    while i + 1 < buf.len() {
        if buf[i] != 0xFF {
            out.extend_from_slice(&buf[i..]);
            return out;
        }
        let marker = buf[i + 1];
        if marker == 0xD8 {
            i += 2;
            continue;
        }
        if marker == 0xDA || marker == 0xD9 {
            out.extend_from_slice(&buf[i..]);
            return out;
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            out.extend_from_slice(&buf[i..i + 2]);
            i += 2;
            continue;
        }
        if i + 4 > buf.len() {
            out.extend_from_slice(&buf[i..]);
            return out;
        }
        let len = u16::from_be_bytes([buf[i + 2], buf[i + 3]]) as usize;
        if len < 2 || i + 2 + len > buf.len() {
            out.extend_from_slice(&buf[i..]);
            return out;
        }
        if marker != 0xE1 {
            out.extend_from_slice(&buf[i..i + 2 + len]);
        }
        i += 2 + len;
    }
    out.extend_from_slice(&buf[i..]);
    out
}

pub fn decode(buf: &[u8]) -> Result<RgbImage, String> {
    let img = image::load_from_memory_with_format(buf, ImageFormat::Jpeg)
        .map_err(|e| format!("JPEG 解码失败：{e}"))?;
    Ok(img.to_rgb8())
}

/// Encode baseline JPEG, 4:2:0 chroma subsampling (matches the DNG preview
/// YCbCrSubSampling tag written by the TIFF writer).
pub fn encode(img: &RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    if img.width() > 65535 || img.height() > 65535 {
        return Err("图像尺寸超出 JPEG 上限".to_string());
    }
    let mut out = Vec::new();
    {
        let mut enc = Encoder::new(&mut out, quality.clamp(60, 100));
        enc.set_sampling_factor(SamplingFactor::R_4_2_0);
        enc.encode(
            img.as_raw().as_slice(),
            img.width() as u16,
            img.height() as u16,
            ColorType::Rgb,
        )
        .map_err(|e| format!("JPEG 编码失败：{e}"))?;
    }
    Ok(out)
}
