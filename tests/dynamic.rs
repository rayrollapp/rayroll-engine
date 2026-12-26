pub mod common;
use rayroll::{Renderer, Scene, director::compile};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn document(nodes: Value) -> Value {
    json!({"width":64,"height":64,"fps":10,"duration":2,"nodes":nodes})
}
// What the check command runs before it reports success.
fn checked(document: Value, base: &Path) -> anyhow::Result<Scene> {
    let scene = compile(document, base)?.scene;
    Renderer::new(&scene, base)?;
    scene.validate_frames(base)?;
    Ok(scene)
}
fn rejection(document: Value, base: &Path) -> String {
    match checked(document.clone(), base) {
        Ok(_) => panic!("scene should be rejected: {document}"),
        Err(error) => format!("{error:#}"),
    }
}
fn pixel(f: &[u8], x: usize, y: usize) -> [u8; 3] {
    let i = (64 * y + x) * 4;
    f[i..i + 3].try_into().unwrap()
}

#[test]
fn check_finds_the_first_failing_frame_of_computed_values() {
    let dir = common::scratch("dynamic");
    fs::write(
        dir.0.join("e.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect id="r" width="8" height="8"/><path id="p" d="M0 0H9" stroke="red"/></svg>"#,
    )
    .unwrap();
    let pole = "=1/(time-1)";
    let hsl = "=hsl(0,time*100,50)";
    for (nodes, expected) in [
        (
            json!([{"kind":"rectangle","opacity":"=time"}]),
            "nodes[0]: frame 11: invalid opacity value 1.1 at 1.1s",
        ),
        (
            json!([{"kind":"rectangle"},{"kind":"rectangle","x":pole}]),
            "nodes[1]: frame 10: invalid x value NaN at 1s",
        ),
        (
            json!([{"kind":"rectangle","scale":"=1-time"}]),
            "nodes[0]: frame 11: invalid scale value",
        ),
        (
            json!([{"kind":"rectangle","fill":hsl}]),
            "nodes[0]: frame 11: fill: invalid HSL components (0, 110, 50) at 1.1s",
        ),
        (
            json!([{"kind":"rectangle","stroke":[{"time":0,"value":"#ff0000"},{"time":1,"value":hsl}]}]),
            "nodes[0]: frame 11: stroke: invalid HSL",
        ),
        (
            json!([{"kind":"rectangle","gradient":{"from":"#000000","to":hsl}}]),
            "nodes[0]: frame 11: gradient.to: invalid HSL",
        ),
        (
            json!([{"kind":"rectangle","gradient":{"from":"#000000","to":"#ffffff","angle":pole}}]),
            "nodes[0]: frame 10: invalid gradient angle value NaN",
        ),
        (
            json!([{"kind":"path","path":"M0 0H9","reveal":pole}]),
            "nodes[0]: frame 10: invalid reveal value NaN",
        ),
        (
            json!([{"kind":"path","path":"M0 0H9","morph":{"to":"M0 0H5","progress":pole}}]),
            "nodes[0]: frame 10: invalid morph.progress value NaN",
        ),
        (
            json!([{"kind":"rectangle","motion_path":{"path":"M0 0H9","progress":pole}}]),
            "nodes[0]: frame 10: invalid motion_path.progress value NaN",
        ),
        (
            json!([{"kind":"rectangle","z":"=time*1200"}]),
            "nodes[0]: frame 10: projection reaches the near plane",
        ),
        (
            json!([{"kind":"svg","src":"e.svg","elements":[{"target":"#r","x":pole}]}]),
            "nodes[0]: frame 10: invalid #r x value NaN at 1s",
        ),
        (
            json!([{"kind":"svg","src":"e.svg","elements":[{"target":"#p","reveal":pole}]}]),
            "nodes[0]: frame 10: invalid #p reveal value NaN",
        ),
        (
            json!([{"kind":"svg","src":"e.svg","elements":[{"target":"#r","opacity":"=time"}]}]),
            "nodes[0]: frame 11: invalid #r opacity value 1.1",
        ),
        // A constant expression on a path or SVG track is tested at time 0.
        (
            json!([{"kind":"svg","src":"e.svg","elements":[{"target":"#r","x":"=1/0"}]}]),
            "nodes[0]: invalid #r x value NaN at 0s",
        ),
        (
            json!([{"kind":"path","path":"M0 0H9","reveal":"=sqrt(0-1)"}]),
            "nodes[0]: invalid reveal value NaN at 0s",
        ),
        // Computed SVG offsets keep the coordinate limit of constants.
        (
            json!([{"kind":"svg","src":"e.svg","elements":[{"target":"#r","x":"=time*100000000"}]}]),
            "nodes[0]: frame 2: invalid #r x value 20000000 at 0.2s",
        ),
        // Local clocks follow nested starts, masks and repeat instances.
        (
            json!([{"kind":"group","start":0.5,"children":[
                {"kind":"rectangle"},{"kind":"rectangle","start":0.25,"x":"=1/(time-0.25)"}]}]),
            "nodes[0]: children[1]: frame 10: invalid x value NaN at 0.25s",
        ),
        (
            json!([{"kind":"rectangle","start":1,"mask":{"kind":"ellipse","fill":"=hsl(0,time*200,50)"}}]),
            "nodes[0]: mask: frame 16: fill: invalid HSL",
        ),
        (
            json!([{"kind":"rectangle","repeat":3,"x":"=1/(time*10-index-5)"}]),
            "nodes[0]: frame 5: invalid x value NaN at 0.5s",
        ),
    ] {
        let message = rejection(document(nodes), &dir.0);
        assert!(message.contains(expected), "{message}");
    }
    let mut scene = document(json!([]));
    scene["background"] = json!(hsl);
    let message = rejection(scene, &dir.0);
    assert!(message.contains("background: frame 11: invalid HSL"), "{message}");
}

#[test]
fn checked_scenes_render_every_frame() {
    let spring = |from: f32, to: f32| json!({"from":from,"to":to,"spring":{"mass":1,"stiffness":200,"damping":2}});
    let nodes = json!([
        {"kind":"rectangle","repeat":4,"width":8,"height":8,"x":"=index*16","y":"=8*sin(TAU*time+index)+20"},
        {"kind":"path","path":"M0 0H40","stroke":"#ffffff","stroke_width":2,"reveal":"=time-1"},
        {"kind":"rectangle","width":8,"height":8,"opacity":spring(0.,1.),"x":spring(0.,40.)},
        // These poles lie outside the frames on which the nodes are drawn.
        {"kind":"rectangle","duration":0.4,"x":"=1/(time-0.5)"},
        {"kind":"group","start":1.5,"children":[{"kind":"rectangle","fill":"=hsl(0,time*100,50)"}]},
        {"kind":"rectangle","x":"=1/(time-0.55)","fill":"=hsl(360*progress,100,50)"}
    ]);
    let scene = checked(document(nodes), Path::new(".")).unwrap();
    let mut renderer = Renderer::new(&scene, Path::new(".")).unwrap();
    for frame in 0..scene.frames() {
        renderer.frame(frame).unwrap();
    }
}

#[test]
fn parser_messages_reach_the_author() {
    for (node, expected) in [
        (
            json!({"kind":"rectangle","x":"=sin(time"}),
            r#"nodes[0]: x: invalid expression "=sin(time": missing )"#,
        ),
        (
            json!({"kind":"rectangle","y":"=2 +* 3"}),
            r#"nodes[0]: y: invalid expression "=2 +* 3": unknown variable """#,
        ),
        (
            json!({"kind":"rectangle","gradient":{"from":"#000000","to":"#ffffff","angle":"=speed"}}),
            r#"nodes[0]: gradient angle: invalid expression "=speed": unknown variable "speed""#,
        ),
        (
            json!({"kind":"path","path":"M0 0H9","reveal":"=1e999"}),
            "nodes[0]: reveal: invalid expression \"=1e999\": nonfinite number",
        ),
        (json!({"kind":"rectangle","x":"=2e"}), "unexpected input \"e\""),
        (
            json!({"kind":"rectangle","fill":"=hsl(0,50)"}),
            r#"nodes[0]: fill: invalid color "=hsl(0,50)": expected hsl(h,s,l)"#,
        ),
        (
            json!({"kind":"rectangle","stroke":[{"time":0,"value":"=hsl(0,50,hue)"}]}),
            r#"nodes[0]: stroke: invalid color "=hsl(0,50,hue)": unknown variable "hue""#,
        ),
        (
            json!({"kind":"rectangle","fill":"#GG0000"}),
            r##"nodes[0]: fill: invalid color "#GG0000", expected #RRGGBB"##,
        ),
    ] {
        let message = rejection(document(json!([node])), Path::new("."));
        assert!(message.contains(expected), "{message}");
    }
}

#[test]
fn numbers_accept_scientific_notation() {
    for (source, expected) in
        [("=1e3", 1000.), ("=1.5E+2 + 2e-1", 150.2), ("=.5e1*time", 10.), ("=2e0", 2.)]
    {
        let track: rayroll::scene::Value = serde_json::from_value(json!(source)).unwrap();
        assert_eq!(track.at(2.), expected, "{source}");
    }
    checked(document(json!([{"kind":"rectangle","x":"=1e1"}])), Path::new(".")).unwrap();
}

#[test]
fn spring_undershoot_does_not_mirror_the_layer() {
    let nodes = json!([{"kind":"rectangle","x":30,"y":30,"width":20,"height":20,
        "anchor_x":0,"anchor_y":0,
        "scale":{"from":1,"to":0,"spring":{"mass":1,"stiffness":200,"damping":2}}}]);
    let scene = compile(document(nodes), Path::new(".")).unwrap().scene;
    assert!(scene.nodes[0].scale.at(0.2) < -0.5);
    let mut renderer = Renderer::new(&scene, Path::new(".")).unwrap();
    assert_eq!(pixel(renderer.frame(0).unwrap(), 40, 40), [255; 3]);
    // The spring is negative at 0.2s. Nothing may appear mirrored through the anchor.
    assert!(renderer.frame(2).unwrap().chunks(4).all(|p| p[..3] == [0; 3]));
    // It is positive again at 0.5s.
    assert_eq!(pixel(renderer.frame(5).unwrap(), 32, 32), [255; 3]);
}

#[test]
fn expansion_errors_name_the_authored_node() {
    let rect = json!({"kind":"rectangle"});
    for (nodes, expected) in [
        (json!([rect, {"kind":"rectangle","repeat":0}]), "nodes[1]: repeat must be at least 1"),
        (json!([{"kind":"rectangle","repeat":-1}]), "nodes[0]: repeat must be a positive integer"),
        (
            json!([{"kind":"rectangle","repeat":20001}]),
            "nodes[0]: expanded node limit of 20000 exceeded",
        ),
        (
            json!([rect, {"kind":"group","repeat":200,"children":[rect, {"kind":"rectangle","repeat":200}]}]),
            "nodes[1].children[1]: expanded node limit of 20000 exceeded",
        ),
        (
            json!([{"kind":"rectangle","mask":{"kind":"ellipse","repeat":2}}]),
            "nodes[0]: mask: wrap repeated masks in a group",
        ),
        (
            json!([{"kind":"rectangle","mask":{"kind":"group","children":[{"kind":"ellipse","repeat":0}]}}]),
            "nodes[0].mask.children[0]: repeat must be at least 1",
        ),
        (
            json!([rect, {"use":"missing-component"}]),
            "nodes[1]: component missing-component: unknown component",
        ),
    ] {
        let message = rejection(document(nodes), Path::new("."));
        assert!(message.starts_with(expected), "{message}");
    }
    let project = json!({"library":{"components":{"card":{"nodes":[
            {"kind":"group","children":[rect, {"kind":"rectangle","repeat":0}]}]}}},
        "sequence":[{"duration":1,"nodes":[rect]},{"duration":1,"nodes":[rect, {"use":"card"}]}]});
    let message = rejection(project, Path::new("."));
    assert!(
        message
            .starts_with("sequence[1].nodes[1].children[0].children[1]: repeat must be at least 1"),
        "{message}"
    );
}

#[test]
fn cli_check_and_render_reject_a_late_failure_before_drawing() {
    let dir = common::scratch("late");
    let scene = document(json!([{"kind":"rectangle","opacity":"=time"}]));
    fs::write(dir.0.join("scene.json"), scene.to_string()).unwrap();
    let run = |args: &[&str]| {
        let result = common::cli().current_dir(&dir.0).args(args).output().unwrap();
        let text = if result.status.success() { result.stdout } else { result.stderr };
        let value: Value = serde_json::from_slice(&text).unwrap();
        (result.status.success(), value)
    };
    let expected = "nodes[0]: frame 11: invalid opacity value 1.1 at 1.1s";
    assert_eq!(run(&["check", "scene.json"]), (false, json!({"ok":false,"error":expected})));
    assert_eq!(
        run(&["render", "scene.json", "out.mp4"]),
        (false, json!({"ok":false,"error":expected}))
    );
    assert!(!dir.0.join("out.mp4").exists());
    // A still tests time 0 and the frame it draws.
    assert!(run(&["frame", "scene.json", "10", "ten.png"]).0);
    let (ok, late) = run(&["frame", "scene.json", "11", "eleven.png"]);
    assert!(!ok && late["error"].as_str().unwrap().contains("invalid opacity value 1.1"));
}

#[test]
fn authored_formulas_keep_the_field_and_node_in_errors() {
    for (vars, source) in [
        (json!({"a":"=twice(3)"}), "=a+twice(5)+oops"),
        (json!({}), "=twice(3,4)"),
        (json!({}), "=twice(3)2"),
        (json!({}), "=1;@0+twice(2)"),
    ] {
        let mut node = json!({"kind":"rectangle","x":source});
        if vars != json!({}) {
            node["vars"] = vars;
        }
        let mut doc = document(json!([{"kind":"group","children":[{"kind":"ellipse"},node]}]));
        doc["library"] = json!({"functions":{"twice":{"args":["v"],"body":"v*2"}}});
        let msg = rejection(doc, Path::new("."));
        assert!(
            msg.contains("nodes[0].children[1]") && msg.contains(source) && msg.contains("x:"),
            "{msg}"
        );
        if !source.contains('@') {
            assert!(!msg.contains('@'), "{msg}");
        }
    }
}

#[test]
fn reserve_numeric_color_and_path_builtins_even_at_other_arities() {
    for name in
        ["lerp", "clamp", "random", "map", "pointX", "ik2X", "nearestU", "distanceToPath", "hsl"]
    {
        let mut doc = document(json!([]));
        doc["library"] = json!({"functions":{(name):{"args":["a","b"],"body":"a+b"}}});
        let msg = rejection(doc, Path::new("."));
        assert!(msg.contains("reserved") && msg.contains(name), "{msg}");
    }
}

#[test]
fn expanded_programs_have_separate_limits_and_round_trip_as_core() {
    let base = Path::new(".");
    let mut doc = document(
        json!([{"kind":"ellipse","x":"=wide(1)+wide(2)+wide(3)+wide(4)+wide(5)+wide(6)+wide(7)"}]),
    );
    let body = format!("v{}", "+0.00000000000000000000".repeat(10));
    doc["library"] = json!({"functions":{"wide":{"args":["v"],"body":body}}});
    let core = compile(doc.clone(), base).unwrap().json;
    assert!(core["nodes"][0]["x"].as_str().unwrap().len() > 1024);
    let replay = compile(core, base).unwrap().scene;
    assert_eq!(replay.nodes[0].x.at(0.), 28.);
    doc["nodes"][0]["x"] = json!(format!("=wide(1){}", " ".repeat(1024)));
    assert!(rejection(doc, base).contains("limit 1024"));
}

#[test]
fn caller_scope_is_captured_only_for_typed_component_inputs() {
    let base = Path::new(".");
    let mut doc = document(json!([{"use":"label","vars":{"big":"=baseSize*2","baseSize":5},
        "props":{"s":"=big+twice(2)","ink":"=hsl(big,50,50)","title":"=big"}}]));
    doc["library"] = json!({"functions":{"twice":{"args":["x"],"body":"2*x"}},
        "components":{"label":{"nodes":[{"kind":"text","text":"${title}","vars":{"big":80},"font_size":"${s}","fill":"${ink}","y":"=big"}]}}});
    let result = compile(doc, base).unwrap();
    let child = &result.scene.nodes[0].children[0];
    assert_eq!(child.font_size.at(0.), 14.);
    assert_eq!(child.y.at(0.), 80.);
    assert_eq!(child.text.as_deref(), Some("=big"));
}

#[test]
fn parser_binds_only_value_tokens_and_prunes_unused_arguments() {
    let base = Path::new(".");
    let mut doc = document(json!([
        {"kind":"path","id":"track","path":"M0 4H32"},
        {"kind":"rectangle","vars":{"track":3,"centerX":4,"e3":8},
        "x":"=keep(pointX(track,0.5)+track.centerX+track+centerX+1e3,absent.left)",
        "y":"=pick(keep(1,1/0),pick(2,3))","fill":[{"time":0,"value":"=hsl(pick(10,20),70,55)"}]},
        {"kind":"text","text":"=pick(2)","id":"=pick(1)","font":"=pick(4)"}
    ]));
    doc["library"] = json!({"functions":{"keep":{"args":["v","unused"],"body":"v"},"pick":{"args":["a","b"],"body":"10*a+b"}}});
    let result = compile(doc, base).unwrap();
    assert_eq!(result.scene.nodes[1].y.at(0.), 33.);
    assert!(!result.json["nodes"][1]["x"].as_str().unwrap().contains("absent"));
    assert_eq!(result.json["nodes"][2]["text"], "=pick(2)");
    result.scene.validate_frames(base).unwrap();
}

#[test]
fn component_props_keep_the_callers_repeat_in_whole_and_embedded_slots() {
    let base = Path::new(".");
    let mut doc = document(json!([
        {"use":"squares","repeat":2,"vars":{"big":"=10+index"},"props":{"s":"=big"}},
        {"kind":"group","repeat":2,"children":[
            {"use":"squares","props":{"s":"=size(10)+time"}}
        ]}
    ]));
    doc["library"] = json!({
        "functions":{"size":{"args":["x"],"body":"x+index+count"}},
        "components":{"squares":{"nodes":[
            {"kind":"rectangle","repeat":3,"width":"${s}","height":"=${s}*2",
             "x":"=index*12","y":"=count+${s}-10"},
            {"kind":"text","text":"literal ${s}"}
        ]}}
    });
    let result = compile(doc, base).unwrap();
    result.scene.validate_frames(base).unwrap();
    for (i, group) in result.json["nodes"].as_array().unwrap().iter().enumerate() {
        let children = if i < 2 { &group["children"] } else { &group["children"][0]["children"] };
        let expected = [10., 11., 12., 13.][i];
        for (j, node) in children.as_array().unwrap()[..3].iter().enumerate() {
            assert_eq!(node["instance"], json!([j, 3]));
            assert_eq!(node["x"], "=index*12");
            for (key, k) in [("width", 1.), ("height", 2.)] {
                let track: rayroll::scene::Value =
                    serde_json::from_value(node[key].clone()).unwrap();
                assert_eq!(track.at(0.), expected * k);
                assert_eq!(track.at(1.), (expected + f32::from(i >= 2)) * k);
            }
        }
        if i < 2 {
            assert_eq!(children[3]["text"], "literal =big");
        }
    }
    let mut renderer = Renderer::new(&result.scene, base).unwrap();
    let frame = renderer.frame(0).unwrap();
    for x in [0, 12, 24] {
        assert_eq!(pixel(frame, x, 10), [255; 3]);
    }
}

#[test]
fn internal_programs_require_core_input_regardless_of_library() {
    let base = Path::new(".");
    let source = "=time+1;@0*@0";
    let nodes = json!([{"kind":"ellipse","x":source}]);
    for library in
        [Value::Null, json!({}), json!({"functions":{"twice":{"args":["x"],"body":"2*x"}}})]
    {
        let mut doc = document(nodes.clone());
        if !library.is_null() {
            doc["library"] = library;
        }
        let msg = rejection(doc, base);
        for part in ["nodes[0]", "x:", source, "reserved Core binding syntax"] {
            assert!(msg.contains(part), "{msg}");
        }
    }
    let mut doc = document(nodes);
    doc["compiled"] = json!(true);
    assert_eq!(checked(doc, base).unwrap().nodes[0].x.at(1.), 4.);
    let text = document(json!([{"kind":"text","text":source}]));
    assert_eq!(compile(text, base).unwrap().scene.nodes[0].text.as_deref(), Some(source));
    // A placeholder is a formula too, with or without a library. Other text is free.
    for library in [Value::Null, json!({})] {
        let mut doc = document(json!([{"kind":"text","text":"a; b@c {=time*2;@0+1}"}]));
        if !library.is_null() {
            doc["library"] = library;
        }
        assert!(rejection(doc, base).contains("reserved Core binding syntax"));
    }
    // A scene without nodes is valid. One that is not an object gets a JSON error.
    assert!(common::stdin("check", br#"{"duration":1}"#).status.success());
    for bad in ["[]", "3"] {
        let out = common::stdin("check", bad.as_bytes());
        let error: Value = serde_json::from_slice(&out.stderr).expect("a JSON error");
        assert_eq!(error["ok"], false);
    }
    let free = document(json!([{"kind":"text","text":"a; b@c {=time*2}"}]));
    assert!(compile(free, base).is_ok());
    let mut color = document(json!([]));
    color["background"] = json!("=hsl(time;@0,50,40)");
    assert!(rejection(color, base).contains("reserved Core binding syntax"));
}

#[test]
fn emitted_programs_round_trip_through_the_cli() {
    let nodes = json!([{"kind":"ellipse","vars":{"a":"=time+1"},"x":"=a*a"}]);
    for doc in [document(nodes.clone()), json!({"sequence":[{"duration":2,"nodes":nodes}]})] {
        let compiled = common::stdin("compile", doc.to_string().as_bytes());
        assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
        let raw: Value = serde_json::from_slice(&compiled.stdout).unwrap();
        assert_eq!(raw["compiled"], true);
        assert!(raw.to_string().contains(";@0*@0"));
        let replay = common::stdin("check", &compiled.stdout);
        assert!(replay.status.success(), "{}", String::from_utf8_lossy(&replay.stderr));
    }
}

#[test]
fn compiled_simulate_scenes_load_again_and_stale_keys_still_fail() {
    let nodes = json!([{"kind":"rectangle","width":20,"height":20,"y":"=y",
        "simulate":{"state":{"y":0,"vy":0},"step":{"vy":"=vy+900*dt","y":"=y+vy*dt"}}}]);
    let compiled = common::stdin("compile", document(nodes).to_string().as_bytes());
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let replay = common::stdin("check", &compiled.stdout);
    assert!(replay.status.success(), "{}", String::from_utf8_lossy(&replay.stderr));
    let again = common::stdin("compile", &compiled.stdout);
    assert_eq!(again.stdout, compiled.stdout);
    let mut stale: Value = serde_json::from_slice(&compiled.stdout).unwrap();
    stale["nodes"][0]["vars"] = json!({});
    assert!(!common::stdin("check", stale.to_string().as_bytes()).status.success());
}

#[test]
fn curve_variable_errors_trace_the_declaring_local() {
    let base = Path::new(".");
    let vars = json!({"a":"=u","b":"=2*a"});
    for source in ["=a", "=b"] {
        let doc = document(json!([{"kind":"ellipse","vars":vars,"x":source}]));
        let msg = rejection(doc, base);
        assert!(
            msg.contains("nodes[0]")
                && msg.contains("vars.a: =u")
                && msg.contains("unknown variable \"u\""),
            "{msg}"
        );
    }
    let mut curve = json!({"kind":"curve","vars":vars,"curve":{"samples":3,"x":"=b","y":"=u*10"}});
    checked(document(json!([curve])), base).unwrap();
    curve["x"] = json!("=b");
    assert!(rejection(document(json!([curve])), base).contains("vars.a: =u"));
}
