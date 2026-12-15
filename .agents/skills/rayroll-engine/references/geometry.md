# Geometry and path sampling
Use for paths, guides, curves, ribbons, shape morphs, reveal, deformation, tangents, nearest points and sibling references.

Use identifier-safe sibling IDs such as `trail`. Read `trail.left`, `.right`, `.top`, `.bottom`, `.width`, `.height`, `.centerX`, `.centerY`, `.anchorX` and `.anchorY`. Bounds include transforms and ballistic motion. Read them in node `x`, `y`, `width`, `height`, `rotation`, curve formulas and path deformation. Colors, opacity and `follow.progress` cannot read sibling geometry.

Siblings resolve in dependency order and paint in document order. Use a shared driver to break cycles. Keep full IDs unique across the compiled scene and each referenced local name unambiguous among siblings. Shots, components and repeats add scopes. Geometry-dependent overlays sit outside row and column layout. A transparent guide works. Missing or ambiguous IDs fail validation. An inactive or collapsed path can hide its dependents. A mask root cannot follow a sibling.

- `motion_path` supplies a private SVG route. `follow` places the anchor on a sibling path or curve, with x/y offsets in parent pixels. Choose one. `orient:true` adds tangent rotation. For custom banking, keep it off and compute rotation directly. The example uses one progress formula for both reads.
- `curve` takes expression strings for x and y. `open` includes both endpoints. `closed` samples [0,1). Supply 2–4,096 samples, at least 3 for closed. `smooth:true` gives centripetal Catmull–Rom interpolation for fixed samples. Positive `tolerance` uses adaptive straight segments with the sample count as a cap. Select precision for the largest on-screen size and tightest bend.
- For a `ribbon`, supply full `width` as pixels or a formula along `u`. Tight bends can narrow the inside edge. Omit width to draw the two edges explicitly with `side` equal to −1 or +1. For a strip between two paths, use `lerp(pointX(a,u),pointX(b,u),(side+1)/2)` and its y counterpart.
- With `curve.guide`, `u` samples the guide by distance. x is tangential offset and y is normal offset in pixels. Read `gx`, `gy`, `tx`, `ty`, `nx`, `ny` and `length` for the sampled point, unit vectors and guide length. The guide position is already applied. A guided curve cannot also follow a route.

```json
{
  "background":"#E4E4E4","width":640,"height":360,"duration":3,
  "nodes":[
    {"kind":"curve","id":"trail","fill":"#00000000","stroke":"#A0A0A0","stroke_width":2,
     "curve":{"samples":48,"smooth":true,"x":"=50+540*u","y":"=180+60*sin(TAU*u+time)"}},
    {"kind":"ellipse","id":"bead","fill":"#202020","width":26,"height":12,"vars":{"p":"=smoothstep(0,1,progress)"},
     "follow":{"target":"trail","progress":"=p"},"rotation":"=.6*tangentAngle(trail,p)"},
    {"kind":"ellipse","width":6,"height":6,"fill":"#606060","x":"=bead.anchorX-3","y":"=bead.top-12"}
  ]
}
```

- `deform` remaps a native path or SVG path element. On any other node, such as a group, image, video, text or SVG, it bends the finished picture on a 32 × 32 grid, with `sourceX` and `sourceY` in the node box. Content outside the box is cut off, so pad a group around strokes and overhangs. `sourceX` and `sourceY` are local source coordinates. `u` is normalized horizontal position in the path bounds, or vertical for zero width. With `deform.guide`, x is a clamped distance fraction and y is a normal offset. To keep multiple details registered, use a common source span, such as `{"guide":"trail","x":"=sourceX/540","y":"=sourceY"}` for paths authored from x=0 to 540 around y=0. Otherwise each detail defaults to its own bounds.
- `reveal` trims visible length. `morph` interpolates compatible SVG verbs and conic weights. List further targets in `morph.also`, each with its own `to` and `progress`. Every target adds its own offset from the original, so a smile and a raised brow combine without undoing each other. Use `boolean` with `op` set to `union`, `intersect` or `difference` plus a second local `path` for static geometry. Boolean paths cannot morph. For SVG element motion, set the pivot in local SVG units and use the parent SVG space for its route.

## Nearest points

Supply a bare sibling ID and a query point in the same parent space. Queries use the whole transformed path before reveal. They skip gaps between contours and approximate curved segments with short straight pieces. A ribbon is a closed outline, so use an open guide for its centerline. A nearest point can jump between branches as the query moves. Use a driven fraction for continuous travel.

Here the probe moves horizontally. The tracking marker stays on the rail and grows as the dot approaches. Read the fraction in `x` and `y` because `follow.progress` cannot read siblings.

```json
{
  "width":320,"height":200,"duration":3,"background":"#E4E4E4",
  "nodes":[
    {"kind":"path","id":"rail","path":"M20 150Q160 10 300 150",
     "fill":"#00000000","stroke":"#A0A0A0","stroke_width":2},
    {"kind":"ellipse","id":"probe","x":"=14+280*progress","y":54,
     "width":12,"height":12,"fill":"#202020"},
    {"kind":"ellipse","fill":"#606060",
     "vars":{"p":"=nearestU(rail,probe.centerX,probe.centerY)",
             "d":"=distanceToPath(rail,probe.centerX,probe.centerY)",
             "r":"=3+5*(1-smoothstep(15,60,d))"},
     "x":"=pointX(rail,p)-r","y":"=pointY(rail,p)-r","width":"=2*r","height":"=2*r"}
  ]
}
```
