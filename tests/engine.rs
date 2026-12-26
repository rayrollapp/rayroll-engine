use serde_json::json;
pub mod common;
use common::{ffmpeg, scene, scratch};
use rayroll::{Renderer, Scene};
use std::{fs, path::Path};

fn tiny_scene(nodes: serde_json::Value) -> Scene {
    scene(nodes, 32, 100, 1.1)
}

#[test]
fn boundaries_and_random_access() {
    let s = tiny_scene(json!([{"kind":"group","start":0.1,"duration":0.2,"children":[
        {"kind":"rectangle","width":4,"height":4,"x":[{"time":0,"value":0},{"time":0.2,"value":20}]}
    ]}]));
    assert_eq!(s.frames(), 110);
    let mut r = Renderer::new(&s, Path::new(".")).unwrap();
    let frame = r.frame(20).unwrap().to_vec();
    assert_eq!(&frame[40..44], &[255; 4]);
    assert_eq!(frame[0], 0);
    assert!(r.frame(30).unwrap().as_chunks::<4>().0.iter().all(|p| p[0] == 0));
    assert_eq!(r.frame(10).unwrap()[0], 255);
    assert_eq!(r.frame(20).unwrap(), frame);
    assert!(r.frame(110).is_err());
}

#[test]
fn overlapping_children_share_group_opacity() {
    let s = tiny_scene(
        json!([{"kind":"group","opacity":0.5,"children":[{"kind":"rectangle"},{"kind":"rectangle"}]}]),
    );
    let mut r = Renderer::new(&s, Path::new(".")).unwrap();
    assert!((127..=128).contains(&r.frame(0).unwrap()[0]));
}

#[test]
fn row_places_children_in_order() {
    let s = tiny_scene(
        json!([{"kind":"group","layout":"row","justify":"center","gap":4,"children":[
            {"kind":"rectangle","width":6,"fill":"#ff0000"},{"kind":"rectangle","width":6,"fill":"#00ff00"}
        ]}]),
    );
    let mut r = Renderer::new(&s, Path::new(".")).unwrap();
    let p = r.frame(0).unwrap();
    assert_eq!(&p[32..36], &[255, 0, 0, 255]);
    assert_eq!(&p[60..64], &[0, 0, 0, 255]);
    assert_eq!(&p[72..76], &[0, 255, 0, 255]);
}

#[test]
fn reject_invalid_nodes() {
    for node in [
        json!({"kind":"ellipse","children":[{"kind":"rectangle"}]}),
        json!({"kind":"path","path":"bad path"}),
        json!({"kind":"rectangle","x":[{"time":0,"value":1},{"time":0,"value":2}]}),
        json!({"kind":"text"}),
        json!({"kind":"rectangle","fill":"#black"}),
    ] {
        let s = tiny_scene(json!([node]));
        assert!(Renderer::new(&s, Path::new(".")).is_err());
    }
}

#[test]
fn text_and_vector_shapes_render() {
    for node in [
        json!({"kind":"text","font_size":16,"text":"Hi"}),
        json!({"kind":"path","path":"M0 0 L16 0 L16 16 Z"}),
        json!({"kind":"ellipse","gradient":{"from":"#ff0000","to":"#0000ff"},"enter":{"kind":"fade"}}),
    ] {
        let s = tiny_scene(json!([node]));
        let mut r = Renderer::new(&s, Path::new(".")).unwrap();
        assert!(r.frame(40).unwrap().as_chunks::<4>().0.iter().any(|p| p[0] > 0));
    }
}

#[test]
fn image_and_svg() {
    let tmp = scratch("assets");
    fs::write(tmp.0.join("x.svg"),r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="red"/></svg>"#).unwrap();
    let s = tiny_scene(json!([{"kind":"svg","src":"x.svg"}]));
    let png = rayroll::frame_png(&s, &tmp.0, 0).unwrap();
    fs::write(tmp.0.join("x.png"), png).unwrap();
    let s = tiny_scene(json!([{"kind":"image","src":"x.png"}]));
    let mut r = Renderer::new(&s, &tmp.0).unwrap();
    assert_eq!(&r.frame(0).unwrap()[4092..], &[255, 0, 0, 255]);
}

#[test]
fn streamed_mp4_with_audio_and_independent_trims() {
    let tmp = scratch("media");
    common::tone(&tmp.0.join("tone.wav"));
    let input:Scene=serde_json::from_value(json!({"width":32,"height":32,"duration":1,"fps":4,
        "audio":[{"src":"tone.wav","start":0.25,"volume":0.5},{"src":"tone.wav","start":0.5,"trim":0.25,"volume":0.5}],
        "nodes":[{"kind":"rectangle","fill":"#ff0000","duration":0.5},{"kind":"rectangle","fill":"#0000ff","start":0.5}]})).unwrap();
    let output = tmp.0.join("x.mp4");
    let backend = rayroll::render_mp4_backend(&input, &tmp.0, &output).unwrap();
    match std::env::var("RAYROLL_BACKEND").as_deref() {
        Ok("metal") => assert_eq!(backend, "metal-videotoolbox"),
        Ok("cpu") => assert_eq!(backend, "cpu-libx264"),
        _ => assert!(matches!(backend, "metal-videotoolbox" | "cpu-libx264")),
    }
    let hashes = ffmpeg()
        .args(["-v", "error", "-i"])
        .arg(&output)
        .args(["-map", "0:v:0", "-fps_mode", "passthrough", "-f", "framemd5", "-"])
        .output()
        .unwrap();
    assert!(hashes.status.success(), "{}", String::from_utf8_lossy(&hashes.stderr));
    let hashes = String::from_utf8(hashes.stdout).unwrap();
    assert!(hashes.contains("#tb 0: 1/4"), "{hashes}");
    let pts: Vec<_> = hashes
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|row| row.split(',').nth(2).unwrap().trim().parse::<i64>().unwrap())
        .collect();
    assert_eq!(pts, [0, 1, 2, 3]);
    let audio = common::audio_samples(&output);
    assert!((95000..=99000).contains(&audio.len()), "audio bytes {}", audio.len());
    assert!(audio[..18000].iter().all(|b| *b == 0));
    assert!(audio[32000..].iter().any(|b| *b != 0));
    let s:Scene=serde_json::from_value(json!({"width":64,"height":32,"duration":1.5,"fps":4,
        "nodes":[{"kind":"video","width":32,"src":"x.mp4"},{"kind":"video","x":32,"width":32,"src":"x.mp4","trim":0.5}]})).unwrap();
    let mut r = Renderer::new(&s, &tmp.0).unwrap();
    let first = r.frame(0).unwrap().to_vec();
    assert!(first[0] > 200 && first[130] > 200);
    assert!(r.frame(5).unwrap()[2] > 200);
    assert_eq!(r.frame(0).unwrap(), first);
}

