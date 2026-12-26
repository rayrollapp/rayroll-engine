use crate::{
    core::{Backend, rgba_info},
    expression::Bounds,
    layout,
    media::Decoder,
    paths::{Geometry, Measured, Route},
    scene::{Blend, Effect, Kind, Node, Sample, Scene, inner_size},
    validation::MAX_PIXELS,
};
use anyhow::{Context, Result, ensure};
use skia_safe::{
    self as sk, Canvas, Color, FontMgr, Paint, Rect,
    textlayout::{FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, TextStyle},
};
use std::{
    cell::{OnceCell, RefCell},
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
    layers: Layers,
    base: PathBuf,
    manager: FontMgr,
    first: usize,
    report: Option<RefCell<Report>>,
    checking: bool,
}

#[derive(Default)]
struct Layers {
    items: Vec<Layer>,
    order: Vec<usize>,
    world: Option<Box<crate::rigid::World>>,
    /// The parent group's solved rig, read by children that name a bone.
    bones: std::collections::BTreeMap<String, sk::Matrix>,
}

struct Layer {
    source_index: usize,
    rotation: f32,
    overlay: bool,
    links: crate::scene::Links,
    node: Node,
    mask: Layers,
    route: Option<Route>,
    chain: Option<Box<crate::physics::Chain>>,
    stepper: Option<crate::physics::Stepper>,
    texture: Option<sk::Shader>,
    field: Option<sk::ImageFilter>,
    content: Content,
}

enum Content {
    Group(Layers),
    Shape(Option<Geometry>),
    Text(Option<TextCache>),
    Image(sk::Image),
    Svg(crate::svg::Document),
    Video { path: PathBuf, size: (u32, u32), decoder: Option<Box<Decoder>> },
}

struct TextCache {
    text: String,
    width: f32,
    size: f32,
    paragraph: Paragraph,
    color: Color,
}

impl<'a> Drawing<'a> {
    fn empty(scene: &'a Scene, base: &Path, checking: bool) -> Self {
        let manager = FontMgr::new();
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(manager.clone(), None);
        Self {
            scene,
            fonts,
            manager,
            base: base.into(),
            layers: Layers::default(),
            first: 0,
            report: None,
            checking,
        }
    }
    pub fn new(scene: &'a Scene, base: &Path) -> Result<Self> {
        let mut drawing = Self::empty(scene, base, false);
        if scene.plan.is_some() {
            for i in scene.shots() {
                drawing.shot(i)?;
            }
        } else {
            scene.validate(base)?;
            drawing.layers = drawing.prepare(scene.nodes.clone(), &mut HashMap::new(), false)?;
        }
        Ok(drawing)
    }

