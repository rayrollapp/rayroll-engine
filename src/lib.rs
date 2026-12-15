pub mod animation;
mod cache;
pub mod constraints;
pub mod deform;
pub mod expression;
mod layout;
mod media;
#[cfg(target_os = "macos")]
mod metal;
pub mod paint;
pub mod paths;
pub mod physics;
pub mod pose;
mod render;
pub mod rig;
pub mod rigid;
pub mod scene;
pub mod svg;
mod validation;

pub mod assets;
pub mod core;
pub mod curve;
pub mod director;
pub mod motion;

// Preserve the original scene and rendering API.
#[cfg(target_os = "macos")]
pub(crate) use self::core::DrawError;
pub use self::core::{
    Audio, Renderer, Scene, frame_png, frame_png_backend, render_mp4, render_mp4_backend,
};
