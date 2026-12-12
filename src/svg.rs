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

// Decode only animated files; static artwork keeps Skia's encoding support.
fn animated_xml(bytes: &[u8]) -> Result<Cow<'_, str>> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        ensure!(bytes.len().is_multiple_of(2), "truncated UTF-16 SVG");
        let decode = if bytes[0] == 0xff {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        };
        let words: Vec<_> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(decode)
            .collect();
        return Ok(Cow::Owned(String::from_utf16(&words)?));
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.starts_with(b"<?xml")
        && let Some(end) = bytes.windows(2).position(|w| w == b"?>")
    {
        let header = std::str::from_utf8(&bytes[..end])?.to_ascii_lowercase();
        if header
            .as_bytes()
            .get(5)
            .is_some_and(u8::is_ascii_whitespace)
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
            let (encoding, _) = value[1..]
                .split_once(quote)
                .context("unterminated encoding")?;
            match encoding {
                "iso-8859-1" => {
                    return Ok(Cow::Owned(bytes.iter().copied().map(char::from).collect()));
                }
                "utf-8" | "utf8" => {}
                _ => bail!("unsupported animated SVG encoding {encoding}"),
            }
        }
    }
    Ok(Cow::Borrowed(std::str::from_utf8(bytes).context(
        "animated SVG requires UTF-8, BOM-marked UTF-16 or declared ISO-8859-1",
    )?))
}

// For loose static exports, retry just the root with undeclared editor
// namespaces supplied. Keep the original prolog (including DTD defaults)
// and fall back to Skia's untouched bytes if the XML still cannot be read.
fn static_references(text: &str, mut err: roxmltree::Error) -> Result<Cow<'_, [u8]>> {
    let Some(start) = text.find("<svg") else {
        return Ok(Cow::Borrowed(text.as_bytes()));
    };
    let mut body = text[start..].to_owned();
    for _ in 0..8 {
        match err {
            roxmltree::Error::UnknownNamespace(ref prefix, _) => {
                let uri = if prefix == "xlink" {
                    "http://www.w3.org/1999/xlink"
                } else {
                    "urn:velora:editor"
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
    let range = if animated {
        root.range()
    } else {
        0..bytes.len()
    };
    let mut cursor = range.start;
    let mut output = Vec::new();
    let targets: HashSet<_> = elements.iter().map(|e| &e.target[1..]).collect();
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
        ) || !node
            .attributes()
            .any(|a| a.name() == "href" && a.namespace().is_none())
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
