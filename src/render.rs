use crate::{
    core::{Backend, rgba_info},
    layout,
    media::Decoder,
    paths::{Geometry, Route},
    scene::{Blend, Effect, Kind, Node, Sample, Scene, inner_size},
    validation::MAX_PIXELS,
};
use anyhow::{Context, Result, ensure};
use skia_safe::{
    self as sk, Canvas, Color, FontMgr, Paint, Rect,
    textlayout::{FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, TextStyle},
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub struct Renderer<'a> {
    drawing: Drawing<'a>,
    pixels: Vec<u8>,
    #[cfg(target_os = "macos")]
    metal: Option<crate::metal::Metal>,
    #[cfg(target_os = "macos")]
    mode: Backend,
}

pub(crate) struct Drawing<'a> {
    scene: &'a Scene,
    fonts: FontCollection,
    layers: Vec<Layer<'a>>,
}

struct Layer<'a> {
    node: &'a Node,
    mask: Vec<Layer<'a>>,
    route: Option<Route<'a>>,
    content: Content<'a>,
}

enum Content<'a> {
    Group(Vec<Layer<'a>>),
    Shape(Option<Geometry<'a>>),
    Text(Option<TextCache>),
    Image(sk::Image),
    Svg(crate::svg::Document<'a>),
    Video {
        path: PathBuf,
        size: (u32, u32),
        decoder: Option<Box<Decoder>>,
    },
}

struct TextCache {
    width: f32,
    size: f32,
    paragraph: Paragraph,
    color: Color,
}

impl<'a> Drawing<'a> {
    pub fn new(scene: &'a Scene, base: &Path) -> Result<Self> {
        scene.validate(base)?;
        let manager = FontMgr::new();
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(manager.clone(), None);
        let layers = prepare(
            &scene.nodes,
            base,
            &manager,
            &mut HashMap::new(),
            (scene.width, scene.height),
        )?;
        Ok(Self {
            scene,
            fonts,
            layers,
        })
    }

    pub fn draw(&mut self, canvas: &Canvas, index: u32) -> Result<()> {
        let s = self.scene;
        let clock = s.clock(index as f64 / s.fps as f64);
        canvas.clear(s.background.sample(clock)?);
        let frame = Frame {
            canvas,
            fonts: &self.fonts,
            fps: s.fps,
            focal: s.focal_distance,
        };
        frame.draw(
            &mut self.layers,
            None,
            (s.width as f32, s.height as f32),
            clock,
            s.duration,
        )
    }
}

impl<'a> Renderer<'a> {
    pub fn new(scene: &'a Scene, base: &Path) -> Result<Self> {
        Self::with_mode(scene, base, Backend::preference()?)
    }

    pub(crate) fn with_mode(scene: &'a Scene, base: &Path, mode: Backend) -> Result<Self> {
        let drawing = Drawing::new(scene, base)?;
        #[cfg(target_os = "macos")]
        let metal = if mode == Backend::Cpu {
            None
        } else {
            match objc2::rc::autoreleasepool(|_| crate::metal::Metal::new()) {
                Ok(m) => Some(m),
                Err(e) if mode.can_fallback(&e) => None,
                Err(e) => return Err(e),
            }
        };
        #[cfg(not(target_os = "macos"))]
        let _ = mode;
        Ok(Self {
            drawing,
            pixels: Vec::new(),
            #[cfg(target_os = "macos")]
            metal,
            #[cfg(target_os = "macos")]
            mode,
        })
    }

    pub fn backend(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        if self.metal.is_some() {
            return "metal";
        }
        "cpu"
    }

    /// Render one zero-based frame. The returned buffer is premultiplied RGBA8.
    pub fn frame(&mut self, index: u32) -> Result<&[u8]> {
        let s = self.drawing.scene;
        ensure!(
            index < s.frames(),
            "frame {index} outside 0..{}",
            s.frames()
        );
        let info = rgba_info(s.width, s.height, sk::AlphaType::Premul);
        self.pixels.resize(info.compute_min_byte_size(), 0);

        #[cfg(target_os = "macos")]
        if let Some(metal) = &mut self.metal {
            let result = objc2::rc::autoreleasepool(|_| -> Result<()> {
                let mut surface = metal.surface(&info)?;
                self.drawing
                    .draw(surface.canvas(), index)
                    .context(crate::DrawError)?;
                ensure!(
                    surface.read_pixels(&info, &mut self.pixels, info.min_row_bytes(), (0, 0)),
                    "read Metal pixels"
                );
                Ok(())
            });
            match result {
                Ok(()) => return Ok(&self.pixels),
                Err(e) if self.mode.can_fallback(&e) => self.metal = None,
                Err(e) => return Err(e),
            }
        }
        {
            let mut surface = sk::surfaces::wrap_pixels(&info, &mut self.pixels, None, None)
                .context("create RGBA surface")?;
            self.drawing.draw(surface.canvas(), index)?;
        }
        Ok(&self.pixels)
    }
}
