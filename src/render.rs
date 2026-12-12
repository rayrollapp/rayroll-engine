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

struct Frame<'a> {
    canvas: &'a Canvas,
    fonts: &'a FontCollection,
    fps: u32,
    focal: f32,
}

impl Frame<'_> {
    fn draw(
        &self,
        layers: &mut [Layer],
        parent: Option<&Node>,
        size: (f32, f32),
        time: Sample,
        duration: f64,
    ) -> Result<()> {
        let available = inner_size(size, parent.map_or(0., |p| p.padding));
        let mut active = Vec::new();
        let mut items = Vec::new();
        for (i, layer) in layers.iter_mut().enumerate() {
            let n = layer.node;
            let Some((t, d)) = n.local_sample(time, duration) else {
                layer.release_video();
                continue;
            };
            n.check_dynamic(t).with_context(|| format!("node {i}"))?;
            let (mut w, mut h) = n.size_with(available, |v| v.sample(t));
            if let Content::Text(cache) = &mut layer.content {
                let size = n.font_size.sample(t).max(0.01);
                let paragraph = paragraph(cache, n, self.fonts, w, size, n.fill.sample(t)?);
                if n.width.is_none() {
                    w = paragraph.longest_line().ceil().min(w);
                }
                if n.height.is_none() {
                    h = paragraph.height();
                }
            }
            active.push((i, d));
            items.push((n, t, w, h));
        }
        let bounds = layout::arrange(parent, size.0, size.1, &items)?;
        for (((i, d), (n, t, _, _)), rect) in active.into_iter().zip(items).zip(bounds) {
            if rect.is_empty() {
                continue;
            }
            let saved = self.canvas.save();
            let result = self.paint(&mut layers[i], rect, t, d);
            self.canvas.restore_to_count(saved);
            result.with_context(|| {
                format!(
                    "node {i} ({}) at {:.4}s",
                    n.id.as_deref().unwrap_or("unnamed"),
                    t.seconds
                )
            })?;
        }
        Ok(())
    }

    fn paint(&self, layer: &mut Layer, rect: Rect, t: Sample, d: f64) -> Result<()> {
        let n = layer.node;
        let c = self.canvas;
        let (w, h) = (rect.width(), rect.height());
        let bounds = Rect::from_wh(w, h);
        c.translate((rect.left, rect.top));
        let mut opacity = n.opacity.sample(t).clamp(0., 1.);
        let mut wipe = 1_f32;
        for (transition, elapsed, sign) in
            [(&n.enter, t.seconds, 1.), (&n.exit, d - t.seconds, -1.)]
        {
            if let Some(tr) = transition {
                let fraction = (elapsed / tr.duration).clamp(0., 1.) as f32;
                let offset = sign * (1. - fraction);
                let slide = |x, y| {
                    c.translate((x, y));
                };
                match tr.kind {
                    Effect::Fade => opacity *= fraction,
                    Effect::SlideLeft => slide(w * offset, 0.),
                    Effect::SlideRight => slide(-w * offset, 0.),
                    Effect::SlideUp => slide(0., h * offset),
                    Effect::SlideDown => slide(0., -h * offset),
                    Effect::Wipe => wipe = wipe.min(fraction),
                }
            }
        }
        // A spring may undershoot zero. A negative scale would mirror the layer.
        let scale = n.scale.sample(t).max(0.);
        if opacity == 0. || scale == 0. {
            return Ok(());
        }
        let path = match &layer.content {
            Content::Shape(Some(path)) => Some(path.bounds()),
            _ => None,
        };
        let plane = n.anchor_box((w, h), path);
        let ax = plane.left + n.anchor_x * plane.width();
        let ay = plane.top + n.anchor_y * plane.height();
        let (position, angle) = if let Some(route) = &layer.route {
            route.sample(t)?
        } else {
            (sk::Point::new(ax, ay), 0.)
        };
        c.translate(position)
            .rotate(n.rotation.sample(t) + angle, None);
        if let Some(matrix) = n.projection(t, self.focal, (plane.width(), plane.height()), scale)? {
            c.concat(sk::Matrix::default().set_9(&matrix));
        }
        c.scale((scale, scale)).translate((-ax, -ay));
        // A child can extend beyond its tilted parent, even with no local tilt.
        let m = c.local_to_device_as_3x3();
        if m.has_perspective() {
            let nearest = m[8]
                + (m.persp_x() * plane.left).min(m.persp_x() * plane.right)
                + (m.persp_y() * plane.top).min(m.persp_y() * plane.bottom);
            ensure!(
                m.is_finite() && nearest > 0.,
                "nested projection crosses the camera plane"
            );
        }
        if n.clip || wipe < 1. {
            c.clip_rect(Rect::from_wh(w * wipe, h), None, true);
        }
        let blur = n.blur.sample(t).max(0.);
        if opacity < 1. || blur > 0. || !layer.mask.is_empty() || n.blend != Blend::Normal {
            let mut p = Paint::default();
            p.set_alpha_f(opacity).set_blend_mode(n.blend.skia());
            if blur > 0. {
                p.set_image_filter(sk::image_filters::blur((blur, blur), None, None, None));
            }
            c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&p));
        }
        match &mut layer.content {
            Content::Group(children) => self.draw(children, Some(n), (w, h), t, d)?,
            Content::Shape(path) => {
                let sampled = path.as_ref().map(|path| path.sample(t)).transpose()?;
                shape(c, n, sampled.as_ref(), bounds, t)?;
            }
            Content::Text(Some(text)) => text.paragraph.paint(c, (0., 0.)),
            Content::Text(None) => {}
            Content::Image(image) => draw_image(c, image, bounds),
            Content::Svg(dom) => dom.draw(c, (w, h), t)?,
            Content::Video {
                path,
                decoder,
                size,
            } => {
                let (dw, dh) = *size;
                if decoder.is_none() {
                    *decoder = Some(Box::new(Decoder::new(path, n.trim, dw, dh, self.fps)?));
                }
                let decoder = decoder.as_mut().context("missing decoder")?;
                let index = t.frame(self.fps);
                let data = sk::Data::new_copy(decoder.frame(index)?);
                let info = rgba_info(dw, dh, sk::AlphaType::Unpremul);
                let image = sk::images::raster_from_data(&info, data, info.min_row_bytes())
                    .context("invalid decoded frame")?;
                draw_image(c, &image, bounds);
            }
        }
        if !layer.mask.is_empty() {
            let mut alpha = Paint::default();
            alpha.set_blend_mode(sk::BlendMode::DstIn);
            c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&alpha));
            self.draw(&mut layer.mask, None, (w, h), t, d)?;
            c.restore();
        }
        Ok(())
    }
}

