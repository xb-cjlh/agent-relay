use crate::{api::Api, local::MAX_FILE};
use anyhow::{bail, Context, Result};
use image::GenericImageView;
use serde_json::Value;
use std::os::unix::fs::OpenOptionsExt;
use std::{fs::OpenOptions, io::Read, path::Path};

#[derive(Clone)]
pub struct AttachmentDraft {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub image: bool,
}
impl AttachmentDraft {
    pub fn from_value(v: Value, image: bool) -> Result<Self> {
        Ok(Self {
            id: v["id"].as_str().context("附件标识无效")?.into(),
            name: v["name"].as_str().context("附件名称无效")?.into(),
            size: v["size"].as_u64().context("附件大小无效")?,
            image,
        })
    }
}
pub fn compress_image(data: &[u8]) -> Result<(Vec<u8>, String)> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(180 * 1024 * 1024);
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    reader.limits(limits);
    let source = reader.decode()?;
    let (w, h) = source.dimensions();
    if w.max(h) <= 2048 && data.len() <= 1024 * 1024 && data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok((data.into(), "image/png".into()));
    }
    let mut image = source.thumbnail(2048, 2048).to_rgb8();
    for _ in 0..5 {
        for quality in [85, 72, 55, 40] {
            let mut out = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
                .encode_image(&image)?;
            if out.len() <= 1024 * 1024 {
                return Ok((out, "image/jpeg".into()));
            }
        }
        image = image::imageops::resize(
            &image,
            (image.width() * 3 / 4).max(1),
            (image.height() * 3 / 4).max(1),
            image::imageops::FilterType::Triangle,
        );
    }
    bail!("图片压缩失败")
}
pub async fn upload_file(api: &Api, path: &Path) -> Result<AttachmentDraft> {
    let mut bytes = Vec::new();
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    if !file.metadata()?.is_file() {
        bail!("请选择普通文件")
    }
    file.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE {
        bail!("单个附件最大 16 MiB")
    }
    let name = path
        .file_name()
        .context("附件名称无效")?
        .to_string_lossy()
        .into_owned();
    let image = is_image(path);
    let (bytes, mime) = if image {
        compress_image(&bytes)?
    } else {
        (bytes, "application/octet-stream".into())
    };
    AttachmentDraft::from_value(api.upload_bytes(&name, &mime, bytes, image).await?, image)
}

pub fn is_image(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    )
}
pub fn compress_rgba(image: image::RgbaImage) -> Result<(Vec<u8>, String)> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    image.write_to(&mut buffer, image::ImageFormat::Png)?;
    compress_image(buffer.get_ref())
}
