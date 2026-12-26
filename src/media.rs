use crate::scene::{Sample, Value, normal_speed};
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

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Audio {
    pub src: String,
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub trim: f64,
    #[serde(default = "crate::scene::one")]
    pub volume: Value,
    #[serde(default = "normal_speed")]
    pub speed: f64,
    pub duration: Option<f64>,
}

pub fn validate_audio(audio: &Audio, base: &Path, scene: &crate::Scene) -> Result<()> {
    let total = scene.duration;
    not_blank(&audio.src, "audio src")?;
    ensure!(
        audio.start.is_finite() && audio.start >= 0.0 && audio.start < total,
        "audio start must be within the scene"
    );
    nonnegative(audio.trim, "audio trim")?;
    positive(audio.speed * scene.speed, "audio speed")?;
    ensure!(
        matches!(audio.volume, Value::Constant(_) | Value::Keyframes(_)),
        "volume requires a number or keyframes"
    );
    audio.volume.validate(
        audio.duration.unwrap_or((total - audio.start) * audio.speed),
        "audio volume",
        &(0.0..=f32::MAX),
    )?;
    if let Some(span) = audio.duration {
        positive(span, "audio duration")?;
    }
    local_file(&base.join(&audio.src))?;
    Ok(())
}

/// Up to eight threads. Each can hold three frames, limited to 512 MiB in total.
pub(crate) fn workers(frame_bytes: usize) -> usize {
    let fit = (512 << 20) / (3 * frame_bytes).max(64 << 20);
    thread::available_parallelism().map_or(1, |n| n.get().min(fit.max(1)))
}

