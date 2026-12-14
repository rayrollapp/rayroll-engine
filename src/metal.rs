use crate::{Scene, render::Drawing};
use anyhow::{Context, Result, bail, ensure};
use skia_safe::{
    self as sk,
    gpu::{self, mtl},
};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::Path,
    ptr,
};

type Handle = *mut c_void;
type Failure = *const c_char;

unsafe extern "C" {
    fn vel_create(device: *mut Handle, queue: *mut Handle) -> Handle;
    fn vel_drop(target: Handle);
    fn vel_start(target: Handle, path: *const c_char, w: i32, h: i32, fps: i32) -> Failure;
    fn vel_texture(target: Handle, texture: *mut Handle) -> Failure;
    fn vel_submit(target: Handle, index: u32) -> Failure;
    fn vel_finish(target: Handle, frames: u32) -> Failure;
}

struct Target(Handle);
impl Drop for Target {
    fn drop(&mut self) {
        // SAFETY: this is the sole owner of the retained vel_create result.
        unsafe { vel_drop(self.0) }
    }
}

// SAFETY: call immediately with an error returned by the live target.
// Its UTF-8 description remains valid until the next native call.
unsafe fn check(error: Failure) -> Result<()> {
    if !error.is_null() {
        let message = unsafe { CStr::from_ptr(error) }.to_string_lossy();
        bail!("{message}");
    }
    Ok(())
}

pub(crate) struct Metal {
    // Drop Skia first so any outstanding work completes before the target
    // releases a frame that failed before its completion marker was committed.
    context: gpu::DirectContext,
    target: Target,
}

impl Metal {
    pub fn new() -> Result<Self> {
        let mut device = ptr::null_mut();
        let mut queue = ptr::null_mut();
        // SAFETY: both outputs are initialized on success and retained by target.
        let raw = unsafe { vel_create(&mut device, &mut queue) };
        ensure!(!raw.is_null(), "Metal device unavailable");
        let target = Target(raw);
        let backend = unsafe { mtl::BackendContext::new(device.cast(), queue.cast()) };
        let context = gpu::direct_contexts::make_metal(&backend, None)
            .context("create Skia Metal context")?;
        Ok(Self { context, target })
    }

    pub fn surface(&mut self, info: &sk::ImageInfo) -> Result<sk::Surface> {
        gpu::surfaces::render_target(
            &mut self.context,
            gpu::Budgeted::Yes,
            info,
            None,
            gpu::SurfaceOrigin::TopLeft,
            None,
            None,
            None,
        )
        .context("allocate Metal surface")
    }

    pub fn encode(mut self, drawing: &mut Drawing, scene: &Scene, path: &Path) -> Result<()> {
        let path = CString::new(path.as_os_str().as_encoded_bytes())?;
        let dims = (scene.width as i32, scene.height as i32);
        let target = self.target.0;
        // SAFETY: one writer per target. The path is valid through the call.
        unsafe {
            check(vel_start(
                target,
                path.as_ptr(),
                dims.0,
                dims.1,
                scene.fps as i32,
            ))?;
        }
        let range = scene.output_frames();
        for index in range.clone() {
            objc2::rc::autoreleasepool(|_| -> Result<()> {
                let mut texture = ptr::null_mut();
                // SAFETY: the target retains the pixel buffer and Metal view
                // through GPU completion and ordered handoff to the writer.
                let mut surface = unsafe {
                    check(vel_texture(target, &mut texture))?;
                    let info = mtl::TextureInfo::new(texture.cast());
                    let rt = gpu::backend_render_targets::make_mtl(dims, &info);
                    gpu::surfaces::wrap_backend_render_target(
                        &mut self.context,
                        &rt,
                        gpu::SurfaceOrigin::TopLeft,
                        sk::ColorType::BGRA8888,
                        None,
                        None,
                    )
                    .context("wrap shared Metal texture")?
                };
                drawing
                    .draw(surface.canvas(), index)
                    .context(crate::DrawError)?;
                self.context.flush_surface(&mut surface);
                ensure!(
                    self.context.submit(gpu::SyncCpu::No),
                    "Metal command submission failed"
                );
                drop(surface);
                unsafe { check(vel_submit(target, index - range.start)) }
            })
            .with_context(|| format!("Metal frame {index}"))?;
            scene.report(index);
        }
        // SAFETY: the target drains the remaining submitted frames in order
        // and lives through writer completion.
        unsafe { check(vel_finish(target, range.end - range.start)) }
    }
}