impl Layer<'_> {
    fn release_video(&mut self) {
        self.mask.iter_mut().for_each(Self::release_video);
        match &mut self.content {
            Content::Video { decoder, .. } => *decoder = None,
            Content::Group(children) => children.iter_mut().for_each(Self::release_video),
            _ => {}
        }
    }
}

fn draw_image(c: &Canvas, image: &sk::Image, bounds: Rect) {
    c.draw_image_rect_with_sampling_options(
        image,
        None,
        bounds,
        sk::FilterMode::Linear,
        &Paint::default(),
    );
}

fn paragraph<'a>(
    cache: &'a mut Option<TextCache>,
    n: &Node,
    fonts: &FontCollection,
    width: f32,
    size: f32,
    color: Color,
) -> &'a Paragraph {
    if cache
        .as_ref()
        .is_none_or(|entry| entry.width != width || entry.size != size || entry.color != color)
    {
        let mut style = TextStyle::new();
        style
            .set_font_families(&[n.font.as_str()])
            .set_font_size(size)
            .set_color(color);
        if n.bold {
            style.set_font_style(sk::FontStyle::bold());
        }
        let mut builder = ParagraphBuilder::new(&ParagraphStyle::new(), fonts.clone());
        builder
            .push_style(&style)
            .add_text(n.text.as_deref().unwrap_or_default());
        let mut paragraph = builder.build();
        paragraph.layout(width);
        *cache = Some(TextCache {
            width,
            size,
            paragraph,
            color,
        });
    }
    &cache.as_ref().unwrap().paragraph
}

fn shape(c: &Canvas, n: &Node, path: Option<&sk::Path>, bounds: Rect, t: Sample) -> Result<()> {
    let mut paint = Paint::default();
    paint.set_anti_alias(true).set_color(n.fill.sample(t)?);
    if let Some(g) = &n.gradient {
        let (sin, cos) = g.angle.sample(t).to_radians().sin_cos();
        let (x, y) = (bounds.width() / 2., bounds.height() / 2.);
        let len = x * cos.abs() + y * sin.abs();
        let (dx, dy) = (len * cos, len * sin);
        let colors = [g.from.sample(t)?, g.to.sample(t)?];
        paint
            .set_color(Color::WHITE)
            .set_shader(sk::gradient_shader::linear(
                ((x - dx, y - dy), (x + dx, y + dy)),
                colors.as_slice(),
                None,
                sk::TileMode::Clamp,
                None,
                None,
            ));
    }
    let draw = |p: &Paint| {
        if let Some(path) = path {
            c.draw_path(path, p);
        } else if n.kind == Kind::Ellipse {
            c.draw_oval(bounds, p);
        } else {
            let r = n.radius.sample(t).max(0.);
            c.draw_round_rect(bounds, r, r, p);
        }
    };
    draw(&paint);
    if let Some(stroke) = &n.stroke {
        paint
            .set_shader(None)
            .set_color(stroke.sample(t)?)
            .set_style(sk::PaintStyle::Stroke)
            .set_stroke_width(n.stroke_width);
        draw(&paint);
    }
    Ok(())
}
