//! Named local files. Only the compiler sees catalog entries.
use crate::validation::{lookup, not_blank};
use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Image,
    Video,
    Svg,
    Audio,
}

#[derive(Debug, Deserialize, serde::Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    /// File relative to the declaring library or project.
    pub src: String,
    pub kind: AssetKind,
    #[serde(default)]
    pub metadata: BTreeMap<String, Value>,
}

pub type Catalog = BTreeMap<String, Asset>;

pub(crate) fn absolute(base: &Path, src: &str) -> Result<String> {
    not_blank(src, "asset path")?;
    let path = std::path::absolute(base.join(src))?;
    path.into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("asset path must be UTF-8"))
}

pub(crate) fn prepare(catalog: &mut Catalog, base: &Path) -> Result<()> {
    for (name, asset) in catalog {
        not_blank(name, "asset name")?;
        asset.src = absolute(base, &asset.src).with_context(|| format!("asset {name}"))?;
    }
    Ok(())
}

pub(crate) fn resolve(
    object: &mut Map<String, Value>,
    catalog: &Catalog,
    base: &Path,
    audio: bool,
) -> Result<()> {
    if let Some(reference) = object.get("asset") {
        ensure!(!object.contains_key("src"), "use either asset or src");
        let name = reference.as_str().context("asset must be a name")?;
        let asset = lookup(catalog, name, "asset")?;
        let expected = if audio {
            AssetKind::Audio
        } else {
            AssetKind::deserialize(object.get("kind").context("missing node kind")?)
                .context("invalid asset kind")?
        };
        // A video's audio stream may also be used as an explicit audio track.
        ensure!(
            asset.kind == expected || (audio && asset.kind == AssetKind::Video),
            "asset {name:?} is {:?}, expected {expected:?}",
            asset.kind
        );
        object.remove("asset");
        object.insert("src".into(), Value::String(asset.src.clone()));
    } else if let Some(src) = object.get_mut("src") {
        *src = Value::String(absolute(base, src.as_str().context("src must be a path")?)?);
    }
    Ok(())
}
