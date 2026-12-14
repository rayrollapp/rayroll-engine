pub mod common;
use common::scene;
use serde_json::{Value, json};
use std::path::Path;
use velora::Renderer;

fn lit(frame: &[u8], x: usize, y: usize) -> bool {
    frame[(y * 64 + x) * 4] > 128
}

fn cord(x: &str) -> Value {
    json!({"kind":"curve","id":"line","curve":{"samples":2,"x":x,"y":"=24","rope":{"acceleration":[0,0]}},
           "stroke_width":4,"stroke":"#ffffff","fill":"#00000000"})
}

#[test]
fn follow_positions_the_curve_without_replacing_its_geometry() {
    let base = Path::new(".");
    for (kind, curve) in [
        ("static", json!({"samples":2,"x":"=16*u","y":"=0"})),
        (
            "animated",
            json!({"samples":2,"x":"=(16+24*time)*u","y":"=0"}),
        ),
        ("rope", cord("=16*u")["curve"].clone()),
    ] {
        let s = scene(
            json!([
                 {"kind":"curve","curve":curve,"stroke":"#ffffff","stroke_width":4,"fill":"#00000000",
                  "follow":{"target":"guide","progress":"=time"}},
                 {"kind":"path","id":"guide","opacity":0,"path":"M16 32H48"}
            ]),
            64,
            10,
            1.,
        );
        s.validate_frames(base).unwrap();
        let mut r = Renderer::new(&s, base).unwrap();
        let f = r.frame(0).unwrap();
        assert!(
            lit(f, 16, 32) && !lit(f, 28, 32) && !lit(f, 16, 38),
            "{kind}"
        );
        let f = r.frame(5).unwrap();
        assert!(
            lit(f, 32, 32) && !lit(f, 16, 32) && !lit(f, 32, 38),
            "{kind}"
        );
        assert_eq!(lit(f, 43, 32), kind == "animated");
    }
}

#[test]
fn coincident_points_recover_with_one_or_two_pins() {
    for both in [false, true] {
        let mut c = cord("=10+10*u+min(time*1200,10)*(1-u)");
        if both {
            c["curve"]["x"] = json!("=10+20*u+min(time*1200,10)*(1-u)");
            c["curve"]["samples"] = json!(3);
            c["curve"]["rope"]["pin_end"] = json!(true);
        }
        let s = scene(json!([c]), 64, 120, 1.);
        let mut r = Renderer::new(&s, Path::new(".")).unwrap();
        let f = r.frame(1).unwrap().to_vec();
        assert!(lit(&f, 20, 24) && lit(&f, 29, 24));
        if both {
            assert!(lit(&f, 25, 32) || lit(&f, 25, 15));
        } else {
            assert!(!lit(&f, 18, 24));
        }
        r.frame(8).unwrap();
        assert_eq!(r.frame(1).unwrap(), f);
    }
}

#[test]
fn fractional_ticks_track_pins_and_leave_whole_ticks_unchanged() {
    let base = Path::new(".");
    for (fps, x) in [(25, 48), (240, 5)] {
        let mut c = cord("=1200*time+10*u");
        c["curve"]["rope"]["pin_end"] = json!(true);
        let s = scene(json!([c]), 64, fps, 0.1);
        let mut r = Renderer::new(&s, base).unwrap();
        let f = r.frame(1).unwrap();
        assert!(lit(f, x, 24) && !lit(f, x - 1, 24) && lit(f, x + 9, 24) && !lit(f, x + 10, 24));
    }
    let mut c = cord("=4+30*u+10*sin(time*9)");
    c["curve"]["samples"] = json!(8);
    c["curve"]["rope"]["acceleration"] = json!([0, 145]);
    let mut s = scene(json!([c]), 64, 240, 1.);
    let mut r = Renderer::new(&s, base).unwrap();
    let expected = r.frame(97).unwrap().to_vec();
    let whole = r.frame(98).unwrap().to_vec();
    for frame in 0..97 {
        r.frame(frame).unwrap();
    }
    assert_eq!(r.frame(97).unwrap(), expected);
    drop(r);
    s.select(97. / 240., 0.5).unwrap();
    let mut r = Renderer::new(&s, base).unwrap();
    s.validate_frames(base).unwrap();
    assert_eq!(r.frame(97).unwrap(), expected);
    drop(r);
    let other = scene(json!([c]), 64, 120, 1.);
    assert_eq!(
        Renderer::new(&other, base).unwrap().frame(49).unwrap(),
        whole
    );
}