    fn prepare(
        &self,
        nodes: Vec<Node>,
        images: &mut HashMap<PathBuf, sk::Image>,
        prune: bool,
    ) -> Result<Layers> {
        let (mut order, links) = crate::scene::check_links(&nodes, None, None)?;
        let base = &self.base;
        let fonts = &self.manager;
        let canvas_size = (self.scene.width, self.scene.height);
        // Only prune independent free-layout siblings during geometry validation.
        // Keep the indices from the authored list for error reporting.
        let items = nodes
            .into_iter()
            .zip(links)
            .enumerate()
            .filter(|(_, (n, links))| {
                !prune || n.needs_geometry_pass() || links.watched || links.guiding
            })
            .map(|(i, (mut node, links))| {
                let content = match node.kind {
                    Kind::Group => {
                        let independent = prune
                            && node.camera.is_none()
                            && !node.tilted()
                            && node.layout == crate::scene::Layout::Free;
                        Content::Group(self.prepare(
                            std::mem::take(&mut node.children),
                            images,
                            independent,
                        )?)
                    }
                    Kind::Text => Content::Text(None),
                    Kind::Path => {
                        let label = || format!("path node {i}");
                        let p = node.local_path().with_context(label)?;
                        let g = Geometry::new(p, node.morph.as_ref(), node.reveal.as_ref(), 1.);
                        Content::Shape(Some(g.with_context(label)?))
                    }
                    Kind::Rectangle | Kind::Ellipse | Kind::Curve => Content::Shape(None),
                    Kind::Image | Kind::Video | Kind::Svg
                        if self.checking && !node.svg_geometry() =>
                    {
                        Content::Shape(None)
                    }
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
                        Content::Video { path: node.media_path(base)?, size: (w, h), decoder: None }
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
                        let bytes = fs::read(&path)?;
                        let svg =
                            crate::svg::Document::new(&bytes, fonts, &node.elements, canvas_size);
                        Content::Svg(svg.with_context(|| format!("SVG {}", path.display()))?)
                    }
                };
                let route = Route::prepare(node.motion_path.as_ref(), 1.)
                    .with_context(|| format!("motion_path at node {i}"))?;
                let mask = if let Some(m) = node.mask.take() {
                    self.prepare(vec![*m], images, false)?
                } else {
                    Layers::default()
                };
                Ok(Layer {
                    source_index: i,
                    rotation: 0.,
                    links,
                    overlay: node.overlay(),
                    texture: node.texture.as_ref().map(|n| n.shader()).transpose()?,
                    field: node.displacement.as_ref().map(|d| d.field()).transpose()?,
                    node,
                    mask,
                    content,
                    route,
                    chain: None,
                    stepper: None,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        if prune && !order.is_empty() {
            let mut kept = vec![None; order.len()];
            for (i, layer) in items.iter().enumerate() {
                kept[layer.source_index] = Some(i);
            }
            order = order.into_iter().filter_map(|i| kept[i]).collect();
        }
        Ok(Layers { items, order, world: None, bones: Default::default() })
    }
    fn shot(&self, i: usize) -> Result<Layer> {
        let root = self.scene.shot(i, &self.base, false)?;
        Ok(self
            .prepare(vec![root], &mut HashMap::new(), false)
            .with_context(|| format!("sequence[{i}]"))?
            .items
            .remove(0))
    }

    pub fn draw(&mut self, canvas: &Canvas, index: u32) -> Result<()> {
        let s = self.scene;
        let clock = s.clock(index as f64 / s.fps as f64);
        if s.plan.is_some() {
            let range = s.active(clock);
            if self.first != range.start || self.layers.items.len() != range.len() {
                let mut old = std::mem::take(&mut self.layers.items);
                // Pop in reverse to reuse the overlap, including after a backwards seek.
                for i in range.clone().rev() {
                    let layer = if i >= self.first && i - self.first < old.len() {
                        old.remove(i - self.first)
                    } else {
                        self.shot(i)?
                    };
                    self.layers.items.push(layer);
                }
                self.layers.items.reverse();
                self.first = range.start;
            }
        }
        canvas.clear(s.background.sample(clock)?);
        self.draw_layers(canvas, clock)
    }
    fn draw_layers(&mut self, canvas: &Canvas, clock: Sample) -> Result<()> {
        let s = self.scene;
        let frame = Frame {
            canvas,
            fonts: &self.fonts,
            fps: s.fps,
            focal: s.focal_distance,
            checking: self.checking,
            report: self.report.as_ref(),
            viewport: Rect::from_wh(s.width as f32, s.height as f32),
        };
        frame.draw(
            &mut self.layers,
            None,
            (s.width as f32, s.height as f32),
            clock,
            s.camera.as_ref(),
        )
    }
}

#[derive(Default)]
struct Report {
    warnings: Vec<String>,
    visible: Vec<String>,
}
impl Scene {
    /// Inspect layout at a playback time without decoding video or rasterizing pixels.
    pub fn diagnose(
        &self,
        base: &Path,
        at: f64,
        expected: &[(&str, bool)],
    ) -> Result<serde_json::Value> {
        self.validate(base)?;
        ensure!((0.0..self.playback_duration()).contains(&at), "time outside scene");
        let index = Sample::new(at).frame(self.fps).min(self.frames() - 1);
        let mut d = Drawing::empty(self, base, true);
        d.report = Some(RefCell::default());
        if self.plan.is_none() {
            d.layers = d.prepare(self.nodes.clone(), &mut HashMap::new(), false)?;
        }
        let mut surface = sk::surfaces::null((self.width as i32, self.height as i32))
            .context("diagnostic surface")?;
        d.draw(surface.canvas(), index)?;
        let Report { mut warnings, visible } = d.report.unwrap().into_inner();
        for &(id, want) in expected {
            if visible.iter().any(|v| v == id) != want {
                let state = if want { "visible" } else { "hidden" };
                warnings.push(format!("expected {id} to be {state}"));
            }
        }
        Ok(
            serde_json::json!({"frame":index,"time":f64::from(index)/f64::from(self.fps),"visible":visible,"warnings":warnings}),
        )
    }
}

// Reuse actual layout and transforms without allocating pixels, opening media or encoding.
pub(crate) fn check_geometry(
    scene: &Scene,
    base: &Path,
    nodes: &[Node],
    frames: impl Iterator<Item = u32>,
) -> Result<()> {
    let mut drawing = Drawing::empty(scene, base, true);
    drawing.layers =
        drawing.prepare(nodes.to_vec(), &mut HashMap::new(), scene.camera.is_none())?;
    let mut surface = sk::surfaces::null((scene.width as i32, scene.height as i32))
        .context("geometry check surface")?;
    for i in frames {
        drawing
            .draw_layers(surface.canvas(), scene.clock(i as f64 / scene.fps as f64))
            .with_context(|| format!("frame {i}"))?;
    }
    Ok(())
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
        ensure!(index < s.frames(), "frame {index} outside 0..{}", s.frames());
        let info = rgba_info(s.width, s.height, sk::AlphaType::Premul);
        self.pixels.resize(info.compute_min_byte_size(), 0);

        #[cfg(target_os = "macos")]
        if let Some(metal) = &mut self.metal {
            let result = objc2::rc::autoreleasepool(|_| -> Result<()> {
                let mut surface = metal.surface(&info)?;
                self.drawing.draw(surface.canvas(), index).context(crate::DrawError)?;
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

#[derive(Clone, Copy)]
struct Frame<'a> {
    canvas: &'a Canvas,
    fonts: &'a FontCollection,
    fps: u32,
    focal: f32,
    report: Option<&'a RefCell<Report>>,
    viewport: Rect,
    checking: bool,
}

fn spatial(v: &crate::scene::Value, t: Sample, b: &Bounds, name: &str) -> Result<f32> {
    if let crate::scene::Value::Expression(e) = v {
        let x = e.evaluate(t, Some(b)) as f32;
        e.scoped(&t)?;
        ensure!(
            crate::scene::property_range(name)?.contains(&x),
            "invalid spatial {name} at {}s",
            t.seconds
        );
        return Ok(x);
    }
    let x = v.sample(t);
    Ok(if matches!(name, "width" | "height") { x.max(0.) } else { x })
}
impl Frame<'_> {
    fn draw(
        &self,
        layers: &mut Layers,
        parent: Option<&Node>,
        size: (f32, f32),
        time: Sample,
        camera: Option<&crate::scene::Camera>,
    ) -> Result<()> {
        let available = inner_size(size, parent.map_or(0., |p| p.padding));
        let Layers { items: layers, order, world, bones: skeleton } = layers;
        if layers.iter().any(|l| l.node.body.is_some()) {
            let tick = time.frame(120);
            if world.as_ref().is_none_or(|w| w.tick > tick) {
                let mut w = crate::rigid::World::new();
                for (i, l) in layers.iter().enumerate().filter(|(_, l)| l.node.body.is_some()) {
                    w.add(i, &l.node, time).with_context(|| l.label())?;
                }
                *world = Some(Box::new(w));
            }
            world.as_mut().unwrap().advance(tick, time, |i| &layers[i].node);
        }
        let mut guides = HashMap::<usize, OnceCell<Measured>>::new();
        let mut poses = vec![None; layers.len()];
        let mut skeletons = vec![std::collections::BTreeMap::new(); layers.len()];
        let mut items = Vec::new();
        for (layer, pose) in layers.iter_mut().zip(&mut poses) {
            let Some(t) = layer.node.local_sample(time) else {
                layer.release_video();
                continue;
            };
            let n = &layer.node;
            if n.simulate.is_none() {
                n.check_dynamic(t).with_context(|| layer.label())?;
            }
            for &source in layer.links.paths.iter().chain(&layer.links.guide) {
                guides.entry(source).or_default();
            }
            if !layer.overlay && n.guide().is_none() {
                let (w, h) = self.measure(layer, available, t, None)?;
                items.push((&layer.node, layer.node.position_time(t), w, h));
            }
            *pose = Some((t, None, None));
        }
        let mut layout = layout::arrange(parent, size.0, size.1, &items)?.into_iter();
        for (layer, pose) in layers.iter().zip(&mut poses) {
            if let Some((_, rect, _)) = pose {
                let n = &layer.node;
                if !layer.overlay && n.guide().is_none() {
                    *rect = layout.next();
                }
            }
        }

        // Resolve in dependency order, keeping layout and paint in authored order.
        let mut views = Bounds::new();
        for index in 0..layers.len() {
            let i = order.get(index).copied().unwrap_or(index);
            let Some((t, rect, follow)) = poses[i].as_mut() else {
                continue;
            };
            let layer = &mut layers[i];
            let n = &layer.node;
            let guide = layer.links.guide.and_then(|j| guides.get(&j)?.get());
            let missing =
                |(id, path): (&String, bool)| views.get(id).is_none_or(|v| path && v.2.is_none());
            if (layer.links.guide.is_some() && guide.is_none())
                || layer.overlay && n.layer_references().any(missing)
                || n.rig_references().any(missing)
            {
                layer.release_video();
                poses[i] = None;
                continue;
            }
            let mut resolve = || -> Result<()> {
                if let Some(s) = &layer.node.simulate {
                    t.state = s.advance(*t, &views, &mut layer.stepper)?;
                    layer.node.check_dynamic(*t)?;
                }
                let t = *t;
                if rect.is_none() {
                    let (w, h) = self.measure(layer, available, t, Some(&views))?;
                    let n = &layer.node;
                    *rect = Some(Rect::from_xywh(
                        spatial(&n.x, n.position_time(t), &views, "x")?,
                        spatial(&n.y, n.position_time(t), &views, "y")?,
                        w,
                        h,
                    ));
                }
                let n = &layer.node;
                layer.rotation = spatial(&n.rotation, t, &views, "rotation")?;
                if let (Some(w), Some(r)) = (world.as_ref(), rect.as_mut())
                    && let Some((x, y, angle)) = w.pose(i)?
                {
                    let (w, h) = (r.width(), r.height());
                    *r = Rect::from_xywh(x - w * n.anchor_x, y - h * n.anchor_y, w, h);
                    layer.rotation = angle;
                }
                if let (Some(link), Some(g)) = (&n.follow, guide) {
                    *follow = Some(g.at(link.progress.unit_sample(t)?.into(), link.orient)?);
                }
                // Following moves the anchor. Only curve.guide changes the sampled geometry.
                layer.update_geometry(t, guide.filter(|_| n.follow.is_none()), Some(&views))
            };
            resolve().with_context(|| layer.label())?;
            // Solve rigs in dependency order so siblings can read the bones with boneX.
            let mut outward = sk::Matrix::default();
            if let (Some(rig), Some(r)) = (&layer.node.rig, *rect) {
                if let Content::Svg(dom) = &mut layer.content {
                    outward = dom.user_space((r.width(), r.height()));
                }
                outward = self.matrix(layer, r, *t, *follow)? * outward;
                let solved = rig.solve(*t, outward.invert(), Some(&views));
                skeletons[i] = solved.with_context(|| layer.label())?;
            }
            let n = &layer.node;
            let Some(r) = rect.filter(|r| !r.is_empty()) else {
                continue;
            };
            let Some(id) = n.local_id() else {
                continue;
            };
            let slot = guides.get(&layer.source_index);
            let watched =
                layer.links.watched || camera.and_then(|c| c.follow.as_deref()) == Some(id);
            if (!watched && slot.is_none()) || n.scale.sample(*t) <= 0. {
                continue;
            }
            let m = self.matrix(layer, r, *t, *follow)?;
            let geometry = match &layer.content {
                Content::Shape(g) => g.as_ref(),
                _ => None,
            };
            let path =
                geometry.map(|g| g.full_path(*t).map(|p| p.with_transform(&m))).transpose()?;
            if let (Some(slot), Some(path)) = (slot, &path) {
                let resolution = self.canvas.local_to_device_as_3x3().max_scale().clamp(1., 1024.);
                let measured = Measured::measure(path, resolution)
                    .with_context(|| format!("guide node {}", layer.source_index))?;
                if !measured.is_empty() {
                    slot.get_or_init(|| measured);
                }
            }
            if watched {
                let plane = n.anchor_box((r.width(), r.height()), geometry.map(Geometry::bounds));
                let anchor = m.map_point((
                    plane.left + plane.width() * n.anchor_x,
                    plane.top + plane.height() * n.anchor_y,
                ));
                let radius = n.radius.sample(*t).max(0.);
                let bbox = match path {
                    Some(p) => p.compute_tight_bounds(),
                    None if n.kind == Kind::Ellipse => {
                        sk::Path::oval(plane, None).with_transform(&m).compute_tight_bounds()
                    }
                    None if n.kind == Kind::Rectangle && radius > 0. => {
                        sk::Path::rrect(sk::RRect::new_rect_xy(plane, radius, radius), None)
                            .with_transform(&m)
                            .compute_tight_bounds()
                    }
                    _ => m.map_rect(plane).0,
                };
                ensure!(anchor.is_finite() && bbox.is_finite(), "invalid bounds for {id}");
                let joints = n.rig.as_ref().map(|r| r.joints(&skeletons[i], outward));
                let path = slot.and_then(OnceCell::get);
                views.insert(id.to_owned(), (bbox, anchor, path, joints.unwrap_or_default()));
            }
        }
        let _guard = camera.map(|_| sk::canvas::AutoCanvasRestore::guard(self.canvas, true));
        if let Some(c) = camera {
            let mut time = time;
            time.viewport = size;
            let center = (size.0 * 0.5, size.1 * 0.5);
            let zoom = c.zoom.sample(time);
            ensure!(
                (f32::MIN_POSITIVE..=crate::scene::MAX_COORDINATE).contains(&zoom),
                "invalid camera zoom at {}s",
                time.seconds
            );
            let aim = if let Some(id) = &c.follow {
                if !views.contains_key(id)
                    && let Some(report) = self.report
                {
                    report
                        .borrow_mut()
                        .warnings
                        .push(format!("inactive or collapsed camera target {id}"));
                }
                views.get(id).map(|(r, ..)| (r.center_x(), r.center_y()))
            } else {
                let axis = |v: &Option<crate::scene::Value>, default| {
                    v.as_ref().map_or(Ok(default), |v| {
                        v.checked(time, "camera center", &crate::scene::SIGNED)
                    })
                };
                Some((axis(&c.x, center.0)?, axis(&c.y, center.1)?))
            };
            if let Some((x, y)) = aim {
                self.canvas.translate(center).scale((zoom, zoom)).translate((-x, -y));
            }
        }
        let mut sequence: Vec<usize> = (0..layers.len()).collect();
        let rank = |i: &usize| poses[*i].map_or(0., |(t, ..)| layers[*i].node.order.sample(t));
        sequence.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
        for i in sequence {
            let layer = &mut layers[i];
            let Some((t, Some(rect), follow)) = poses[i] else {
                continue;
            };
            let bones = std::mem::take(&mut skeletons[i]);
            // SVG paths depend on sibling geometry, but the SVG box stays in layout.
            match &mut layer.content {
                Content::Svg(dom) => {
                    dom.update(t, Some(&views), &bones).with_context(|| layer.label())?
                }
                Content::Group(children) => children.bones = bones,
                _ => {}
            }
            if rect.is_empty() {
                continue;
            }
            let saved = self.canvas.save();
            if let Some(a) = &layer.node.attach {
                let bone = skeleton.get(&a.bone);
                let bone =
                    *bone.with_context(|| format!("{}: unknown bone {}", layer.label(), a.bone))?;
                let n = &layer.node;
                let plane = n.anchor_box((rect.width(), rect.height()), layer.shape_bounds());
                let at = (
                    plane.left + plane.width() * n.anchor_x,
                    plane.top + plane.height() * n.anchor_y,
                );
                let pivot = self.matrix(layer, rect, t, follow)?.map_point(at);
                let delta = a.delta(t, bone, sk::Matrix::default(), pivot, pivot);
                self.canvas.concat(&delta.with_context(|| layer.label())?);
            }
            let result = self.paint(layer, rect, t, follow, &views);
            self.canvas.restore_to_count(saved);
            result.with_context(|| format!("{} at {:.4}s", layer.label(), t.seconds))?;
        }
        Ok(())
    }

    fn measure(
        &self,
        layer: &mut Layer,
        available: (f32, f32),
        t: Sample,
        views: Option<&Bounds>,
    ) -> Result<(f32, f32)> {
        let n = &layer.node;
        let (mut w, mut h) = if let Some(b) = views {
            let axis = |v: &Option<crate::scene::Value>, default, name| {
                v.as_ref().map_or(Ok(default), |v| spatial(v, t, b, name))
            };
            (axis(&n.width, available.0, "width")?, axis(&n.height, available.1, "height")?)
        } else {
            n.size_with(available, |v| v.sample(t))
        };
        if let Content::Text(cache) = &mut layer.content {
            let size = n.font_size.sample(t).max(0.01);
            let text = n.text.as_ref().map(|s| s.at(t)).transpose()?.unwrap_or_default();
            let paragraph = paragraph(cache, n, &text, self.fonts, w, size, n.fill.sample(t)?);
            if n.width.is_none() {
                w = paragraph.longest_line().ceil().min(w);
            }
            if n.height.is_none() {
                h = paragraph.height();
            }
        }
        Ok((w, h))
    }
    fn matrix(
        &self,
        layer: &Layer,
        r: Rect,
        t: Sample,
        follow: Option<(sk::Point, f32)>,
    ) -> Result<sk::Matrix> {
        let canvas = sk::canvas::AutoCanvasRestore::guard(self.canvas, true);
        canvas.reset_matrix();
        self.place(layer, r, t, follow, true)?;
        Ok(canvas.local_to_device_as_3x3())
    }
    fn place(
        &self,
        layer: &Layer,
        rect: Rect,
        t: Sample,
        follow: Option<(sk::Point, f32)>,
        measuring: bool,
    ) -> Result<(f32, f32, Option<Rect>)> {
        let n = &layer.node;
        let c = self.canvas;
        let (w, h) = (rect.width(), rect.height());
        c.translate((rect.left, rect.top));
        if n.ballistic.is_some() || n.release.is_some() {
            c.translate(n.displacement_at(t)?);
        }
        let mut opacity = n.opacity.sample(t).clamp(0., 1.);
        let mut wipe = 1_f32;
        for (transition, elapsed, sign) in
            [(&n.enter, t.seconds, 1.), (&n.exit, t.duration - t.seconds, -1.)]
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
        if scale == 0. || (!measuring && !self.checking && opacity == 0.) {
            return Ok((0., wipe, None));
        }
        let path = layer.shape_bounds();
        let plane = n.anchor_box((w, h), path);
        let ax = plane.left + n.anchor_x * plane.width();
        let ay = plane.top + n.anchor_y * plane.height();
        let (position, angle) = if let Some(p) = follow {
            p
        } else if let Some(route) = &layer.route {
            route.sample(t)?
        } else {
            (sk::Point::new(ax, ay), 0.)
        };
        c.translate(position).rotate(layer.rotation + angle, None);
        if let Some(matrix) = n.projection(t, self.focal, (plane.width(), plane.height()), scale)? {
            c.concat(sk::Matrix::default().set_9(&matrix));
        }
        c.scale((scale, scale)).translate((-ax, -ay));
        // A child can extend beyond its tilted parent, even with no local tilt.
        let m = c.local_to_device_as_3x3();
        ensure!(m.is_finite(), "nonfinite transform");
        if m.has_perspective() {
            let nearest = m[8]
                + (m.persp_x() * plane.left).min(m.persp_x() * plane.right)
                + (m.persp_y() * plane.top).min(m.persp_y() * plane.bottom);
            ensure!(nearest > 0., "nested projection crosses the camera plane");
        }
        Ok((opacity, wipe, path))
    }
    fn paint(
        &self,
        layer: &mut Layer,
        rect: Rect,
        t: Sample,
        follow: Option<(sk::Point, f32)>,
        views: &Bounds,
    ) -> Result<()> {
        let (opacity, wipe, path) = self.place(layer, rect, t, follow, false)?;
        if opacity == 0. && (!self.checking || layer.node.scale.sample(t) <= 0.) {
            return Ok(());
        }
        let n = &layer.node;
        let c = self.canvas;
        let (w, h) = (rect.width(), rect.height());
        // A path bends its own outline. Other nodes bend their finished picture.
        let warp = n.deform.as_deref().filter(|_| n.kind != Kind::Path);
        let bounds = Rect::from_wh(w, h);
        let (mut from, mut to, mut indices) = (Vec::new(), Vec::new(), Vec::new());
        if let Some(d) = warp {
            if !d.ready(Some(views)) {
                return Ok(());
            }
            // Stretch the recorded picture over a grid whose corners follow the formula.
            const N: usize = 32;
            for j in 0..=N {
                for i in 0..=N {
                    let p = sk::Point::new(w * i as f32 / N as f32, h * j as f32 / N as f32);
                    let mapped = d.map(t, bounds, Some(views), p)?;
                    if self.checking {
                        continue;
                    }
                    to.push(mapped);
                    from.push(p);
                    if i < N && j < N {
                        let a = (j * (N + 1) + i) as u16;
                        let b = a + N as u16 + 1;
                        indices.extend([a, a + 1, b, a + 1, b + 1, b]);
                    }
                }
            }
        }
        let mut inner = *self;
        if let Some(report) = self.report {
            if opacity <= 0. || wipe <= 0. {
                return Ok(());
            }
            let matrix = c.local_to_device_as_3x3();
            if (n.clip || wipe < 1.)
                && !inner.viewport.intersect(matrix.map_rect(Rect::from_wh(w * wipe, h)).0)
            {
                report
                    .borrow_mut()
                    .warnings
                    .push(format!("{} clipped outside viewport", layer.label()));
                return Ok(());
            }
            let stroke = n.stroke_width.sample(t) * 0.5;
            let extent = if let Content::Shape(Some(g)) = &layer.content {
                let sampled = g.sample(t)?;
                if sampled.is_empty() {
                    return Ok(());
                }
                sampled.compute_tight_bounds()
            } else {
                bounds
            };
            let extent = extent.with_outset((stroke, stroke));
            if !inner.viewport.intersects(matrix.map_rect(extent).0) {
                report.borrow_mut().warnings.push(format!("{} outside viewport", layer.label()));
            } else if let Some(id) = n.local_id() {
                report.borrow_mut().visible.push(id.into());
            }
            if let Content::Text(Some(text)) = &layer.content
                && (text.paragraph.height() > h || text.paragraph.longest_line() > w + 0.01)
            {
                report.borrow_mut().warnings.push(format!("{} text overflow", layer.label()));
            }
        }
        if self.checking {
            if let Content::Group(children) = &mut layer.content {
                inner.draw(children, Some(n), (w, h), t, n.camera.as_ref())?;
            }
            if self.report.is_none() && !layer.mask.items.is_empty() {
                self.draw(&mut layer.mask, None, (w, h), t, None)?;
            }
            return Ok(());
        }
        let m = c.local_to_device_as_3x3();
        if n.clip || wipe < 1. {
            c.clip_rect(Rect::from_wh(w * wipe, h), None, true);
        }
        let blur = n.blur.sample(t).max(0.);
        let displacement = match (&n.displacement, &layer.field) {
            (Some(d), Some(field)) => d.filter(t, field)?,
            _ => None,
        };
        let isolated = displacement.is_some()
            || blur > 0.
            || !layer.mask.items.is_empty()
            || n.blend != Blend::Normal;
        let simple = matches!(n.kind, Kind::Ellipse | Kind::Rectangle);
        let pad = || 2. * n.stroke_width.sample(t).max(0.) + 2. / m.min_scale() + 3. * blur;
        let mut alpha = 1.;
        // A single fill has no overlapping draws that require group compositing.
        if simple && !isolated && n.stroke.is_none() {
            alpha = opacity;
        } else if opacity < 1.
            && !isolated
            && let Some(path_bounds) = path
            && n.morph.is_none()
            && n.reveal.is_none()
            && !m.has_perspective()
            && m.min_scale() >= f32::MIN_POSITIVE
        {
            // Include the default miter limit and two device pixels for hairlines and antialiasing.
            let pad = pad();
            c.save_layer_alpha_f(path_bounds.with_outset((pad, pad)), opacity);
        } else if opacity < 1. || isolated {
            let mut p = Paint::default();
            p.set_alpha_f(opacity).set_blend_mode(n.blend.skia());
            let mut filter = displacement;
            if blur > 0. {
                filter = sk::image_filters::blur((blur, blur), None, filter, None);
            }
            p.set_image_filter(filter);
            let rec = sk::canvas::SaveLayerRec::default().paint(&p);
            if simple
                && n.displacement.is_none()
                && layer.mask.items.is_empty()
                && n.blend == Blend::Normal
                && !m.has_perspective()
                && m.min_scale() >= f32::MIN_POSITIVE
            {
                let pad = pad();
                c.save_layer(&rec.bounds(&bounds.with_outset((pad, pad))));
            } else {
                c.save_layer(&rec);
            }
        }
        let mut recorder = sk::PictureRecorder::new();
        let outer = c;
        let c = if warp.is_some() { recorder.begin_recording(bounds, false) } else { c };
        let inner = Frame { canvas: c, ..*self };
        match &mut layer.content {
            Content::Group(children) => {
                inner.draw(children, Some(n), (w, h), t, n.camera.as_ref())?
            }
            Content::Shape(path) => {
                let sampled = path.as_ref().map(|path| path.sample(t)).transpose()?;
                let texture = layer.texture.as_ref();
                shape(c, n, sampled.as_ref(), bounds, t, texture, alpha)?;
            }
            Content::Text(Some(text)) => text.paragraph.paint(c, (0., 0.)),
            Content::Text(None) => {}
            Content::Image(image) => draw_image(c, image, bounds),
            Content::Svg(dom) => dom.draw(c, (w, h)),
            Content::Video { path, decoder, size } => {
                let (dw, dh) = *size;
                if decoder.is_none() {
                    *decoder =
                        Some(Box::new(Decoder::new(path, n.trim, dw, dh, self.fps, t.speed)?));
                }
                let decoder = decoder.as_mut().context("missing decoder")?;
                let index = t.playback_frame(self.fps);
                let data = sk::Data::new_copy(decoder.frame(index)?);
                let info = rgba_info(dw, dh, sk::AlphaType::Unpremul);
                let image = sk::images::raster_from_data(&info, data, info.min_row_bytes())
                    .context("invalid decoded frame")?;
                draw_image(c, &image, bounds);
            }
        }
        let c = outer;
        if warp.is_some() {
            let picture = recorder.finish_recording_as_picture(None).context("deform picture")?;
            let mut paint = Paint::default();
            paint.set_shader(picture.to_shader(None, sk::FilterMode::Linear, None, &bounds));
            let white = vec![Color::WHITE; to.len()];
            let mode = sk::vertices::VertexMode::Triangles;
            let grid = sk::Vertices::new_copy(mode, &to, &from, &white, Some(&indices));
            c.draw_vertices(&grid, sk::BlendMode::Modulate, &paint);
        }
        if !layer.mask.items.is_empty() {
            let mut alpha = Paint::default();
            alpha.set_blend_mode(sk::BlendMode::DstIn);
            c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&alpha));
            self.draw(&mut layer.mask, None, (w, h), t, None)?;
            c.restore();
        }
        Ok(())
    }
}

impl Layer {
    fn shape_bounds(&self) -> Option<Rect> {
        match &self.content {
            Content::Shape(Some(path)) => Some(path.bounds()),
            _ => None,
        }
    }
    fn label(&self) -> String {
        let id = self.node.id.as_deref().unwrap_or("unnamed");
        format!("node {} ({id})", self.source_index)
    }
    fn update_geometry(
        &mut self,
        t: Sample,
        guide: Option<&Measured>,
        views: Option<&Bounds>,
    ) -> Result<()> {
        if let Content::Shape(Some(p)) = &mut self.content
            && self.node.kind == Kind::Path
        {
            if let Some(d) = &self.node.deform {
                p.deform(t, d, views)?;
            } else if self.node.morph.as_ref().is_some_and(|m| !m.also.is_empty()) {
                p.prepare_morph(t)?;
            }
        }
        if let Some(curve) = &self.node.curve
            && let Content::Shape(geometry) = &mut self.content
            && (!curve.independent() || curve.rope.is_some() || curve.timed() || geometry.is_none())
        {
            let path = curve.path(t, guide, views, &mut self.chain)?;
            *geometry = Some(Geometry::new(path, None, self.node.reveal.as_ref(), 1.)?);
        }
        Ok(())
    }
    fn release_video(&mut self) {
        self.mask.items.iter_mut().for_each(Self::release_video);
        match &mut self.content {
            Content::Video { decoder, .. } => *decoder = None,
            Content::Group(children) => children.items.iter_mut().for_each(Self::release_video),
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
    text: &str,
    fonts: &FontCollection,
    width: f32,
    size: f32,
    color: Color,
) -> &'a Paragraph {
    if cache.as_ref().is_none_or(|entry| {
        entry.width != width || entry.size != size || entry.color != color || entry.text != text
    }) {
        let mut style = TextStyle::new();
        style.set_font_families(&[n.font.as_str()]).set_font_size(size).set_color(color);
        if n.bold {
            style.set_font_style(sk::FontStyle::bold());
        }
        use crate::scene::Align;
        use sk::textlayout::TextAlign;
        let mut layout = ParagraphStyle::new();
        layout.set_text_align(match n.text_align {
            Align::Start => TextAlign::Start,
            Align::Center => TextAlign::Center,
            Align::End => TextAlign::End,
        });
        let mut builder = ParagraphBuilder::new(&layout, fonts.clone());
        builder.push_style(&style).add_text(text);
        let mut paragraph = builder.build();
        paragraph.layout(width);
        if n.width.is_none() && n.text_align != Align::Start {
            paragraph.layout(paragraph.longest_line().ceil().min(width));
        }
        *cache = Some(TextCache { text: text.into(), width, size, paragraph, color });
    }
    &cache.as_ref().unwrap().paragraph
}

fn shape(
    c: &Canvas,
    n: &Node,
    path: Option<&sk::Path>,
    bounds: Rect,
    t: Sample,
    texture: Option<&sk::Shader>,
    alpha: f32,
) -> Result<()> {
    let mut paint = Paint::default();
    paint.set_anti_alias(true).set_color(n.fill.sample(t)?);
    if let Some(g) = &n.gradient {
        paint.set_color(Color::WHITE).set_shader(g.shader(bounds, t)?);
    }
    if let Some(texture) = texture {
        let base = paint.shader().unwrap_or_else(|| sk::shaders::color(paint.color()));
        paint.set_color(Color::WHITE).set_shader(sk::shaders::blend(
            sk::BlendMode::DstIn,
            base,
            texture.clone(),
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
    if alpha < 1. {
        let a = paint.alpha_f();
        paint.set_alpha_f(a * alpha);
    }
    draw(&paint);
    if let Some(stroke) = &n.stroke {
        paint
            .set_shader(None)
            .set_color(stroke.sample(t)?)
            .set_style(sk::PaintStyle::Stroke)
            .set_stroke_cap(n.stroke_cap.skia())
            .set_stroke_join(n.stroke_join.skia())
            .set_stroke_width(n.stroke_width.sample(t).max(0.));
        draw(&paint);
    }
    Ok(())
}
