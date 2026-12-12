pub mod common;
use serde_json::json;
use std::path::Path;
use velora::{Renderer, Scene};

fn scene(nodes: serde_json::Value) -> Scene {
    let mut scene = common::scene(nodes, 64, 10, 1.);
    scene.focal_distance = 40.;
    scene
}

fn pixel(frame: &[u8], x: usize, y: usize) -> &[u8] {
    let offset = 4 * (64 * y + x);
    &frame[offset..offset + 3]
}

#[test]
fn depth_scales_a_group_around_its_anchor_without_reordering() {
    let s = scene(json!([
        {"kind":"group","x":24,"y":24,"width":16,"height":16,
         "z":[{"time":0,"value":0},{"time":0.5,"value":20}],
         "children":[{"kind":"rectangle","fill":"#ff0000"}]},
        {"kind":"rectangle","x":28,"y":28,"width":8,"height":8,"fill":"#00ff00"}
    ]));
    let mut renderer = Renderer::new(&s, Path::new(".")).unwrap();
    assert_eq!(pixel(renderer.frame(0).unwrap(), 19, 32), [0, 0, 0]);
    let frame = renderer.frame(5).unwrap();
    assert_eq!(pixel(frame, 19, 32), [255, 0, 0]);
    assert_eq!(pixel(frame, 45, 32), [255, 0, 0]);
    assert_eq!(pixel(frame, 32, 32), [0, 255, 0]);
}

#[test]
fn animated_tilt_magnifies_the_near_edge() {
    for (axis, near, far) in [
        ("tilt_y", (22, 15), (36, 15)),
        ("tilt_x", (15, 42), (15, 28)),
    ] {
        let s = scene(json!([{
            "kind":"rectangle","x":16,"y":16,"width":32,"height":32,
            (axis):[{"time":0,"value":0},{"time":0.5,"value":60}]
        }]));
        let mut renderer = Renderer::new(&s, Path::new(".")).unwrap();
        assert_eq!(pixel(renderer.frame(0).unwrap(), near.0, near.1), [0; 3]);
        let frame = renderer.frame(5).unwrap();
        assert_eq!(pixel(frame, near.0, near.1), [255; 3], "{axis}");
        assert_eq!(pixel(frame, far.0, far.1), [0; 3], "{axis}");
    }
}

#[test]
fn invalid_camera_and_near_plane_poses_fail_validation() {
    let mut s = scene(json!([]));
    s.focal_distance = 0.;
    assert!(s.validate(Path::new(".")).is_err());
    for node in [
        json!({"kind":"rectangle","z":40}),
        json!({"kind":"rectangle","tilt_x":30,"anchor_y":0,"z":10}),
        json!({"kind":"group","width":100,"children":[{"kind":"rectangle",
            "tilt_y":[{"time":0,"value":0},{"time":0.5,"value":60}]}]}),
    ] {
        let s = scene(json!([node]));
        let error = s.validate(Path::new(".")).unwrap_err();
        assert!(format!("{error:#}").contains("near plane"));
    }
}

#[test]
fn interpolated_and_nested_camera_crossings_fail_before_painting() {
    for node in [
        json!({"kind":"rectangle","z":[
            {"time":0,"value":0,"easing":"spring"},{"time":1,"value":35}]}),
        json!({"kind":"group","tilt_y":60,"children":[
            {"kind":"rectangle","x":-24}]}),
    ] {
        let s = scene(json!([node]));
        let mut renderer = Renderer::new(&s, Path::new(".")).unwrap();
        let error = renderer.frame(3).unwrap_err();
        assert!(format!("{error:#}").contains("plane"));
    }
}

#[test]
fn tilted_moving_paths_use_drawing_bounds_for_both_plane_checks() {
    let moving = |width| {
        scene(
            json!([{"kind":"path","path":format!("M140 100h{width}v20h-{width}Z"),
       "tilt_y":60,"motion_path":{"path":"M32 32H50","progress":0}}]),
        )
    };
    let mut s = moving(20);
    s.focal_distance = 15.;
    let mut renderer = Renderer::new(&s, Path::new(".")).unwrap();
    assert_eq!(pixel(renderer.frame(0).unwrap(), 32, 32), [255; 3]);
    assert!(moving(120).validate(Path::new(".")).is_err());
}
