pub mod common;
use rayroll::{Renderer, Scene, director::compile};
use serde_json::{Value, json};
use std::path::Path;

fn document(nodes: Value) -> Value {
    json!({"width":64,"height":64,"fps":20,"duration":2,"nodes":nodes})
}
// What the check command runs before it reports success.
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
fn x0(nodes: &[Value], i: usize) -> f32 {
    serde_json::from_value::<rayroll::scene::Value>(nodes[i]["x"].clone()).unwrap().at(0.)
}

#[test]
fn split_text_expands_like_repeat_and_flows_in_a_row() {
    let doc = document(json!([{"kind":"group","layout":"row","children":[
        {"kind":"text","id":"t","split":"letters","text":"a b","stagger":0.25,"font_size":20,
         "fill":"=hsl(nth(index,0,120,240),100,50)"}]}]));
    let json = compile(doc.clone(), Path::new(".")).unwrap().json;
    let pieces = json["nodes"][0]["children"].as_array().unwrap();
    assert_eq!(pieces.len(), 3);
    for (j, (text, start)) in [("a", 0.), ("\u{a0}", 0.25), ("b", 0.5)].into_iter().enumerate() {
        assert_eq!(pieces[j]["text"], text);
        assert_eq!(pieces[j]["instance"], json!([j, 3]));
        assert_eq!(pieces[j]["id"], format!("1:{j}.t"));
        assert_eq!(pieces[j]["start"].as_f64().unwrap_or(0.), start);
    }
    // Pieces follow the text order, and the no-break space keeps a visible gap.
    let frame = &frames(doc, &[30])[0];
    let columns = |channel: usize| {
        (0..64 * 64)
            .filter(|i| frame[4 * i + channel] > 200 && frame[4 * i + (channel + 1) % 3] < 80)
            .map(|i| i % 64)
            .collect::<Vec<_>>()
    };
    let (red, blue) = (columns(0), columns(2));
    assert!(!red.is_empty() && !blue.is_empty());
    assert!(red.iter().max().unwrap() + 3 < *blue.iter().min().unwrap(), "{red:?} {blue:?}");

    let words = document(json!([{"kind":"group","layout":"row","gap":6,"children":[
        {"kind":"text","split":"words","text":"  one\ttwo  three ","x":"=index"}]}]));
    let json = compile(words, Path::new(".")).unwrap().json;
    let pieces = json["nodes"][0]["children"].as_array().unwrap();
    let texts: Vec<_> = pieces.iter().map(|p| p["text"].as_str().unwrap()).collect();
    assert_eq!(texts, ["one", "two", "three"]);
    assert_eq!(pieces[2]["instance"], json!([2, 3]));
}

#[test]
fn split_rejects_other_nodes_modes_and_repeat() {
    for (node, expected) in [
        (
            json!({"kind":"text","text":"ab","split":"letters","repeat":2}),
            "split cannot combine with repeat",
        ),
        (json!({"kind":"rectangle","text":"ab","split":"words"}), "split requires a text node"),
        (json!({"kind":"text","text":"ab","split":"glyphs"}), "not \"glyphs\""),
        (
            json!({"kind":"text","text":"  ","split":"words"}),
            "split needs visible text, found \"  \"",
        ),
        (json!({"kind":"text","text":"n {=time}","split":"words"}), "\"n {=time}\""),
    ] {
        let msg = rejection(document(json!([{"kind":"group","children":[node]}])));
        assert!(msg.contains("nodes[0].children[0]") && msg.contains(expected), "{msg}");
    }
}

#[test]
fn nth_picks_from_long_lists_through_vars_and_functions() {
    let months: Vec<String> = (0..12).map(|m| (m * 10).to_string()).collect();
    let months = months.join(",");
    let mut doc = document(json!([
        {"kind":"rectangle","x":format!("=nth(11,{months})")},
        {"kind":"rectangle","x":"=nth(1.9,5,6,7)"},
        {"kind":"rectangle","vars":{"i":2},"x":"=nth(i,1,2,month(i))"},
        {"kind":"rectangle","x":"=nth(0,4,1/0)"}
    ]));
    doc["library"] =
        json!({"functions":{"month":{"args":["m"],"body":format!("nth(m,{months})")}}});
    let json = compile(doc, Path::new(".")).unwrap().json;
    let nodes = json["nodes"].as_array().unwrap();
    // Only the chosen value is evaluated.
    assert_eq!([0, 1, 2, 3].map(|i| x0(nodes, i)), [110., 6., 20., 4.]);

    for (x, expected) in [
        ("=nth(3,1,2,3)", "invalid x value NaN at 0s"),
        ("=nth(0-1,1,2)", "invalid x value NaN at 0s"),
        ("=nth(time*10,1,2)", "frame 4: invalid x value NaN at 0.2s"),
        ("=nth(1)", "unknown function or wrong argument count: nth(1 arguments)"),
    ] {
        let msg = rejection(document(json!([{"kind":"rectangle","x":x}])));
        assert!(msg.contains("nodes[0]") && msg.contains(expected), "{msg}");
    }
    let mut doc = document(json!([]));
    doc["library"] = json!({"functions":{"nth":{"args":["x"],"body":"x"}}});
    assert!(rejection(doc).contains("reserved function nth"));
}

