pub mod common;
use serde_json::{Value, json};
use std::{fs, path::Path};
use velora::{Renderer, Scene, director::compile};

fn scene(nodes: Value) -> Scene {
    compile(
        json!({"width":64,"height":64,"duration":1,"fps":10,"nodes":nodes}),
        Path::new("."),
    )
    .unwrap()
    .scene
}
fn pixel(f: &[u8], x: usize, y: usize) -> [u8; 3] {
    let i = (64 * y + x) * 4;
    f[i..i + 3].try_into().unwrap()
}

#[test]
fn repeated_components_have_independent_ids_clocks_and_colors() {
    let dir = common::scratch("components");
    fs::write(
        dir.0.join("tile.json"),
        json!({
            "props":{"size":3},
            "nodes":[{"id":"face","kind":"rectangle","width":"${size}","height":"${size}",
                "fill":"=hsl(index * 360 / count,100,50)","y":"=20 * progress"}]
        })
        .to_string(),
    )
    .unwrap();
    let project = json!({"width":64,"height":64,"fps":10,
        "library":{"components":{"nested":{"props":{"side":8},"nodes":[
          {"use":"tile","props":{"size":"${side}"}}]}}},
        "sequence":[{"duration":1,"nodes":[{"use":"nested","repeat":3,"stagger":0.2,
          "props":{"side":10},"x":"=floor(width / count) * index"}]}]});
    let out = compile(project, &dir.0).unwrap();
    let core: Scene = serde_json::from_value(out.json).unwrap();
    let mut r = Renderer::new(&core, &dir.0).unwrap();
    let first = r.frame(0).unwrap().to_vec();
    assert_eq!(pixel(&first, 9, 2), [255, 0, 0]);
    assert_eq!(pixel(&first, 22, 2), [0; 3]);
    let f = r.frame(4).unwrap();
    assert_eq!(pixel(f, 1, 9), [255, 0, 0]);
    assert_eq!(pixel(f, 22, 6), [0, 255, 0]);
    assert_eq!(pixel(f, 43, 1), [0, 0, 255]);
    assert_eq!(r.frame(0).unwrap(), first);
}

#[test]
fn masks_follow_the_layer_and_do_not_clear_siblings() {
    let s = scene(json!([
        {"kind":"rectangle","fill":"#0000ff"},
        {"kind":"group","x":10,"width":30,"children":[{"kind":"rectangle","fill":"#ff0000"}],
            "mask":{"kind":"rectangle","width":10,"x":"=time*20"}}
    ]));
    let mut r = Renderer::new(&s, Path::new(".")).unwrap();
    let f = r.frame(0).unwrap();
    assert_eq!(pixel(f, 11, 7), [255, 0, 0]);
    assert_eq!(pixel(f, 21, 7), [0, 0, 255]);
    let f = r.frame(5).unwrap();
    assert_eq!(pixel(f, 11, 7), [0, 0, 255]);
    assert_eq!(pixel(f, 21, 7), [255, 0, 0]);
    assert_eq!(pixel(f, 44, 7), [0, 0, 255]);
}

#[test]
fn blends_and_animated_gradient() {
    let s = scene(json!([{"kind":"rectangle","fill":"#ff0000"},
        {"kind":"rectangle","width":16,"fill":"#00ffff","blend":"multiply"},
        {"kind":"rectangle","x":16,"width":16,"fill":"#00ffff","blend":"screen"},
        {"kind":"rectangle","x":32,"width":32,"gradient":{"angle":"=180*time",
          "from":[{"time":0,"value":"#ff0000"},{"time":0.5,"value":"#00ff00"}],"to":"#0000ff"}},
        {"kind":"rectangle","y":60,"width":16,"fill":[{"time":0,"value":"#ff0000"},{"time":1,"value":"#00ff00"}]},
        {"kind":"rectangle","x":16,"y":60,"width":16,"fill":[{"time":0,"value":"#ffffff"},{"time":1,"value":"#00000000"}]}
    ]));
    let mut r = Renderer::new(&s, Path::new(".")).unwrap();
    let f = r.frame(0).unwrap();
    assert_eq!(pixel(f, 5, 2), [0; 3]);
    assert_eq!(pixel(f, 21, 2), [255; 3]);
    assert!(pixel(f, 33, 61)[0] > 222);
    let f = r.frame(5).unwrap();
    assert!(pixel(f, 58, 2)[1] > 222 && pixel(f, 33, 61)[2] > 222);
    assert_eq!(pixel(f, 5, 61), [188, 188, 0]);
    assert_eq!(pixel(f, 21, 61), [255; 3]);
}

