pub use crate::cache::cached;
pub use crate::media::{Audio, ffmpeg_executable};
#[cfg(target_os = "macos")]
use crate::metal;
pub use crate::scene::{self, Scene};
use crate::{media, render};
pub use render::Renderer;

use anyhow::{Context, Result};
use skia_safe as sk;
use std::path::Path;

pub fn render_mp4(scene: &Scene, base: &Path, output: &Path) -> Result<()> {
    render_mp4_backend(scene, base, output).map(|_| ())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Backend {
    Auto,
    Cpu,
    #[cfg(target_os = "macos")]
    Metal,
}

impl Backend {
    pub fn preference() -> Result<Self> {
        match std::env::var("VELORA_BACKEND").as_deref() {
            Ok("auto") | Err(std::env::VarError::NotPresent) => Ok(Self::Auto),
            Ok("cpu") => Ok(Self::Cpu),
            #[cfg(target_os = "macos")]
            Ok("metal") => Ok(Self::Metal),
            #[cfg(not(target_os = "macos"))]
            Ok("metal") => anyhow::bail!("Metal requires macOS"),
            _ => anyhow::bail!("VELORA_BACKEND requires auto, cpu or metal"),
        }
    }

    #[cfg(target_os = "macos")]
    pub fn can_fallback(self, error: &anyhow::Error) -> bool {
        self == Self::Auto && !error.is::<DrawError>()
    }
}

pub(crate) fn rgba_info(width: u32, height: u32, alpha: sk::AlphaType) -> sk::ImageInfo {
    sk::ImageInfo::new(
        (width as i32, height as i32),
        sk::ColorType::RGBA8888,
        alpha,
        None,
    )
}

#[cfg(target_os = "macos")]
#[derive(Debug)]
pub(crate) struct DrawError;
#[cfg(target_os = "macos")]
impl std::fmt::Display for DrawError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("draw scene")
    }
}

pub fn render_mp4_backend(scene: &Scene, base: &Path, output: &Path) -> Result<&'static str> {
    let mode = Backend::preference()?;
    // Reject a value that would fail on a later frame before encoding starts.
    scene.validate_frames(base)?;
    #[cfg(target_os = "macos")]
    if mode != Backend::Cpu {
        let mut drawing = render::Drawing::new(scene, base)?;
        let mut retry = false;
        let result = media::hardware_export(scene, base, output, |path| {
            let result = objc2::rc::autoreleasepool(|_| {
                metal::Metal::new()?.encode(&mut drawing, scene, path)
            });
            retry = result.as_ref().is_err_and(|e| mode.can_fallback(e));
            result
        });
        match result {
            Ok(()) => return Ok("metal-videotoolbox"),
            Err(_) if retry => {}
            Err(error) => return Err(error),
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = mode;
    let mut renderer = Renderer::with_mode(scene, base, Backend::Cpu)?;
    let mut encoder = media::Encoder::new(output, base, scene)?;
    for i in scene.output_frames() {
        encoder.write(renderer.frame(i).with_context(|| format!("frame {i}"))?)?;
        scene.report(i);
    }
    encoder.finish()?;
    Ok("cpu-libx264")
}

pub fn frame_png(scene: &Scene, base: &Path, index: u32) -> Result<Vec<u8>> {
    Ok(frame_png_backend(scene, base, index)?.0)
}

pub fn frame_png_backend(
    scene: &Scene,
    base: &Path,
    index: u32,
) -> Result<(Vec<u8>, &'static str)> {
    let mut renderer = Renderer::new(scene, base)?;
    let rgba = renderer.frame(index)?;
    let info = rgba_info(scene.width, scene.height, sk::AlphaType::Premul);
    let image = sk::images::raster_from_data(&info, sk::Data::new_copy(rgba), info.min_row_bytes())
        .context("make frame image")?;
    let encoded = image
        .encode(None, sk::EncodedImageFormat::PNG, None)
        .context("encode PNG")?;
    Ok((encoded.as_bytes().to_vec(), renderer.backend()))
}
