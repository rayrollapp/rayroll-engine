# Rig a drawing
Use for rigging, bones, joints, poses, inverse kinematics, IK, SVG artwork, mesh, attachments and limb ordering.

For native shape groups attach children to a group rig in local pixels. For SVG artwork give each moving part an ID. Save this as `arm.svg` beside the scene.

```svg
<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">
  <circle id="hand" cx="30" cy="20" r="3" fill="currentColor"/>
  <path id="cloth" d="M10 32H30V42H10Z" fill="currentColor"/>
</svg>
```

```json
{
  "background":"#E4E4E4","width":256,"height":256,"duration":2,
  "library":{"poses":{"lift":{"upper":[0,"=-4*progress",0]}}},
  "nodes":[{"kind":"svg","src":"arm.svg",
    "rig":{
      "bones":[{"name":"upper","pivot":[10,20]},
               {"name":"lower","parent":"upper","pivot":[20,20],"limits":[0,140]}],
      "ik":[{"root":"upper","bone":"lower","tip":[30,20],"x":24,"y":"=20+5*sin(PI*time)"}],
      "poses":{"layers":[{"clip":"lift","start":0.5,"weight":1}]}
    },
    "elements":[
      {"target":"#hand","pivot":[30,20],"attach":{"bone":"lower","at":[30,20]}},
      {"target":"#cloth","mesh":{"pins":[[[0,0],{"bone":"lower"}],[[0,0],[0,"=3*sin(PI*time)"]]]}}
    ]
  }]
}
```

1. At rest, mark each pivot and contact tip. Use one coordinate system for the skeleton, either root SVG units or group-local pixels. Use the element’s own local units for its pivot.
2. Define parents before children. Place each joint at its drawn hinge. Draw a little overlap around elbows and knees. For a rigid part attach its pivot to a bone. For a continuous SVG path that must flex, use a grid of mesh pins.
3. Establish the main pose with local tracks or a shared pose clip. Let IK solve the remaining reach. Set a consistent bend sign or pick a bent rest shape with preferred angles. Add limits for impossible poses. Keep an extra segment for a fixed wrist or foot angle.
4. For exact contact turn on strict IK. If the goal is beyond reach, shift the shoulder, alter the stance or adjust the target. Check the minimum reach and joint limits before changing limb lengths. Later IK chains can move shared joints again.
5. Use sibling order for group parts. For SVG parts pass an arm around the torso with relative order. Keep the silhouette readable in both poses.

Read [advanced controls](../../references/rig-controls.md) for pose weights, mesh bounds, ordering and preferred angles. See [hand contact](hands-and-interactions.md) for interactions between rigs.

## Preparing an SVG

- Give an SVG node an `elements` array. Each entry uses one literal `target` such as `"#wheel"`. Only targeted IDs need to be unique. Animate `x`, `y`, `rotation`, `scale` or `opacity` with constants or node-local keyframes. Use `pivot: [x, y]` in the element's local SVG units. Original transforms and parent motion are preserved. Opacity multiplies the authored value.
- A `motion_path` takes SVG path data in `path`, a `progress` track from 0 to 1 by distance and optional `orient: true` to follow the tangent. A node's anchor follows coordinates relative to its layout origin. A native path with omitted dimensions uses its original drawing bounds on those axes. An SVG element's pivot follows coordinates in its parent SVG space. Motion routes require positive length.
- On native paths and SVG path elements, `reveal` is a 0–1 track for visible length. Use an unfilled stroke for line drawing. `morph` takes destination path data in `to` and a 0–1 `progress` track. Both paths need matching verbs and conic weights. `morph.also` lists further targets whose offsets add. `deform` on a node that is not a path bends its picture on a grid.
- Animated artwork accepts UTF-8, UTF-16 with a byte order mark and XML-declared ISO-8859-1. Prefer UTF-8 with declared namespace prefixes and no custom entities. Static files retain Skia's native parser fallback. Keep coordinates, geometry sizes, scales, pivots and path control points within ±16,777,216 (the exact integer limit of 32-bit floats).
