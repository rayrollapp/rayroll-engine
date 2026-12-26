//! Each layer owns its SVG DOM. Resolve IDs once, then always sample from authored values.
use crate::{
    paths::{self, Geometry, Route},
    scene::{MAX_COORDINATE, Sample, Track, Value, property_range},
    validation::not_blank,
};
use anyhow::{Context, Result, bail, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use skia_safe::{
    self as sk, Matrix,
    svg::{self, TypedNode as T},
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    ffi::CString,
    ptr,
};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Element {
    /// One literal #id within this SVG instance.
    #[schemars(extend("pattern"="^#[^#\\s]+$"))]
    pub target: String,
    /// Local SVG user units, before the element's own transform.
    #[serde(default)]
    pub pivot: [f32; 2],
    pub attach: Option<Box<crate::constraints::Attach>>,
    pub mesh: Option<Box<crate::deform::Mesh>>,
    pub x: Option<Value>,
    pub y: Option<Value>,
    pub scale: Option<Value>,
    pub rotation: Option<Value>,
    /// Multiplies the element's authored opacity.
    pub opacity: Option<Value>,
    /// Negative paints the element behind the whole SVG and positive in front of it.
    /// At 0 it keeps its drawn place. Avoid nesting ordered elements.
    pub order: Option<Value>,
    /// Another literal #id. A nonzero `order` then paints just above it (positive) or
    /// just below it (negative) instead of in front of or behind the whole SVG.
    #[schemars(extend("pattern"="^#[^#\\s]+$"))]
    pub relative_to: Option<String>,
    /// Pivot follows this path in the parent SVG coordinate system.
    pub motion_path: Option<paths::MotionPath>,
    pub morph: Option<paths::Morph>,
    pub deform: Option<Box<paths::Deform>>,
    /// Visible fraction of a path. Prefer fill="none" for line drawings.
    pub reveal: Option<Value>,
}

impl Element {
    fn transforms(&self) -> impl Iterator<Item = Track<'_>> {
        let target = self.target.as_str();
        [
            ("order", &self.order),
            ("x", &self.x),
            ("y", &self.y),
            ("scale", &self.scale),
            ("rotation", &self.rotation),
            ("opacity", &self.opacity),
        ]
        .into_iter()
        .filter_map(move |(name, v)| Some((target, name, property_range(name).ok()?, v.as_ref()?)))
    }
    pub(crate) fn tracks(&self) -> impl Iterator<Item = Track<'_>> {
        let motion = paths::tracks(&self.target, &self.motion_path, &self.morph, &self.reveal);
        self.transforms()
            .chain(motion)
            .chain(self.attach.iter().flat_map(|a| a.tracks()))
            .chain(self.mesh.iter().flat_map(|m| m.tracks()))
    }
}

pub(crate) fn validate(
    elements: &[Element],
    rig: Option<&crate::rig::Rig>,
    duration: f64,
) -> Result<()> {
    let mut bones = Default::default();
    if let Some(r) = rig {
        bones = r.validate(duration)?;
        r.poses.validate(duration, &bones)?;
    }
    let mut seen = HashSet::new();
    for e in elements {
        let id = e.target.strip_prefix('#').context("SVG target must start with #")?;
        not_blank(id, "SVG target")?;
        ensure!(
            !id.contains('#') && !id.contains(char::is_whitespace),
            "expected a literal SVG #id"
        );
        ensure!(seen.insert(id), "duplicate SVG target #{}", id);
        if let Some(r) = &e.relative_to {
            let other = r.strip_prefix('#').filter(|r| !r.is_empty() && *r != id);
            let literal = other.is_some_and(|r| !r.contains(['#', ' ', '\t', '\n', '\r']));
            ensure!(literal, "relative_to of #{id} needs another literal SVG #id");
            ensure!(e.order.is_some(), "relative_to of #{id} requires order");
        }
        ensure!(e.pivot.iter().all(|v| v.abs() <= MAX_COORDINATE), "invalid pivot for #{id}");
        if let Some(a) = &e.attach {
            a.validate(duration, &bones)?;
        }
        if let Some(m) = &e.mesh {
            m.validate(duration, &bones)?;
        }
        paths::validate(duration, &e.motion_path, &e.morph, &e.reveal)
            .with_context(|| format!("SVG target #{id}"))?;
        for (_, name, range, value) in e.transforms() {
            value.validate(duration, name, range).with_context(|| format!("SVG target #{id}"))?;
        }
    }
    Ok(())
}