#[test]
fn spring_regimes_and_arithmetic_are_seekable() {
    for damping in [0., 8., 20., 30.] {
        let track: velora::scene::Value = serde_json::from_value(json!({
            "from":2,"to":12,"spring":{"mass":1,"stiffness":100,"damping":damping,"velocity":3}
        }))
        .unwrap();
        let middle = track.at(0.4);
        assert!((track.at(0.) - 2.).abs() < 0.0001);
        assert_eq!(track.at(0.4), middle);
        if damping == 0. {
            assert!(middle > 12.);
        } else {
            assert!((track.at(6.) - 12.).abs() < 0.001);
        }
    }
    let track: velora::scene::Value =
        serde_json::from_value(json!("=2+3*4%7-sin(TAU*time)+abs(-2)")).unwrap();
    assert_eq!(track.at(0.25), 8.);
}

#[test]
fn malformed_or_unbounded_inputs_fail() {
    for item in [
        json!({"kind":"rectangle","repeat":0}),
        json!({"kind":"rectangle","repeat":9999999}),
        json!({"kind":"rectangle","x":"=unknown(2)"}),
        json!({"kind":"rectangle","x":"=1/0"}),
        json!({"kind":"rectangle","fill":"=hsl(0,300,10)"}),
        json!({"kind":"rectangle","x":{"from":0,"to":1,"spring":{"mass":0,"stiffness":1,"damping":1}}}),
    ] {
        assert!(compile(json!({"duration":1,"nodes":[item]}), Path::new(".")).is_err());
    }
    let cycle = json!({"duration":1,"library":{"components":{"a":{"nodes":[{"use":"a"}]}}},"nodes":[{"use":"a"}]});
    assert!(compile(cycle, Path::new(".")).is_err());
    let s = scene(json!([{"kind":"ellipse","x":"=1/(time-0.5)"}]));
    let mut r = Renderer::new(&s, Path::new(".")).unwrap();
    assert!(r.frame(5).is_err());
    assert!(r.frame(1).is_ok());
}

#[cfg(target_os = "macos")]
#[test]
fn metal_drains_short_and_long_queues_in_order() {
    if std::env::var("VELORA_BACKEND").as_deref() != Ok("metal") {
        return;
    }
    let tmp = common::scratch("pipeline");
    for count in [1, 2, 3, 17] {
        let mut s =
            scene(json!([{"kind":"rectangle","fill":"=hsl((round(time*10)%3)*120,100,50)"}]));
        s.duration = f64::from(count) / 10.;
        let file = tmp.0.join(format!("{count}.mp4"));
        assert_eq!(
            velora::render_mp4_backend(&s, &tmp.0, &file).unwrap(),
            "metal-videotoolbox"
        );
        let raw = common::ffmpeg()
            .args(["-v", "error", "-i"])
            .arg(&file)
            .args(["-vsync", "0", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
            .output()
            .unwrap();
        assert!(raw.status.success());
        let size = 64 * 64 * 3;
        assert_eq!(raw.stdout.len(), count as usize * size);
        for i in 0..count as usize {
            assert!(raw.stdout[i * size + i % 3] > 215, "out of order at {i}");
        }
    }
}
