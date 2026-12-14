use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};
use velora::{Scene, core::ffmpeg_executable};

pub fn scene(nodes: Value, side: u32, fps: u32, duration: f64) -> Scene {
    serde_json::from_value(
        json!({"duration":duration,"fps":fps,"width":side,"height":side,"nodes":nodes}),
    )
    .unwrap()
}

pub struct Scratch(pub PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub fn scratch(label: &str) -> Scratch {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "velora-{label}-{id}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    Scratch(dir)
}

pub fn ffmpeg() -> Command {
    Command::new(ffmpeg_executable())
}

pub fn tone(path: &Path) {
    assert!(
        ffmpeg()
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1"
            ])
            .arg(path)
            .status()
            .unwrap()
            .success()
    );
}

pub fn audio_samples(path: &Path) -> Vec<u8> {
    let result = ffmpeg()
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-map", "0:a:0", "-ac", "1", "-ar", "48000", "-f", "s16le", "-",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}

pub fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_velora"));
    let exe = ffmpeg_executable();
    if exe.components().count() > 1 {
        cmd.env("VELORA_FFMPEG", std::path::absolute(exe).unwrap());
    }
    cmd
}

pub fn stdin(cmd: &str, input: &[u8]) -> Output {
    let mut child = cli()
        .args([cmd, "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}
