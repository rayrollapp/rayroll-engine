# rayroll-engine math reference

## Expression functions

Use a string beginning with `=` in an animated field. Names are case sensitive. `time` and `duration` are local seconds, `progress` is their ratio, `width` and `height` are canvas pixels, and `index` and `count` refer to the nearest repeat. Without a repeat they are 0 and 1. `TAU` is 2 × `PI`. Positive y points down.

| Call | Meaning and use |
|---|---|
| `sin(x)`, `cos(x)`, `tan(x)` | Radians. Use `sin(TAU*progress)` for a seamless single cycle. |
| `asin(x)`, `acos(x)`, `atan2(y,x)` | Return radians. The first two require −1 ≤ x ≤ 1. Multiply by `180/PI` for rotation. |
| `abs(x)`, `sqrt(x)`, `pow(x,p)`, `exp(x)`, `log(x)` | Magnitude, square root, power, exponential and natural log. Use `exp(-3*time)` for decay. Guard roots and logs against invalid domains. |
| `floor(x)`, `ceil(x)`, `round(x)` | Quantize values. For 12 columns use `index%12` and `floor(index/12)`. `%` is Euclidean modulo. |
| `min(a,b)`, `max(a,b)`, `clamp(x,lo,hi)` | Bound values. Require lo ≤ hi. Keep expression opacity in [0,1] and scale nonnegative. |
| `lerp(a,b,t)`, `map(x,a,b,c,d)` | Linear interpolation and mapping [a,b] onto [c,d]. Both extrapolate. For `map`, a and b must differ. |
| `smoothstep(a,b,x)` | Clamped cubic ramp from 0 to 1, a < b. Use `1-smoothstep(.6,1,progress)` to fade out. |
| `random(seed)`, `random(seed,lo,hi)` | Repeatable scalar in [0,1) or scaled into ordered bounds. Separate seed ranges for different attributes. Reuse a seed for deliberate correlation. |
| `noise(x)`, `noise2(x,y)` | Smooth deterministic gradient noise in [−1,1]. Integer lattice points give zero. Try `noise2(index*.37+.2,time*.8)` for continuous drift. A changing random seed creates jumps. |
| `length(x,y)`, `distance(ax,ay,bx,by)`, `angle(ax,ay,bx,by)` | Vector magnitude, point distance, and direction from A to B in clockwise screen degrees. |
| `dot(ax,ay,bx,by)`, `cross(ax,ay,bx,by)` | Scalar product and signed 2D determinant. Use dot with a unit vector for projection and cross for the side of a line. |
| `ik2X(ax,ay,bx,by,l1,l2,bend)`, `ik2Y(ax,ay,bx,by,l1,l2,bend)` | Middle joint of two segments from A toward B. Both lengths must be positive. Use the same nonzero bend sign for both coordinates. |
| `pathLength(id)`, `pointX(id,p)`, `pointY(id,p)` | Full transformed sibling path length in parent pixels and position at clamped fraction p of arc length, before reveal. Pass a bare ID. |
| `normalX(id,p)`, `normalY(id,p)`, `tangentAngle(id,p)` | Unit normal (−ty, tx) and tangent direction in degrees. Add `normalX(track,p)*offset` and the matching y term for parallel motion. |
| `=hsl(h,s,l)` | Color fields only. Hue in degrees, saturation and lightness in [0,100]. Put transparency in opacity or hex alpha. |

Use `+ - * / %`, unary minus, parentheses and scientific notation. All intermediate values must be finite. Division or modulo by zero and reversed random bounds fail. For an even distribution including both endpoints, use `index/max(1,count-1)`. For a closed loop, use `index/count` to avoid a duplicate endpoint.

## Reuse and timing

- `vars` takes numbers or `=` expressions. A node's children and mask have their own scopes. Define shared pure formulas in `library.functions` with `args` and `body`. Avoid built-in names. Dependencies must be acyclic. Repeated arguments share a result within one expression evaluation. Curve values can vary per sample.
- Each statement allows 96 terms. Allow up to 96 local variables and 96 compiled bindings per program. The assembled numeric expression must fit 1,024 bytes. Let the compiler produce its own internal slot syntax. Split long calculations by meaning, remove repeated arithmetic and reference existing geometry.
- Use `library.components` and `use` for groups, including variants via `props`. Whole `${name}` substitutions preserve JSON types. Use typed slots for static gradient definitions, paths or deformation objects. Substitution happens before repeat expansion. Use expressions for per-copy variation in animatable fields. Inner repeats hide the outer index. The expansion budget is 20,000 nodes per expansion, with nesting up to 32 levels.
- Keyframe easing applies to the outgoing interval. Options are `linear`, `step`, `ease_in`, `ease_out`, `ease_in_out` and `spring`. A physical spring instead takes `{"from":0,"to":1,"spring":{"mass":1,"stiffness":160,"damping":16,"velocity":0}}`. Mass and stiffness must be positive. Damping is nonnegative. Velocity is in property units per second.
- Node starts are parent-relative and ends exclusive. Spring and ballistic motion begin at local time zero. To delay a phase, start its node later. A new node has its own clock. Match position and velocity explicitly across that boundary. Use index-based `stagger` for uniform delays and keep every start inside the parent.

