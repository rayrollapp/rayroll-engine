# rayroll-engine

rayroll-engine renders local JSON scenes with Rust, Skia, Taffy and FFmpeg. Run commands from this directory with stable Rust and Cargo. FFmpeg needs libx264 and AAC. Set `VELORA_FFMPEG` to the executable if it is outside PATH. Keep machine-specific paths in the ignored `.cargo/config.toml`.

On macOS, rayroll-engine uses Metal by default and shares MP4 frames with VideoToolbox. Read the CLI result’s `backend` field to see the active path. Set `VELORA_BACKEND=metal` to require hardware or `VELORA_BACKEND=cpu` for software. The default `auto` allows CPU fallback. The Apple bridge in `src/apple.m` needs the macOS SDK. Run the integration suite with both backend settings when changing `src/metal.rs` or the bridge.

## Design principles

rayroll-engine is a small, programmable visual engine. Maximize what authors can express with a few clear instructions while keeping rendering efficient and deterministic.

- Before adding a feature, identify the repeated work it removes and how it helps across different kinds of scenes. Prefer the smallest primitive that composes with existing features.
- Prioritize mathematical geometry construction, spatial relationships and deformation. For example, let authors sample a curve to place both leaf veins and river highlights.
- Give authors tools to define and reuse their own content through functions, parameters, components and references. Keep asset collections, artistic themes, ready-made UI widgets and object-specific behaviors outside the engine.
- Judge improvements by the instructions an author can eliminate at comparable visual quality. Include custom generators and libraries in that assessment.

## Procedural authoring

For rayroll-engine scenes, animations, templates and size optimizations, use `$rayroll-engine`. If the skill is unavailable in your client, read [SKILL.md](.agents/skills/rayroll-engine/SKILL.md) directly. The [math reference](.agents/skills/rayroll-engine/references/math.md) lists every expression function and shows how to combine geometry, motion and physics.

- Choose the visual style, environment, lighting and color palette independently for each project, based on the subject, narrative and emotional intent. Technical examples demonstrate engine capabilities only and carry no artistic preference. Avoid carrying over aesthetic choices from previous projects unless requested.
- Keep distinctive silhouettes, poses, material layers and timing intentional. Describe repeated detail once with `repeat`, stable seeds and per-copy variation.
- Use external scripts as needed to author, assemble and serialize compact scene definitions, especially for long productions. Scripts can assemble distinct shots, import timestamps and populate templates with unique content.
- Keep procedural repetition, mathematical geometry, variation, animation and physics in rayroll-engine. Do not use scripts to expand behavior the engine can express natively into individual nodes or baked keyframes.
- Minimize authoring effort and generated JSON complexity while preserving visual quality. Evaluate both the resulting scene and any supporting generators. Doubling a particle count should change one number. Adding a narrated section may add a shot.
- If a necessary behavior cannot be expressed natively, identify the missing engine capability before introducing an external workaround.
- Reuse `vars` for local calculations, `library.functions` for formulas, components for groups and sibling references for shared geometry. Check the existing primitives before proposing new engine code.
- Preserve composition, detail density, resolution, frame rate and motion continuity when reducing size. If exact placement matters, keep authored values. A new seed changes the scene. A size target applies only when requested.
- Validate the authored scene. `check` tests scene validity. For a requested video, inspect the resulting motion around transitions and contact frames before judging visual quality.

## Author a scene

- Get the current JSON Schema with `cargo run --quiet --locked -- schema`. Generate only fields it accepts.
- Validate with `cargo run --quiet --locked -- check scene.json`. Use `-` for stdin. Paths resolve from the scene file's parent or the working directory for stdin. Validation checks timing, assets and structure. Media stream decoding happens at render time.
- For a requested still use `cargo run --quiet --locked -- frame scene.json 0 still.png`. For a requested video use `cargo run --quiet --locked -- render scene.json out.mp4`. Use a new output path. Never render a preview or an export just to edit a template.
- Each command writes one JSON value to stdout on success. On failure read the JSON error on stderr and check the nonzero exit status.

```json
{
  "width": 640, "height": 360, "fps": 30, "duration": 2,
  "background": "#FFF4DE",
  "nodes": [
    {
      "kind": "ellipse", "id": "dot", "fill": "#00786B",
      "width": 48, "height": 48, "y": 156,
      "x": [{"time": 0, "value": 40, "easing": "ease_in_out"}, {"time": 1.5, "value": 552}]
    }
  ]
}
```

