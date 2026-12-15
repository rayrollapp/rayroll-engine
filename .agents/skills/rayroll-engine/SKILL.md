---
name: rayroll-engine
description: Author, revise, debug or compact rayroll-engine JSON scenes, shots, components and animations. Use for procedural detail, linked geometry, character motion, physical effects and source-size targets while preserving visual quality.
---

# rayroll-engine scene authoring

Work from the repository root. Read the [math reference](references/math.md) for the relevant technique before building a workaround. It includes runnable scenes for [nearest points](references/math.md#nearest-points), [release and impact](references/math.md#ballistics-and-impacts), moving guides, two-bone IK and ropes.

## Plan the motion

- Choose the visual style, environment, lighting and color palette independently for each project, based on the subject, narrative and emotional intent. Technical examples demonstrate engine capabilities only and carry no artistic preference. Avoid carrying over aesthetic choices from previous projects unless requested.
- Identify what the viewer should follow, which shapes define the silhouette, where contacts occur and which details can vary. Keep intentional asymmetry and art-directed timing.
- Choose a shared driver for each relationship. A moving curve can supply an outline, an attachment point, a tangent and dozens of offsets. Change the driver once to move them together.
- Get the current schema with `cargo run --quiet --locked -- schema`. Use `schema project` for sequences or `schema library` for reusable definitions. Consult the reference for expression syntax and units that the schema omits.

## Replace duplication with rules

- Use external scripts as needed to author, assemble and serialize compact scene definitions, especially for long productions. Scripts can assemble distinct shots, import timestamps and populate templates with unique content.
- Keep procedural repetition, mathematical geometry, variation, animation and physics in rayroll-engine. Do not use scripts to expand behavior the engine can express natively into individual nodes or baked keyframes.
- Minimize authoring effort and generated JSON complexity while preserving visual quality. Evaluate both the resulting scene and any supporting generators. Doubling a particle count should change one number. Adding a narrated section may add a shot.
- If a necessary behavior cannot be expressed natively, identify the missing engine capability before introducing an external workaround.

| Repeated work | Use |
|---|---|
| Copies with small differences | `repeat`, `index`, `count`, optional `stagger` and stable `random` seeds |
| Shared calculations or controls | Node `vars`, `library.functions`, typed `${name}` slots and component `props` |
| Similar silhouettes with distinct motion | One path with `deform`, a parametric `curve`, or a ribbon with a width profile |
| Copied positions and rotation tracks | Sibling bounds, path readers, `follow` and `ik2X` / `ik2Y` |
| Sampling many points to estimate proximity | `distanceToPath` for pixels or `nearestU` for a fraction to pass to `pointX` and `pointY` |
| Duplicating an object to start free fall | `release.at` on independent free-layout `x` and `y` tracks. Share the attachment formula with the moving object. Direct release from `follow` is unsupported. |
| Hand-scheduled landings | `on_impact` with `ballistic` or `release` for a fixed horizontal boundary |
| Squash timed by hand at each bounce | `bounceTime` under `ballistic.floor`, applied to `width` and `height` |
| Motion that depends on the previous frame, such as particles bouncing off a drawn shape | `simulate` with named `state` and per-tick `step` rules that query still sibling paths |
| Hand-animated falls, stacks and collisions between solid objects | Sibling `body` nodes with fixed paths as walls and floors, as in [rigid bodies](references/math.md#rigid-bodies) |
| Separate nodes per letter or word | `split` on a text node inside a row group |
| Retyped numbers, counters and chart labels | `{=expr:N}` text placeholders with `nth(i,...)` for data |
| Hand-keyed foot plants and rope ends | A staircase step function, path readers and ropes pinned to library functions of time, as in the [walk](references/math.md#two-bone-motion) and [kite](references/math.md#rope-and-taper) examples |
| Coordinating limbs, props and expressions | [Rigs and poses](references/math.md#svg-rigs-and-poses) on an SVG or a group, with joint limits, `prefer` angles, IK targets with a tip `angle`, shared `outer` targets, `boneX`/`boneY` reads of another character's bones, attachments with weights, mesh pins, `order` with `relative_to` and timed pose layers |
| Combining facial shapes | One `morph` with further targets in `also`, each on its own weight |
| Bending a picture, text or group | `deform` on the node, the same formulas as a path |

For example, one definition produces 350 moving highlights. The positions and phases stay stable when seeking. The shared blur reduces per-shape filtering. Group blur can change how overlapping marks blend, so use it where the combined appearance fits.

```json
{
  "width": 960, "height": 540, "fps": 30, "duration": 4, "background": "#79BBD5",
  "library": {"functions": {"pick": {"args": ["seed","lo","hi"], "body": "random(index+seed,lo,hi)"}}},
  "nodes": [{"kind":"group","blur":1.4,"children":[
    {"kind":"ellipse","repeat":350,
     "vars":{"phase":"=pick(400,0,TAU)","depth":"=pick(800,0,1)"},
     "x":"=pick(0,-80,width)+12*sin(TAU*progress+phase)",
     "y":"=lerp(280,530,depth)+2*cos(TAU*progress+phase)",
     "width":"=pick(1200,12,95)*(0.6+depth)","height":"=0.6+2*depth",
     "fill":"=hsl(pick(1600,40,65),70,pick(2000,85,100))",
     "opacity":"=pick(2400,.07,.32)*(.7+.3*cos(2*TAU*progress+phase))"}
  ]}]
}
```

For a family of veins, draw one carefully shaped path and vary `deform.y` with `=sourceY*random(index+100,.03,.98)`. Give all copies the same `deform.guide` and source span. This preserves the bend across the entire surface. Specify the main vein and any distinctive edge highlights separately.

## Preserve quality

- Keep hero geometry, gradients, highlights, shadows and secondary motion. Reuse their definitions first. Keep explicit exceptions for landmarks, aligned textures and specific poses. A random replacement cannot guarantee the same pixels.
- For a handoff, compare the outgoing anchor and velocity with the incoming pose in the same coordinate system. Account for the anchor offset, parent transforms and each node's own clock. Inspect the last active frame and first new frame when a video is requested.
- For a byte target, use `wc -c < scene.json`. Count the authoring files needed to reproduce the shot, including custom libraries and generators. Distinguish source size, expanded Core JSON, compressed storage and MP4 size. Keep a standalone request self-contained. Preserve the requested frame rate, resolution, duration and visual density.
- For compiler errors, fix the reported field in the authored node. Check [function names, expression limits and prop scope](references/math.md#reuse-and-timing) before expanding formulas by hand.
- Validate with `cargo run --quiet --locked -- check scene.json`. Use `cargo run --quiet --locked -- compile scene.json` to diagnose expansion, scoped IDs or impact times. Fewer source bytes can still produce the same drawing cost. Report any visual differences or unverified aspects. Render only requested outputs and use new paths.
