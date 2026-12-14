use crate::validation::{local_file, nonnegative, not_blank, positive};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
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
            .args(["-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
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

        Ok(Self {
            process: MediaProcess::spawn(&mut command, "encode video")?,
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
        let input = self
            .process
            .child
            .stdin
            .as_mut()
            .context("FFmpeg input pipe is closed")?;
        if let Err(error) = input.write_all(rgba) {
            drop(self.process.child.stdin.take());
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
        drop(self.process.child.stdin.take());
        self.process.check()?;
        self.temporary.publish(&self.output)
    }
}

pub struct Decoder {
    path: PathBuf,
    trim: f64,
    width: u32,
    height: u32,
    fps: u32,
    process: Option<DecoderProcess>,
    pixels: Vec<u8>,
    index: Option<u32>,
    exhausted: bool,
}

impl Decoder {
    pub fn new(path: &Path, trim: f64, width: u32, height: u32, fps: u32) -> Result<Self> {
        nonnegative(trim, "video trim")?;
        ensure!(fps > 0, "video frame rate must be positive");
        let size = frame_bytes(width, height)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(size)
            .context("allocate decoded frame")?;
        pixels.resize(size, 0);

        Ok(Self {
            path: local_file(path)?,
            trim,
            width,
            height,
            fps,
            process: None,
            pixels,
            index: None,
            exhausted: false,
        })
    }

    pub fn frame(&mut self, index: u32) -> Result<&[u8]> {
        // Large jumps seek on the original clip clock. If the target lies past
        // EOF, replay from trim to recover the last displayable frame.
        let jump = index.saturating_sub(self.index.unwrap_or(0)) > self.fps * 2 && !self.exhausted;
        if jump || self.index.is_some_and(|current| index < current) {
            self.process = None;
            self.index = None;
            self.exhausted = false;
        }
        if self.process.is_none() && !self.exhausted {
            if index > self.fps * 2 {
                let mut process = self.start(index)?;
                if process.read_frame(&mut self.pixels)? {
                    self.index = Some(index);
                    self.process = Some(process);
                    return Ok(&self.pixels);
                }
            }
            self.process = Some(self.start(0)?);
        }
        while !self.exhausted && self.index.is_none_or(|current| current < index) {
            let process = self.process.as_mut().context("FFmpeg decoder is missing")?;
            match process.read_frame(&mut self.pixels) {
                Ok(true) => self.index = Some(self.index.map_or(0, |current| current + 1)),
                Ok(false) => {
                    self.process = None;
                    self.exhausted = true;
                }
                Err(error) => {
                    self.process = None;
                    self.index = None;
                    return Err(error)
                        .with_context(|| format!("decode video {}", self.path.display()));
                }
            }
        }
        ensure!(
            self.index.is_some(),
            "no video frames in {} at trim {}",
            self.path.display(),
            self.trim
        );
        Ok(&self.pixels)
    }

    fn start(&self, index: u32) -> Result<DecoderProcess> {
        let target = self.trim + f64::from(index) / f64::from(self.fps);
        let mut command = ffmpeg();
        // Some inputs round seeks to whole frames. Seek early, keeping the original
        // timestamps, then shift by the trim in a time base divisible by the scene fps.
        if target > 1.0 {
            command.arg("-ss").arg(seconds(target - 1.0)).args([
                "-noaccurate_seek",
                "-copyts",
                "-start_at_zero",
            ]);
        }
        let offset = if target > 0.0 {
            format!(
                "settb=1/{},setpts=PTS-round({}/TB)-{index}*1000000,",
                self.fps * 1_000_000,
                seconds(self.trim)
            )
        } else {
            String::new()
        };
        command
            .arg("-i")
            .arg(&self.path)
            .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf"])
            .arg(format!(
                "{offset}fps=fps={}:start_time=0:round=up:eof_action=pass,scale={}:{}:flags=lanczos,setsar=1",
                self.fps, self.width, self.height
            ))
            .args([
                "-c:v",
                "rawvideo",
                "-threads:v",
                "1",
                "-pix_fmt",
                "rgba",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped());

        let mut process = MediaProcess::spawn(&mut command, "decode video")?;
        let stdout = process
            .child
            .stdout
            .take()
            .context("FFmpeg output pipe is missing")?;
        Ok(DecoderProcess {
            stdout: BufReader::new(stdout),
            process,
        })
    }
}

struct DecoderProcess {
    stdout: BufReader<ChildStdout>,
    process: MediaProcess,
}

impl DecoderProcess {
    fn read_frame(&mut self, rgba: &mut [u8]) -> Result<bool> {
        match self.stdout.read_exact(&mut rgba[..1]) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
                self.process.check()?;
                return Ok(false);
            }
            Err(error) => return Err(error).context("read RGBA frame from FFmpeg"),
        }
        if let Err(error) = self.stdout.read_exact(&mut rgba[1..]) {
            if error.kind() == io::ErrorKind::UnexpectedEof {
                self.process.check()?;
            }
            return Err(error).context("read complete RGBA frame from FFmpeg");
        }
        Ok(true)
    }
}

/// Configured executable, or the platform's PATH lookup by default.
pub fn ffmpeg_executable() -> PathBuf {
    env::var_os("VELORA_FFMPEG").map_or_else(|| "ffmpeg".into(), PathBuf::from)
}

fn ffmpeg() -> Command {
    let mut command = Command::new(ffmpeg_executable());
    command.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    command
}

struct MediaProcess {
    child: Child,
    stderr: Option<JoinHandle<Vec<u8>>>,
    action: &'static str,
}

impl MediaProcess {
    fn spawn(command: &mut Command, action: &'static str) -> Result<Self> {
        let program = command.get_program().to_string_lossy().into_owned();
        let child = command
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("start {program} to {action}"))?;
        let mut process = Self {
            child,
            stderr: None,
            action,
        };
        let stderr = process
            .child
            .stderr
            .take()
            .context("FFmpeg error pipe is missing")?;
        let reader = thread::Builder::new().name("velora-ffmpeg-stderr".into());
        process.stderr = Some(
            reader
                .spawn(move || collect_stderr(stderr))
                .context("read FFmpeg diagnostics")?,
        );
        Ok(process)
    }

    fn check(&mut self) -> Result<()> {
        let action = self.action;
        let status = self
            .child
            .wait()
            .with_context(|| format!("wait for FFmpeg to {action}"))?;
        let stderr = self
            .stderr
            .take()
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default();
        if !status.success() {
            let diagnostics = String::from_utf8_lossy(&stderr);
            let diagnostics = diagnostics.trim();
            if diagnostics.is_empty() {
                bail!("FFmpeg could not {action} ({status})");
            }
            bail!("FFmpeg could not {action} ({status}): {diagnostics}");
        }
        Ok(())
    }
}

impl Drop for MediaProcess {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn collect_stderr(mut input: impl Read) -> Vec<u8> {
    const LIMIT: usize = 32 * 1024;
    let mut collected = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        match input.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                collected.extend_from_slice(&chunk[..read]);
                let excess = collected.len().saturating_sub(LIMIT);
                collected.drain(..excess);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    collected
}

struct TemporaryOutput(PathBuf);

impl TemporaryOutput {
    fn publish(&self, output: &Path) -> Result<()> {
        let metadata = fs::metadata(&self.0).context("check encoded MP4")?;
        ensure!(metadata.len() > 0, "FFmpeg produced an empty MP4");
        // Publish only a completed file, without replacing a concurrent writer.
        // TemporaryOutput drops the other link after publication.
        fs::hard_link(&self.0, output).with_context(|| format!("save MP4 to {}", output.display()))
    }

    fn new(output: &Path) -> Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // FFmpeg can interpret relative directories as options or protocols.
        let output = std::path::absolute(output)?;
        let parent = output.parent().context("MP4 output needs a file name")?;
        let name = output.file_name().context("MP4 output needs a file name")?;
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let candidate = format!(".velora-{}-{id}.mp4", std::process::id());
            if name == candidate.as_str() {
                continue;
            }
            let path = parent.join(candidate);
            match OpenOptions::new().create_new(true).write(true).open(&path) {
                Ok(_) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("create MP4 beside {}", output.display()));
                }
            }
        }
    }
}