fn lookup(dom: &mut svg::Dom, id: &str) -> Result<svg::TypedNode> {
    let key = CString::new(id)?;
    // SAFETY: in pinned skia-safe 0.90.0, Dom and Node are repr(transparent)
    // RCHandles over NonNull of their respective Skia objects. The mapper owns
    // its sk_sp. Borrow the checked pointer slot only long enough to clone the
    // handle (SkRefCnt::ref); never take ownership of the mapper's reference.
    unsafe {
        let raw = ptr::from_mut(dom).cast::<*mut skia_bindings::SkSVGDOM>().read();
        let slot = skia_bindings::SkSVGDOM_findNodeById(raw, key.as_ptr());
        ensure!(
            !slot.is_null() && !(*slot).fPtr.is_null(),
            "missing or unsupported SVG target #{id}"
        );
        let borrowed = ptr::addr_of!((*slot).fPtr).cast::<svg::Node>();
        Ok((*borrowed).clone().typed())
    }
}

fn replace_path(node: &mut svg::Path, mut next: sk::Path) {
    // The 0.90 wrapper passes a non-trivial SkPath by value across C ABI.
    // Use the pointer-only swap instead. SAFETY: RCHandle and Handle are
    // transparent in this pinned release. getPath returns the address of the
    // mutable fPath member (SkSVGNode.h SVG_ATTR). No other references to that
    // member are live here, and this instance is never shared across renderers.
    // The old value moves into next and drops normally after the swap.
    unsafe {
        let raw = ptr::from_mut(node).cast::<*mut skia_bindings::SkSVGPath>().read();
        let current = skia_bindings::C_SkSVGPath_getPath(raw).cast_mut();
        skia_bindings::SkPath_swap(current, ptr::from_mut(&mut next).cast());
    }
}

fn transformable(node: &T) -> Result<&svg::TransformableNode> {
    Ok(match node {
        T::G(n) => n,
        T::Rect(n) => n,
        T::Circle(n) => n,
        T::Ellipse(n) => n,
        T::Path(n) => n,
        T::Line(n) => n,
        T::Polyline(n) | T::Polygon(n) => n,
        T::Image(n) => n,
        T::Text(n) => n,
        T::Use(n) => n,
        _ => bail!("unsupported SVG target type"),
    })
}

#[derive(Clone, Copy, Default)]
struct Space {
    parent: Matrix,
    ancestor: Option<usize>,
    depth: usize,
    tracked: bool,
}

struct Binding {
    space: Space,
    element: Element,
    route: Option<Route>,
    geometry: Option<(svg::Path, Geometry)>,
    node: svg::TransformableNode,
    original: Matrix,
    opacity: f32,
    opacity_now: f32,
    order: f32,
    hidden: bool,
    /// Paint-order span of the relative_to element in `Document::spans`.
    around: Option<[usize; 2]>,
}

pub(crate) struct Document {
    dom: svg::Dom,
    bindings: Vec<Binding>,
    /// A second copy that shows only the elements with `order`, drawn behind or in front.
    overlay: Option<Box<Document>>,
    isolated: bool,
    /// Visible nodes in paint order, each spanning itself and its descendants.
    spans: Vec<(svg::TransformableNode, usize, usize)>,
}

fn spans(container: &svg::Container, out: &mut Vec<(svg::TransformableNode, usize, usize)>) {
    for child in container.children_typed() {
        let at = out.len();
        let own = transformable(&child).ok().map(|n| out.push((n.clone(), at, at)));
        match &child {
            T::G(n) => spans(n, out),
            T::Svg(n) => spans(n, out),
            _ => {}
        }
        if own.is_some() {
            out[at].2 = out.len();
        }
    }
}

