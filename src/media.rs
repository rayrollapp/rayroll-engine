use crate::validation::{local_file, nonnegative, not_blank, positive};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};

use anyhow::{Context, Result, bail, ensure};
use schemars::JsonSchema;
use serde::Deserialize;

const AUDIO_RATE: u32 = 48_000;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Audio {
    pub src: String,
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub trim: f64,
    #[serde(default = "default_volume")]
    pub volume: f64,
    pub duration: Option<f64>,
}

fn default_volume() -> f64 {
    1.0
}

pub fn validate_audio(audio: &Audio, base: &Path, total: f64) -> Result<()> {
    not_blank(&audio.src, "audio src")?;
    ensure!(
        audio.start.is_finite() && audio.start >= 0.0 && audio.start < total,
        "audio start must be within the scene"
    );
    nonnegative(audio.trim, "audio trim")?;
    nonnegative(audio.volume, "audio volume")?;
    if let Some(span) = audio.duration {
        positive(span, "audio duration")?;
    }
    local_file(&base.join(&audio.src))?;
    Ok(())
}

pub struct Encoder {
    input: Option<ChildStdin>,
    process: MediaProcess,
    temporary: TemporaryOutput,
    output: PathBuf,
    frame_bytes: usize,
    frames: u32,
    written: u32,
}

impl Encoder {
    pub fn new(output: &Path, base: &Path, scene: &crate::Scene) -> Result<Self> {
        let (width, height, fps, frames) = (scene.width, scene.height, scene.fps, scene.frames());
        let frame_bytes = frame_bytes(width, height)?;
        ensure!(
            fps > 0 && frames > 0,
            "video needs a positive frame rate and frame count"
        );
        let mut command = ffmpeg();
        command
            .args([
                "-y",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgba",
                "-video_size",
            ])
            .arg(format!("{width}x{height}"))
            .arg("-framerate")
            .arg(fps.to_string())
            .args(["-i", "pipe:0"]);

        add_audio(&mut command, base, scene)?;
        let temporary = TemporaryOutput::new(output)?;
        // Encoder::finish checks the count and closes stdin. A separate -frames:v
        // limit stops FFmpeg 5 before it finishes draining the audio filters.
        command
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .args(["-movflags", "+faststart", "-f", "mp4"])
            .arg(&temporary.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null());

        let mut process = MediaProcess::spawn(&mut command, "encode video")?;
        let input = process
            .child
            .stdin
            .take()
            .context("FFmpeg input pipe is missing")?;
        Ok(Self {
            input: Some(input),
            process,
            temporary,
            output: output.to_owned(),
            frame_bytes,
            frames,
            written: 0,
        })
    }

    pub fn write(&mut self, rgba: &[u8]) -> Result<()> {
        ensure!(
            rgba.len() == self.frame_bytes,
            "expected {} RGBA bytes, got {}",
            self.frame_bytes,
            rgba.len()
        );
        ensure!(
            self.written < self.frames,
            "all video frames have already been written"
        );
        let input = self.input.as_mut().context("FFmpeg input pipe is closed")?;
        if let Err(error) = input.write_all(rgba) {
            drop(self.input.take());
            self.process.check()?;
            return Err(error).context("write RGBA frame to FFmpeg");
        }
        self.written += 1;
        Ok(())
    }

    pub fn finish(mut self) -> Result<()> {
        ensure!(
            self.written == self.frames,
            "expected {} video frames, wrote {}",
            self.frames,
            self.written
        );
        drop(self.input.take());
        self.process.check()?;
        self.temporary.publish(&self.output)
    }
}
