use anyhow::{Context, Result, bail, ensure};
use rayroll::{
    Renderer,
    director::{self, Library, Project},
    frame_png_backend, render_mp4_backend,
};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

const USAGE: &str = "rayroll schema [project|library] | compile SCENE | inspect SCENE [--at SECONDS [--diagnostics [--visible ID | --hidden ID]...]] | check SCENE | frame SCENE INDEX OUTPUT.png | render SCENE OUTPUT.mp4 [--from SECONDS] [--to SECONDS] [--progress] [--cache DIR]";

fn main() -> ExitCode {
    let mut out = io::BufWriter::new(io::stdout().lock());
    let result = run(&mut out).and_then(|value| {
        if !value.is_null() {
            writeln!(out, "{value}")?;
        }
        Ok(out.flush()?)
    });
    if let Err(error) = result
        && !error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
    {
        eprintln!("{}", json!({"ok":false,"error":format!("{error:#}")}));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run(out: &mut impl Write) -> Result<Value> {
    let args = env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().ok().context("expected UTF-8 arguments"))
        .collect::<Result<Vec<_>>>()?;
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    let mut at = None;
    let mut diagnostics = None;
    let mut cache = None;
    let (mut from, mut to, mut progress) = (None, None, false);
    let (input, output, index) = match words.as_slice() {
        ["schema", "project"] => return Ok(json!(schemars::schema_for!(Project))),
        ["schema", "library"] => return Ok(json!(schemars::schema_for!(Library))),
        ["schema"] => return director::scene_schema(),
        [] | ["--help" | "-h"] => {
            return Ok(
                json!({"usage":USAGE,"stdin":"Use - for SCENE. Assets resolve from the working directory."}),
            );
        }
        ["check" | "compile" | "inspect", input] => (*input, None, None),
        ["inspect", input, "--at", time, "--diagnostics", flags @ ..] => {
            let mut expected = Vec::new();
            for pair in flags.chunks(2) {
                let [flag @ ("--visible" | "--hidden"), id] = pair else { bail!(USAGE) };
                expected.push((*id, *flag == "--visible"));
            }
            diagnostics = Some((time.parse()?, expected));
            (*input, None, None)
        }
        ["inspect", input, "--at", time] => {
            at = Some(time.parse()?);
            (*input, None, None)
        }
        ["render", input, output, flags @ ..] => {
            let mut flags = flags.iter();
            while let Some(&key) = flags.next() {
                match key {
                    "--progress" => progress = true,
                    "--cache" => {
                        ensure!(cache.is_none(), "duplicate --cache");
                        cache = Some(Path::new(flags.next().context(USAGE)?));
                    }
                    "--from" | "--to" => {
                        let slot = if key == "--from" { &mut from } else { &mut to };
                        ensure!(slot.is_none(), "duplicate {key}");
                        *slot = Some(flags.next().context(USAGE)?.parse::<f64>()?);
                    }
                    _ => bail!(USAGE),
                }
            }
            (*input, Some(*output), None)
        }
        ["frame", input, index, output] => {
            let index = index.parse::<u32>().context("expected a zero-based frame index")?;
            (*input, Some(*output), Some(index))
        }
        _ => bail!(USAGE),
    };
    let path = Path::new(input);
    let (document, base): (Value, _) = if input == "-" {
        (serde_json::from_reader(io::stdin().lock()).context("parse JSON")?, Path::new("."))
    } else {
        let data = fs::read(path).with_context(|| format!("read {input}"))?;
        (
            serde_json::from_slice(&data).context("parse JSON")?,
            path.parent().unwrap_or(Path::new(".")),
        )
    };
    let mut compiled = {
        let compiled = if document.get("sequence").is_some() {
            let project: Project = serde_json::from_value(document)?;
            if let Some(t) = at {
                return project.at(base, t);
            }
            project.build(base, true)?
        } else {
            ensure!(at.is_none(), "--at requires a sequence");
            director::compile(document, base)?
        };

        match args[0].as_str() {
            "compile" => {
                compiled.write_core(base, out)?;
                return Ok(Value::Null);
            }
            "inspect" => {
                if let Some((t, expected)) = diagnostics {
                    return compiled.scene.diagnose(base, t, &expected);
                }
                compiled.scene.validate(base)?;
                return Ok(compiled.inspect());
            }
            _ => compiled,
        }
    };
    let scene = &mut compiled.scene;
    if cache.is_none() {
        compiled.json = Value::Null;
    }
    compiled.timeline.clear();
    scene.progress = progress;
    if from.is_some() || to.is_some() {
        scene.select(from.unwrap_or(0.), to.unwrap_or(scene.playback_duration()))?;
    }
    let mut backend = None;
    let (width, height, fps, frames) =
        (scene.width, scene.height, scene.fps, scene.output_frames().len());
    if let Some(output) = output {
        let path = Path::new(output);
        let extension = if index.is_some() { "png" } else { "mp4" };
        ensure!(
            path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(extension)),
            "expected .{extension} output"
        );
        ensure!(!path.exists() && !path.is_symlink(), "output already exists: {output}");
        if let Some(i) = index {
            if i < scene.frames() {
                scene.select(
                    f64::from(i) / f64::from(fps),
                    (f64::from(i + 1) / f64::from(fps)).min(scene.playback_duration()),
                )?;
            }
            let (png, used) = frame_png_backend(scene, base, i)?;
            backend = Some(used);
            fs::File::create_new(path)?.write_all(&png)?;
        } else {
            backend = Some(match cache {
                Some(dir) => rayroll::core::cached(compiled, base, path, dir)?,
                None => render_mp4_backend(scene, base, path)?,
            });
        }
    } else {
        Renderer::new(scene, base)?;
        scene.validate_frames(base)?;
    }
    Ok(
        json!({"ok":true,"width":width,"height":height,"fps":fps,"frames":frames,"output":output,"frame":index,"backend":backend}),
    )
}