// Hide everything except the kept elements and the groups that lead to them.
fn isolate(container: &svg::Container, keep: &HashSet<usize>, hidden: &mut HashSet<usize>) -> bool {
    let mut found = false;
    for child in container.children_typed() {
        let Ok(node) = transformable(&child) else { continue };
        let key = ptr::from_ref(node.transform()).addr();
        let inner = keep.contains(&key)
            || match &child {
                T::G(n) => isolate(n, keep, hidden),
                T::Svg(n) => isolate(n, keep, hidden),
                _ => false,
            };
        if !inner {
            node.clone().set_opacity(0.);
            hidden.insert(key);
        }
        found |= inner;
    }
    found
}

// Decode only animated files; static artwork keeps Skia's encoding support.
fn animated_xml(bytes: &[u8]) -> Result<Cow<'_, str>> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        ensure!(bytes.len().is_multiple_of(2), "truncated UTF-16 SVG");
        let decode = if bytes[0] == 0xff { u16::from_le_bytes } else { u16::from_be_bytes };
        let words: Vec<_> = bytes[2..].as_chunks::<2>().0.iter().copied().map(decode).collect();
        return Ok(Cow::Owned(String::from_utf16(&words)?));
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.starts_with(b"<?xml")
        && let Some(end) = bytes.windows(2).position(|w| w == b"?>")
    {
        let header = std::str::from_utf8(&bytes[..end])?.to_ascii_lowercase();
        if header.as_bytes().get(5).is_some_and(u8::is_ascii_whitespace)
            && let Some((_, suffix)) = header.split_once("encoding")
        {
            let value = suffix
                .trim_start()
                .strip_prefix('=')
                .context("invalid encoding declaration")?
                .trim_start();
            let quote = value
                .chars()
                .next()
                .filter(|c| matches!(c, '\'' | '"'))
                .context("expected quoted encoding")?;
            let (encoding, _) = value[1..].split_once(quote).context("unterminated encoding")?;
            match encoding {
                "iso-8859-1" => {
                    return Ok(Cow::Owned(bytes.iter().copied().map(char::from).collect()));
                }
                "utf-8" | "utf8" => {}
                _ => bail!("unsupported animated SVG encoding {encoding}"),
            }
        }
    }
    Ok(Cow::Borrowed(
        std::str::from_utf8(bytes)
            .context("animated SVG requires UTF-8, BOM-marked UTF-16 or declared ISO-8859-1")?,
    ))
}

// For loose static exports, retry just the root with undeclared editor
// namespaces supplied. Keep the original prolog (including DTD defaults)
// and fall back to Skia's untouched bytes if the XML still cannot be read.
fn static_references(text: &str, mut err: roxmltree::Error) -> Result<Cow<'_, [u8]>> {
    let Some(start) = text.find("<svg") else {
        return Ok(Cow::Borrowed(text.as_bytes()));
    };
    let mut body = text[start..].to_owned();
    // Each pass declares one more prefix, with its own URI so that two
    // prefixes can carry the same attribute name.
    loop {
        match err {
            roxmltree::Error::UnknownNamespace(ref prefix, _) => {
                let uri = if prefix == "xlink" {
                    "http://www.w3.org/1999/xlink".to_owned()
                } else {
                    format!("urn:rayroll:{prefix}")
                };
                body.insert_str(4, &format!(" xmlns:{prefix}='{uri}'"));
            }
            roxmltree::Error::DtdDetected if start > 0 => {}
            _ => break,
        }
        match roxmltree::Document::parse(&body) {
            Ok(_) => {
                let mut result = text.as_bytes()[..start].to_vec();
                result.extend_from_slice(&prepare_svg(&body, &[])?);
                return Ok(Cow::Owned(result));
            }
            Err(next) => err = next,
        }
    }
    Ok(Cow::Borrowed(text.as_bytes()))
}

