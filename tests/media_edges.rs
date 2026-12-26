use serde_json::json;
pub mod common;
use rayroll::{Renderer, Scene};
use std::fs;

#[cfg(unix)]
#[test]
fn invalid_argument_is_a_json_error() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let result = common::cli().arg("check").arg(OsStr::from_bytes(b"\xff")).output().unwrap();
    assert!(!result.status.success());
    let error: serde_json::Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(error["ok"], false);
}

#[test]
fn fractional_trims_and_audio_boundaries_in_a_relative_output_directory() {
    let tmp = common::scratch("edges");
    fs::create_dir(tmp.0.join("-media")).unwrap();
    common::tone(&tmp.0.join("tone.wav"));

    let scene = json!({
        "width":32, "height":32, "fps":4, "duration":0.8, "background":"#0000ff",
        "nodes":[{"kind":"rectangle","duration":0.25,"fill":"#ff0000"}],
        "audio":[{"src":"tone.wav","duration":1e-9},{"src":"tone.wav","start":0.4}]
    });
    fs::write(tmp.0.join("scene.json"), scene.to_string()).unwrap();
    let output = "-media/clip.mp4";
    let render =
        common::cli().current_dir(&tmp.0).args(["render", "scene.json", output]).output().unwrap();
    assert!(render.status.success(), "{}", String::from_utf8_lossy(&render.stderr));

    // At 1 fps both zero and a partial trim still sample the first red frame.
    // The last blue frame remains visible until the source ends at 1 second.
    let sample: Scene = serde_json::from_value(json!({
        "width":96, "height":32, "fps":1, "duration":1,
        "nodes":[{"kind":"video","src":output,"width":32},
                 {"kind":"video","src":output,"width":32,"x":32,"trim":0.125},
                 {"kind":"video","src":output,"width":32,"x":64,"trim":0.875}]
    }))
    .unwrap();
    let mut renderer = Renderer::new(&sample, &tmp.0).unwrap();
    let pixels = renderer.frame(0).unwrap();
    assert!(pixels[0] > 200 && pixels[32 * 4] > 200 && pixels[64 * 4 + 2] > 200);

    // At 48 kHz, mono s16le has 96,000 bytes per second. Leave room for AAC ringing.
    let audio = common::audio_samples(&tmp.0.join(output));
    assert!(audio.len() >= 96_000);
    assert!(audio[..24_000].iter().all(|&b| b == 0));
    assert!(audio[48_000..67_200].iter().any(|&b| b != 0));
    assert!(audio[86_400..96_000].iter().all(|&b| b == 0));
}

#[test]
fn a_seek_past_the_end_holds_the_same_last_frame_as_playing_through() {
    let tmp = common::scratch("tail");
    let scene = json!({"width":32,"height":32,"fps":30,"duration":4,"background":"#000000",
        "nodes":[{"kind":"rectangle","width":8,"height":32,"fill":"#ffffff","x":"=6*time"}]});
    // The source runs at 30 fps for 4 seconds and the bar keeps moving.
    fs::write(tmp.0.join("scene.json"), scene.to_string()).unwrap();
    let render = common::cli()
        .current_dir(&tmp.0)
        .args(["render", "scene.json", "clip.mp4"])
        .output()
        .unwrap();
    assert!(render.status.success(), "{}", String::from_utf8_lossy(&render.stderr));
    // A different rate and a fractional trim put the scene's ticks between source frames.
    for (trim, fps) in [(0., 30), (3.5, 30), (0.13, 4), (2.9, 4), (0.07, 3), (3.31, 7), (1.01, 24)]
    {
        let sample: Scene = serde_json::from_value(json!({"width":32,"height":32,"fps":fps,
            "duration":40,"nodes":[{"kind":"video","src":"clip.mp4","trim":trim}]}))
        .unwrap();
        let mut played = Renderer::new(&sample, &tmp.0).unwrap();
        let mut last = Vec::new();
        for i in 0..=fps * 5 {
            last = played.frame(i).unwrap().to_vec();
        }
        let mut jumped = Renderer::new(&sample, &tmp.0).unwrap();
        for i in [fps * 9, fps * 9 + 1, fps * 6] {
            let held = jumped.frame(i).unwrap();
            let worst = held.iter().zip(&last).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(worst <= 2, "trim {trim} at {fps} fps, frame {i} differs by {worst}");
        }
    }
    let empty: Scene = serde_json::from_value(json!({"width":32,"height":32,"fps":10,
        "duration":12,"nodes":[{"kind":"video","src":"clip.mp4","trim":9}]}))
    .unwrap();
    let error = format!("{:#}", Renderer::new(&empty, &tmp.0).unwrap().frame(100).unwrap_err());
    assert!(error.contains("no video frames"), "{error}");
}