impl Drop for TemporaryOutput {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn frame_bytes(width: u32, height: u32) -> Result<usize> {
    ensure!(width > 0 && height > 0, "video size must be positive");
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .context("RGBA frame size is too large")
}

fn seconds(time: f64) -> String {
    format!("{time:.9}")
}

fn samples(time: f64) -> u64 {
    (time * f64::from(AUDIO_RATE)).round() as u64
}

struct Clip {
    path: PathBuf,
    delay: u64,
    length: u64,
    trim: f64,
    volume: f64,
}
impl Clip {
    // Give compressed audio a second of decoder preroll, then cut on the
    // same 48 kHz sample grid in both the streaming and disk mixers.
    fn input(&self, cmd: &mut Command) -> String {
        let seek = (self.trim - 1.).max(0.);
        if seek > 0. {
            cmd.arg("-ss").arg(seconds(seek));
        }
        cmd.arg("-i").arg(&self.path);
        let start = samples(self.trim - seek);
        let end = start + self.length;
        let volume = self.volume;
        format!(
            "aformat=sample_rates={AUDIO_RATE}:channel_layouts=stereo,\
                 atrim=start_sample={start}:end_sample={end},asetpts=PTS-STARTPTS,volume={volume}"
        )
    }
}

fn add_audio(command: &mut Command, base: &Path, scene: &crate::Scene) -> Result<()> {
    let audio = &scene.audio;
    let mut filters = String::new();
    let mut mix_inputs = String::new();
    for (index, track) in audio.iter().enumerate() {
        let path = local_file(&base.join(&track.src))?;
        let end = track.duration.map_or(scene.duration, |span| {
            (track.start + span).min(scene.duration)
        });
        if track.trim > 0.0 {
            command.arg("-ss").arg(seconds(track.trim));
        }
        command.arg("-i").arg(path);

        let input = index + 1;
        let delay = samples(track.start);
        let volume = track.volume;
        // atrim treats a duration rounded to zero as unlimited.
        let length = samples(end) - delay;
        filters.push_str(&format!(
            "[{input}:a:0]aformat=sample_rates={AUDIO_RATE}:channel_layouts=stereo,\
                 atrim=end_sample={length},asetpts=PTS-STARTPTS,\
                 volume={volume},adelay={delay}S:all=1[a{input}];"
        ));
        mix_inputs.push_str(&format!("[a{input}]"));
    }

    command.args(["-map", "0:v:0"]);
    if !audio.is_empty() {
        let count = audio.len();
        // Pad the fractional final frame with silence.
        let total_samples = samples(f64::from(scene.frames()) / f64::from(scene.fps));
        filters.push_str(&format!(
            "{mix_inputs}amix=inputs={count}:duration=longest:dropout_transition=0:normalize=0,\
                 apad=whole_len={total_samples},atrim=end_sample={total_samples}[audio]"
        ));
        command
            .arg("-filter_complex")
            .arg(filters)
            .args(["-map", "[audio]", "-c:a", "aac", "-b:a", "192k"]);
    }

    Ok(())
}

#[cfg(target_os = "macos")]
pub(crate) fn hardware_export(
    scene: &crate::Scene,
    base: &Path,
    output: &Path,
    draw: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    let video = TemporaryOutput::new(output)?;
    // AVAssetWriter requires a fresh URL. Reserve a private directory with a
    // unique name and write the video inside it.
    let dir = video.0.with_extension("work");
    fs::create_dir(&dir)?;
    struct WorkDir(PathBuf);
    impl Drop for WorkDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir(&self.0);
        }
    }
    let dir = WorkDir(dir);
    let track = TemporaryOutput(dir.0.canonicalize()?.join("video.mp4"));
    draw(&track.0)?;
    if scene.audio.is_empty() {
        return track.publish(output);
    }
    let mut command = ffmpeg();
    command.args(["-y", "-i"]).arg(track.0.canonicalize()?);
    add_audio(&mut command, base, scene)?;
    command
        .args(["-c:v", "copy", "-movflags", "+faststart", "-f", "mp4"])
        .arg(&video.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    MediaProcess::spawn(&mut command, "mux audio")?.check()?;
    video.publish(output)
}