// Rewrite SVG2 references only when necessary. Preserve the prolog and native
// parser fallback for static files, including DTD defaults and editor prefixes.
fn prepare_svg<'a>(text: &'a str, elements: &[Element]) -> Result<Cow<'a, [u8]>> {
    let bytes = text.as_bytes();
    let animated = !elements.is_empty();
    if !animated && !text.contains("href") {
        return Ok(Cow::Borrowed(bytes));
    }
    // Skia rejects entity declarations itself. Never enable XML external resolution.
    let options = roxmltree::ParsingOptions {
        allow_dtd: !text.contains("<!ENTITY"),
        entity_resolver: None,
        ..Default::default()
    };
    let xml = match roxmltree::Document::parse_with_options(text, options) {
        Err(err) if !animated => return static_references(text, err),
        Ok(xml) => xml,

        Err(roxmltree::Error::DtdDetected) => bail!("SVG entity declarations are unsupported"),
        Err(err) => return Err(err.into()),
    };
    let root = xml.root_element();
    let range = if animated { root.range() } else { 0..bytes.len() };
    let mut cursor = range.start;
    let mut output = Vec::new();
    let ids = elements.iter().flat_map(|e| [Some(&e.target), e.relative_to.as_ref()]);
    let targets: HashSet<_> = ids.flatten().map(|id| &id[1..]).collect();
    let mut ids = HashSet::new();
    const XLINK: &str = "http://www.w3.org/1999/xlink";
    for node in root.descendants().filter(|n| n.is_element()) {
        if let Some(id) = node.attribute("id")
            && targets.contains(id)
        {
            ensure!(ids.insert(id), "duplicate SVG id #{id}");
        }
        if !matches!(
            node.tag_name().name(),
            "use"
                | "image"
                | "feImage"
                | "pattern"
                | "linearGradient"
                | "radialGradient"
                | "textPath"
        ) || !node.attributes().any(|a| a.name() == "href" && a.namespace().is_none())
        {
            continue;
        }
        for attr in node.attributes().filter(|a| a.name() == "href") {
            match attr.namespace() {
                None => {
                    let name = attr.range_qname();
                    output.extend_from_slice(&bytes[cursor..name.start]);
                    if node.lookup_namespace_uri(Some("xlink")).is_none() {
                        output.extend_from_slice(b"xmlns:xlink='http://www.w3.org/1999/xlink' ");
                    }
                    output.extend_from_slice(b"xlink:href");
                    cursor = name.end;
                }
                Some(XLINK) => {
                    // SVG2 gives the unprefixed attribute priority in either order.
                    output.extend_from_slice(&bytes[cursor..attr.range().start]);
                    cursor = attr.range().end;
                }
                _ => {}
            }
        }
    }
    if cursor == range.start {
        return Ok(Cow::Borrowed(&bytes[range]));
    }
    output.extend_from_slice(&bytes[cursor..range.end]);
    Ok(Cow::Owned(output))
}

// Index the actual Skia tree, including anonymous groups. The matrix field
// lives on the native node, so cloned handles identify the same matrix.
fn parent_transforms(root: &svg::Svg, animated: &HashSet<usize>) -> HashMap<usize, Space> {
    let mut parents = HashMap::new();
    let mut stack = vec![(root.as_base().clone(), Space::default())];
    while let Some((container, outer)) = stack.pop() {
        let parent = outer.parent * *container.transform();
        for child in container.children_typed() {
            let mut space = Space { parent, depth: outer.depth + 1, ..outer };
            if let Ok(node) = transformable(&child) {
                let key = ptr::from_ref(node.transform()).addr();
                space.tracked = animated.contains(&key);
                parents.insert(key, space);
                if space.tracked {
                    space.ancestor = Some(key);
                }
            }
            let group: &svg::Container = match &child {
                T::G(n) => n,
                T::Svg(n) => n,
                T::Defs(n) => n,
                T::ClipPath(n) => n,
                T::Pattern(n) => n,
                T::Mask(n) => n,
                _ => continue,
            };
            stack.push((group.clone(), space));
        }
    }
    parents
}

