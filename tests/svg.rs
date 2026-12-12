pub mod common;
use serde_json::{Value, json};
use velora::{Renderer, Scene};

fn fixture(body: &str, tracks: Value) -> (common::Scratch, Scene) {
    let tmp = common::scratch("svg");
    std::fs::write(tmp.0.join("world.svg"),format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">{body}</svg>"#)).unwrap();
    let scene = common::scene(
        json!([{"kind":"svg","src":"world.svg","elements":tracks}]),
        64,
        10,
        1.,
    );
    (tmp, scene)
}
fn pixel(buf: &[u8], x: usize, y: usize) -> &[u8] {
    let i = 4 * (y * 64 + x);
    &buf[i..i + 3]
}

#[test]
fn parent_and_child_keep_authored_transforms_across_seeks() {
    let (dir, scene) = fixture(
        r##"<g id="car" transform="translate(4 8)">
        <rect x="0" y="0" width="20" height="20" fill="#ff0000"/>
        <g id="wheel" transform="translate(2 2)" opacity="0.5">
        <rect width="8" height="4" fill="#0000ff"/></g></g>
        <rect x="40" y="10" width="2" height="8" fill="#00ff00"/>"##,
        json!([{"target":"#wheel","pivot":[4,4],"rotation":[{"time":0,"value":0},{"time":0.5,"value":90}],"opacity":0.5},
               {"target":"#car","x":[{"time":0,"value":0},{"time":0.5,"value":32}]}]),
    );
    let mut r = Renderer::new(&scene, &dir.0).unwrap();
    let start = r.frame(0).unwrap().to_vec();
    assert!((62..=66).contains(&pixel(&start, 7, 11)[2]));
    let mid = r.frame(5).unwrap().to_vec();
    assert_eq!(pixel(&mid, 7, 11), [0, 0, 0]);
    assert_eq!(pixel(&mid, 39, 11), [255, 0, 0]);
    assert_eq!(pixel(&mid, 41, 12), [0, 255, 0]);
    assert!((62..=66).contains(&pixel(&mid, 44, 16)[2]));
    assert_eq!(r.frame(0).unwrap(), start);
    assert_eq!(r.frame(5).unwrap(), mid);
}
