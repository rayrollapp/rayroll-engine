<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="examples/rayroll-mark-dark.svg">
    <img alt="Rayroll" src="examples/rayroll-mark.svg" width="88" height="88">
  </picture>
</p>
<h1 align="center">Rayroll Animation Engine</h1>
<p align="center"><strong>A programmable animation engine built for AI agents.</strong><br>
Describe the motion in JSON. Render it locally to MP4 or PNG.</p>

## Install for Codex and Claude Code

On macOS or Linux, use Node.js 20+ and the [GitHub CLI](https://cli.github.com/) signed in with access to this private repository. Run this from an empty directory.

```sh
gh run download -R rayrollapp/rayroll-engine -n rayroll-installer && npx --yes ./rayroll.tgz install
```

Already have this checkout? Run `node install.mjs install` from the repository root. If you prefer the browser, download **rayroll-installer** from the latest successful [installer build](https://github.com/rayrollapp/rayroll-engine/actions/workflows/binaries.yml), unzip it, and run `npx --yes ./rayroll.tgz install` beside the archive.

The installer selects Apple Silicon or Intel on macOS, or ARM64 or x86-64 on Linux. It installs the native CLI and both skills. No Rust, Cargo or API key is required. Linux needs glibc, Fontconfig and a system font. The CLI uses FFmpeg with libx264 and AAC. Setup reuses a compatible copy or downloads and verifies a [pinned FFmpeg build](https://github.com/eugeneware/ffmpeg-static/releases/tag/b6.1.1).

Start a new chat in your project and try one of these prompts.

**Codex**

> $rayroll-engine Make an eight-second sunrise over a moving ocean. Save sunrise.json, validate it and render sunrise.mp4.

**Claude Code**

> /rayroll-engine Make an eight-second sunrise over a moving ocean. Save sunrise.json, validate it and render sunrise.mp4.

The agent can now edit the JSON and rerender locally. To check the installation yourself, run `rayroll --help`. If the installer reports a directory missing from PATH, add it to your shell’s PATH.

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

The [76-second showcase](examples/showcase.json) follows rolling balls, falling dominoes, collapsing stacks and a pegboard. Open [the JSON](examples/showcase.json) and search for `bounce` to compare how much energy each ball retains after impact. From the engine checkout, render your own copy with a new output name.

```sh
rayroll render examples/showcase.json physics.mp4
```

macOS uses Metal when available. Linux and Windows use CPU rendering. Check the CLI’s JSON `backend` field to see which renderer ran. Set `RAYROLL_BACKEND` to `cpu`, `metal` or `auto` (default).

## Where the skills live

The [authoring skill](.agents/skills/rayroll-engine/SKILL.md) installs into `~/.agents/skills/rayroll-engine` for Codex and `~/.claude/skills/rayroll-engine` for Claude Code. A custom `CLAUDE_CONFIG_DIR` is respected. The installer leaves unrelated existing skills in place and stops if their names conflict.

For manual authoring, start with [scene layout](.agents/skills/rayroll-engine/references/authoring.md), [the field reference](.agents/skills/rayroll-engine/references/fields.md) and [choosing a physics model](.agents/skills/rayroll-engine/guides/physics/choosing-physics.md).

## License

Rayroll Animation Engine and the included authoring skill are licensed under [Apache 2.0](LICENSE). FFmpeg is a separate executable distributed under its own license.