#[test]
fn only_consumed_guides_are_measured_in_parent_space() {
    let base = Path::new(".");
    let guide = json!({"id":"g","kind":"path","path":"M0 0H100","x":16777200});
    let follower =
        json!({"kind":"rectangle","width":4,"height":4,"follow":{"target":"g","progress":1}});
    for consumer in [
        follower.clone(),
        json!({"kind":"curve","curve":{"guide":"g","samples":2,"x":"=0","y":"=0"}}),
    ] {
        let s = scene(json!([guide, consumer]), 64, 10, 1.);
        let err = s.validate_frames(base).unwrap_err();
        assert!(format!("{err:#}").contains("coordinate range"));
    }
    let mut late = follower;
    late["start"] = json!(0.5);
    let mut s = scene(json!([guide, late]), 64, 10, 1.);
    s.select(0., 0.5).unwrap();
    s.validate_frames(base).unwrap();
}

#[test]
fn projection_sweep_is_independent_of_unrelated_ropes() {
    let rect = json!({"kind":"rectangle","z":[{"time":0,"value":0,"easing":"spring"},{"time":1,"value":35}]});
    for nodes in [json!([rect]), json!([rect, cord("=10*u")])] {
        let mut s = scene(nodes, 64, 10, 1.);
        s.focal_distance = 40.;
        Renderer::new(&s, Path::new(".")).unwrap();
        let err = s.validate_frames(Path::new(".")).unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("frame 2") && msg.contains("near plane"),
            "{msg}"
        );
    }
    let mut c = cord("=10*u");
    c["motion_path"] = json!({"path":"M0 0H32","progress":0.5});
    c["tilt_y"] = json!([{"time":0,"value":0},{"time":0.5,"value":60}]);
    let mut s = scene(json!([c]), 64, 10, 1.);
    s.focal_distance = 20.;
    s.validate_frames(Path::new(".")).unwrap();
}

#[test]
fn last_short_contour_survives_long_first_contour() {
    let path = "M0 0H16777216 M0 10H1";
    let base = Path::new(".");
    let s = scene(
        json!([
            {"kind":"path","id":"g","path":path,"opacity":0},
            {"kind":"rectangle","width":4,"height":4,"motion_path":{"path":path,"progress":1}},
            {"kind":"rectangle","width":4,"height":4,"x":10,"follow":{"target":"g","progress":1}},
            {"kind":"curve","curve":{"guide":"g","samples":2,"x":"=0","y":"=1/(length-16777216)"},"opacity":0}
        ]),
        64,
        10,
        1.,
    );
    s.validate_frames(base).unwrap();
    let mut r = Renderer::new(&s, base).unwrap();
    let f = r.frame(0).unwrap();
    assert!(lit(f, 1, 10) && lit(f, 11, 10));
}

#[test]
fn partial_reveal_keeps_short_contours_and_full_reveal_includes_last() {
    let s = scene(
        json!([{"kind":"path","path":"M0 0H16777216 M10 8h1 M10 22h1 M10 36h1 M10 50h1",
        "stroke":"#ffffff","stroke_width":4,"stroke_cap":"round","fill":"#00000000",
        "reveal":[{"time":0,"value":0.99999994},{"time":0.1,"value":1}]}]),
        64,
        10,
        1.,
    );
    let mut r = Renderer::new(&s, Path::new(".")).unwrap();
    let f = r.frame(0).unwrap();
    assert!(lit(f, 10, 8) && lit(f, 10, 36) && !lit(f, 10, 50));
    assert!(lit(r.frame(1).unwrap(), 10, 50));
}

#[test]
fn follow_validates_rope_substeps_and_preserves_node_indices() {
    let mut c = cord("=10*u+1/(1-120*time)");
    c["follow"] = json!({"target":"g","progress":0.5});
    let s = scene(
        json!([{"kind":"rectangle"},c,{"kind":"path","id":"g","path":"M0 0H10"}]),
        64,
        30,
        1.,
    );
    let msg = format!("{:#}", s.validate_frames(Path::new(".")).unwrap_err());
    assert!(
        msg.contains("frame 1: node 1") && msg.contains("invalid curve point"),
        "{msg}"
    );
}

#[test]
fn fractional_sample_never_reads_a_future_pin() {
    let s = scene(json!([cord("=10*u+1/(1-120*time)")]), 64, 240, 0.008);
    s.validate_frames(Path::new(".")).unwrap();
}
