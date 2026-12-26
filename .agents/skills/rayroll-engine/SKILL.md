---
name: rayroll-engine
description: Author, revise, debug or compact rayroll-engine JSON scenes, animations and sequences in Rayroll. Use for building any subject from maths, linked geometry, natural motion, light, rigs, physics, camera work, cuts, templates and source-size targets.
---

# Build scenes from rules

Run `rayroll` from the user’s project directory. Use the installed executable for every command below. If the shell cannot find it, use the full executable path provided at installation. No Rust toolchain or engine checkout is needed.

- Validate with `rayroll check scene.json`. Read JSON errors on stderr and fix the reported field.
- Inspect a moment with `rayroll inspect scene.json --at 1.2 --diagnostics`.
- Only for requested outputs, use `rayroll frame scene.json 30 still.png` or `rayroll render scene.json out.mp4`. Choose a new output path.

rayroll-engine draws what formulas describe. Work out how the subject is built and what moves it, express that once, and let shapes, copies, contacts and light read it. A small change to an existing scene can go straight to its source.

## Keep the user informed

The user sees nothing while you think. Before every long step say in one short, plain line what you are about to do, such as planning the movement, writing the scene, checking it or rendering. Say it before you start thinking, not after. If planning runs long, decide the open point, say what you chose and write the scene. Name any problem when you find it. If you skip a step on this page or cannot meet it, say which one and why.

## Open the core pages together

Nearly every scene needs these, so open them all at once, one read per page in the same message. Joining them into a single command cuts the output off. The pages are [build from maths](guides/build-from-maths.md), [every field](references/fields.md), [authoring](references/authoring.md), [math](references/math.md), [components](references/components.md) and [geometry](references/geometry.md).

## Decide

**Construct from first principles by default.** Derive the geometry, movement and style from the brief and supplied material. Reuse a prebuilt component or template only when the user explicitly asks for it or when its shape, proportions, motion and visual style genuinely fit the brief. A matching name or convenience alone is insufficient. When unsure, build it from scratch. Reuse math functions freely and turn repeated work within the project into local components.

1. Keep everything the brief fixes: subject, events, order, duration, size, supplied artwork and style.
2. Name the two or three facts that make this subject recognizable and the one thing the viewer should follow. For every living thing or object the story depends on, also name its closest lookalike and the visible differences in body, proportion, posture and movement. Build those differences first. If a viewer would name the lookalike, it is wrong.
3. Choose the look with the steps below, unless the brief or existing artwork already sets it.
4. Add no creature, prop or drifting decoration that the brief did not ask for. Fill an empty frame by moving the camera closer or placing the subject better. If the story truly needs an addition, tell the user what and why before building it.
5. Break the subject into generators and drivers. No page is named after a subject, so a missing subject is normal.

### Choose the look

Left alone, every run makes the same picture of a subject. Told to avoid it, every run makes the same second one. So let chance pick, and keep this short.

1. In one message write two options each for **place and light** and **drawing manner**, a few words per option, none of them the expected picture. Then draw with `echo $((RANDOM%2+1)) $((RANDOM%2+1))` and keep the result. Colors follow from the light you drew.
2. Take the viewpoint that shows the main action most clearly and that the formulas in these pages can build.
3. Tell the user the result in one line and start. Spend no more thought on the look.

One light explains every highlight and shadow, and one accent color appears only where the eye should go. Finish matters more than novelty: a simple look with solid edges, believable material and clean shadows beats an unusual one that is half built.

## Open more only if the task needs it

| Task | Page |
|---|---|
| App walkthroughs, cursor, clicks, typing, screen recordings | [Screen tutorials](guides/production/screen-tutorials.md) |
| Camera, framing, cuts, pacing | [Camera and story](guides/camera-and-story.md) |
| Formula, spring, rope, flight, solid bodies or stepped state | [Choosing physics](guides/physics/choosing-physics.md) |
| Skeletons, IK, SVG artwork | [Rigging](guides/characters/rigging.md), then [controls](references/rig-controls.md) |
| Steps, hands meeting, faces | [Walking](guides/characters/walking-and-running.md), [hands](guides/characters/hands-and-interactions.md), [faces](guides/characters/facial-animation.md) |
| Charts, titles, counters | [Information design](guides/production/motion-graphics.md), [type](guides/production/typography.md) |
| Several shots, templates, audio | [Sequences](guides/production/sequences.md) |
| An error or a failed check | [Debugging](guides/production/debugging.md) |
| Slow scenes, byte targets | [Performance](references/performance.md) |

