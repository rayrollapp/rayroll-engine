use serde_json::json;
pub mod common;
use common::{ffmpeg, scene, scratch};
use std::{fs, path::Path};
use velora::{Renderer, Scene};

fn tiny_scene(nodes: serde_json::Value) -> Scene {
    scene(nodes, 32, 100, 1.1)
}

#[test]
fn boundaries_and_random_access() {
    let s = tiny_scene(
        json!([{"kind":"group","start":0.1,"duration":0.2,"children":[
            {"kind":"rectangle","width":4,"height":4,"x":[{"time":0,"value":0},{"time":0.2,"value":20}]}
        ]}]),
    );
    assert_eq!(s.frames(), 110);
    let mut r = Renderer::new(&s, Path::new(".")).unwrap();
    let frame = r.frame(20).unwrap().to_vec();
    assert_eq!(&frame[40..44], &[255; 4]);
    assert_eq!(frame[0], 0);
    assert!(
        r.frame(30)
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0] == 0)
    );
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