Use pixels, seconds, clockwise degrees and #RRGGBB or #RRGGBBAA. Frames are zero-based. A node starts relative to its parent and disappears at its end. Keyframe times are local to the node. Easing belongs to the outgoing interval. Later siblings paint on top.

Only groups contain children. Free layout uses top-left offsets. In row and column layouts offsets apply after layout. Specify sizes for flex children. Unspecified dimensions fill the parent content area except for measured text. Paths use local SVG path coordinates. Shape gradients and strokes apply to rectangles, ellipses and paths. Media fills its box. Video holds the last decoded frame. Add sound explicitly in the scene audio array, including sound from a video. Font availability affects text metrics.

## Animate SVG and paths

- For [rigs, attachments, mesh and poses](.agents/skills/rayroll-engine/references/math.md#svg-rigs-and-poses), put a `rig` on an SVG in root SVG coordinates or on a group in local pixels, parent bones first. Bind an SVG element or a group child with `attach` (`bone`, `at`, `weight`, `orient`), or deform an SVG path with `mesh.pins`. Share pose clips through `library.poses` and start them with `rig.poses.layers`. A bone's `prefer` angle picks the elbow side of a chain without `bend` and shapes longer chains. On an IK chain, `angle` holds the tip bone's direction, `outer: true` reads the target in parent coordinates so two characters can share one formula, and `strict: true` fails when the tip misses and names the cause. `boneX(id, bone)` and `boneY(id, bone)`, with an optional rig point `px, py`, read a sibling's posed bone in parent coordinates in x, y, rotation, size and IK targets.
- `order` repaints a node among its siblings, higher later. On an SVG element, a positive `order` moves it in front of the whole SVG and a negative one behind it. Add `relative_to: "#torso"` to place it just above or just below that element instead.

- Give an SVG node an `elements` array. Each entry uses one literal `target` such as `"#wheel"`. Only targeted IDs need to be unique. Animate `x`, `y`, `rotation`, `scale` or `opacity` with constants or node-local keyframes. Use `pivot: [x, y]` in the element's local SVG units. Original transforms and parent motion are preserved. Opacity multiplies the authored value.
- A `motion_path` takes SVG path data in `path`, a `progress` track from 0 to 1 by distance and optional `orient: true` to follow the tangent. A node's anchor follows coordinates relative to its layout origin. A native path with omitted dimensions uses its original drawing bounds on those axes. An SVG element's pivot follows coordinates in its parent SVG space. Motion routes require positive length.
- On native paths and SVG path elements, `reveal` is a 0–1 track for visible length. Use an unfilled stroke for line drawing. `morph` takes destination path data in `to` and a 0–1 `progress` track. Both paths need matching verbs and conic weights. `morph.also` lists further targets whose offsets add. `deform` on a node that is not a path bends its picture on a grid.
- Animated artwork accepts UTF-8, UTF-16 with a byte order mark and XML-declared ISO-8859-1. Prefer UTF-8 with declared namespace prefixes and no custom entities. Static files retain Skia's native parser fallback. Keep coordinates, geometry sizes, scales, pivots and path control points within ±16,777,216 (the exact integer limit of 32-bit floats).
- Compatibility change: SVG2 `href` references such as `<use href="#tile"/>` now draw and take precedence over `xlink:href`. Older compositions can show previously invisible content. The 0.90.0 Skia pin protects two unsafe operations in svg.rs. Before any Skia upgrade recheck native handle layout, ID lookup ownership and the SVG path swap against the new source, then run the SVG tests on CPU and Metal.

## Author a sequence

Use `cargo run --quiet --locked -- schema project` or `schema library` for the authoring formats. Existing Core scenes still work. The following project uses the shipped library when saved at the repository root.

```json
{
  "library": "library/default.json",
  "sequence": [
    {"template": "title", "params": {"title": "Opening"}},
    {"template": "title", "params": {"title": "Closing"}, "transition": "dissolve"}
  ]
}
```

- `inspect project.json` reports shot times, overlaps and assets. `compile project.json` emits Core JSON to stdout. Named assets resolve to absolute paths on the compiling machine. Share the authoring files and media for portability. The existing check, frame and render commands accept either format.
- A library may be inline. Asset entries have a kind, src and optional metadata. Paths in catalogs are relative to the file declaring the catalog. Direct src values are relative to the project. Project assets override the library catalog by name. Reference an entry using `"asset": "logo"` instead of src.
- Use `${name}` in template values. Whole slots preserve JSON types. Parameters on a shot override project parameters, which override library tokens. Repeated IDs are scoped by shot index.
- A named motion supplies keyframes or transitions. Avoid explicit properties that the motion already sets. Stagger on a group or shot delays siblings by index times the delay in seconds. A shot transition overlaps the previous shot, with incoming content painted on top. Set a shot background for full-frame dissolves. Shot audio starts locally and ends at the shot boundary.
- Keyframe tilt_x and tilt_y in degrees and z in pixels. Positive z moves toward the viewer. The scene shares focal_distance (default 1200 pixels). Stay clear of the camera plane. Layers retain sibling order unless `order` changes it.

## Compute values and reuse nodes

These fields work in plain scenes and in sequence shots.

- Start numeric expressions with `=`, for example `"x": "=width / 2 + 40 * sin(TAU * time)"`. Use `+ - * / %`, parentheses and scientific notation. Euclidean modulo gives `(-0.5) % 1 = 0.5`. Variables include node-local `time`, `duration`, `progress`, nearest-repeat `index` and `count`, canvas `width` and `height`, `PI` and `TAU`. Under a node with `ballistic.floor`, `bounceTime` gives seconds since the latest floor contact, negative before the first, and children share it. Elsewhere it is invalid. A component caller can pass `"props":{"size":"=big"}` from its own `vars` into `"width":"${size}"` or `"width":"=${size}*2"`. Inside the prop, `index` and `count` refer to the caller’s repeat. The child’s own expression uses its nearest repeat. Time still follows the receiving node’s clock.
- Budget 1,024 bytes per authored numeric expression and 16,384 bytes per compiled numeric program, including bindings. Each statement allows 96 terms and each program up to 96 bindings. A shared reference costs one term. Keep generated binding syntax out of authored JSON.
- Library functions cannot reuse built-in names. When compilation fails, use the reported node, field and original formula to fix the authoring file. Use `compile` to inspect expansion and `check` to validate the result.
- The [function index](.agents/skills/rayroll-engine/references/math.md#expression-functions) covers trig, interpolation, seeded variation, vectors, `ik2X` and `ik2Y`, path sampling, list lookup and color. `nth(i, v0, v1, ...)` picks by floored index within the 96-term limit. An index outside the list is invalid. Trig uses radians. `angle`, `tangentAngle` and rotation use degrees. `noise` and `noise2` use quintic gradient noise and differ from the earlier sine-based implementation.
- A computed value must be finite and stay within the range of a constant on every frame, for example opacity from 0 to 1 and scale of at least 0. Only `reveal` and path `progress` clamp to 0–1. `check` and `render` test every frame and name the first failing node and frame. `frame` tests time 0 and the frame it draws.
- For a nearby point on a sibling path or curve, use `nearestU(id,x,y)` with `pointX` and `pointY`. Use `distanceToPath(id,x,y)` for proximity in parent pixels. Query an open centerline when following the middle of a ribbon.
- For a [timed release](.agents/skills/rayroll-engine/references/math.md#ballistics-and-impacts), use `"release":{"at":0.5,"acceleration":[0,980]}` on a free-layout node with independent `x` and `y` tracks. It inherits incoming velocity unless overridden. Do not combine with `follow`, `motion_path` or `ballistic`. Both `release` and `ballistic` support `on_impact` at a fixed horizontal boundary.
- For motion that depends on the previous frame, use `"simulate":{"state":{"y":0,"vy":0},"step":{"vy":"=vy+900*dt","y":"=y+vy*dt"}}` and read the states by name, for example `"y":"=y"`. See [stepped state](.agents/skills/rayroll-engine/references/math.md#stepped-state). It steps 120 times a second with `dt` as the tick length. Rules read the previous tick and may query sibling paths that hold still. Use up to 8 states and 120 seconds per clip. Children do not see the names. `dt` and `s0` to `s7` are reserved.
- For solid objects that fall, stack and push each other, add `"body":{}` to siblings in free layout and `"body":{"fixed":true}` to walls, floors and path outlines. See [rigid bodies](.agents/skills/rayroll-engine/references/math.md#rigid-bodies). Rapier steps them at 120 Hz and replays from tick zero, so keep clips at or under 120 seconds. A body reads its position, size, rotation, scale, `velocity` and `spin` once when it starts, may vary them by `index`, and collides only with siblings, so put `body` on a component's `use` node. A fixed body with animated `x`, `y` or `rotation` pushes others. `bounce` and `friction` are averaged per contact. `drag` and `rolling` are damping rates that also act in the air. There are no joints yet.
- A spring is `{"from": 0, "to": 1, "spring": {"mass": 1, "stiffness": 200, "damping": 12}}` with optional `velocity` in units per second. It starts at node time 0. Mass and stiffness are positive and damping is not negative. `from` and `to` follow the range of a constant. Overshoot is allowed within the coordinate limit. Scale, sizes, radius and blur stop at 0 and opacity stays within 0–1.
- A color also accepts `=hsl(h, s, l)` with hue in degrees and saturation and lightness from 0 to 100. Each part is an expression. `background`, `fill`, `stroke` and gradient stops take color keyframes such as `[{"time": 0, "value": "#FF0000", "easing": "ease_out"}, {"time": 1, "value": "=hsl(120, 100, 50)"}]`, interpolated in premultiplied linear RGB with linear alpha, then converted back to sRGB. A gradient `angle` is an animated number.
- `repeat` turns one node into siblings that read `index` and `count`. An expanded document holds at most 20,000 nodes. `stagger` on the same node delays each copy by index times the seconds given. Every start must stay inside the parent duration. Children read the index of the nearest repeated ancestor. An inner repeat hides the outer index, so offset an outer repeated group for rows and repeat inside it for columns.
- `"split": "letters"` or `"words"` on a text node makes one text node per piece with `index`, `count`, `stagger` and scoped IDs, like `repeat`. Put it in a row group. Letters keep spaces as no-break spaces. Words drop whitespace, so set the row `gap`. Use words for joined scripts such as Arabic and Urdu and for combining marks. Split cannot combine with `repeat`.
- Text shows a computed number with `{=expr}`, rounded to an integer, or `{=expr:N}` with N decimals from 0 to 6. Placeholders use the node clock, `vars` and library functions, but not sibling geometry.
- `"use": "card"` places a component as a group. Do not add `kind` or `children`. The name is a library `components` entry or a local file such as `card.json` inside the project folder. A component is `{"props": {"size": 20}, "nodes": [...]}`. `props` on the node override those defaults in `${name}` slots. Nesting stops at 32 levels and components cannot recurse. Repeated and component IDs are scoped per copy.
- `mask` takes one node whose alpha clips its layer. It uses the layer's box and clock. Wrap several shapes or a repeat in a group. `blend` is `normal`, `multiply`, `screen`, `overlay`, `add`, `difference` or `destination_in`.

## Maintain the engine

- Keep production code at or below 8,000 lines, including comments, blanks, Objective-C and build.rs. Check with `wc -l build.rs src/*`. Tests belong in tests/.
- The expression compiler fixes have a one-time budget of 100 net new production lines from the 7,993-line baseline. Only those fixes may take the total above 8,000, up to 8,093 lines.
- Rigid body physics in `src/rigid.rs` and its hooks has a one-time budget of 150 lines above 8,000. Only that work may take the total up to 8,150 lines.
- The approved rig, attachment, mesh, pose, ordering and morph work has a one-time allowance of 1,401 net production lines from the 8,149-line baseline, including integration and fixes. The resulting ceiling is 9,550 lines. Unused allowance stays specific to this work.
- Director compiles project JSON into Core scenes using assets.rs and motion.rs. Core owns the scene clock, validation, layout, rendering and encoding. Keep preset and template lookup outside Core. The CLI lives in main.rs.
- Windows and Linux use CPU rendering with FFmpeg. Windows builds use MSVC and the Windows SDK. Debian and Ubuntu builds need g++, pkg-config, libfontconfig1-dev, libfreetype6-dev and a system font such as fonts-dejavu-core. Install FFmpeg with libx264 and AAC and keep it on PATH.
- Preserve frame-indexed time, clip-local decoding and streaming output. Keep the CLI noninteractive. Do not introduce a browser runtime.
- For engine changes run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked`. Media tests use temporary files and require FFmpeg.
