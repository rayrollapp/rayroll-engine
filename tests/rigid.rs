pub mod common;
use rayroll::{Renderer, Scene, director::compile};
use serde_json::{Value, json};
use std::path::Path;

const W: usize = 200;
fn document(nodes: Value) -> Value {
    json!({"width":W,"height":W,"fps":30,"duration":3,"nodes":nodes})
}
fn checked(document: Value) -> anyhow::Result<Scene> {
    let base = Path::new(".");
    let scene = compile(document, base)?.scene;
    Renderer::new(&scene, base)?;
    scene.validate_frames(base)?;
    Ok(scene)
}
fn rejection(document: Value) -> String {
    match checked(document.clone()) {
        Ok(_) => panic!("scene should be rejected: {document}"),
        Err(error) => format!("{error:#}"),
    }
}
fn frames(document: Value, indices: &[u32]) -> Vec<Vec<u8>> {
    let scene = checked(document).unwrap();
    let mut renderer = Renderer::new(&scene, Path::new(".")).unwrap();
    indices.iter().map(|&i| renderer.frame(i).unwrap().to_vec()).collect()
}
/// Left, top, right and bottom of the red pixels, and their centre.
fn red(frame: &[u8]) -> ([usize; 4], (f32, f32)) {
    let (mut b, mut sum, mut n) = ([usize::MAX, usize::MAX, 0, 0], (0., 0.), 0.);
    for (i, p) in frame.chunks(4).enumerate() {
        if p[0] > 128 && p[1] < 100 {
            let (x, y) = (i % W, i / W);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            sum = (sum.0 + x as f32, sum.1 + y as f32);
            n += 1.;
        }
    }
    (b, (sum.0 / n, sum.1 / n))
}
fn floor(y: u32) -> Value {
    json!({"kind":"path","id":"f","path":format!("M0 {y} L200 {y}"),"fill":"#00000000",
        "width":200,"height":200,"body":{"fixed":true,"bounce":0}})
}
fn ball(x: f32, y: f32, body: Value) -> Value {
    json!({"kind":"ellipse","fill":"#FF0000","x":x,"y":y,"width":20,"height":20,"body":body})
}

#[test]
fn any_frame_renders_alone_and_a_backward_seek_replays() {
    let doc = document(json!([floor(180),
        {"kind":"path","path":"M10 40 L10 180 M190 40 L190 180","fill":"#00000000",
         "width":200,"height":200,"body":{"fixed":true}},
        {"kind":"rectangle","fill":"#FF0000","x":"=60+index*30","y":"=100-index*25",
         "width":20,"height":20,"rotation":"=index*20","repeat":3,"body":{"bounce":0.2}},
        ball(90., 10., json!({"velocity":[80,0]}))]));
    let order = [70, 20, 45, 89, 0, 33];
    let sequence = frames(doc.clone(), &order);
    for (frame, expected) in order.iter().zip(&sequence) {
        assert!(&frames(doc.clone(), &[*frame])[0] == expected, "frame {frame} differs");
    }
    assert_ne!(sequence[0], sequence[1]);
}

#[test]
fn a_ball_dropped_on_a_flat_path_stays_put() {
    let doc = document(json!([floor(150), ball(90., 20., json!({"bounce":0}))]));
    let all: Vec<u32> = (0..90).step_by(5).collect();
    for (i, f) in frames(doc, &all).iter().enumerate() {
        let (_, (x, _)) = red(f);
        assert!((x - 99.5).abs() < 0.2, "frame {}: x {x}", all[i]);
    }
}