These pages are complete. Read each once, then write the scene. Snippets use plain grey and arbitrary proportions, so take the mechanism and leave the composition. Do not query the engine, read its source, search the project for samples or write probing scripts. Use earlier productions only when the user points to them.

## Replace repeated work with one rule

| If you are about to write | Use |
|---|---|
| Copies with small differences | `repeat`, `index`, `count`, optional `stagger`, stable `random` seeds |
| The same calculation twice | Node `vars`, `library.functions`, typed `${name}` slots, component `props` |
| Similar silhouettes by hand | One parametric `curve` or ribbon with a width profile, or one path with `deform` |
| Copied positions and rotations | Sibling bounds, path readers, `follow`, `ik2X` and `ik2Y` |
| Many sample points to find the closest | `distanceToPath` for pixels, `nearestU` for a fraction to pass to `pointX` and `pointY` |
| Gears, wheels, lids and round things at an angle | [Ready formulas](guides/build-from-maths.md#round-things-on-a-surface-seen-at-an-angle) for squash, hinge and teeth |
| Points of a solid drawn by eye | Projected corners picked with `nth` in a four-sample closed curve, with `order` from depth |
| A second object that starts to fall | `release.at` on independent `x` and `y` tracks |
| A landing scheduled by hand | `on_impact` with `ballistic` or `release`, `bounceTime` for the squash |
| Keyframes for falls, stacks and pushes | Sibling `body` nodes with fixed paths as walls |
| Baked frames because motion has memory | `simulate` with named `state` and `step` rules |
| Foot and rope-end keyframes | A staircase step function and ropes pinned to library functions of time |
| Limbs, props and faces timed separately | One rig with shared IK targets, bone readers, attachments and pose layers. `morph.also` for combined face shapes |
| A node per letter, or typed numbers | `split` in a row group, `{=expr:N}` with `nth` for data |

Doubling a count should change one number. Scripts may assemble distinct shots, import timings and serialize sources, but they should not expand behavior the engine can express. If nothing here fits, name the missing capability before working around it.

Keep hero shapes, landmarks and timing that carry meaning authored by hand. Rules serve the detail around them.

## Build in stages

Do not solve the whole scene in your head before writing. Long silent planning is the largest part of the wait, and it is lost if the connection drops. Save something early and improve the file.

1. **Rough, straight after reading.** Give every main part one plain rectangle or ellipse, with round numbers for position and size, and put the timing in a few library functions. Use no detail, no derived geometry and no final colors. Being wrong here is fine because the next stage replaces it. Save, run `check` and tell the user the rough version is saved.
2. **Detail.** Replace two or three parts per edit, starting with what the viewer follows. Think only about the parts in that edit, write them into the file, then move on. Use the first construction that works. Put each part in its own group with an `id` so you can replace it without rewriting the rest.
3. **Finish.** Add light, shadows, material and texture, then follow the section below.

Use a formula from these pages before deriving your own.

## Finish

The user is waiting. Check the rough version and the finished one, not every edit. These mistakes cause most failures:

- A child reads `vars` from its parent. Repeat them on the child or use a library function.
- A field has the wrong name or sits on the wrong object. Copy names from [every field](references/fields.md).
- A constant is given a formula. Anchors, `repeat`, `start`, `duration` and `samples` never animate, and noise `seed` is a whole number.
- A placeholder such as `${name}` has no value.
- A number starts with a dot. JSON needs `0.8`, while `.8` works only inside a formula.
- A path or curve with a gradient, rotation or scale has no `width` and `height`. This one passes and looks wrong.

Run `check` on the finished file, fix everything it can tell you and stop when it passes. Valid does not mean it looks right.

Produce only what was requested, at new paths. For a requested video choose three or four telling moments, such as the opening, the main contact, a cut and the end. Render each with `rayroll frame scene.json 45 still.png`, where 45 is the frame number counted from 0, and look at them together. Ask of each frame:

- Does it match the look you announced, viewpoint included, or has it slid back to the expected picture?
- Would someone who has not read the brief name each thing correctly, or name its lookalike?
- Is any large area empty without a purpose? Reframe it instead of adding props.
- Is every part the right size beside its neighbors, and does anything float that should be attached or driven?
- Does everything that rests or lands have a contact shadow?
- Is every outline complete and separate from what lies behind it, and does each material look like itself?

Fix everything in one pass, look once more and render the video. Each output needs a new file name. Without a requested picture or video, say that nobody has seen the result yet.
