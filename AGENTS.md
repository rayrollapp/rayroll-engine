# rayroll-engine

rayroll-engine renders local JSON scenes with Rust, Skia, Taffy and FFmpeg. Use the installed `rayroll` CLI for authoring. Only engine development requires stable Rust and Cargo. FFmpeg needs libx264 and AAC. Set `RAYROLL_FFMPEG` to the executable if it is outside PATH. Keep machine-specific paths in the ignored `.cargo/config.toml`.

On macOS, rayroll-engine uses Metal by default and shares MP4 frames with VideoToolbox. Read the CLI result’s `backend` field to see the active path. Set `RAYROLL_BACKEND=metal` to require hardware or `RAYROLL_BACKEND=cpu` for software. The default `auto` allows CPU fallback. The Apple bridge in `src/apple.m` needs the macOS SDK. Run the integration suite with both backend settings when changing `src/metal.rs` or the bridge.

## Design principles

rayroll-engine is a small, programmable visual engine. Maximize what authors can express with a few clear instructions while keeping rendering efficient and deterministic.

- Before adding a feature, identify the repeated work it removes and how it helps across different kinds of scenes. Prefer the smallest primitive that composes with existing features.
- Prioritize mathematical geometry construction, spatial relationships and deformation. For example, let authors sample a curve to place both leaf veins and river highlights.
- Give authors tools to define and reuse their own content through functions, parameters, components and references. Keep asset collections, artistic themes, ready-made UI widgets and object-specific behaviors outside the engine.
- Judge improvements by the instructions an author can eliminate at comparable visual quality. Include custom generators and libraries in that assessment.

## Procedural authoring

For rayroll-engine scenes, animation, templates, camera work and size optimization, use `$rayroll-engine`. If unavailable, open [SKILL.md](.agents/skills/rayroll-engine/SKILL.md) directly. Its table routes by task, and it teaches construction from maths instead of one recipe per subject. Keep it that way when adding to it. Work from the brief and supplied assets without relying on local sample projects.

Choose colors and visual style for the brief. Replace the neutral greys in the skill’s snippets. The skill ships without sample scenes, so keep runnable code inside its pages. Use engine expressions, repeats, components and physics for behavior. Scripts may assemble shots and serialize compact sources. Preserve authored placement, seeds, detail, timing and delivery settings during optimization.

The skill lists every field, so write the scene from it without querying the schema. Save a rough version early, then add detail. Validate the rough and the finished scene with `rayroll check scene.json`. When testing local engine changes, use `cargo run --release --quiet --locked -- check scene.json` instead. Use `frame scene.json 0 still.png` or `render scene.json out.mp4` in place of `check` only for requested outputs, always to new paths. Never render a preview or export for a template edit. For requested videos inspect motion at contacts and cuts.

## Maintain the engine

- Keep production code at or below 8,000 lines, including comments, blanks, Objective-C and build.rs. Check with `wc -l build.rs src/*`. Tests belong in tests/.
- The expression compiler fixes have a one-time budget of 100 net new production lines from the 7,993-line baseline. Only those fixes may take the total above 8,000, up to 8,093 lines.
- Rigid body physics in `src/rigid.rs` and its hooks has a one-time budget of 150 lines above 8,000. Only that work may take the total up to 8,150 lines.
- The approved rig, attachment, mesh, pose, ordering and morph work has a one-time allowance of 1,401 net production lines from the 8,149-line baseline, including integration and fixes. The resulting ceiling is 9,550 lines. Unused allowance stays specific to this work.
- Shared curve maths and parallel CPU export have a one-time budget of 73 net production lines.
- Director compiles project JSON into Core scenes using assets.rs and motion.rs. Core owns the scene clock, validation, layout, rendering and encoding. Keep preset and template lookup outside Core. The CLI lives in main.rs.
- Windows and Linux use CPU rendering with FFmpeg. Windows builds use MSVC and the Windows SDK. Debian and Ubuntu builds need g++, pkg-config, libfontconfig1-dev, libfreetype6-dev and a system font such as fonts-dejavu-core. Install FFmpeg with libx264 and AAC and keep it on PATH.
- Preserve frame-indexed time, clip-local decoding and streaming output. Keep the CLI noninteractive. Do not introduce a browser runtime.
- For engine changes run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked`. Media tests use temporary files and require FFmpeg.
- SVG2 `href` references such as `<use href="#tile"/>` now draw and take precedence over `xlink:href`. Older compositions can show previously invisible content. The 0.90.0 Skia pin protects two unsafe operations in svg.rs. Before any Skia upgrade recheck native handle layout, ID lookup ownership and the SVG path swap against the new source, then run the SVG tests on CPU and Metal.
