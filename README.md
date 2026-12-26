# Rayroll Engine

Describe an animation in JSON and render it locally to MP4 or PNG. Rayroll uses Rust, Skia, Taffy and Rapier to draw scenes, lay out text and simulate motion. The command line and the included authoring skill work from the same scene files.

**Developer alpha · 0.1.0-alpha.1** — Scene fields and CLI options may change.

[Watch the physics showcase](examples/showcase.mp4) · [Read the scene](examples/showcase.json) · [Explore the skill](.agents/skills/rayroll-engine/SKILL.md)

## Render your first scene

Install current stable Rust with Cargo and FFmpeg with libx264 and AAC. Put FFmpeg on your PATH or set `RAYROLL_FFMPEG` to its executable path.

| Platform | Build tools |
| --- | --- |
| macOS | Xcode Command Line Tools with the macOS SDK |
| Debian or Ubuntu | `sudo apt install g++ pkg-config libfontconfig1-dev libfreetype6-dev fonts-dejavu-core ffmpeg` |
| Windows | Rust MSVC toolchain, Visual Studio C++ Build Tools and Windows SDK |

From the repository root, validate [hello.json](hello.json), then render a three-second animation. The first build downloads dependencies and may take several minutes.

```sh
cargo run --release --locked -- check hello.json
cargo run --release --locked -- render hello.json hello.mp4
```

Try changing the second keyframe in `nodes[0].x` from 2 seconds to 1. The text will reach the same position in half the time. To inspect the result one second in, export frame 30 at the scene’s 30 fps.

```sh
cargo run --release --locked -- frame hello.json 30 hello.png
```

## Explore the physics demo

The [76-second showcase](examples/showcase.mp4) follows rolling balls, falling dominoes, collapsing stacks and a pegboard. Open [the JSON](examples/showcase.json) and search for `bounce` to compare how much energy each ball retains after impact. Render your own copy with a new output name.

```sh
cargo run --release --locked -- render examples/showcase.json physics.mp4
```

macOS uses Metal when available. Linux and Windows use CPU rendering. Check the CLI’s JSON `backend` field to see which renderer ran. Set `RAYROLL_BACKEND` to `cpu`, `metal` or `auto` (default).

## Use the Rayroll Engine skill

Open the repository root in Codex. The [project skill](.agents/skills/rayroll-engine/SKILL.md) is included in `.agents/skills/rayroll-engine`. Start a new chat and try this prompt.

> $rayroll-engine Create a five-second scene where three balls bounce to different heights. Save it as bounce.json and validate it.

To install for other projects on macOS or Linux, copy the entire skill folder once from this repository. Skip this command if you already have a copy installed.

```sh
mkdir -p ~/.agents/skills
cp -R .agents/skills/rayroll-engine ~/.agents/skills/
```

The skill provides authoring guidance. Keep the engine checkout available to run Cargo commands. For a standalone CLI, run `cargo install --locked --path .` from the repository root, then use `rayroll check path/to/scene.json`.

For manual authoring, start with [scene layout](.agents/skills/rayroll-engine/references/authoring.md), [the field reference](.agents/skills/rayroll-engine/references/fields.md) and [choosing a physics model](.agents/skills/rayroll-engine/guides/physics/choosing-physics.md).

## License

Rayroll Engine and the included authoring skill are licensed under [Apache 2.0](LICENSE). FFmpeg is installed separately.