#[test]
fn a_ball_rolls_in_a_curved_bowl_and_a_box_stops_at_a_thin_wall() {
    let bowl = json!({"kind":"path","path":"M0 50 Q100 250 200 50","fill":"#00000000",
        "width":200,"height":200,"body":{"fixed":true}});
    let all: Vec<u32> = (0..90).step_by(3).collect();
    let xs: Vec<f32> = frames(document(json!([bowl, ball(20., 40., json!({}))])), &all)
        .iter()
        .map(|f| red(f).1.0)
        .collect();
    // It passes the bottom, turns back and stays inside the bowl.
    assert!(xs.iter().any(|&x| x > 130.) && xs.last() < Some(&130.), "{xs:?}");
    let wall = document(json!([
        {"kind":"path","path":"M0 100 L150 150 M150 0 L150 200","fill":"#00000000",
         "width":200,"height":200,"body":{"fixed":true,"friction":0}},
        {"kind":"rectangle","fill":"#FF0000","x":100,"y":75,"width":16,"height":16,
         "body":{"friction":0,"bounce":0,"velocity":[600,0]}}]));
    for f in frames(wall, &all) {
        assert!(red(&f).0[2] <= 150, "{:?}", red(&f).0);
    }
}

#[test]
fn repeated_bodies_start_at_their_own_positions() {
    let doc = document(json!([floor(150),
        {"kind":"rectangle","fill":"#FF0000","x":"=20+index*60","y":20,"width":20,"height":20,
         "repeat":3,"body":{}}]));
    let f = &frames(doc, &[0])[0];
    let columns: Vec<bool> = (0..W)
        .map(|x| (0..W).any(|y| f[4 * (W * y + x)] > 128 && f[4 * (W * y + x) + 1] < 100))
        .collect();
    assert_eq!(columns.iter().filter(|c| **c).count(), 60);
    assert!(columns[20] && columns[80] && columns[140] && !columns[50]);
}

#[test]
fn a_body_falls_from_its_start_and_stops_colliding_at_its_end() {
    let mut late = ball(90., 20., json!({"bounce":0}));
    late["start"] = json!(1);
    let late = document(json!([floor(150), late]));
    let f = frames(late, &[30, 36]);
    // Edge antialiasing differs slightly between backends.
    let (x, y) = red(&f[0]).1;
    assert!(x == 99.5 && (y - 29.5).abs() < 0.1, "{x} {y}");
    assert!(red(&f[1]).1.1 > 31.);
    // The shelf leaves at 0.3 s, before the ball reaches it.
    let shelf = |duration: f64| {
        document(json!([floor(150),
            {"kind":"rectangle","x":80,"y":80,"width":40,"height":10,"duration":duration,
             "body":{"fixed":true}},
            ball(90., 10., json!({"bounce":0}))]))
    };
    assert!((148..=149).contains(&red(&frames(shelf(0.3), &[60])[0]).0[3]));
    assert!((78..=79).contains(&red(&frames(shelf(3.), &[60])[0]).0[3]));
}

#[test]
fn start_rotation_scale_and_anchor_shape_the_collider() {
    // A 20 px square scaled 2x and turned 45 degrees balances on its corner.
    let tilted = document(json!([floor(180),
        {"kind":"rectangle","fill":"#FF0000","x":90,"y":40,"width":20,"height":20,"scale":2,
         "rotation":45,"body":{"bounce":0}}]));
    let f = frames(tilted, &[0, 89]);
    assert!(red(&f[0]).0[2] - red(&f[0]).0[0] > 54);
    assert!((178..=179).contains(&red(&f[1]).0[3]));
    // A corner anchor still draws where the body is.
    let anchored = document(json!([floor(150),
        {"kind":"rectangle","fill":"#FF0000","x":90,"y":20,"width":20,"height":20,"anchor_x":0,
         "anchor_y":0,"body":{"bounce":0}}]));
    assert_eq!(red(&frames(anchored, &[89])[0]).0, [90, 130, 109, 149]);
    // A rotated fixed plank deflects a falling ball to the right.
    let plank = document(json!([
        {"kind":"rectangle","x":50,"y":120,"width":100,"height":6,"rotation":20,"body":{"fixed":true}},
        ball(90., 20., json!({"bounce":0}))]));
    let xs: Vec<f32> = frames(plank, &[5, 20]).iter().map(|f| red(f).1.0).collect();
    assert!((xs[0] - 99.5).abs() < 0.1 && xs[1] > 120., "{xs:?}");
}

