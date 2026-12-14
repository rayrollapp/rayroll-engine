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
