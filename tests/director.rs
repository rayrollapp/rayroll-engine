use serde_json::{Value, json};
pub mod common;
use std::{fs, path::Path};
use velora::{Renderer, Scene, director::compile};

#[test]
fn templates_compile_to_reusable_core_scenes() {
    let input = json!({
        "width":320,"height":180,"fps":30,
        "library":"library/default.json",
        "params":{"title_size":32,"title":"First"},
        "sequence":[{"template":"title"},{"template":"title","params":{"title":"Next"},"transition":"dissolve"}]
    });
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let result = compile(input, base).unwrap();
    assert_eq!(result.scene.frames(), 108);
    assert_eq!(result.inspect()["timeline"][1]["start"], 1.6);
    let children = &result.json["nodes"][1]["children"][1]["children"];
    assert_eq!(children[0]["text"], "Next");
    assert_eq!(children[0]["id"], "1.title");
    assert_eq!(children[0]["font_size"], 32);
    assert_eq!(children[1]["start"], 0.12);
    assert_eq!(children[1]["tilt_y"][0]["value"], -32.);
    let raw: Scene = serde_json::from_value(result.json).unwrap();
    let mut renderer = Renderer::new(&raw, base).unwrap();
    for index in [0, 15, 48, 51, 107] {
        assert_eq!(renderer.frame(index).unwrap().len(), 320 * 180 * 4);
    }
}

#[test]
fn catalog_paths_and_audio_are_local_to_their_declarations() {
    let dir = common::scratch("library");
    let lib = dir.0.join("lib");
    fs::create_dir(&lib).unwrap();
    fs::write(
        lib.join("logo.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#,
    )
    .unwrap();
    fs::write(dir.0.join("sound.wav"), []).unwrap();
    fs::write(
        lib.join("assets.json"),
        json!({"assets":{"logo":{"kind":"svg","src":"logo.svg","metadata":{"key":42}}}})
            .to_string(),
    )
    .unwrap();
    let doc = json!({"library":"lib/assets.json","assets":{"music":{"kind":"audio","src":"sound.wav"}},
        "sequence":[{"duration":1},{"duration":2,"nodes":[{"kind":"svg","asset":"logo"}],
        "audio":[{"asset":"music","start":0.5,"duration":10}]}]});
    let result = compile(doc, &dir.0).unwrap();
    assert_eq!(result.inspect()["assets"]["logo"]["metadata"]["key"], 42);
    let track = &result.scene.audio[0];
    assert_eq!((track.start, track.duration), (1.5, Some(1.5)));
    assert!(Path::new(&track.src).is_absolute());
    result.scene.validate(Path::new(".")).unwrap();
}
