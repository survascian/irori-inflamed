//! Thumbnail passthrough (`hard_link` or atomic copy) and downscale encoding
//! for the on-disk art cache.

use std::path::Path;

use anyhow::{Context as _, Result};

use super::paths::write_atomic;

/// Maximum file size eligible for zero-decode thumbnail passthrough on small buckets.
const MAX_PASSTHROUGH_BYTES: u64 = 512 * 1024;
/// Maximum file size eligible for zero-decode passthrough on large hero buckets (`>= 1920`).
const MAX_PASSTHROUGH_LARGE_BYTES: u64 = 2 * 1024 * 1024;
/// JPEG quality for resized disk thumbnails.
const THUMB_JPEG_QUALITY: u8 = 90;

/// Maximum thumbnail height allowed for a given physical width bucket.
pub fn max_thumb_height(width: u32) -> u32 {
    width.saturating_mul(2)
}

/// Fast path for thumbnails that already match the target format and width:
/// checks only the file size and image header (no pixel decode), then
/// atomically hard-links (or copies across filesystems) `source` to `out`.
pub fn try_passthrough(source: &Path, width: u32, keep_alpha: bool, out: &Path) -> Result<bool> {
    let Ok(meta) = std::fs::metadata(source) else {
        return Ok(false);
    };
    let limit = if width >= 1920 {
        MAX_PASSTHROUGH_LARGE_BYTES
    } else {
        MAX_PASSTHROUGH_BYTES
    };
    if meta.len() == 0 || meta.len() > limit {
        return Ok(false);
    }
    let Ok(reader) = image::ImageReader::open(source).and_then(|r| r.with_guessed_format()) else {
        return Ok(false);
    };
    let expected = if keep_alpha {
        image::ImageFormat::Png
    } else {
        image::ImageFormat::Jpeg
    };
    if reader.format() != Some(expected) {
        return Ok(false);
    }
    let Ok((src_w, src_h)) = reader.into_dimensions() else {
        return Ok(false);
    };
    if src_w == 0 || src_h == 0 || src_w > width || src_h > max_thumb_height(width) {
        return Ok(false);
    }
    write_atomic(out, |tmp| {
        if std::fs::hard_link(source, tmp).is_err() {
            std::fs::copy(source, tmp)?;
        }
        Ok(())
    })?;
    Ok(true)
}

/// Decode a static image, falling back to the first animation frame for
/// multi-frame WebP / GIF / APNG artwork (such as SteamGridDB animated grids).
fn decode_first_frame(source: &Path) -> Result<image::DynamicImage> {
    let reader = image::ImageReader::open(source)?.with_guessed_format()?;
    let format = reader.format();
    match reader.decode() {
        Ok(img) => Ok(img),
        Err(first_err) => {
            use image::AnimationDecoder as _;
            let file = std::io::BufReader::new(std::fs::File::open(source)?);
            match format {
                Some(image::ImageFormat::WebP) => {
                    let dec = image::codecs::webp::WebPDecoder::new(file)?;
                    if let Some(frame) = dec.into_frames().next() {
                        return Ok(image::DynamicImage::ImageRgba8(frame?.into_buffer()));
                    }
                }
                Some(image::ImageFormat::Gif) => {
                    let dec = image::codecs::gif::GifDecoder::new(file)?;
                    if let Some(frame) = dec.into_frames().next() {
                        return Ok(image::DynamicImage::ImageRgba8(frame?.into_buffer()));
                    }
                }
                Some(image::ImageFormat::Png) => {
                    let dec = image::codecs::png::PngDecoder::new(file)?;
                    if dec.is_apng()?
                        && let Some(frame) = dec.apng()?.into_frames().next()
                    {
                        return Ok(image::DynamicImage::ImageRgba8(frame?.into_buffer()));
                    }
                }
                _ => {
                    // Fallback for animated `.webm`/`.mp4` assets (e.g. SteamGridDB video grids)
                    // using Irori's managed ffmpeg if present.
                    if let Some(img) = decode_video_first_frame(source) {
                        return Ok(img);
                    }
                }
            }
            Err(first_err).with_context(|| format!("decoding {}", source.display()))
        }
    }
}

fn decode_video_first_frame(source: &Path) -> Option<image::DynamicImage> {
    let header = {
        use std::io::Read as _;
        let mut buf = [0u8; 12];
        let mut f = std::fs::File::open(source).ok()?;
        if f.read(&mut buf).ok()? < 4 {
            return None;
        }
        buf
    };
    let is_webm = header.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]);
    let is_mp4 = header.get(4..8) == Some(b"ftyp");
    if !is_webm && !is_mp4 {
        return None;
    }
    let managed = irori_core::Paths::get()
        .tools_dir()
        .join("ffmpeg")
        .join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    let program = if managed.is_file() {
        managed
    } else {
        which::which("ffmpeg").ok()?
    };
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd
        .args([
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-i",
        ])
        .arg(source)
        .args(["-frames:v", "1", "-f", "image2pipe", "-vcodec", "png", "pipe:1"])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    image::load_from_memory_with_format(&out.stdout, image::ImageFormat::Png).ok()
}

/// Decode, downscale preserving aspect ratio, and atomically write a PNG or JPEG thumbnail.
pub fn resize(source: &Path, width: u32, keep_alpha: bool, out: &Path) -> Result<()> {
    let img = decode_first_frame(source)?;
    let max_height = max_thumb_height(width);
    let img = if img.width() > width || img.height() > max_height {
        img.resize(width, max_height, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    write_atomic(out, |tmp| {
        if keep_alpha {
            img.save_with_format(tmp, image::ImageFormat::Png)?;
        } else {
            let rgb = img.into_rgb8();
            let file = std::io::BufWriter::new(std::fs::File::create(tmp)?);
            image::codecs::jpeg::JpegEncoder::new_with_quality(file, THUMB_JPEG_QUALITY)
                .encode_image(&rgb)?;
        }
        Ok(())
    })
}