#[test]
fn an_animated_fixed_body_pushes_others() {
    let doc = document(json!([floor(150),
        {"kind":"rectangle","x":[{"time":0,"value":0},{"time":2,"value":120}],"y":130,
         "width":20,"height":20,"body":{"fixed":true}},
        {"kind":"rectangle","fill":"#FF0000","x":60,"y":130,"width":20,"height":20,"body":{"bounce":0}}]));
    let f = frames(doc, &[0, 60]);
    assert_eq!(red(&f[0]).0[0], 60);
    assert!(red(&f[1]).0[0] >= 139, "{:?}", red(&f[1]).0);
}

#[test]
fn body_errors_name_the_node() {
    let one = |node: Value| rejection(document(json!([floor(150), node])));
    let rect = |extra: Value, body: Value| {
        let mut n = json!({"kind":"rectangle","x":10,"y":10,"width":20,"height":20,"body":body});
        n.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        one(n)
    };
    for (extra, body, expected) in [
        (json!({}), json!({"bounce":2}), "body needs bounce from 0 to 1"),
        (json!({}), json!({"friction":-1}), "nonnegative friction"),
        (json!({}), json!({"density":0}), "positive density"),
        (json!({"height":10}), json!({"ball":true}), "needs equal width and height"),
        (
            json!({"y":[{"time":0,"value":0},{"time":1,"value":9}]}),
            json!({}),
            "body reads y when it starts",
        ),
        (json!({"scale":"=1+time"}), json!({"fixed":true}), "body reads scale when it starts"),
        (json!({}), json!({"velocity":["=time",0]}), "body reads body.velocity when it starts"),
        (
            json!({"ballistic":{"velocity":[1,0]}}),
            json!({}),
            "body cannot read siblings or combine",
        ),
        (json!({"x":"=f.right"}), json!({}), "body cannot read siblings"),
    ] {
        let msg = rect(extra, body);
        assert!(msg.contains("nodes[1]") && msg.contains(expected), "{msg}");
    }
    let msg = one(json!({"kind":"path","path":"M0 0 L9 9","width":20,"height":20,"body":{}}));
    assert!(msg.contains("nodes[1]: a path body must be fixed"), "{msg}");
    let msg = rejection(document(json!([{"kind":"group","layout":"row","width":200,"height":200,
        "children":[{"kind":"rectangle","width":20,"height":20,"body":{}}]}])));
    assert!(msg.contains("children[0]: body needs free layout"), "{msg}");
    let long = json!({"width":W,"height":W,"fps":30,"duration":121,"nodes":[floor(150)]});
    assert!(rejection(long).contains("at most 120 seconds"));
}

#[test]
fn a_fully_rounded_box_rolls_like_a_ball_and_a_rounded_box_keeps_its_weight() {
    let roll = |shape: Value| {
        let mut node = json!({"fill":"#FF0000","x":20,"y":120,"width":60,"height":60,
            "body":{"velocity":[60,0],"friction":1,"bounce":0}});
        node.as_object_mut().unwrap().extend(shape.as_object().unwrap().clone());
        let floor = json!({"kind":"path","path":"M0 180 L200 180","fill":"#00000000",
            "width":200,"height":200,"body":{"fixed":true,"bounce":0,"friction":1}});
        red(&frames(document(json!([floor, node])), &[50])[0]).1.0
    };
    let (disc, round) =
        (roll(json!({"kind":"ellipse"})), roll(json!({"kind":"rectangle","radius":30})));
    assert!(disc > 100., "the disc should roll, at {disc}");
    assert!((disc - round).abs() < 2., "disc {disc}, rounded box {round}");
    // A light box is knocked away much faster than a heavy one. Rounding must not make it light.
    let hit = |radius: u32| {
        let target = json!({"kind":"rectangle","fill":"#FF0000","x":100,"y":70,"width":60,
            "height":60,"radius":radius,"body":{"gravity":0,"friction":0}});
        let bullet = json!({"kind":"rectangle","fill":"#0000FF","x":20,"y":80,"width":40,
            "height":40,"body":{"gravity":0,"friction":0,"velocity":[200,0],"bounce":1}});
        red(&frames(document(json!([target, bullet])), &[30])[0]).1.0
    };
    let (square, rounded) = (hit(0), hit(15));
    assert!(square > 135. && (square - rounded).abs() < 6., "square {square}, rounded {rounded}");
}
