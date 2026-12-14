//! Optional local five-second checkpoints. Audio is always remixed once.
use crate::{director::Compiled, media, render_mp4_backend};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
};

fn digest(path: &Path) -> Result<u64> {
    let mut file = fs::File::open(path)?;
    let mut hash = DefaultHasher::new();
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(hash.finish());
        }
        hash.write(&buf[..n]);
    }
}

type Files = HashMap<PathBuf, (PathBuf, std::time::SystemTime, u64)>;
fn sources(v: &Value, base: &Path, files: &mut Files, hash: &mut DefaultHasher) -> Result<()> {
    let mut stack = vec![v];
    while let Some(node) = stack.pop() {
        if let Some(items) = node.as_array() {
            stack.extend(items);
            continue;
        }
        stack.extend(node.get("children"));
        stack.extend(node.get("mask"));
        if matches!(node["kind"].as_str(), Some("image" | "video" | "svg"))
            && let Some(src) = node["src"].as_str()
        {
            let input = base.join(src);
            if let std::collections::hash_map::Entry::Vacant(slot) = files.entry(input.clone()) {
                let path = crate::validation::local_file(&input)?;
                let stamp = path.metadata()?.modified()?;
                let fingerprint = digest(&path)?;
                slot.insert((path, stamp, fingerprint));
            }
            files[&input].2.hash(hash);
        }
    }
    Ok(())
}

fn unchanged(files: &Files) -> Result<()> {
    for (input, (path, stamp, _)) in files {
        ensure!(
            input.canonicalize()? == *path && path.metadata()?.modified()? == *stamp,
            "media changed during export: {}",
            input.display()
        );
    }
    Ok(())
}

/// Reusing the directory resumes a failed render. Use a fresh directory after
/// changing system fonts or external codecs. Only trust a local, private cache.
pub fn cached(
    mut project: Compiled,
    base: &Path,
    output: &Path,
    dir: &Path,
) -> Result<&'static str> {
    fs::create_dir_all(dir)?;
    let dir = dir.canonicalize()?;
    let scene = &mut project.scene;
    let whole = scene.output_frames();
    let audio = std::mem::take(&mut scene.audio);
    let progress = std::mem::take(&mut scene.progress);
    scene.segment = true;
    let roots = project.json["nodes"].take();
    project.json["audio"] = Value::Null;
    let mut common = DefaultHasher::new();
    digest(&std::env::current_exe()?)?.hash(&mut common);
    std::env::var_os("VELORA_BACKEND").hash(&mut common);
    media::ffmpeg_executable().hash(&mut common);
    project.json.hash(&mut common);
    let mut files = HashMap::new();
    let mut list = String::new();
    let mut shots = HashMap::new();
    let mut backend = None;
    let step = 5 * scene.fps;
    for start in whole.clone().step_by(step as usize) {
        let end = start.saturating_add(step).min(whole.end);
        scene.window = Some(start..end);
        let mut hash = common.clone();
        (start, end).hash(&mut hash);
        if let Some(plan) = &scene.plan {
            for i in scene.shots() {
                if let std::collections::hash_map::Entry::Vacant(slot) = shots.entry(i) {
                    let mut shot = DefaultHasher::new();
                    roots[i].hash(&mut shot);
                    let nodes = plan.expanded(i, base)?;
                    nodes.hash(&mut shot);
                    sources(&nodes, base, &mut files, &mut shot)?;
                    slot.insert(shot.finish());
                }
                shots[&i].hash(&mut hash);
            }
        } else {
            roots.hash(&mut hash);
            sources(&roots, base, &mut files, &mut hash)?;
        }
        let key = format!("{:016x}", hash.finish());
        let mut hit = None;
        let folder = dir.join(&key);
        fs::create_dir_all(&folder)?;
        ensure!(!folder.is_symlink(), "unexpected cache symlink");
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            for mode in ["cpu-libx264", "metal-videotoolbox"] {
                if let Some(suffix) = name.strip_prefix(mode)
                    && let Some((id, checksum)) =
                        suffix.strip_prefix('-').and_then(|s| s.split_once('-'))
                    && !id.is_empty()
                    && id.bytes().all(|b| b.is_ascii_digit())
                    && checksum == format!("{:016x}.mp4", digest(&entry.path())?)
                {
                    hit = Some((mode, name.to_owned()));
                    break;
                }
            }
        }
        unchanged(&files)?;
        let reused = hit.is_some();
        let (mode, name) = if let Some(hit) = hit {
            hit
        } else {
            // Never replace a checkpoint. A corrupt file is ignored and a
            // retry publishes a new, independently verified generation.
            let id = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos() as u64;
            let part = folder.join(format!("part-{}-{id}.mp4", std::process::id()));
            let mode = render_mp4_backend(scene, base, &part)?;
            if let Err(error) = unchanged(&files) {
                let _ = fs::remove_file(part);
                return Err(error);
            }
            let name = format!("{mode}-{id}-{:016x}.mp4", digest(&part)?);
            fs::hard_link(&part, folder.join(&name))?;
            fs::remove_file(part)?;
            (mode, name)
        };
        ensure!(
            backend.is_none_or(|b| b == mode),
            "mixed encoders, select a fixed VELORA_BACKEND"
        );
        backend = Some(mode);
        list.push_str(&format!(
            "file {key}/{name}\nduration {:.9}\n",
            f64::from(end - start) / f64::from(scene.fps)
        ));
        if progress {
            eprintln!(
                "{}",
                serde_json::json!({"rendered":end-whole.start,"total":whole.len(),"reused":reused})
            );
        }
    }
    scene.window = Some(whole);
    scene.audio = audio;
    media::join(scene, base, output, &dir, &list)?;
    backend.context("empty export")
}
