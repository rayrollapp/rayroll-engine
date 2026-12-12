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

fn prepare<'a>(
    nodes: &'a [Node],
    base: &Path,
    fonts: &FontMgr,
    images: &mut HashMap<PathBuf, sk::Image>,
    canvas_size: (u32, u32),
) -> Result<Vec<Layer<'a>>> {
    nodes
        .iter()
        .enumerate()
        .map(|(i, node)| {
            let content = match node.kind {
                Kind::Group => {
                    Content::Group(prepare(&node.children, base, fonts, images, canvas_size)?)
                }
                Kind::Text => Content::Text(None),
                Kind::Path => Content::Shape(Some(
                    Geometry::new(
                        crate::paths::parse(node.path.as_deref().unwrap_or_default())
                            .with_context(|| format!("path node {i}"))?,
                        node.morph.as_ref(),
                        node.reveal.as_ref(),
                        1.,
                    )
                    .with_context(|| format!("path node {i}"))?,
                )),
                Kind::Rectangle | Kind::Ellipse => Content::Shape(None),
                Kind::Video => {
                    // Validate the fixed decode allocation before starting any export.
                    let (w, h) = (canvas_size.0 as f32, canvas_size.1 as f32);
                    let w = node.width.as_ref().map_or(w, |v| v.maximum(w));
                    let h = node.height.as_ref().map_or(h, |v| v.maximum(h));
                    let (w, h) = (w.round().max(1.) as u32, h.round().max(1.) as u32);
                    ensure!(
                        u64::from(w) * u64::from(h) <= u64::from(MAX_PIXELS),
                        "video too large at node {i}"
                    );
                    Content::Video {
                        path: node.media_path(base)?,
                        size: (w, h),
                        decoder: None,
                    }
                }
                Kind::Image => {
                    let path = node.media_path(base)?;
                    if !images.contains_key(&path) {
                        let bytes = fs::read(&path)?;
                        let image = sk::Image::from_encoded(sk::Data::new_copy(&bytes))
                            .with_context(|| format!("invalid image {}", path.display()))?;
                        images.insert(path.clone(), image);
                    }
                    Content::Image(images[&path].clone())
                }
                Kind::Svg => {
                    let path = node.media_path(base)?;
                    Content::Svg(
                        crate::svg::Document::new(
                            &fs::read(&path)?,
                            fonts,
                            &node.elements,
                            canvas_size,
                        )
                        .with_context(|| format!("SVG {}", path.display()))?,
                    )
                }
            };
            let route = Route::prepare(node.motion_path.as_ref(), 1.)
                .with_context(|| format!("motion_path at node {i}"))?;
            let mask = if let Some(m) = node.mask.as_deref() {
                prepare(std::slice::from_ref(m), base, fonts, images, canvas_size)?
            } else {
                Vec::new()
            };
            Ok(Layer {
                node,
                mask,
                content,
                route,
            })
        })
        .collect()
}