## Spatial references, curves and paths

Use identifier-safe sibling IDs such as `trail`. Read `trail.left`, `.right`, `.top`, `.bottom`, `.width`, `.height`, `.centerX`, `.centerY`, `.anchorX` and `.anchorY`. Bounds include transforms and ballistic motion. Read them in node `x`, `y`, `width`, `height`, `rotation`, curve formulas and path deformation. Colors, opacity and `follow.progress` cannot read sibling geometry.

Siblings resolve in dependency order and paint in document order. Use a shared driver to break cycles. Keep full IDs unique across the compiled scene and each referenced local name unambiguous among siblings. Shots, components and repeats add scopes. Geometry-dependent overlays sit outside row and column layout. A transparent guide works. Missing or ambiguous IDs fail validation. An inactive or collapsed path can hide its dependents. A mask root cannot follow a sibling.

- `motion_path` supplies a private SVG route. `follow` places the anchor on a sibling path or curve, with x/y offsets in parent pixels. Choose one. `orient:true` adds tangent rotation. For custom banking, keep it off and compute rotation directly. The example uses one progress formula for both reads.
- `curve` takes expression strings for x and y. `open` includes both endpoints. `closed` samples [0,1). Supply 2–4,096 samples, at least 3 for closed. `smooth:true` gives centripetal Catmull–Rom interpolation for fixed samples. Positive `tolerance` uses adaptive straight segments with the sample count as a cap. Select precision for the largest on-screen size and tightest bend.
- For a `ribbon`, supply full `width` as pixels or a formula along `u`. Tight bends can narrow the inside edge. Omit width to draw the two edges explicitly with `side` equal to −1 or +1. For a strip between two paths, use `lerp(pointX(a,u),pointX(b,u),(side+1)/2)` and its y counterpart.
- With `curve.guide`, `u` samples the guide by distance. x is tangential offset and y is normal offset in pixels. Read `gx`, `gy`, `tx`, `ty`, `nx`, `ny` and `length` for the sampled point, unit vectors and guide length. The guide position is already applied. A guided curve cannot also follow a route.

```json
{
  "width":640,"height":360,"duration":3,
  "nodes":[
    {"kind":"curve","id":"trail","fill":"#00000000","stroke":"#86CACC","stroke_width":2,
     "curve":{"samples":48,"smooth":true,"x":"=50+540*u","y":"=180+60*sin(TAU*u+time)"}},
    {"kind":"ellipse","id":"bead","width":26,"height":12,"vars":{"p":"=smoothstep(0,1,progress)"},
     "follow":{"target":"trail","progress":"=p"},"rotation":"=.6*tangentAngle(trail,p)"},
    {"kind":"ellipse","width":6,"height":6,"fill":"#FCD881","x":"=bead.anchorX-3","y":"=bead.top-12"}
  ]
}
```

- `deform` remaps a native path or SVG path element. `sourceX` and `sourceY` are local source coordinates. `u` is normalized horizontal position in the path bounds, or vertical for zero width. With `deform.guide`, x is a clamped distance fraction and y is a normal offset. To keep multiple details registered, use a common source span, such as `{"guide":"trail","x":"=sourceX/540","y":"=sourceY"}` for paths authored from x=0 to 540 around y=0. Otherwise each detail defaults to its own bounds.
- `reveal` trims visible length. `morph` interpolates compatible SVG verbs and conic weights. Use `boolean` with `op` set to `union`, `intersect` or `difference` plus a second local `path` for static geometry. Boolean paths cannot morph. For SVG element motion, set the pivot in local SVG units and use the parent SVG space for its route.

## Two-bone motion

For a downward limb, positive bend puts the joint to the right. A fixed sign avoids elbow flips. The solver clamps unreachable distances for the middle joint. Keep the endpoint distance between `abs(l1-l2)` and `l1+l2` to maintain both lengths when drawing the endpoint itself. With three samples, the following piecewise linear interpolation visits the root, solved joint and tip exactly.

```json
{
  "width":320,"height":240,"duration":2,
  "nodes":[
    {"kind":"ellipse","id":"tip","width":10,"height":10,"x":"=191+18*sin(TAU*progress)","y":160},
    {"kind":"curve","fill":"#00000000","stroke":"#F3BD77","stroke_width":6,"stroke_join":"round",
     "vars":{"bx":"=tip.centerX","by":"=tip.centerY",
       "jx":"=ik2X(80,60,bx,by,94,90,1)","jy":"=ik2Y(80,60,bx,by,94,90,1)"},
     "curve":{"samples":3,
       "x":"=lerp(80,jx,min(2*u,1))+max(2*u-1,0)*(bx-jx)",
       "y":"=lerp(60,jy,min(2*u,1))+max(2*u-1,0)*(by-jy)"}}
  ]
}
```

