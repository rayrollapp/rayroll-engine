use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};
use velora::{Renderer, director, frame_png_backend, render_mp4_backend};

const USAGE: &str = "velora schema [project|library] | compile SCENE | inspect SCENE | check SCENE | frame SCENE INDEX OUTPUT.png | render SCENE OUTPUT.mp4";

fn main() -> ExitCode {
    match run() {
        Ok(value) => {
            if let Err(e) = writeln!(io::stdout().lock(), "{value}")
                && e.kind() != io::ErrorKind::BrokenPipe
            {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}", json!({"ok":false,"error":format!("{error:#}")}));
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<Value> {
    let args = env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().ok().context("expected UTF-8 arguments"))
        .collect::<Result<Vec<_>>>()?;
    let args = args.as_slice();
    let (input, output, index) = match args {
        [cmd, kind] if cmd == "schema" && kind == "project" => {
            return Ok(serde_json::to_value(schemars::schema_for!(
                director::Project
            ))?);
        }
        [cmd, kind] if cmd == "schema" && kind == "library" => {
            return Ok(serde_json::to_value(schemars::schema_for!(
                director::Library
            ))?);
        }
        [cmd] if cmd == "schema" => return director::scene_schema(),
        _ if args.is_empty() || matches!(args, [cmd] if cmd=="--help" || cmd=="-h") => {
            return Ok(
                json!({"usage":USAGE,"stdin":"Use - for SCENE. Assets resolve from the working directory."}),
            );
        }
        [cmd, input] if matches!(cmd.as_str(), "check" | "compile" | "inspect") => {
            (input, None, None)
        }
        [cmd, input, output] if cmd == "render" => (input, Some(output), None),
        [cmd, input, index, output] if cmd == "frame" => (
            input,
            Some(output),
            Some(
                index
                    .parse::<u32>()
                    .context("expected a zero-based frame index")?,
            ),
        ),
        _ => bail!(USAGE),
    };
    let (data, base) = if input == "-" {
        let mut data = Vec::new();
        io::stdin().read_to_end(&mut data)?;
        (data, Path::new("."))
    } else {
        let path = Path::new(input);
        (
            fs::read(path).with_context(|| format!("read {input}"))?,
            path.parent().unwrap_or(Path::new(".")),
        )
    };
    let document = serde_json::from_slice(&data).context("parse JSON")?;
    let scene = {
        let compiled = director::compile(document, base)?;
        match args[0].as_str() {
            "compile" => return Ok(compiled.json),
            "inspect" => return Ok(compiled.inspect()),
            _ => compiled.scene,
        }
    };
    let mut backend = None;
    if let Some(output) = output {
        let path = Path::new(output);
        let extension = if index.is_some() { "png" } else { "mp4" };
        ensure!(
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(extension)),
            "expected .{extension} output"
        );
        ensure!(
            !path.exists() && !path.is_symlink(),
            "output already exists: {output}"
        );
        if let Some(i) = index {
            let (png, used) = frame_png_backend(&scene, base, i)?;
            backend = Some(used);
            fs::File::create_new(path)?.write_all(&png)?;
        } else {
            backend = Some(render_mp4_backend(&scene, base, path)?);
        }
    } else {
        Renderer::new(&scene, base)?;
        scene.validate_frames(base)?;
    }
    Ok(
        json!({"ok":true,"width":scene.width,"height":scene.height,"fps":scene.fps,"frames":scene.frames(),"output":output,"frame":index,"backend":backend}),
    )
}