#[test]
fn nested_boundaries_and_step_keys() {
    let mut s = tiny_scene(json!([{"kind":"group","start":10,"children":[
        {"kind":"rectangle","start":0.1,"duration":0.2,"width":8,
          "x":[{"time":0,"value":0,"easing":"step"},{"time":0.1,"value":16}]}
    ]}]));
    s.fps = 30;
    s.duration = 11.;
    let mut r = Renderer::new(&s, Path::new(".")).unwrap();
    for (i, left, right) in
        [(302, 0, 0), (303, 255, 0), (305, 255, 0), (306, 0, 255), (308, 0, 255), (309, 0, 0)]
    {
        let pixels = r.frame(i).unwrap();
        assert_eq!((pixels[0], pixels[64]), (left, right), "frame {i}");
    }
    let mut s = tiny_scene(json!([{"kind":"rectangle","start":0.1,
        "opacity":[{"time":0,"value":0,"easing":"step"},{"time":0.2,"value":1}]}]));
    s.fps = 10;
    let mut r = Renderer::new(&s, Path::new(".")).unwrap();
    assert_eq!(r.frame(2).unwrap()[0], 0);
    assert_eq!(r.frame(3).unwrap()[0], 255);
}

#[test]
fn malformed_path_returns_json_instead_of_panicking() {
    let output =
        common::stdin("check", br#"{"duration":1,"nodes":[{"kind":"path","path":"M0 0\u0000Z"}]}"#);
    assert_eq!(output.status.code(), Some(1));
    let msg: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(msg["error"].as_str().unwrap().contains("NUL"));
}

#[test]
fn parallel_cpu_export_keeps_every_frame_in_order() {
    let tmp = scratch("order");
    // A curve that mixes shared and per-point maths, under a color that steps each frame.
    let input = json!({"width":32,"height":32,"duration":2.5,"fps":10,"background":"#000000",
        "nodes":[{"kind":"rectangle","fill":"=hsl(0,0,4*round(time*10))"},
            {"kind":"curve","fill":"#ffffff","curve":{"mode":"ribbon","samples":24,
                "x":"=32*u","y":"=16+(4+time)*sin(TAU*u+time)","width":"=1+(4+time)*u"}}]});
    std::fs::write(tmp.0.join("scene.json"), input.to_string()).unwrap();
    let render = common::cli()
        .current_dir(&tmp.0)
        .env("RAYROLL_BACKEND", "cpu")
        .args(["render", "scene.json", "order.mp4"])
        .output()
        .unwrap();
    assert!(render.status.success(), "{}", String::from_utf8_lossy(&render.stderr));
    assert!(String::from_utf8_lossy(&render.stdout).contains("cpu-libx264"));
    let decoded = ffmpeg()
        .args(["-v", "error", "-i"])
        .arg(tmp.0.join("order.mp4"))
        .args(["-f", "rawvideo", "-pix_fmt", "gray", "-"])
        .output()
        .unwrap();
    let corners: Vec<_> = decoded.stdout.chunks(32 * 32).map(|frame| frame[0]).collect();
    assert_eq!(corners.len(), 25);
    assert!(corners.is_sorted_by(|a, b| a < b), "{corners:?}");
}

#[test]
fn frame_checks_reject_scenes_without_frames() {
    for (field, value) in [("fps", json!(0)), ("duration", json!(0)), ("duration", json!(-1))] {
        let mut doc = json!({"width":32,"height":32,"duration":1,"fps":10,"nodes":[]});
        doc[field] = value;
        let scene: Scene = serde_json::from_value(doc).unwrap();
        let error = scene.validate_frames(std::path::Path::new(".")).unwrap_err();
        assert!(error.to_string().contains(field), "{error}");
    }
}
