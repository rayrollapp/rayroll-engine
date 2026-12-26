pub mod common;
use rayroll::{Renderer, Scene};
use serde_json::{Value, json};

fn fixture(body: &str, tracks: Value) -> (common::Scratch, Scene) {
    let tmp = common::scratch("svg");
    std::fs::write(tmp.0.join("world.svg"),format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">{body}</svg>"#)).unwrap();
    let scene =
        common::scene(json!([{"kind":"svg","src":"world.svg","elements":tracks}]), 64, 10, 1.);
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

fn progress() -> Value {
    json!([{"time":0,"value":0},{"time":0.8,"value":1}])
}

#[test]
fn reveal_and_morph_work_on_svg_and_native_paths() {
    let line = "M4 10 H20 M28 10 H60";
    let shape = "M4 22 L16 22 L16 34 L4 34 Z";
    let morph = json!({"to":"M36 22 L48 22 L48 34 L36 34 Z","progress":progress()});
    let (tmp, svg) = fixture(
        &format!(
            r#"<path id="line" stroke="white" stroke-width="4" fill="none" d="{line}"/><path id="box" fill="white" d="{shape}"/>"#
        ),
        json!([{"target":"#line","reveal":progress()},{"target":"#box","morph":morph}]),
    );
    let native = common::scene(
        json!([
        {"kind":"path","path":line,"stroke":"#ffffff","stroke_width":4,"fill":"#00000000","reveal":progress()},
        {"kind":"path","path":shape,"morph":morph}]),
        64,
        10,
        1.,
    );
    for s in [&svg, &native] {
        let mut renderer = Renderer::new(s, &tmp.0).unwrap();
        for i in [0, 4, 8, 4, 0] {
            let frame = renderer.frame(i).unwrap();
            assert_eq!(pixel(frame, 8, 10)[0], if i == 0 { 0 } else { 255 });
            assert_eq!(pixel(frame, 32, 10)[0], if i == 0 { 0 } else { 255 });
            assert_eq!(pixel(frame, 44, 10)[0], if i == 8 { 255 } else { 0 });
            assert_eq!(pixel(frame, 10 + i as usize * 4, 28), [255; 3]);
        }
    }
}

#[test]
fn pivot_follows_distance_and_tangent_on_both_paths() {
    let route = json!({"path":"M 10 10 L 20 10 L 20 40","orient":true,"progress":progress()});
    let (tmp, svg) = fixture(
        r#"<rect id="pin" x="4" y="8" width="12" height="4" fill="white" transform="translate(6 6)"/>"#,
        json!([{"target":"#pin","pivot":[10,10],"motion_path":route}]),
    );
    let native = common::scene(
        json!([{"kind":"rectangle","width":12,"height":4,"motion_path":route}]),
        64,
        10,
        1.,
    );
    for s in [&svg, &native] {
        let mut renderer = Renderer::new(s, &tmp.0).unwrap();
        let mid = renderer.frame(4).unwrap();
        assert_eq!(pixel(mid, 20, 24), [255; 3]);
        assert_eq!(pixel(mid, 24, 20), [0; 3]);
        assert_eq!(pixel(renderer.frame(8).unwrap(), 20, 43), [255; 3]);
        assert_eq!(pixel(renderer.frame(0).unwrap(), 14, 10), [255; 3]);
    }
}

#[test]
fn isolated_instances_of_one_file() {
    let (dir, mut s) = fixture(
        r#"<circle id="dot" cx="6" cy="6" r="4" fill="red"/>"#,
        json!([{"target":"#dot","x":20}]),
    );
    s.nodes.push(
        serde_json::from_value(
            json!({"kind":"svg","src":"world.svg","elements":[{"target":"#dot","y":20}]}),
        )
        .unwrap(),
    );
    let mut r = Renderer::new(&s, &dir.0).unwrap();
    let frame = r.frame(0).unwrap();
    assert_eq!(pixel(frame, 6, 26), [255, 0, 0]);
    assert_eq!(pixel(frame, 26, 6), [255, 0, 0]);
    assert_eq!(pixel(frame, 26, 26), [0, 0, 0]);
}

#[test]
fn invalid_svg_tracks_fail_before_rendering() {
    let body = r#"<circle id="dot" r="2"/><path id="p" d="M0 0 L4 4"/><defs id="defs"/>"#;
    for tracks in [
        json!([{"target":"#missing"}]),
        json!([{"target":"dot"}]),
        json!([{"target":"#dot"},{"target":"#dot"}]),
        json!([{"target":"#dot","opacity":1.1}]),
        json!([{"target":"#dot","reveal":0.5}]),
        json!([{"target":"#p","morph":{"to":"M0 0 Q10 10 20 5","progress":0.5}}]),
        json!([{"target":"#p","motion_path":{"path":"M0 0 L0 0","progress":1}}]),
        json!([{"target":"#defs"}]),
    ] {
        let (dir, s) = fixture(body, tracks.clone());
        assert!(Renderer::new(&s, &dir.0).is_err(), "{tracks}");
    }
    let (dir, s) = fixture(r#"<g id="a"/><g id="a"/>"#, json!([{"target":"#a"}]));
    assert!(Renderer::new(&s, &dir.0).is_err());
}

#[test]
fn collapsed_morph_is_empty_for_one_frame_then_recovers() {
    let morph = json!({"to":"M52 20 L12 20","progress":progress()});
    let (dir, svg) = fixture(
        r#"<path id="line" d="M12 20 L52 20" stroke="white" stroke-width="4" fill="none"/>"#,
        json!([{"target":"#line","morph":morph,"reveal":0.5}]),
    );
    let native = common::scene(
        json!([{"kind":"path","path":"M12 20 L52 20",
        "stroke":"#ffffff","stroke_width":4,"fill":"#00000000","morph":morph,"reveal":0.5}]),
        64,
        10,
        1.,
    );
    for scene in [&svg, &native] {
        let mut r = Renderer::new(scene, &dir.0).unwrap();
        let before = r.frame(3).unwrap().to_vec();
        assert_eq!(pixel(&before, 29, 20), [255; 3]);
        assert!(r.frame(4).unwrap().as_chunks::<4>().0.iter().all(|p| p[..3] == [0; 3]));
        assert_eq!(pixel(r.frame(5).unwrap(), 35, 20), [255; 3]);
        assert_eq!(r.frame(3).unwrap(), before);
    }
}

#[test]
fn svg2_references_render_and_override_legacy_attributes() {
    let body = r##"<defs><rect id="tile" width="12" height="12" fill="lime"/></defs>
      <use id="copy" href="#tile" xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="#missing"/>
      <image x="24" width="12" height="12" id="photo" href='data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC'/>
      <use y="42" xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="#tile"/>
      <use x="24" y="42" xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="#missing" href="#tile"/>"##;
    for y in [0, 16] {
        let tracks = if y == 0 {
            json!([])
        } else {
            json!([{"target":"#copy","y":y},{"target":"#photo","y":y}])
        };
        let (dir, s) = fixture(body, tracks);
        let mut r = Renderer::new(&s, &dir.0).unwrap();
        let frame = r.frame(0).unwrap();
        assert_eq!(pixel(frame, 5, y + 5), [0, 255, 0]);
        assert_eq!(pixel(frame, 29, y + 5), [255, 0, 0]);
        assert_eq!(pixel(frame, 5, 47), [0, 255, 0]);
        assert_eq!(pixel(frame, 29, 47), [0, 255, 0]);
    }
}

#[test]
fn svg_doctype_is_ignored_but_entity_declarations_are_rejected() {
    let (dir, s) = fixture("", json!([{"target":"#dot","x":10}]));
    let file = dir.0.join("world.svg");
    let doc = |decl: &str| {
        format!(
            r#"<?xml version="1.0"?>
        <!-- exported artwork -->{decl}
        <svg xmlns="http://www.w3.org/2000/svg" width="64" height="64">
        <circle id="dot" cx="6" cy="6" r="4" fill="red"/></svg>"#
        )
    };
    for declaration in [
        "<!DOCTYPE svg>",
        r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN"
        "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">"#,
        r#"<!DOCTYPE svg SYSTEM "missing.dtd">"#,
    ] {
        std::fs::write(&file, doc(declaration)).unwrap();
        let mut r = Renderer::new(&s, &dir.0).unwrap();
        assert_eq!(pixel(r.frame(0).unwrap(), 16, 6), [255, 0, 0]);
    }
    for decl in [
        r#"<!DOCTYPE svg [<!ENTITY name "value">]>"#,
        r#"<!DOCTYPE svg [<!ENTITY name SYSTEM "missing.txt">]>"#,
    ] {
        std::fs::write(&file, doc(decl)).unwrap();
        assert!(Renderer::new(&s, &dir.0).is_err());
    }
}

#[test]
fn unit_viewbox_keeps_curves_visible_for_motion_and_reveal() {
    let loop_path = "M.5 .5 C0 0 1 0 .5 .5";
    let (dir, scene) = fixture(
        "",
        json!([
            {"target":"#loop","reveal":0.5},
            {"target":"#dot","motion_path":{"path":loop_path,"progress":0.5}}
        ]),
    );
    std::fs::write(
        dir.0.join("world.svg"),
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 1 1">
        <path id="loop" d="{loop_path}" stroke="white" fill="none" stroke-width=".05"/>
        <circle id="dot" r=".06" fill="red"/></svg>"#
        ),
    )
    .unwrap();
    let mut renderer = Renderer::new(&scene, &dir.0).unwrap();
    let f = renderer.frame(0).unwrap();
    assert_eq!(pixel(f, 32, 8), [255, 0, 0]);
    assert!(pixel(f, 23, 16)[1] > 64);
    assert_eq!(pixel(f, 41, 16), [0, 0, 0]);
}

#[test]
fn reveal_keeps_round_dots_in_sequence() {
    let (dir, scene) = fixture(
        r#"<path id="ink" d="M8 8 L8 8 M8 20 H40 M48 8 L48 8 M8 32 H40" fill="none" stroke="white" stroke-width="6" stroke-linecap="round"/>"#,
        json!([{"target":"#ink","reveal":progress()}]),
    );
    let mut r = Renderer::new(&scene, &dir.0).unwrap();
    for (i, first, second) in [(0, 0, 0), (2, 255, 0), (6, 255, 255), (2, 255, 0)] {
        let f = r.frame(i).unwrap();
        assert_eq!(pixel(f, 8, 8)[0], first);
        assert_eq!(pixel(f, 48, 8)[0], second);
    }
}

#[test]
fn unsized_path_uses_its_own_bounds_for_the_moving_anchor() {
    let s = common::scene(
        json!([{"kind":"path","path":"M4 6 h10 v10 h-10 Z",
        "motion_path":{"path":"M10 12 H50","progress":progress()}}]),
        64,
        10,
        1.,
    );
    let mut r = Renderer::new(&s, std::path::Path::new(".")).unwrap();
    for (i, x) in [(0, 10), (4, 30), (8, 50)] {
        let f = r.frame(i).unwrap();
        assert_eq!(pixel(f, x, 12), [255; 3]);
        assert_eq!(pixel(f, x + 6, 12), [0; 3]);
    }
}

#[test]
fn static_legacy_xml_preserves_declared_defaults_and_editor_prefixes() {
    let (dir, s) = fixture("", json!([]));
    let file = dir.0.join("world.svg");
    for (header, extra, fill) in [
        ("", "<sodipodi:tag/><!-- href -->", "fill='red'"),
        ("<!DOCTYPE svg [<!ATTLIST rect fill CDATA 'red'>]>", "<!-- href -->", ""),
        ("<!DOCTYPE svg>", "<!-- <!ENTITY -->", "fill='red'"),
    ] {
        std::fs::write(&file,format!(r#"{header}<svg width="64" height="64" xmlns="http://www.w3.org/2000/svg">{extra}<rect width="32" height="32" {fill}/></svg>"#)).unwrap();
        let mut r = Renderer::new(&s, &dir.0).unwrap();
        assert_eq!(pixel(r.frame(0).unwrap(), 5, 5), [255, 0, 0], "{header} {extra}");
    }
}

#[test]
fn only_target_ids_must_be_unique_and_common_encodings_work() {
    let (dir, s) = fixture("", json!([{"target":"#live","x":8}]));
    let body = r#"<svg width="64" height="64"><g id="unused"/><g id="unused"/><title>café</title><rect id="live" width="8" height="8" fill="red"/></svg>"#;
    let latin = format!(r#"<?xml version="1.0" encoding="ISO-8859-1"?>{body}"#);
    for bytes in [
        body.as_bytes().to_vec(),
        latin.chars().map(|c| c as u8).collect(),
        std::iter::once(0xfeff).chain(body.encode_utf16()).flat_map(u16::to_le_bytes).collect(),
        std::iter::once(0xfeff).chain(body.encode_utf16()).flat_map(u16::to_be_bytes).collect(),
    ] {
        std::fs::write(dir.0.join("world.svg"), bytes).unwrap();
        let mut r = Renderer::new(&s, &dir.0).unwrap();
        assert_eq!(pixel(r.frame(0).unwrap(), 12, 4), [255, 0, 0]);
    }
}

#[test]
fn bad_path_reports_node_and_extreme_geometry_fails_preflight() {
    for data in ["bad path", "M0 0 L1e35 1e35"] {
        let s = common::scene(json!([{"kind":"group"},{"kind":"path","path":data}]), 64, 10, 1.);
        let err = Renderer::new(&s, std::path::Path::new(".")).err().unwrap();
        assert!(format!("{err:#}").contains("path node 1"), "{err:#}");
    }
    let (dir, s) =
        fixture(r#"<g id="g"/>"#, json!([{"target":"#g","pivot":[1e35,1e35],"scale":1e35}]));
    assert!(Renderer::new(&s, &dir.0).is_err());
}

#[test]
fn nested_scaled_groups_measure_in_display_pixels() {
    let route = "M.032 .032 C0 0 .064 0 .032 .032";
    let (dir, scene) = fixture(
        &format!(
            r#"<g transform="scale(25)"><g transform="scale(40)">
        <path id="loop" d="{route}" fill="none" stroke="white" stroke-width=".004"/>
        <circle id="point" r=".003" fill="red"/></g></g>"#
        ),
        json!([{"target":"#loop","reveal":0.5},
               {"target":"#point","motion_path":{"path":route,"progress":0.5}}]),
    );
    let mut renderer = Renderer::new(&scene, &dir.0).unwrap();
    let pixels = renderer.frame(0).unwrap();
    assert_eq!(pixel(pixels, 32, 8), [255, 0, 0]);
    assert!(pixel(pixels, 23, 16)[1] > 100);
    assert_eq!(pixel(pixels, 41, 16), [0, 0, 0]);
}

#[test]
fn close_only_dots_follow_the_reveal_front() {
    let (dir, scene) = fixture(
        r#"<path id="p" d="M8 8Z M8 20H40 M48 8Z M8 32H40"
        stroke="white" stroke-linecap="round" stroke-width="6" fill="none"/>"#,
        json!([{"target":"#p","reveal":progress()}]),
    );
    let mut renderer = Renderer::new(&scene, &dir.0).unwrap();
    for (frame, a, b) in [(0, 0, 0), (2, 255, 0), (6, 255, 255), (2, 255, 0)] {
        let pixels = renderer.frame(frame).unwrap();
        assert_eq!([pixel(pixels, 8, 8)[0], pixel(pixels, 48, 8)[0]], [a, b]);
    }
}

#[test]
fn declared_encoding_must_match_exactly() {
    let (dir, scene) = fixture("", json!([{"target":"#x"}]));
    let file = dir.0.join("world.svg");
    for (encoding, expected) in
        [("ISO-8859-15", false), ("iso-8859-10", false), ("iSo-8859-1", true)]
    {
        let xml = format!(
            r#"<?xml version="1.0" encoding = '{encoding}'?><svg width="64" height="64"><title>café</title><g id="x"/></svg>"#
        );
        std::fs::write(&file, xml.chars().map(|c| c as u8).collect::<Vec<_>>()).unwrap();
        assert_eq!(Renderer::new(&scene, &dir.0).is_ok(), expected);
    }
}

#[test]
fn static_editor_prefix_does_not_hide_plain_href() {
    let (dir, scene) = fixture(
        r##"<sodipodi:tag/><defs><rect id="tile" width="12" height="12" fill="lime"/></defs>
       <use href="#tile"/><use x="20" xlink:href="#tile"/>"##,
        json!([]),
    );
    let mut renderer = Renderer::new(&scene, &dir.0).unwrap();
    let pixels = renderer.frame(0).unwrap();
    for x in [4, 24] {
        assert_eq!(pixel(pixels, x, 4), [0, 255, 0]);
    }
}

#[test]
fn many_editor_prefixes_may_share_an_attribute_name() {
    let tags: String = (0..9).map(|i| format!("<p{i}:tag/>")).collect();
    let (dir, scene) = fixture(
        &format!(
            r##"{tags}<defs><rect id="tile" width="12" height="12" fill="lime" p0:label="a" p1:label="b"/></defs>
       <use href="#tile"/>"##
        ),
        json!([]),
    );
    let mut renderer = Renderer::new(&scene, &dir.0).unwrap();
    assert_eq!(pixel(renderer.frame(0).unwrap(), 4, 4), [0, 255, 0]);
}

fn rig_fixture(elements: Value, rig: Value) -> (common::Scratch, Scene) {
    let (dir, mut scene) =
        fixture(r#"<g id="parent"><path id="part" fill="white" d="M8 8H16V16H8Z"/></g>"#, elements);
    scene.nodes[0].rig = Some(serde_json::from_value(rig).unwrap());
    (dir, scene)
}

#[test]
fn rigged_parts_can_collapse_and_reappear_on_seek() {
    for target in ["#part", "#parent"] {
        for mut part in [
            json!({"target":"#part","attach":{"bone":"move"}}),
            json!({"target":"#part","mesh":{"pins":[
                [{"bone":"move"},{"bone":"move"}],[{"bone":"move"},{"bone":"move"}]
            ]}}),
        ] {
            let mut parent = json!({"target":"#parent","x":4});
            let scaled = if target == "#part" { &mut part } else { &mut parent };
            scaled["scale"] = json!([{"time":0,"value":0},{"time":0.5,"value":1}]);
            let (dir, scene) = rig_fixture(
                json!([part, parent]),
                json!({
                    "bones":[{"name":"move","pivot":[0,0],"x":20}]
                }),
            );
            scene.validate_frames(&dir.0).unwrap();
            let mut r = Renderer::new(&scene, &dir.0).unwrap();
            let shown = r.frame(5).unwrap().to_vec();
            assert_eq!(pixel(&shown, 29, 12), [255; 3]);
            assert!(r.frame(0).unwrap().as_chunks::<4>().0.iter().all(|p| p[0] == 0));
            assert_eq!(r.frame(5).unwrap(), shown);
        }
    }
}

#[test]
fn moving_ik_target_with_limits_can_reverse_the_bend() {
    for limits in [json!(null), json!([-120, 0]), json!([0, 120])] {
        let (dir, scene) = rig_fixture(
            json!([{"target":"#part","pivot":[12,12],
            "attach":{"bone":"lower","at":[30,20]}}]),
            json!({
                "bones":[{"name":"upper","pivot":[10,20]},
                    {"name":"lower","parent":"upper","pivot":[20,20],"limits":limits}],
                "ik":[{"root":"upper","bone":"lower","tip":[30,20],"x":"=23+5*time","y":20}]
            }),
        );
        let mut r = Renderer::new(&scene, &dir.0).unwrap();
        for i in [0, 4, 8, 2] {
            let pixels = r.frame(i).unwrap();
            let mut mass = 0.;
            let mut sum = [0.; 2];
            for (j, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
                let weight = f64::from(p[0]);
                mass += weight;
                sum[0] += weight * ((j % 64) as f64 + 0.5);
                sum[1] += weight * ((j / 64) as f64 + 0.5);
            }
            assert!((sum[0] / mass - 23. - f64::from(i) * 0.5).abs() < 0.5);
            assert!((sum[1] / mass - 20.).abs() < 0.5);
        }
    }
}

#[test]
fn library_poses_use_layer_time_and_allow_local_overrides() {
    let (dir, _) = fixture(r#"<path id="part" fill="white" d="M8 8H16V16H8Z"/>"#, json!([]));
    let input = json!({"width":64,"height":64,"fps":10,"duration":1,
        "library":{"poses":{"slide":{"arm":["=speed*time",0,0]},"raise":{"arm":[0,40,0]}}},
        "nodes":[{"kind":"svg","src":"world.svg","vars":{"speed":40},
            "rig":{"bones":[{"name":"arm","pivot":[0,0]}],
                "poses":{"clips":{"raise":{"arm":[0,20,0]}},"layers":[
                    {"clip":"slide","start":0.3,"weight":"=progress"},
                    {"clip":"raise","start":0.3,"weight":0.5,"additive":true}]}},
            "elements":[{"target":"#part","attach":{"bone":"arm"}}]}]});
    let compiled = rayroll::director::compile(input, &dir.0).unwrap();
    compiled.scene.validate_frames(&dir.0).unwrap();
    let mut r = Renderer::new(&compiled.scene, &dir.0).unwrap();
    assert_eq!(pixel(r.frame(2).unwrap(), 12, 12), [255; 3]);
    assert_eq!(pixel(r.frame(3).unwrap(), 12, 22), [255; 3]);
    assert_eq!(pixel(r.frame(8).unwrap(), 26, 22), [255; 3]);
    assert_eq!(pixel(r.frame(8).unwrap(), 12, 22), [0; 3]);
}

#[test]
fn unused_clips_are_valid_but_missing_bones_are_rejected() {
    let (dir, scene) = rig_fixture(
        json!([]),
        json!({"bones":[{"name":"a","pivot":[0,0]}],
        "poses":{"clips":{"rest":{"a":[0,0,0]}}}}),
    );
    scene.validate_frames(&dir.0).unwrap();
    let (dir, scene) = rig_fixture(
        json!([{"target":"#part","attach":{"bone":"missing"}}]),
        json!({"bones":[{"name":"a","pivot":[0,0]}]}),
    );
    assert!(
        format!("{:#}", scene.validate_frames(&dir.0).unwrap_err())
            .contains("unknown attachment bone")
    );
}

#[test]
fn mesh_reveal_measures_the_warped_path_before_trimming() {
    let (dir, scene) = fixture(
        r#"<path id="line" d="M4 12H24" stroke="white" stroke-width="4"/>"#,
        json!([{"target":"#line","mesh":{"pins":[[[0,0],[20,0]],[[0,0],[20,0]]]},"reveal":0.5}]),
    );
    let mut r = Renderer::new(&scene, &dir.0).unwrap();
    let p = r.frame(0).unwrap();
    assert_eq!(pixel(p, 22, 12), [255; 3]);
    assert_eq!(pixel(p, 26, 12), [0; 3]);
}

fn arm(ik: Value) -> Value {
    json!({"bones":[{"name":"a","pivot":[20,10]},{"name":"b","parent":"a","pivot":[20,20]},
        {"name":"c","parent":"b","pivot":[20,30]}],"ik":[ik]})
}

#[test]
fn ik_angle_fixes_the_tip_bone_and_strict_reports_a_miss() {
    let hand = r#"<path id="part" stroke="white" stroke-width="4" d="M20 30V40"/>"#;
    let part = json!([{"target":"#part","attach":{"bone":"c"}}]);
    let ik = json!({"root":"a","bone":"c","tip":[20,40],"x":40,"y":20,"angle":-90,"strict":true});
    let (dir, mut scene) = fixture(hand, part);
    scene.nodes[0].rig = Some(serde_json::from_value(arm(ik.clone())).unwrap());
    scene.validate_frames(&dir.0).unwrap();
    let mut r = Renderer::new(&scene, &dir.0).unwrap();
    let p = r.frame(0).unwrap();
    // The hand lies flat and ends on the target instead of pointing along the forearm.
    for x in [32, 35, 38] {
        assert_eq!(pixel(p, x, 20), [255; 3]);
        assert_eq!(pixel(p, x, 25), [0; 3]);
    }
    assert_eq!(pixel(p, 43, 20), [0; 3]);
    let mut far = ik;
    far["x"] = json!(200);
    scene.nodes[0].rig = Some(serde_json::from_value(arm(far)).unwrap());
    let error = format!("{:#}", scene.validate_frames(&dir.0).unwrap_err());
    assert!(error.contains("IK target for c is out of reach"), "{error}");
    assert!(error.contains("beyond its full reach of 20.0"), "{error}");
    // A wrist limit that forbids the requested angle leaves the real tip short.
    let mut wrist =
        arm(json!({"root":"a","bone":"c","tip":[20,40],"x":40,"y":20,"angle":-90,"strict":true}));
    wrist["bones"][2]["limits"] = json!([80, 100]);
    scene.nodes[0].rig = Some(serde_json::from_value(wrist).unwrap());
    let error = format!("{:#}", scene.validate_frames(&dir.0).unwrap_err());
    assert!(error.contains("IK target for c is out of reach"), "{error}");
    assert!(error.contains("bone c stopped at its joint limit"), "{error}");
}

#[test]
fn strict_ik_names_minimum_reach_and_joint_limits() {
    for (limits, x, y, cause) in [
        (json!(null), 22, 12, "inside its minimum reach of 16.0"),
        (json!([0, 0]), 30, 25, "bone b stopped at its joint limit"),
    ] {
        let rig = json!({"bones":[{"name":"a","pivot":[20,10]},
            {"name":"b","parent":"a","pivot":[20,30],"limits":limits}],
            "ik":[{"root":"a","bone":"b","tip":[20,34],"x":x,"y":y,"strict":true}]});
        let (dir, scene) = rig_fixture(json!([]), rig);
        let error = format!("{:#}", scene.validate_frames(&dir.0).unwrap_err());
        assert!(error.contains("IK target for b is out of reach"), "{error}");
        assert!(error.contains(cause), "{error}");
    }
}

#[test]
fn outer_ik_targets_and_group_rigs_share_parent_coordinates() {
    let (dir, _) = fixture(r#"<circle id="part" cx="20" cy="50" r="4" fill="white"/>"#, json!([]));
    let rig = json!({"bones":[{"name":"a","pivot":[20,10]},{"name":"b","parent":"a","pivot":[20,30]}],
        "ik":[{"root":"a","bone":"b","tip":[20,50],"x":30,"y":26,"outer":true,"strict":true}]});
    // The SVG is drawn at half size, moved and turned. The group uses the same numbers.
    let mut scene = common::scene(
        json!([{"kind":"svg","src":"world.svg","x":10,"y":6,"width":32,"height":32,"rig":rig,
            "elements":[{"target":"#part","attach":{"bone":"b"}}]},
        {"kind":"group","x":30,"y":30,"width":64,"height":64,"rotation":90,"anchor_x":0,"anchor_y":0,
            "rig":{"bones":rig["bones"],"ik":[{"root":"a","bone":"b","tip":[20,50],
                "x":10,"y":50,"outer":true,"strict":true}]},
            "children":[{"kind":"ellipse","attach":{"bone":"b"},"x":16,"y":46,"width":8,"height":8,
                "fill":"#ff0000"}]}]),
        64,
        10,
        1.,
    );
    scene.validate_frames(&dir.0).unwrap();
    let p = Renderer::new(&scene, &dir.0).unwrap().frame(0).unwrap().to_vec();
    assert_eq!(pixel(&p, 30, 26), [255; 3]);
    assert_eq!(pixel(&p, 20, 31), [0; 3]);
    assert_eq!(pixel(&p, 10, 50), [255, 0, 0]);
    scene.nodes[1].children[0].attach =
        Some(serde_json::from_value(json!({"bone":"missing"})).unwrap());
    let error = format!("{:#}", scene.validate(&dir.0).unwrap_err());
    assert!(error.contains("unknown attachment bone missing"), "{error}");
}

#[test]
fn further_morph_targets_add_their_own_offsets() {
    let wide = json!({"to":"M10 10L40 10L40 20L10 20Z","progress":1,
        "also":[{"to":"M10 10L20 10L20 40L10 40Z","progress":0.5}]});
    let scene = common::scene(
        json!([{"kind":"path","path":"M10 10L20 10L20 20L10 20Z","morph":wide}]),
        64,
        10,
        1.,
    );
    let dir = common::scratch("morph");
    let mut r = Renderer::new(&scene, &dir.0).unwrap();
    let p = r.frame(0).unwrap();
    // A plain blend toward the second target would pull the first one back.
    assert_eq!(pixel(p, 37, 27), [255; 3]);
    assert_eq!(pixel(p, 37, 33), [0; 3]);
    assert_eq!(pixel(p, 43, 15), [0; 3]);
}

#[test]
fn order_repaints_svg_elements_and_native_siblings() {
    let up = json!([{"time":0,"value":0,"easing":"step"},{"time":0.3,"value":1,"easing":"step"},
        {"time":0.6,"value":-1}]);
    let (dir, _) = fixture(
        r##"<g transform="translate(2 0)"><rect id="red" x="8" y="8" width="20" height="20" fill="#ff0000"/></g>
        <rect id="blue" x="18" y="18" width="20" height="20" fill="#0000ff"/>"##,
        json!([]),
    );
    let scene = common::scene(
        json!([{"kind":"svg","src":"world.svg","elements":[{"target":"#red","order":up,"x":2},
            {"target":"#blue","opacity":1}]},
        {"kind":"rectangle","x":40,"y":40,"width":12,"height":12,"fill":"#ff0000","order":up},
        {"kind":"rectangle","x":46,"y":46,"width":12,"height":12,"fill":"#0000ff"}]),
        64,
        10,
        1.,
    );
    scene.validate_frames(&dir.0).unwrap();
    let mut r = Renderer::new(&scene, &dir.0).unwrap();
    for (frame, top) in [(0, [0, 0, 255]), (4, [255, 0, 0]), (8, [0, 0, 255]), (4, [255, 0, 0])] {
        let p = r.frame(frame).unwrap();
        assert_eq!(pixel(p, 25, 25), top, "svg frame {frame}");
        assert_eq!(pixel(p, 49, 49), top, "native frame {frame}");
        assert_eq!(pixel(p, 14, 12), [255, 0, 0]);
        assert_eq!(pixel(p, 35, 35), [0, 0, 255]);
    }
}

#[test]
fn deform_bends_any_node_and_mesh_bends_straight_edges() {
    let (dir, _) = fixture(r#"<path id="box" fill="white" d="M40 44H60V60H40Z"/>"#, json!([]));
    let lean = json!({"y":"=sourceY+12*u"});
    let scene = common::scene(
        json!([{"kind":"group","x":4,"y":4,"width":24,"height":30,"deform":lean,"children":[
            {"kind":"rectangle","width":24,"height":12,"fill":"#ffffff"}]},
        {"kind":"svg","src":"world.svg","elements":[{"target":"#box","mesh":{"pins":[
            [[0,0],[0,-8],[0,0]],[[0,0],[0,0],[0,0]]]}}]}]),
        64,
        10,
        1.,
    );
    scene.validate_frames(&dir.0).unwrap();
    let mut r = Renderer::new(&scene, &dir.0).unwrap();
    let p = r.frame(0).unwrap();
    // The right side of the group slides down by 12 pixels.
    assert_eq!(pixel(p, 6, 6), [255; 3]);
    assert_eq!(pixel(p, 25, 6), [0; 3]);
    assert_eq!(pixel(p, 25, 22), [255; 3]);
    // The straight top edge rises in the middle and stays put at the corners.
    assert_eq!(pixel(p, 50, 39), [255; 3]);
    assert_eq!(pixel(p, 42, 39), [0; 3]);
    assert_eq!(pixel(p, 58, 39), [0; 3]);
}

fn centroid(pixels: &[u8]) -> (f64, f64) {
    let (mut mass, mut x, mut y) = (0., 0., 0.);
    for (j, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let w = f64::from(p[0]);
        mass += w;
        x += w * ((j % 64) as f64 + 0.5);
        y += w * ((j / 64) as f64 + 0.5);
    }
    (x / mass, y / mass)
}

#[test]
fn uneven_limits_keep_the_preferred_bend_instead_of_jumping() {
    let (dir, scene) = rig_fixture(
        json!([{"target":"#part","pivot":[12,12],"attach":{"bone":"upper","at":[30,30]}}]),
        json!({"bones":[{"name":"upper","pivot":[10,30]},
            {"name":"lower","parent":"upper","pivot":[30,30],"limits":[-150,40]}],
            "ik":[{"root":"upper","bone":"lower","tip":[50,30],"x":"=49-20*time","y":30,"bend":1}]}),
    );
    let mut r = Renderer::new(&scene, &dir.0).unwrap();
    let mut last = centroid(r.frame(0).unwrap());
    for i in 1..10 {
        let elbow = centroid(r.frame(i).unwrap());
        // The elbow stays on the preferred side and the tip falls short gradually.
        assert!(elbow.1 < 30., "frame {i}: {elbow:?}");
        assert!((elbow.0 - last.0).hypot(elbow.1 - last.1) < 3., "frame {i}: {last:?} {elbow:?}");
        last = elbow;
    }
}

fn elbow(rig: Value, frame: u32, at: [f32; 2]) -> (f64, f64) {
    let (dir, scene) = rig_fixture(
        json!([{"target":"#part","pivot":[12,12],"attach":{"bone":"upper","at":at}}]),
        rig,
    );
    scene.validate_frames(&dir.0).unwrap();
    centroid(Renderer::new(&scene, &dir.0).unwrap().frame(frame).unwrap())
}

#[test]
fn prefer_sets_a_constant_elbow_side_unless_bend_is_given() {
    let rig = |prefer: Value, bend: Value| {
        json!({"bones":[{"name":"upper","pivot":[10,30]},
            {"name":"lower","parent":"upper","pivot":[30,30],"prefer":prefer}],
            "ik":[{"root":"upper","bone":"lower","tip":[50,30],"x":"=45-10*time","y":30,"bend":bend}]})
    };
    for (prefer, bend, below) in [
        (json!(null), json!(null), false),
        (json!(30), json!(null), false),
        (json!(-30), json!(null), true),
        (json!(-30), json!(1), false),
    ] {
        let mut last = None;
        for frame in [0, 3, 6, 9, 4] {
            let e = elbow(rig(prefer.clone(), bend.clone()), frame, [30., 30.]);
            assert_eq!(e.1 > 30., below, "prefer {prefer} bend {bend} frame {frame}: {e:?}");
            if let Some((x, y)) = last {
                assert!(f64::hypot(e.0 - x, e.1 - y) < 8., "frame {frame}");
            }
            last = Some(e);
        }
    }
    let (dir, scene) = rig_fixture(
        json!([]),
        json!({"bones":[{"name":"a","pivot":[0,0],"limits":[0,10],"prefer":20}]}),
    );
    assert!(format!("{:#}", scene.validate(&dir.0).unwrap_err()).contains("within its limits"));
}

#[test]
fn prefer_shapes_longer_chains_toward_the_preferred_pose() {
    let chain = |prefer: bool| {
        let p = |v: f32| if prefer { json!(v) } else { json!(null) };
        json!({"bones":[{"name":"root","pivot":[30,10]},
            {"name":"upper","parent":"root","pivot":[30,30],"prefer":p(30.)},
            {"name":"lower","parent":"upper","pivot":[30,50],"prefer":p(-30.)}],
            "ik":[{"root":"root","bone":"lower","tip":[30,60],
                "x":"=30-20*sin(PI/6)","y":"=30+20*cos(PI/6)+10","strict":true}]})
    };
    // At the preferred tip the joints return to the preferred pose: the knee sits at
    // (30-20*sin 30°, 30+20*cos 30°). The default length split puts it elsewhere.
    let (x, y) = elbow(chain(true), 0, [30., 50.]);
    assert!((x - 20.).hypot(y - 47.32) < 0.6, "{x} {y}");
    let (x, y) = elbow(chain(false), 0, [30., 50.]);
    assert!((x - 20.).hypot(y - 47.32) > 2., "{x} {y}");
    // The bias stays smooth while the target sweeps across and back.
    let mut moving = chain(true);
    moving["ik"][0]["x"] = json!("=30-20*sin(PI/6)+8*sin(PI*time)");
    moving["ik"][0]["strict"] = json!(false);
    let mut last = elbow(moving.clone(), 0, [30., 50.]);
    for frame in 1..10 {
        let e = elbow(moving.clone(), frame, [30., 50.]);
        assert!((e.0 - last.0).hypot(e.1 - last.1) < 2.5, "frame {frame}: {last:?} {e:?}");
        last = e;
    }
}

#[test]
fn native_children_attach_with_weight_point_and_orientation() {
    for (attach, center, off) in [
        (json!({"bone":"arm"}), (32, 44), (44, 32)),
        (json!({"bone":"arm","weight":0.5}), (38, 38), (44, 32)),
        (
            json!({"bone":"arm","weight":[{"time":0,"value":1},{"time":0.5,"value":0}]}),
            (44, 32),
            (32, 44),
        ),
        (json!({"bone":"arm","orient":false,"at":[32,26]}), (38, 32), (44, 32)),
    ] {
        let scene = common::scene(
            json!([{"kind":"group","rig":{"bones":[{"name":"arm","pivot":[32,32],"rotation":90}]},
                "children":[{"kind":"rectangle","x":39,"y":30,"width":10,"height":4,
                    "fill":"#ffffff","attach":attach}]}]),
            64,
            10,
            1.,
        );
        let dir = common::scratch("attach");
        scene.validate_frames(&dir.0).unwrap();
        let mut r = Renderer::new(&scene, &dir.0).unwrap();
        let p = r.frame(5).unwrap();
        assert_eq!(pixel(p, center.0, center.1), [255; 3], "{attach}");
        assert_eq!(pixel(p, off.0, off.1), [0; 3], "{attach}");
        if attach.get("orient").is_some() {
            // Position only: the bar stays horizontal.
            assert_eq!(pixel(p, center.0 + 4, center.1), [255; 3]);
            assert_eq!(pixel(p, center.0, center.1 + 4), [0; 3]);
        }
    }
}

#[test]
fn formulas_and_ik_targets_read_a_sibling_bone() {
    let father = json!({"kind":"group","id":"father",
        "rig":{"bones":[{"name":"arm","pivot":[10,30],
            "rotation":[{"time":0,"value":0},{"time":1,"value":-20}]},
            {"name":"hand","parent":"arm","pivot":[25,30]}]}});
    let son = json!({"kind":"group","id":"son",
        "rig":{"bones":[{"name":"u","pivot":[40,48]},{"name":"l","parent":"u","pivot":[40,33]}],
            "ik":[{"root":"u","bone":"l","tip":[40,18],"outer":true,"strict":true,
                "x":"=boneX(father, hand)","y":"=boneY(father, hand)"}]},
        "children":[{"kind":"ellipse","x":38,"y":16,"width":4,"height":4,"fill":"#00ff00",
            "attach":{"bone":"l"}}]});
    let prop = json!({"kind":"ellipse","width":4,"height":4,"fill":"#ff0000",
        "x":"=boneX(father,hand,35,30)-2","y":"=boneY(father,hand,35,30)-2"});
    // Readers come first in the list. Dependency order still solves the father first.
    let scene = common::scene(json!([prop, son.clone(), father.clone()]), 64, 10, 1.);
    let dir = common::scratch("bones");
    scene.validate_frames(&dir.0).unwrap();
    let mut r = Renderer::new(&scene, &dir.0).unwrap();
    for (frame, hand, tip) in
        [(5, (24, 27), (34, 25)), (0, (24, 29), (34, 29)), (5, (24, 27), (34, 25))]
    {
        let p = r.frame(frame).unwrap();
        assert_eq!(pixel(p, hand.0, hand.1), [0, 255, 0], "frame {frame}");
        assert_eq!(pixel(p, tip.0, tip.1), [255, 0, 0], "frame {frame}");
    }
    let mut looped = father;
    looped["rig"]["ik"] = json!([{"root":"arm","bone":"hand","tip":[35,30],"outer":true,
        "x":"=boneX(son,l)","y":20}]);
    let scene = common::scene(json!([son, looped]), 64, 10, 1.);
    let error = format!("{:#}", scene.validate(&dir.0).unwrap_err());
    assert!(error.contains("spatial dependency cycle"), "{error}");
}

#[test]
fn relative_order_slots_an_element_between_chosen_layers() {
    let body = r##"<rect id="floor" x="0" y="40" width="64" height="24" fill="#ffffff"/>
        <rect id="arm" x="4" y="22" width="56" height="22" fill="#ff0000"/>
        <g id="body"><rect id="torso" x="10" y="10" width="20" height="24" fill="#0000ff"/>
        <rect id="belt" x="10" y="26" width="20" height="4" fill="#ffff00"/></g>
        <rect id="head" x="40" y="14" width="16" height="16" fill="#00ff00"/>"##;
    let up = json!([{"time":0,"value":0,"easing":"step"},{"time":0.3,"value":1,"easing":"step"},
        {"time":0.6,"value":-1}]);
    let (dir, scene) = fixture(body, json!([{"target":"#arm","order":up,"relative_to":"#torso"}]));
    scene.validate_frames(&dir.0).unwrap();
    let mut r = Renderer::new(&scene, &dir.0).unwrap();
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    for (frame, torso) in [(0, blue), (4, red), (8, blue), (4, red), (0, blue)] {
        let p = r.frame(frame).unwrap();
        assert_eq!(pixel(p, 20, 32), torso, "torso frame {frame}");
        // The belt and head stay above the arm, and the floor below it, in every slot.
        assert_eq!(pixel(p, 20, 28), [255, 255, 0], "belt frame {frame}");
        assert_eq!(pixel(p, 48, 26), [0, 255, 0], "head frame {frame}");
        assert_eq!(pixel(p, 34, 42), red, "floor frame {frame}");
        assert_eq!(pixel(p, 34, 24), red, "arm frame {frame}");
        assert_eq!(pixel(p, 20, 12), blue, "torso top frame {frame}");
    }
    for (part, error) in [
        (json!({"target":"#arm","relative_to":"#torso"}), "requires order"),
        (json!({"target":"#arm","order":1,"relative_to":"#arm"}), "another literal"),
    ] {
        let (dir, scene) = fixture(body, json!([part]));
        let e = format!("{:#}", scene.validate(&dir.0).unwrap_err());
        assert!(e.contains(error), "{e}");
    }
    let (dir, scene) = fixture(body, json!([{"target":"#torso","order":1,"relative_to":"#body"}]));
    let e = format!("{:#}", Renderer::new(&scene, &dir.0).err().unwrap());
    assert!(e.contains("relative_to must lie outside the target"), "{e}");
}
