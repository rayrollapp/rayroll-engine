<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="examples/rayroll-mark-dark.svg">
    <img alt="Rayroll" src="examples/rayroll-mark.svg" width="88" height="88">
  </picture>
</p>
<h1 align="center">Rayroll Animation Engine</h1>
<p align="center"><strong>An open-source animation engine written in Rust, built for AI agents.</strong><br>
Render editable JSON scenes locally to MP4 or PNG.<br>
<strong>No Chrome, Chromium, or other browser required.</strong></p>

https://github.com/user-attachments/assets/5f26fd0f-ea4c-42c7-8ec2-b232c0b86bb4

**[From a Line](https://www.rayroll.app/engine#from-a-line) · 0:41**

A single line becomes a wave, then an ocean. Watch the JSON trace a humpback whale, animate its flipper and send it leaping through the sunrise.

<p align="center">
  <a href="#install-for-codex-and-claude-code">Install</a> ·
  <a href="#render-your-first-scene">CLI quickstart</a> ·
  <a href="#how-rayroll-renders-a-frame">Inside the engine</a> ·
  <a href="#animation-demos">All ten demos</a>
</p>

## Install for Codex and Claude Code

Run this once on **macOS or Linux** with Node.js 20 or later.

```sh
npx --yes rayroll install
```

The installer selects a precompiled Rust binary for your machine, sets up both agent skills, and checks for FFmpeg. **You don’t need Rust or Cargo installed.** Once setup is complete, the native `rayroll` command runs independently of Node.js.

Start a new chat in your project. Use `$rayroll-engine` in Codex or `/rayroll-engine` in Claude Code, followed by a prompt like this one.

> Make an eight-second sunrise over a moving ocean. Save sunrise.json, validate it and render sunrise.mp4.

Then change one part of the scene.

> Make the waves half as tall. Keep the camera, colors and timing of the sunrise. Render a second version as calm.mp4.

The agent edits the same JSON file. You can review the diff, adjust a value by hand, or render a single frame before exporting the whole animation.

<details>
<summary>Supported systems and installation details</summary>

- **macOS** supports Apple Silicon and Intel. **Linux** supports ARM64 and x86-64 with glibc, Fontconfig and a system font. This alpha has no Windows binaries.
- **FFmpeg** needs libx264 and AAC. Setup reuses a compatible executable or downloads and verifies a [pinned build](https://github.com/eugeneware/ffmpeg-static/releases/tag/b6.1.1). Set `RAYROLL_FFMPEG` to use a specific executable.
- **Verify installation** with `rayroll --help`. If setup reports a directory missing from PATH, add it to your shell’s PATH.
- **Install from an archive** by downloading `rayroll.tgz` from the [GitHub release](https://github.com/rayrollapp/rayroll-engine/releases/tag/v0.1.0-alpha.1) and running `npx --yes ./rayroll.tgz install` in the download folder.

</details>

## Render your first scene

You can also write scenes directly. Save this as [hello.json](hello.json). The text moves across the frame over two seconds and holds for one more.

```json
{
  "width": 640,
  "height": 360,
  "fps": 30,
  "duration": 3,
  "background": "#101820",
  "nodes": [
    {
      "kind": "text",
      "text": "Hello, World!",
      "font_size": 48,
      "fill": "#FFFFFF",
      "x": [
        { "time": 0, "value": 40 },
        { "time": 2, "value": 320 }
      ],
      "y": 150
    }
  ]
}
```

```sh
rayroll check hello.json
rayroll render hello.json hello.mp4
```

Try changing the second keyframe in `nodes[0].x` from 2 seconds to 1. The text will reach the same position in half the time. To inspect the result one second in, export frame 30 at the scene’s 30 fps.

```sh
rayroll frame hello.json 30 hello.png
```

## How Rayroll renders a frame

Rayroll’s Rust engine evaluates the scene at a specific frame, lays out the elements with Taffy, and draws them with Skia. Rapier handles rigid-body collisions. FFmpeg handles media decoding and encoding. The renderer never launches a browser or takes screenshots of a web page.

On **Linux and macOS**, CPU workers can draw frames in parallel. Bounded queues deliver those frames to FFmpeg in order. On **macOS**, Rayroll uses Metal when available and can pass frames to VideoToolbox for MP4 encoding.

Check the `backend` field in the CLI’s JSON output to see which path ran. Set `RAYROLL_BACKEND` to `cpu`, `metal`, or `auto` (the default).

### A city in 946 lines of JSON

[The Infinite City](https://www.rayroll.app/engine#the-infinite-city) follows a camera through neon traffic, into an apartment and back above the skyline. Its [scene file](examples/infinite-city.json) defines reusable towers, window patterns and vehicles. Shared projection formulas move them past the camera at different speeds.

The original generated scene took 51,623 lines. The procedural version takes 946 and specifies **4K output at 60 fps**. Those numbers describe the exported video. Render time depends on the scene and hardware.

## From a prompt to a physics simulation

Try the installed [Rayroll Animation Engine skill](.agents/skills/rayroll-engine/SKILL.md).

> $rayroll-engine Build a pegboard with nine staggered rows of 15 pegs. Drop 170 colored balls through it, one every 60 milliseconds. Keep the camera on the board and show where the balls land. Validate the scene before rendering.

At **00:42** in the [showcase](examples/showcase.json), a single node releases all 170 balls. Each starts a little to the left or right of center. Rapier calculates the collisions as the balls fall.

```json
{
  "kind": "ellipse",
  "x": "=6711+14*sin(index*12.9898)",
  "y": 130,
  "width": 18,
  "height": 18,
  "fill": "=hsl(40+index*2,85,62)",
  "repeat": 170,
  "stagger": 0.06,
  "start": 42,
  "body": { "bounce": 0.3, "friction": 0.2 }
}
```

Halve `stagger` to double the release rate, or change `bounce` to see how the pile spreads. From the repository root, render the complete [physics showcase](https://www.rayroll.app/engine#physics) with this command.

```sh
rayroll render examples/showcase.json physics.mp4
```

## What the agent can build

| Ask the agent to… | How Rayroll does it |
| --- | --- |
| Drop a ball onto a seesaw and launch a crate | [Rigid bodies](.agents/skills/rayroll-engine/guides/physics/collisions.md) model contact, friction and bounce. |
| Draw a ribbon that widens through a turn | [Geometry expressions](.agents/skills/rayroll-engine/references/geometry.md) sample a curve and vary the width along it. |
| Have a walking character reach for a handle | [Rig controls](.agents/skills/rayroll-engine/references/rig-controls.md) link bones, poses and mesh deformation. |
| Zoom in on a button as the pointer clicks | [Screen tutorials](.agents/skills/rayroll-engine/guides/production/screen-tutorials.md) tie the cursor, camera and highlight to one cue. |
| Check whether a caption leaves the frame | [Diagnostics](.agents/skills/rayroll-engine/guides/production/debugging.md) report bounds, overflow and visibility at a chosen time. |

## Animation demos

https://github.com/user-attachments/assets/c1d13ad2-186b-419d-bf49-174b415ed999

**[The Infinite City · 0:40](https://www.rayroll.app/engine#the-infinite-city)**

Fly through a neon skyline, pass through an apartment window and pull back above the rooftops. [Read the 946-line city scene](examples/infinite-city.json).

https://github.com/user-attachments/assets/cd2a8892-1d1f-4806-ba37-ba365d40a410

**[From Prompt to Pixels](https://www.rayroll.app/engine#prompt-to-pixels) · 0:23**

Follow an illustrated Codex workflow from an eight-petal flower to a spinning bloom with 24 petals and shifting colors.

https://github.com/user-attachments/assets/86f7cfaf-2b3d-4a64-84b0-2bdfbf50a1a9

**[Catch a Star](https://www.rayroll.app/engine#catch-a-star) · 0:18**

Watch the arm rig guide a paw to a star while a mesh bends the scarf in the wind.

https://github.com/user-attachments/assets/23ae5056-42b4-4916-91fb-509d31b2560e

**[Resonance](https://www.rayroll.app/engine#resonance) · 0:54**

Sixteen motion studies explore springs, waves, collisions and shape morphs.

https://github.com/user-attachments/assets/f2ad15d3-0d85-41a3-a072-4f0aa8d890b5

**[Perihelion](https://www.rayroll.app/engine#perihelion) · 0:15**

Orbiting trails trace a shifting pattern of light around a dark center.

https://github.com/user-attachments/assets/00ec6547-71bd-415c-846c-22d6b0a731a5

**[Loom](https://www.rayroll.app/engine#loom) · 0:25**

Moving curves form ribbons, woven strands and shapes that morph into one another.

https://github.com/user-attachments/assets/647c5551-560a-402f-9773-12ea6f535ddc

**[Kinetic Atelier](https://www.rayroll.app/engine#kinetic-atelier) · 0:08**

A mechanical arm releases a glowing ball as a flexible cord swings beside it.

https://github.com/user-attachments/assets/9aa9ab9b-76fa-4a00-aaaa-adb9ace14f87

**[Rapier Physics Showcase](https://www.rayroll.app/engine#physics) · 1:16**

Follow a chain reaction through dominoes and a seesaw, then watch 170 balls fall through a pegboard.

https://github.com/user-attachments/assets/4baecfb0-e2d5-4b99-90e1-608812c88fc0

**[Eight Engine Tests](https://www.rayroll.app/engine#engine-tests) · 0:32**

Compare bounce heights, follow a moving target and see how a marker travels along a curve.

## Where the skills live

The [authoring skill](.agents/skills/rayroll-engine/SKILL.md) installs into `~/.agents/skills/rayroll-engine` for Codex and `~/.claude/skills/rayroll-engine` for Claude Code. A custom `CLAUDE_CONFIG_DIR` is respected. The installer leaves unrelated existing skills in place and stops if their names conflict.

For manual authoring, start with [scene layout](.agents/skills/rayroll-engine/references/authoring.md), [the field reference](.agents/skills/rayroll-engine/references/fields.md) and [choosing a physics model](.agents/skills/rayroll-engine/guides/physics/choosing-physics.md).

## License

Rayroll Animation Engine and the included authoring skill are licensed under [Apache 2.0](LICENSE). See the [third-party notices](THIRD-PARTY-NOTICES.txt) for bundled dependencies. FFmpeg is a separate executable distributed under its own license.