impl Document {
    pub fn new(
        bytes: &[u8],
        fonts: &sk::FontMgr,
        elements: &[Element],
        canvas_size: (u32, u32),
    ) -> Result<Self> {
        let mut document = Self::build(bytes, fonts, elements, canvas_size, false)?;
        if elements.iter().any(|e| e.order.is_some()) {
            let copy = Self::build(bytes, fonts, elements, canvas_size, true)?;
            document.overlay = Some(Box::new(copy));
        }
        Ok(document)
    }
    fn build(
        bytes: &[u8],
        fonts: &sk::FontMgr,
        elements: &[Element],
        canvas_size: (u32, u32),
        isolated: bool,
    ) -> Result<Self> {
        let decoded;
        let source = if elements.is_empty() {
            match std::str::from_utf8(bytes) {
                Ok(text) => prepare_svg(text, elements)?,
                Err(_) => Cow::Borrowed(bytes),
            }
        } else {
            decoded = animated_xml(bytes)?;
            prepare_svg(&decoded, elements)?
        };
        let mut dom = svg::Dom::from_bytes(&source, fonts.clone())
            .map_err(|_| anyhow::anyhow!("invalid SVG"))?;
        // Skia flattens curves with a tolerance in user units. Measure in
        // output-pixel precision even for normalized (0..1) icon coordinates.
        let root = dom.root();
        let intrinsic = root.intrinsic_size();
        let (w, h) = root
            .view_box()
            .map_or((intrinsic.width, intrinsic.height), |v| (v.width(), v.height()));
        let resolution = if w > 0. && h > 0. {
            (canvas_size.0 as f32 / w).max(canvas_size.1 as f32 / h).max(1.)
        } else {
            1.
        };
        ensure!(resolution.is_finite(), "invalid SVG measurement scale");
        let mut animated = HashSet::new();
        if elements.iter().any(|e| e.attach.is_some() || e.mesh.is_some()) {
            for e in elements {
                let typed = lookup(&mut dom, &e.target[1..])?;
                animated.insert(ptr::from_ref(transformable(&typed)?.transform()).addr());
            }
        }
        let parents = if !animated.is_empty()
            || elements
                .iter()
                .any(|e| e.motion_path.is_some() || e.reveal.is_some() || e.deform.is_some())
        {
            parent_transforms(&root, &animated)
        } else {
            HashMap::new()
        };
        let mut order = Vec::new();
        if !isolated && elements.iter().any(|e| e.relative_to.is_some()) {
            spans(&root, &mut order);
        }
        let key = |n: &svg::TransformableNode| ptr::from_ref(n.transform()).addr();
        let find = |n: &svg::TransformableNode| order.iter().find(|s| key(&s.0) == key(n));
        let mut bindings = Vec::with_capacity(elements.len());
        for e in elements {
            let typed = lookup(&mut dom, &e.target[1..])?;
            let node = transformable(&typed).with_context(|| e.target.clone())?.clone();
            let original = *node.transform();
            ensure!(
                original.is_finite() && (0..6).all(|i| original[i].abs() <= MAX_COORDINATE),
                "{}: SVG transform exceeds the coordinate limit",
                e.target
            );
            // Motion follows a parent-space path. Reveals use the element's own space.
            let space =
                parents.get(&ptr::from_ref(node.transform()).addr()).copied().unwrap_or_default();
            let parent = space.parent;
            let precision = |matrix: Matrix| -> Result<f32> {
                let scale = resolution * matrix.max_scale().max(1.);
                ensure!(matrix.is_finite() && scale.is_finite(), "invalid SVG ancestor scale");
                Ok(scale)
            };
            let route = Route::prepare(e.motion_path.as_ref(), precision(parent)?)
                .with_context(|| e.target.clone())?;
            let geometry = if e.morph.is_some()
                || e.reveal.is_some()
                || e.deform.is_some()
                || e.mesh.is_some()
            {
                let T::Path(path) = typed else {
                    bail!("{}: morph, deform, mesh and reveal require a path", e.target)
                };
                let scale = precision(parent * original)?;
                let data = path.path().clone();
                let prepared = Geometry::new(data, e.morph.as_ref(), e.reveal.as_ref(), scale)
                    .with_context(|| e.target.clone())?;
                Some((path, prepared))
            } else {
                None
            };
            let around = match e.relative_to.as_ref().filter(|_| !isolated) {
                Some(r) => {
                    let anchor = lookup(&mut dom, &r[1..])?;
                    let (_, s, end) =
                        find(transformable(&anchor)?).context("hidden relative_to")?;
                    let (_, a, b) = find(&node).context("unsupported ordered target")?;
                    let apart = *b <= *s || *a >= *end;
                    ensure!(apart, "{}: relative_to must lie outside the target", e.target);
                    Some([*s, *end])
                }
                None => None,
            };
            bindings.push(Binding {
                around,
                space,
                element: e.clone(),
                route,
                geometry,
                original,
                opacity: node.opacity().unwrap_or(1.),
                node,
                opacity_now: 1.,
                order: 0.,
                hidden: false,
            });
        }
        if !animated.is_empty() {
            bindings.sort_by_key(|b| b.space.depth);
        }
        if isolated {
            let key = |b: &Binding| ptr::from_ref(b.node.transform()).addr();
            let keep = bindings.iter().filter(|b| b.element.order.is_some()).map(key).collect();
            let mut hidden = HashSet::new();
            isolate(&root, &keep, &mut hidden);
            for b in &mut bindings {
                b.hidden = hidden.contains(&key(b));
            }
        }
        Ok(Self { dom, bindings, overlay: None, isolated, spans: order })
    }

