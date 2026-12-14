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