#[test]
fn placeholders_render_like_the_equivalent_literal_text() {
    let text = |s: &str| document(json!([{"kind":"text","text":s,"font_size":14,"y":20}]));
    let mut computed =
        document(json!([{"kind":"text","font_size":14,"y":20,"vars":{"v":"=time*10"},
        "text":"{=2.5} {=-0.2} {=PI:3} {=twice(v):1}|{=nth(index,7,8)}"}]));
    computed["library"] = json!({"functions":{"twice":{"args":["x"],"body":"2*x"}}});
    // One renderer must rebuild its cached paragraph when the string changes.
    let shown = frames(computed, &[0, 5, 1]);
    for (frame, literal) in
        shown.iter().zip(["3 0 3.142 0.0|7", "3 0 3.142 5.0|7", "3 0 3.142 1.0|7"])
    {
        assert!(frame == &frames(text(literal), &[0])[0], "{literal}");
    }
    assert!(shown[0] != shown[1]);
    // Text without placeholders keeps its source, braces included.
    let plain = "{a} =b {=";
    let scene = compile(text(&plain[..7]), Path::new(".")).unwrap().scene;
    assert_eq!(scene.nodes[0].text.as_deref(), Some(&plain[..7]));
    assert!(rejection(text(plain)).contains("text: unclosed placeholder in \"{a} =b {=\""));
}

#[test]
fn placeholder_errors_name_the_node_field_and_frame() {
    for (text, expected) in [
        ("n {=1/(time-1)}", "nodes[0]: frame 20: invalid text value NaN at 1s"),
        ("n {=sqrt(0-1)}", "nodes[0]: invalid text value NaN at 0s"),
        ("n {=foo(1)}", "nodes[0]: text: invalid expression \"=foo(1)\""),
        ("n {=time:7}", "nodes[0]: text: placeholder \"{=time:7}\" needs decimals from 0 to 6"),
        ("n {=time:}", "placeholder \"{=time:}\""),
        ("n {=dot.left}", "nodes[0]: text: spatial references"),
    ] {
        let msg = rejection(document(json!([{"kind":"text","text":text}])));
        assert!(msg.contains(expected), "{msg}");
    }
    let msg = rejection(document(json!([{"kind":"text","vars":{"a":1},"text":"{=a+b}"}])));
    assert!(msg.contains("nodes[0]: text: invalid expression \"=a+b\""), "{msg}");
}

#[test]
fn formula_props_reach_text_placeholders_with_the_callers_variables() {
    let mut doc = document(json!([
        {"use":"stat","repeat":2,"vars":{"big":"=4+index"},"props":{"s":"=big*progress"}},
        {"use":"stat","props":{"s":7}}
    ]));
    doc["library"] = json!({"components":{"stat":{"props":{"s":1},"nodes":[
        {"kind":"group","children":[{"kind":"text","text":"v={=${s}:1}"}]},
        {"kind":"text","text":"plain ${s}"}
    ]}}});
    let core = compile(doc.clone(), Path::new(".")).unwrap().json;
    let text = |i: usize| core["nodes"][i]["children"][0]["children"][0]["text"].clone();
    assert_eq!(text(0), "v={=((4+(0))*progress):1}");
    assert_eq!(text(1), "v={=((4+(1))*progress):1}");
    assert_eq!(text(2), "v={=7:1}");
    assert_eq!(core["nodes"][0]["children"][1]["text"], "plain =big*progress");
    checked(doc).unwrap();
}

// Floor 25 at 200 px/s² lands at 0.5 s with 100 px/s. Restitution 0.5 gives
// flights of 0.5, 0.25, 0.125 s and so on, so the bounces settle at 1.5 s.
fn bouncing(child: Value) -> Value {
    document(json!([{"kind":"group","width":64,"height":4,
        "ballistic":{"acceleration":[0,200],"floor":25,"restitution":0.5},"children":[child]}]))
}
fn white_columns(frame: &[u8]) -> usize {
    (0..64).filter(|x| (0..64).any(|y| frame[4 * (64 * y + x)] > 128)).count()
}

#[test]
fn bounce_time_counts_from_the_latest_floor_contact() {
    let width = "=clamp(30+40*bounceTime,0,64)";
    // Frames 5, 15, 22, 30 and 35 are 0.25 s before contact, then 0.25, 0.1, 0 and 0.25 s after.
    let expected = [20, 40, 34, 30, 40];
    for child in [
        json!({"kind":"rectangle","height":4,"width":width}),
        // A later child reads the same contact clock with its own local time.
        json!({"kind":"group","start":0.2,"children":[{"kind":"rectangle","height":4,"width":width}]}),
    ] {
        let doc = bouncing(child);
        for (frame, w) in [30, 5, 35, 22, 15].iter().zip([30, 20, 40, 34, 40]) {
            // Every frame renders alone with the same result as in sequence.
            assert_eq!(white_columns(&frames(doc.clone(), &[*frame])[0]), w);
        }
        let sequence = frames(doc, &[5, 15, 22, 30, 35]);
        assert_eq!(sequence.iter().map(|f| white_columns(f)).collect::<Vec<_>>(), expected);
    }
}