## Ballistics and impacts

Displacement after t seconds is `v*t + 0.5*a*t*t` on each axis. Supply velocity in pixels/s and acceleration in pixels/s². Both accept constants or time-independent expressions, including repeat seeds. Positive y is downward. `floor` is the maximum downward displacement from the starting position and requires positive vertical acceleration. `restitution` in [0,1] sets bounce speed relative to arrival speed and requires a floor.

`on_impact` schedules one component at the first downward crossing of a fixed horizontal `boundary_y` in parent content coordinates. Use free layout, constant-in-time x/y and point offsets, and no follow, motion path or slide transition on the emitter. The optional `point` is relative to the authored origin, default [0,0]. The response inherits repeat context and starts its own clock at the computed contact position. It does not stop the emitter. Use a floor, mask or timed opacity if needed.

Here the bottom of the ball starts at y=40. After one second it reaches y=160 and starts the ring at (104,160). The floor distance is 120.

```json
{
  "width":320,"height":200,"duration":2,
  "library":{"components":{"ring":{"nodes":[
    {"kind":"ellipse","x":-40,"y":-6,"width":80,"height":12,"stroke":"#9DEEDD",
     "stroke_width":2,"fill":"#00000000","scale":"=.1+progress","opacity":"=1-progress"}
  ]}}},
  "nodes":[{"kind":"ellipse","x":52,"y":24,"width":16,"height":16,
    "ballistic":{"velocity":[44,0],"acceleration":[0,240],"floor":120,"restitution":0.5},
    "on_impact":{"point":[8,16],"boundary_y":160,"use":"ring"}}]
}
```

For a transfer from `follow` to free fall, evaluate the outgoing center at the boundary. With a centered 20 × 20 circle, subtract (10,10) to get the new top-left. Estimate velocity from the last two centers using `(p1-p0)*fps` for consecutive frames. Use parent-space positions before camera motion. If the attachment is rotating or scaling, track the actual release point.

## Rope and taper

Use an independent open curve with 2–64 distinct consecutive samples and a clip up to 120 seconds. Initial positions define rest lengths. The first pin follows the curve expression at `u=0`. `pin_end:true` also pins `u=1`. Acceleration is a constant pair, damping is velocity loss in [0,1] per 1/120 second, and adaptive sampling is unavailable. You can animate a pin with local time. Pin formulas cannot reference siblings. Share motion through a library function when a moving object and a rope need the same driver.

```json
{
  "width":320,"height":240,"duration":3,
  "nodes":[
    {"kind":"curve","id":"cord","opacity":0,
     "curve":{"samples":18,"x":"=70+24*sin(3*time)+125*u","y":"=35+65*u",
              "rope":{"acceleration":[0,380],"damping":0.035}}},
    {"kind":"curve","fill":"#E26C58",
     "curve":{"mode":"ribbon","guide":"cord","samples":36,"smooth":true,
              "x":"=0","y":"=2*u*sin(4*PI*u-5*time)","width":"=14-10*u"}}
  ]
}
```

## Color, texture and projection

- Use `#RRGGBB`, `#RRGGBBAA`, HSL or color keyframes. Color keyframes mix premultiplied linear RGB and linear alpha. Gradient `from`, `to` and stop colors can animate. Interior `at` values must increase strictly between 0 and 1. Use animated `angle` in degrees for linear gradients or a fixed `radial` center and positive radius.
- Shape `texture` modulates fill alpha. For grain try `{"frequency":[0.04,0.08],"octaves":3,"seed":7}`. Frequencies are cycles per local pixel in [0,1], with at least one positive. Use 1–8 octaves. `displacement` takes a `noise` object with the same settings and an animated `scale` in local pixels. It acts before blur. Use `mask` for alpha clipping and `blend` for compositing. Modes are `normal`, `multiply`, `screen`, `overlay`, `add`, `difference` and `destination_in`. These tools do not sample the background for physical refraction.
- `anchor_x` and `anchor_y` are normalized and default to 0.5. Scale is uniform. Use clockwise `rotation`, `tilt_x`, `tilt_y` in degrees and `z` in pixels toward the viewer. Check the whole tilted extent against `focal_distance`, including overshoot. A scene or group `camera` can follow a direct child's transformed bounds with fixed positive `zoom`. Depth preserves layer order.

For version differences, inspect `src/expression.rs` for functions and scope, `src/curve.rs` and `src/paths.rs` for geometry, `src/scene.rs` and `src/render.rs` for spatial resolution, and `src/physics.rs` and `src/director.rs` for motion and event scheduling.