    pub fn update(
        &mut self,
        t: Sample,
        views: Option<&crate::expression::Bounds>,
        bones: &BTreeMap<String, Matrix>,
    ) -> Result<()> {
        if let Some(copy) = &mut self.overlay {
            copy.update(t, views, bones)?;
        }
        let isolated = self.isolated;
        let mut deltas = HashMap::new();
        let mut collapsed = HashSet::new();
        for binding in &mut self.bindings {
            let e = &binding.element;
            // Computed values keep the limits that validation applies to constants.
            let sample = |v: &Option<Value>, name, default| -> Result<f32> {
                let Some(v) = v else { return Ok(default) };
                let range = property_range(name)?;
                v.checked(t, format_args!("{} {name}", e.target), range)
            };
            let [px, py] = e.pivot;
            let scale = sample(&e.scale, "scale", 1.)?.max(0.);
            let follow = if let Some(route) = &binding.route {
                let (point, angle) = route.sample(t)?;
                let anchor = binding.original.map_point((px, py));
                Matrix::translate(point)
                    * Matrix::rotate_deg(angle)
                    * Matrix::translate((-anchor.x, -anchor.y))
            } else {
                Matrix::default()
            };
            let mut transform = Matrix::translate((sample(&e.x, "x", 0.)?, sample(&e.y, "y", 0.)?))
                * follow
                * binding.original
                * Matrix::translate((px, py))
                * Matrix::rotate_deg(sample(&e.rotation, "rotation", 0.)?)
                * Matrix::scale((scale, scale))
                * Matrix::translate((-px, -py));
            // A zero-scale subtree has no visible pins or invertible coordinate space.
            // Rebuild from the authored state on the next visible sample.
            if binding.space.tracked
                && (scale == 0. || binding.space.ancestor.is_some_and(|id| collapsed.contains(&id)))
            {
                collapsed.insert(ptr::from_ref(binding.node.transform()).addr());
                binding.node.set_transform(&transform);
                continue;
            }
            // Resolve pins in root space, including animated and mirrored ancestors.
            let parent = binding.space.parent;
            let inherited: Matrix = match binding.space.ancestor {
                Some(key) => *deltas.get(&key).context("singular SVG ancestor")?,
                None => Matrix::default(),
            };
            let current = inherited * parent;
            let bind = parent * binding.original;
            if let Some(a) = &e.attach {
                let pivot = bind.map_point((px, py));
                let from = (current * transform).map_point((px, py));
                let adjust = a.delta(t, bones[&a.bone], inherited, pivot, from)?;
                transform = current.invert().context("singular attachment parent")?
                    * adjust
                    * current
                    * transform;
            }
            let world = current * transform;
            if binding.space.tracked
                && let Some(inv) = bind.invert()
            {
                deltas.insert(ptr::from_ref(binding.node.transform()).addr(), world * inv);
            }
            if let Some((path, geometry)) = &mut binding.geometry {
                if let Some(d) = &e.deform {
                    geometry.deform(t, d, views).with_context(|| e.target.clone())?;
                }
                let data = if let Some(m) = &e.mesh {
                    let inverse = world.invert();
                    let data = m
                        .apply(&geometry.full_path(t)?, t, |name| {
                            Some(inverse? * *bones.get(name)? * bind)
                        })
                        .with_context(|| e.target.clone())?;
                    geometry.revealed(t, data, false)?
                } else {
                    geometry.sample(t)?
                };
                replace_path(path, data);
            }
            ensure!(transform.is_finite(), "invalid SVG transform for {}", e.target);
            binding.node.set_transform(&transform);
            if (e.opacity.is_some() || e.order.is_some()) && !binding.hidden {
                let opacity = binding.opacity * sample(&e.opacity, "opacity", 1.)?.clamp(0., 1.);
                binding.order = sample(&e.order, "order", 0.)?;
                // The main copy leaves a moved element to the overlay passes.
                let moved = binding.order != 0. && !isolated;
                binding.node.set_opacity(if moved { 0. } else { opacity });
                binding.opacity_now = opacity;
            }
        }
        Ok(())
    }
    /// Maps root user units to a node box of this size, for the default aspect mode.
    pub fn user_space(&mut self, size: (f32, f32)) -> Matrix {
        self.dom.set_container_size(size);
        let root = self.dom.root();
        let i = root.intrinsic_size();
        if i.width <= 0. || i.height <= 0. {
            return Matrix::default();
        }
        let fit = Matrix::scale((size.0 / i.width, size.1 / i.height));
        let Some(v) = root.view_box().filter(|v| v.width() > 0. && v.height() > 0.) else {
            return fit;
        };
        let s = (i.width / v.width()).min(i.height / v.height());
        let pad = ((i.width - v.width() * s) / 2., (i.height - v.height() * s) / 2.);
        fit * Matrix::translate(pad) * Matrix::scale((s, s)) * Matrix::translate((-v.left, -v.top))
    }
    pub fn draw(&mut self, c: &sk::Canvas, size: (f32, f32)) {
        self.dom.set_container_size(size);
        let intrinsic = self.dom.root().intrinsic_size();
        if intrinsic.width > 0. && intrinsic.height > 0. {
            c.scale((size.0 / intrinsic.width, size.1 / intrinsic.height));
        }
        let slot = |b: &Binding| {
            let [below, above] = b.around.filter(|_| b.order != 0.)?;
            Some(if b.order > 0. { above } else { below })
        };
        self.pass(c, size, |b| b.order < 0. && b.around.is_none());
        let mut cuts: Vec<usize> = self.bindings.iter().filter_map(slot).collect();
        cuts.sort_unstable();
        cuts.dedup();
        // Draw the main copy in slices that end at each cut, with the moved parts between.
        let saved: Vec<f32> = cuts
            .first()
            .map_or(vec![], |_| self.spans.iter().map(|n| n.0.opacity().unwrap_or(1.)).collect());
        let mut low = 0;
        for cut in cuts.into_iter().chain([usize::MAX]) {
            for ((node, from, to), o) in self.spans.iter_mut().zip(&saved) {
                node.set_opacity(if *to <= low || *from >= cut { 0. } else { *o });
            }
            self.dom.render(c);
            self.pass(c, size, |b| slot(b) == Some(cut));
            low = cut;
        }
        for ((node, ..), o) in self.spans.iter_mut().zip(&saved) {
            node.set_opacity(*o);
        }
        self.pass(c, size, |b| b.order > 0. && b.around.is_none());
    }
    fn pass(&mut self, c: &sk::Canvas, size: (f32, f32), show: impl Fn(&Binding) -> bool) {
        let Some(copy) = &mut self.overlay else { return };
        let mut any = false;
        let ordered = copy.bindings.iter_mut().zip(&self.bindings);
        for (b, main) in ordered.filter(|(b, _)| b.element.order.is_some()) {
            let on = show(main);
            b.node.set_opacity(if on { b.opacity_now } else { 0. });
            any |= on;
        }
        if any {
            copy.dom.set_container_size(size);
            copy.dom.render(c);
        }
    }
}