#[test]
fn bounce_time_requires_a_floor_in_scope_and_is_checked_per_frame() {
    let message =
        "bounceTime in \"=bounceTime\" requires ballistic.floor on this node or an ancestor";
    for (doc, at) in [
        (document(json!([{"kind":"rectangle","x":"=bounceTime"}])), "nodes[0]: x: "),
        (
            document(
                json!([{"kind":"rectangle","ballistic":{"acceleration":[0,800]},"y":"=bounceTime"}]),
            ),
            "nodes[0]: y: ",
        ),
        (
            document(json!([{"kind":"group","children":[{"kind":"curve",
                "curve":{"samples":2,"x":"=bounceTime","y":"=u"}}]}])),
            "nodes[0]: children[0]: ",
        ),
    ] {
        let msg = rejection(doc);
        assert!(msg.contains(&format!("{at}{message}")), "{msg}");
    }
    let msg = rejection(document(json!([{"kind":"rectangle","fill":"=hsl(bounceTime,50,50)"}])));
    assert!(msg.contains("fill: bounceTime requires ballistic.floor"), "{msg}");
    // Values that read bounceTime are sampled on every drawn frame.
    let msg = rejection(bouncing(json!({"kind":"rectangle","opacity":"=clamp(1+bounceTime,0,2)"})));
    assert!(msg.contains("children[0]: frame 11: invalid opacity value 1.05"), "{msg}");
}

fn white_rows(frame: &[u8]) -> Vec<usize> {
    (0..64).filter(|y| (0..64).any(|x| frame[4 * (64 * y + x)] > 128)).collect()
}

#[test]
fn simulate_steps_state_and_any_frame_renders_alone() {
    // 120 ticks a second add 20 px/s, so the width is 10 + 20 * time on whole ticks.
    let doc = document(json!([{"kind":"rectangle","height":4,"width":"=w",
        "simulate":{"state":{"w":"=10+index","hold":3},"step":{"w":"=w+20*dt"}}}]));
    let core = compile(doc.clone(), Path::new(".")).unwrap().json;
    assert_eq!(core["nodes"][0]["width"], "=s1;@0");
    assert_eq!(core["nodes"][0]["simulate"]["step"]["w"], "=s1;@0+20*dt");
    for (frame, w) in [(30, 40), (5, 15), (35, 45), (0, 10)] {
        assert_eq!(white_columns(&frames(doc.clone(), &[frame])[0]), w);
    }
    // A backward seek replays from the start.
    let sequence = frames(doc, &[30, 5, 35]);
    assert_eq!(sequence.iter().map(|f| white_columns(f)).collect::<Vec<_>>(), [40, 15, 45]);
}

#[test]
fn simulate_rules_read_a_still_sibling_path() {
    let doc = document(json!([
        {"kind":"path","id":"ground","path":"M0 40 L64 40","fill":"#00000000","width":64,"height":64},
        {"kind":"rectangle","width":4,"height":4,"x":30,"y":"=py",
         "vars":{"hit":"=clamp(ceil(py+4-pointY(ground,0.5)),0,1)"},
         "simulate":{"state":{"py":0,"vy":0},
            "step":{"vy":"=nth(hit,vy+400*dt,0-0.5*abs(vy))","py":"=py+vy*dt"}}}
    ]));
    let all: Vec<u32> = (0..40).collect();
    let lowest: Vec<usize> =
        frames(doc, &all).iter().map(|f| *white_rows(f).last().unwrap()).collect();
    assert!(lowest.iter().all(|&y| y <= 42), "{lowest:?}");
    assert!(lowest.iter().any(|&y| y >= 38), "{lowest:?}");
    assert!(lowest[30..].iter().all(|&y| y >= 30), "{lowest:?}");
}

#[test]
fn simulate_errors_name_the_state() {
    let sim = |s: Value| document(json!([{"kind":"rectangle","width":4,"height":4,"simulate":s}]));
    for (s, expected) in [
        (json!({"state":{"a":0},"step":{"b":"=1"}}), "simulate.step.b has no state"),
        (json!({"state":{}}), "simulate supports 1 to 8 states"),
        (json!({"state":{"a":"=sqrt(0-1)"}}), "simulate.state.a is invalid"),
        (json!({"state":{"time":0}}), "reserved state time"),
    ] {
        let msg = rejection(sim(s));
        assert!(msg.contains(expected), "{msg}");
    }
    let doc = document(json!([{"kind":"rectangle","id":"p","width":4,"height":4,
        "vars":{"a":1},"simulate":{"state":{"a":0}}}]));
    assert!(rejection(doc).contains("state a is also a var"));
    // check steps every frame, so a rule that fails mid-run is found before rendering.
    let msg = rejection(sim(json!({"state":{"a":0},"step":{"a":"=1/(0.5-time)"}})));
    assert!(
        msg.contains("frame 11: node 0 (unnamed): simulate.step.a is invalid at 0.5s"),
        "{msg}"
    );
}
