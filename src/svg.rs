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
    collections::{HashMap, HashSet},
    ffi::CString,
    ptr,
};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Element {
    /// One literal #id within this SVG instance.
    #[schemars(extend("pattern"="^#[^#\\s]+$"))]
    pub target: String,
    /// Local SVG user units, before the element's own transform.
    #[serde(default)]
    pub pivot: [f32; 2],
    pub x: Option<Value>,
    pub y: Option<Value>,
    pub scale: Option<Value>,
    pub rotation: Option<Value>,
    /// Multiplies the element's authored opacity.
    pub opacity: Option<Value>,
    /// Pivot follows this path in the parent SVG coordinate system.
    pub motion_path: Option<paths::MotionPath>,
    pub morph: Option<paths::Morph>,
    /// Visible fraction of a path. Prefer fill="none" for line drawings.
    pub reveal: Option<Value>,
}

impl Element {
    /// Every animated number with the range its constants must meet.
    pub(crate) fn tracks(&self) -> impl Iterator<Item = Track<'_>> {
        [
            ("x", &self.x),
            ("y", &self.y),
            ("scale", &self.scale),
            ("rotation", &self.rotation),
            ("opacity", &self.opacity),
        ]
        .into_iter()
        .filter_map(|(name, value)| {
            Some((
                &*self.target,
                name,
                property_range(name).ok()?,
                value.as_ref()?,
            ))
        })
        .chain(paths::tracks(
            &self.target,
            &self.motion_path,
            &self.morph,
            &self.reveal,
        ))
    }
}

pub(crate) fn validate(elements: &[Element], duration: f64) -> Result<()> {
    let mut seen = HashSet::new();
    for e in elements {
        let id = e
            .target
            .strip_prefix('#')
            .context("SVG target must start with #")?;
        not_blank(id, "SVG target")?;
        ensure!(
            !id.contains('#') && !id.contains(char::is_whitespace),
            "expected a literal SVG #id"
        );
        ensure!(seen.insert(id), "duplicate SVG target #{}", id);
        ensure!(
            e.pivot.iter().all(|v| v.abs() <= MAX_COORDINATE),
            "invalid pivot for #{}",
            id
        );
        paths::validate(
            duration,
            e.motion_path.as_ref(),
            e.morph.as_ref(),
            e.reveal.as_ref(),
        )
        .with_context(|| format!("SVG target #{id}"))?;
        for (_, name, range, value) in e.tracks() {
            value
                .validate(duration, name, range)
                .with_context(|| format!("SVG target #{id}"))?;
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
        let raw = ptr::from_mut(dom)
            .cast::<*mut skia_bindings::SkSVGDOM>()
            .read();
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
        let raw = ptr::from_mut(node)
            .cast::<*mut skia_bindings::SkSVGPath>()
            .read();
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

struct Binding<'a> {
    element: &'a Element,
    route: Option<Route<'a>>,
    geometry: Option<(svg::Path, Geometry<'a>)>,
    node: svg::TransformableNode,
    original: Matrix,
    opacity: f32,
}

pub(crate) struct Document<'a> {
    dom: svg::Dom,
    bindings: Vec<Binding<'a>>,
}