pub(crate) fn encode_cpu(scene: &crate::Scene, base: &Path, output: &Path) -> Result<()> {
    let (width, height, fps) = (scene.width, scene.height, scene.fps);
    let frames = scene.output_frames();
    let frame_bytes = frame_bytes(width, height)?;
    ensure!(fps > 0 && !frames.is_empty(), "video needs a positive frame rate and frame count");
    let mut command = ffmpeg();
    command
        .args(["-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
        .arg(format!("{width}x{height}"))
        .arg("-framerate")
        .arg(fps.to_string())
        .args(["-i", "pipe:0"]);

    let _mix = add_audio(&mut command, base, scene, output)?;
    if scene.segment {
        command.args(["-bf", "0"]);
    }
    let temporary = TemporaryOutput::new(output)?;
    // Close stdin after the last frame. A separate -frames:v
    // limit stops FFmpeg 5 before it finishes draining the audio filters.
    command
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .args(["-movflags", "+faststart", "-f", "mp4"])
        .arg(&temporary.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null());

    let mut process = MediaProcess::spawn(&mut command, "encode video")?;
    let mut input = process.child.stdin.take().context("FFmpeg input pipe is closed")?;
    // Each worker draws every n-th frame. Bounded queues keep memory flat.
    let n = workers(frame_bytes).min(frames.len());
    thread::scope(|scope| {
        let mut queues = Vec::new();
        for first in 0..n {
            let (sender, queue) = std::sync::mpsc::sync_channel(1);
            let mut turns = frames.clone().skip(first).step_by(n);
            queues.push(queue);
            scope.spawn(move || {
                let mut draw = || -> Result<()> {
                    let mut renderer =
                        crate::Renderer::with_mode(scene, base, crate::core::Backend::Cpu)?;
                    turns.try_for_each(|i| {
                        let rgba = renderer.frame(i).with_context(|| format!("frame {i}"))?;
                        Ok(sender.send(Ok(rgba.to_vec()))?)
                    })
                };
                // Sending fails only after the encoder has stopped.
                draw().or_else(|e| sender.send(Err(e))).ok();
            });
        }
        for (i, queue) in frames.zip(queues.iter().cycle()) {
            let rgba = queue.recv().context("frame worker stopped")??;
            ensure!(rgba.len() == frame_bytes, "expected {frame_bytes} RGBA bytes");
            if let Err(error) = input.write_all(&rgba) {
                drop(input);
                process.check()?;
                return Err(error).context("write RGBA frame to FFmpeg");
            }
            scene.report(i);
        }
        drop(input);
        process.check()
    })?;
    temporary.publish(output)
}

pub struct Decoder {
    path: PathBuf,
    trim: f64,
    width: u32,
    height: u32,
    fps: u32,
    speed: f64,
    process: Option<DecoderProcess>,
    pixels: Vec<u8>,
    index: Option<u32>,
    exhausted: bool,
}

impl Decoder {
    pub fn new(
        path: &Path,
        trim: f64,
        width: u32,
        height: u32,
        fps: u32,
        speed: f64,
    ) -> Result<Self> {
        nonnegative(trim, "video trim")?;
        ensure!(fps > 0, "video frame rate must be positive");
        let size = frame_bytes(width, height)?;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(size).context("allocate decoded frame")?;
        pixels.resize(size, 0);

        Ok(Self {
            path: local_file(path)?,
            trim,
            width,
            height,
            fps,
            speed,
            process: None,
            pixels,
            index: None,
            exhausted: false,
        })
    }

    pub fn frame(&mut self, index: u32) -> Result<&[u8]> {
        // Large jumps seek on the original clip clock. If the target lies past
        // EOF, hold the last frame of the file's final seconds.
        let jump = index.saturating_sub(self.index.unwrap_or(0)) > self.fps * 2 && !self.exhausted;
        if jump || self.index.is_some_and(|current| index < current) {
            self.process = None;
            self.index = None;
            self.exhausted = false;
        }
        if self.process.is_none() && !self.exhausted {
            if index > self.fps * 2 {
                let mut process = self.start(index, false)?;
                if process.read_frame(&mut self.pixels)? {
                    self.index = Some(index);
                    self.process = Some(process);
                    return Ok(&self.pixels);
                }
                // A clip with a frame at its trim ends on the file's last frame.
                // Decode only the tail. Fall back to a replay if that yields nothing.
                if self.start(0, false)?.read_frame(&mut self.pixels)? {
                    let mut tail = self.start(0, true)?;
                    while tail.read_frame(&mut self.pixels)? {
                        self.index = Some(index);
                    }
                    if self.index.is_some() {
                        self.exhausted = true;
                        return Ok(&self.pixels);
                    }
                }
            }
            self.process = Some(self.start(0, false)?);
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

    /// `tail` decodes the file's last two seconds on the clip clock, so its final
    /// frame is the one a full playback ends on.
    fn start(&self, index: u32, tail: bool) -> Result<DecoderProcess> {
        let target = self.trim + f64::from(index) * self.speed / f64::from(self.fps);
        let mut command = ffmpeg();
        // Some inputs round seeks to whole frames. Seek early, keeping the original
        // timestamps, then shift by the trim in a time base divisible by the scene fps.
        if tail {
            command.args(["-sseof", "-2", "-copyts", "-start_at_zero"]);
        } else if target > 1.0 {
            command.arg("-ss").arg(seconds(target - 1.0)).args([
                "-noaccurate_seek",
                "-copyts",
                "-start_at_zero",
            ]);
        }
        // Retime source timestamps before sampling the output grid, including on seeks.
        let offset = if target > 0.0 || self.speed != 1. {
            format!(
                "settb=1/{},setpts=round((PTS-round({}/TB))/{})-{index}*1000000,",
                self.fps * 1_000_000,
                seconds(self.trim),
                self.speed
            )
        } else {
            String::new()
        };
        command
            .arg("-i")
            .arg(&self.path)
            .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf"])
            .arg(format!(
                "{offset}fps=fps={}{}:round=up:eof_action=pass,scale={}:{}:flags=lanczos,setsar=1",
                self.fps,
                if tail { "" } else { ":start_time=0" },
                self.width,
                self.height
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
        let stdout = process.child.stdout.take().context("FFmpeg output pipe is missing")?;
        Ok(DecoderProcess { stdout: BufReader::new(stdout), process })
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
    env::var_os("RAYROLL_FFMPEG").map_or_else(|| "ffmpeg".into(), PathBuf::from)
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
        let mut process = Self { child, stderr: None, action };
        let stderr = process.child.stderr.take().context("FFmpeg error pipe is missing")?;
        let reader = thread::Builder::new().name("rayroll-ffmpeg-stderr".into());
        process.stderr =
            Some(reader.spawn(move || collect_stderr(stderr)).context("read FFmpeg diagnostics")?);
        Ok(process)
    }

    fn check(&mut self) -> Result<()> {
        let action = self.action;
        let status = self.child.wait().with_context(|| format!("wait for FFmpeg to {action}"))?;
        let stderr = self.stderr.take().and_then(|reader| reader.join().ok()).unwrap_or_default();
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
    // Keep the last 32 KiB.
    let (mut collected, mut chunk) = (Vec::new(), [0; 4096]);
    loop {
        match input.read(&mut chunk) {
            Ok(read @ 1..) => {
                collected.extend_from_slice(&chunk[..read]);
                collected.drain(..collected.len().saturating_sub(32 * 1024));
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            _ => return collected,
        }
    }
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
            let candidate = format!(".rayroll-{}-{id}.mp4", std::process::id());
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

struct Clip<'a> {
    path: PathBuf,
    delay: u64,
    length: u64,
    trim: f64,
    volume: &'a Value,
    speed: f64,
    skip: u64,
    source_duration: Option<f64>,
}
impl Clip<'_> {
    // Give compressed audio a second of decoder preroll, then cut on the
    // same 48 kHz sample grid in both the streaming and disk mixers.
    fn input(&self, cmd: &mut Command) -> String {
        let seek = (self.trim - 1.).max(0.);
        if seek > 0. {
            cmd.arg("-ss").arg(seconds(seek));
        }
        cmd.arg("-i").arg(&self.path);
        let start = samples(self.trim - seek);
        let mut filter = format!(
            "aformat=sample_rates={AUDIO_RATE}:channel_layouts=stereo,atrim=start_sample={start}"
        );
        if self.speed != 1. {
            // Keep tempo analysis anchored at the original cue even in partial exports.
            if let Some(span) = self.source_duration {
                filter.push_str(&format!(",atrim=end_sample={}", samples(span)));
            }
            filter.push_str(",asetpts=PTS-STARTPTS,apad=pad_len=4096");
            let mut rate = self.speed;
            while rate != 1. {
                let step = rate.clamp(0.5, 2.);
                filter.push_str(&format!(",atempo={step}"));
                rate /= step;
            }
            filter.push_str(&format!(",atrim=start_sample={}", self.skip));
        }
        filter.push_str(&format!(",atrim=end_sample={},asetpts=PTS-STARTPTS", self.length));
        if let Value::Constant(gain) = self.volume {
            filter.push_str(&format!(",volume={gain}"));
        }
        filter
    }
}

// Mix one source at a time into a seekable float buffer. Late cues need
// no in-memory silence and the command line never grows with track count.
fn mix(clips: &[Clip], total: u64, output: &Path) -> Result<TemporaryOutput> {
    use std::io::{Seek, SeekFrom};
    let temp = TemporaryOutput::new(output)?;
    let mut file = OpenOptions::new().read(true).write(true).open(&temp.0)?;
    file.set_len(total * 8)?;
    let mut buffer = Vec::with_capacity(65536);
    let mut previous = vec![0u8; 65536];
    for clip in clips {
        let mut cmd = ffmpeg();
        let filter = clip.input(&mut cmd);
        cmd.args(["-map", "0:a:0", "-vn", "-af", &filter, "-f", "f32le", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        let mut process = MediaProcess::spawn(&mut cmd, "mix audio")?;
        let mut pipe = BufReader::new(process.child.stdout.take().context("missing audio pipe")?);
        file.seek(SeekFrom::Start(clip.delay * 8))?;
        let mut position = clip.skip;
        loop {
            buffer.clear();
            let n = pipe.by_ref().take(65536).read_to_end(&mut buffer)?;
            if n == 0 {
                break;
            }
            ensure!(n % 8 == 0, "incomplete stereo sample");
            file.read_exact(&mut previous[..n])?;
            file.seek_relative(-(n as i64))?;
            for (frame, old) in
                buffer.as_chunks_mut::<8>().0.iter_mut().zip(previous.as_chunks::<8>().0)
            {
                let gain = if matches!(clip.volume, Value::Keyframes(_)) {
                    let t = Sample::new(position as f64 * clip.speed / f64::from(AUDIO_RATE));
                    clip.volume.sample(t).max(0.)
                } else {
                    1.
                };
                for (a, b) in frame.as_chunks_mut::<4>().0.iter_mut().zip(old.as_chunks::<4>().0) {
                    let sum = f32::from_le_bytes(*a) * gain + f32::from_le_bytes(*b);
                    a.copy_from_slice(&sum.to_le_bytes());
                }
                position += 1;
            }
            file.write_all(&buffer[..n])?;
        }
        process.check()?;
    }
    Ok(temp)
}

fn add_audio(
    command: &mut Command,
    base: &Path,
    scene: &crate::Scene,
    output: &Path,
) -> Result<Option<TemporaryOutput>> {
    let range = scene.output_frames();
    let rate = f64::from(AUDIO_RATE);
    let origin = samples(f64::from(range.start) / f64::from(scene.fps));
    let total = samples(range.len() as f64 / f64::from(scene.fps));
    let mut clips = vec![];
    for track in &scene.audio {
        let speed = scene.speed * track.speed;
        let start = samples(track.start / scene.speed);
        let first = start.max(origin);
        let last = samples(
            track
                .duration
                .map_or(scene.duration, |d| track.start + d / track.speed)
                .min(scene.duration)
                / scene.speed,
        )
        .min(origin + total);
        if last > first {
            clips.push(Clip {
                path: local_file(&base.join(&track.src))?,
                delay: first - origin,
                length: last - first,
                trim: track.trim + if speed == 1. { (first - start) as f64 / rate } else { 0. },
                volume: &track.volume,
                speed,
                skip: first - start,
                source_duration: track.duration,
            });
        }
    }
    if scene.audio.is_empty() {
        command.args(["-map", "0:v:0"]);
        return Ok(None);
    }
    let mut temp = None;
    if clips.is_empty() {
        command.args([
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=48000:cl=stereo",
            "-map",
            "0:v:0",
            "-map",
            "1:a",
            "-af",
            &format!("atrim=end_sample={total}"),
        ]);
    } else if clips.iter().any(|c| matches!(c.volume, Value::Keyframes(_)))
        || clips.len() > 16
        || clips.iter().map(|c| c.delay).sum::<u64>() > 30 * u64::from(AUDIO_RATE)
        || clips.iter().map(|c| c.path.as_os_str().len()).sum::<usize>() > 16000
    {
        let file = mix(&clips, total, output)?;
        command
            .args(["-f", "f32le", "-ar", "48000", "-ac", "2", "-i"])
            .arg(&file.0)
            .args(["-map", "0:v:0", "-map", "1:a"]);
        temp = Some(file);
    } else {
        let mut filters = String::new();
        let mut inputs = String::new();
        for (index, clip) in clips.iter().enumerate() {
            let filter = clip.input(command);
            let input = index + 1;
            let delay = clip.delay;
            filters.push_str(&format!("[{input}:a:0]{filter},adelay={delay}S:all=1[a{input}];"));
            inputs.push_str(&format!("[a{input}]"));
        }
        let count = clips.len();
        filters.push_str(&format!(
            "{inputs}amix=inputs={count}:duration=longest:dropout_transition=0:normalize=0,\
            apad=whole_len={total},atrim=end_sample={total}[audio]"
        ));
        command.arg("-filter_complex").arg(filters).args(["-map", "0:v:0", "-map", "[audio]"]);
    }
    command.args(["-c:a", "aac", "-b:a", "192k"]);
    Ok(temp)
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
    mux(command, scene, base, output, video)
}

fn mux(
    mut command: Command,
    scene: &crate::Scene,
    base: &Path,
    output: &Path,
    video: TemporaryOutput,
) -> Result<()> {
    let _mix = add_audio(&mut command, base, scene, output)?;
    if scene.segment {
        command.arg("-video_track_timescale").arg(scene.fps.to_string());
    }
    command
        .args(["-c:v", "copy", "-movflags", "+faststart", "-f", "mp4"])
        .arg(&video.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    MediaProcess::spawn(&mut command, "mux audio")?.check()?;
    video.publish(output)
}

pub(crate) fn join(
    scene: &crate::Scene,
    base: &Path,
    output: &Path,
    dir: &Path,
    entries: &str,
) -> Result<()> {
    let list = TemporaryOutput::new(&dir.join("segments"))?;
    fs::write(&list.0, entries)?;
    let video = TemporaryOutput::new(output)?;
    let mut cmd = ffmpeg();
    cmd.args(["-y", "-f", "concat", "-safe", "1", "-i"]).arg(&list.0);
    mux(cmd, scene, base, output, video)
}
