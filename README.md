<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="examples/rayroll-mark-dark.svg">
    <img alt="Rayroll" src="examples/rayroll-mark.svg" width="88" height="88">
  </picture>
</p>
<h1 align="center">Rayroll Animation Engine</h1>
<p align="center"><strong>A programmable animation engine built for AI agents.</strong><br>
Describe the motion in JSON. Render it locally to MP4 or PNG.</p>

https://github.com/user-attachments/assets/5f26fd0f-ea4c-42c7-8ec2-b232c0b86bb4

**[From a Line](https://www.rayroll.app/engine#from-a-line) · 0:41**

A single line becomes a wave, then an ocean. Watch the JSON trace a humpback whale, animate its flipper and send it leaping through the sunrise.

<p align="center">
  <a href="#animation-demos">All demos</a> ·
  <a href="#install-for-codex-and-claude-code">Agent setup</a> ·
  <a href="#render-your-first-scene">Quickstart</a>
</p>

## Install for Codex and Claude Code

Run this once in a terminal with Node.js 20 or later on macOS or Linux.

```sh
npx --yes https://github.com/rayrollapp/rayroll-engine/releases/download/v0.1.0-alpha.1/rayroll.tgz install
```

You can also download `rayroll.tgz` from the [GitHub release](https://github.com/rayrollapp/rayroll-engine/releases/tag/v0.1.0-alpha.1) and run `npx --yes ./rayroll.tgz install` in the download folder.

The installer selects Apple Silicon or Intel on macOS, or ARM64 or x86-64 on Linux. It installs the native CLI and both skills. No Rust, Cargo or API key is required. Linux needs glibc, Fontconfig and a system font. The CLI uses FFmpeg with libx264 and AAC. Setup reuses a compatible copy or downloads and verifies a [pinned FFmpeg build](https://github.com/eugeneware/ffmpeg-static/releases/tag/b6.1.1).

Start a new chat in your project and try one of these prompts.

**Codex**

> $rayroll-engine Make an eight-second sunrise over a moving ocean. Save sunrise.json, validate it and render sunrise.mp4.

**Claude Code**

> /rayroll-engine Make an eight-second sunrise over a moving ocean. Save sunrise.json, validate it and render sunrise.mp4.

The agent can now edit the JSON and rerender locally. To check the installation yourself, run `rayroll --help`. If the installer reports a directory missing from PATH, add it to your shell’s PATH.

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

This is an excerpt from the wider scene. Halve `stagger` to double the release rate, or change `bounce` to see how the pile spreads. The rest of the scene stays the same.

## What the agent can build

The skill guides an agent through writing, inspecting and revising scene files. The Rust engine handles layout, simulation and rendering locally. You can edit the same JSON by hand, review a diff or render a single frame to check a change.

| Ask the agent to… | How Rayroll does it |
| --- | --- |
| Drop a ball onto a seesaw and launch a crate | [Rigid bodies](.agents/skills/rayroll-engine/guides/physics/collisions.md) model contact, friction and bounce. |
| Draw a ribbon that widens through a turn | [Geometry expressions](.agents/skills/rayroll-engine/references/geometry.md) sample a curve and vary the width along it. |
| Have a walking character reach for a handle | [Rig controls](.agents/skills/rayroll-engine/references/rig-controls.md) link bones, poses and mesh deformation. |
| Zoom in on a button as the pointer clicks | [Screen tutorials](.agents/skills/rayroll-engine/guides/production/screen-tutorials.md) tie the cursor, camera and highlight to one cue. |
| Check whether a caption leaves the frame | [Diagnostics](.agents/skills/rayroll-engine/guides/production/debugging.md) report bounds, overflow and visibility at a chosen time. |

**Developer alpha · 0.1.0-alpha.1** — Scene fields and CLI options may change.

## Render your first scene

From any directory, save the following as `hello.json`. The text moves across the frame over two seconds and holds for one more.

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

## Explore the physics demo

The [76-second showcase](https://www.rayroll.app/engine#physics) follows rolling balls, falling dominoes, collapsing stacks and a pegboard. Open [the JSON](examples/showcase.json) and search for `bounce` to compare how much energy each ball retains after impact. From the engine checkout, render your own copy with a new output name.

```sh
rayroll render examples/showcase.json physics.mp4
```

macOS uses Metal when available. Linux uses CPU rendering. Windows binaries are not included in this alpha. Check the CLI’s JSON `backend` field to see which renderer ran. Set `RAYROLL_BACKEND` to `cpu`, `metal` or `auto` (default).

## Where the skills live

The [authoring skill](.agents/skills/rayroll-engine/SKILL.md) installs into `~/.agents/skills/rayroll-engine` for Codex and `~/.claude/skills/rayroll-engine` for Claude Code. A custom `CLAUDE_CONFIG_DIR` is respected. The installer leaves unrelated existing skills in place and stops if their names conflict.

For manual authoring, start with [scene layout](.agents/skills/rayroll-engine/references/authoring.md), [the field reference](.agents/skills/rayroll-engine/references/fields.md) and [choosing a physics model](.agents/skills/rayroll-engine/guides/physics/choosing-physics.md).

## License

Rayroll Animation Engine and the included authoring skill are licensed under [Apache 2.0](LICENSE). See the [third-party notices](THIRD-PARTY-NOTICES.txt) for bundled dependencies. FFmpeg is a separate executable distributed under its own license.
