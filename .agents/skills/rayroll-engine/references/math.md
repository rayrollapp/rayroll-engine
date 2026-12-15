# rayroll-engine math reference

## Expression functions

Use a string beginning with `=` in an animated field. Names are case sensitive. `time` and `duration` are local seconds, `progress` is their ratio, `width` and `height` are canvas pixels, and `index` and `count` refer to the nearest repeat. Without a repeat they are 0 and 1. `TAU` is 2 × `PI`. Positive y points down. Under a node with `ballistic.floor`, `bounceTime` is seconds since the latest floor contact and negative before the first. Children share it. Elsewhere it is invalid.

| Call | Meaning and use |
|---|---|
| `sin(x)`, `cos(x)`, `tan(x)` | Radians. Use `sin(TAU*progress)` for a seamless single cycle. |
| `asin(x)`, `acos(x)`, `atan2(y,x)` | Return radians. The first two require −1 ≤ x ≤ 1. Multiply by `180/PI` for rotation. |
| `abs(x)`, `sqrt(x)`, `pow(x,p)`, `exp(x)`, `log(x)` | Magnitude, square root, power, exponential and natural log. Use `exp(-3*time)` for decay. Guard roots and logs against invalid domains. |
| `nth(i,v0,v1,...)` | Value at floored index i, counting from 0. Use it for chart data or per-copy choices with `index`. An index outside the list is invalid. Only the chosen value is evaluated. The list shares the 96-term limit. |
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
| `nearestU(id,x,y)` | Approximate closest fraction of full transformed arc length, in [0,1]. Use the result with point, normal or tangent readers. |
| `distanceToPath(id,x,y)` | Unsigned distance in parent pixels to the nearest point on the path. A point inside a closed shape can have positive distance to its outline. |
| `boneX(id,bone)`, `boneY(id,bone)`, `boneX(id,bone,px,py)`, `boneY(id,bone,px,py)` | Posed joint of a sibling's rig bone, or the rig point (px, py) carried by that bone, in parent pixels. See [SVG rigs and poses](#svg-rigs-and-poses). |
| `=hsl(h,s,l)` | Color fields only. Hue in degrees, saturation and lightness in [0,100]. Put transparency in opacity or hex alpha. |

Use `+ - * / %`, unary minus, parentheses and scientific notation. All intermediate values must be finite. Division or modulo by zero and reversed random bounds fail. For an even distribution including both endpoints, use `index/max(1,count-1)`. For a closed loop, use `index/count` to avoid a duplicate endpoint.

## Reuse and timing

- `vars` takes numbers or `=` expressions. A node's children and mask have their own scopes. Define shared pure formulas in `library.functions` with `args` and `body`. The compiler rejects built-in function names, including path readers and `hsl`, even with different argument counts. Rename conflicting definitions and their calls. Dependencies must be acyclic. Repeated arguments share a result within one expression evaluation. Curve values can vary per sample.
- Keep each authored numeric expression within 1,024 bytes including `=`, and each library function body within 1,024 bytes. Compiled numeric programs have a separate 16,384-byte budget. Allow 96 local variables per node, 96 bindings per program and 96 terms per statement. Split long source formulas with `vars`. If expansion exceeds the compiled budget, reuse identical calls or simplify the function body.
- Fix errors at the reported node and field using the original expression. The compiler resolves variable names in arithmetic while preserving sibling IDs and field names. It only compiles schema-declared formulas and colors. Leave generated `@0` references and semicolon-separated statements in compiled Core JSON.
- Use `library.components` and `use` for groups, including variants via `props`. Whole `${name}` substitutions preserve JSON types. Use typed slots for static gradient definitions, paths or deformation objects. Substitution happens before repeat expansion. Use expressions for per-copy variation in animatable fields. Inner repeats hide the outer index. The expansion budget is 20,000 nodes per expansion, with nesting up to 32 levels.
- With `{"use":"badge","repeat":2,"vars":{"big":"=10+index"},"props":{"s":"=big"}}`, a child can use `"width":"${s}"` or `"height":"=${s}*2"`. Inside the prop, `index` and `count` belong to the caller. If the child repeats three times, widths are 10, 10, 10 in the first badge and 11, 11, 11 in the second. In `"x":"=index*${s}"` the explicit `index` belongs to the child. Time-dependent props still use the receiving node’s clock. A text field receiving `${s}` displays `=big` literally. Inside a placeholder, `"text":"{=${s}:1}"` shows the prop's value.
- Keyframe easing applies to the outgoing interval. Options are `linear`, `step`, `ease_in`, `ease_out`, `ease_in_out` and `spring`. A physical spring instead takes `{"from":0,"to":1,"spring":{"mass":1,"stiffness":160,"damping":16,"velocity":0}}`. Mass and stiffness must be positive. Damping is nonnegative. Velocity is in property units per second.
- Node starts are parent-relative and ends exclusive. Springs and `ballistic` begin at local time zero. Use `release` to start free flight later on the same node. When switching nodes, match position and velocity across their separate clocks. Use index-based `stagger` for uniform delays and keep every start inside the parent.

## Text pieces and computed text

`"split":"letters"` or `"words"` turns one text node into a piece per letter or word. Each piece reads `index` and `count`, takes `stagger` and gets a scoped ID, like `repeat`. Place it in a `row` group so the pieces flow in order. Letters keep spaces as no-break spaces. Words drop whitespace, so space them with the row `gap`. Letters split by character, so use words for joined scripts such as Arabic and Urdu and for combining marks. A split node cannot repeat or contain placeholders.

In `text`, `{=expr}` shows a number rounded to an integer and `{=expr:N}` keeps N decimals from 0 to 6. Ties round away from zero. Placeholders use the node clock, `vars` and library functions. Sibling geometry is unavailable. Text without `{=` is unchanged.

```json
{
  "width":480,"height":160,"duration":2,"background":"#101820",
  "nodes":[
    {"kind":"group","layout":"row","x":20,"y":20,"children":[
      {"kind":"text","split":"letters","text":"Hello there","font_size":40,"stagger":0.04,
       "opacity":"=smoothstep(0,.3,time)","y":"=12*(1-smoothstep(0,.3,time))"}]},
    {"kind":"text","x":20,"y":90,"font_size":32,"vars":{"m":"=floor(12*progress)"},
     "text":"Month {=m+1}: {=nth(m,12,15,11,18,22,25,24,28,30,27,33,36):1}k"}
  ]
}
```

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

- `deform` remaps a native path or SVG path element. On any other node, such as a group, image, video, text or SVG, it bends the finished picture on a 32 × 32 grid, with `sourceX` and `sourceY` in the node box. Content outside the box is cut off, so pad a group around strokes and overhangs. `sourceX` and `sourceY` are local source coordinates. `u` is normalized horizontal position in the path bounds, or vertical for zero width. With `deform.guide`, x is a clamped distance fraction and y is a normal offset. To keep multiple details registered, use a common source span, such as `{"guide":"trail","x":"=sourceX/540","y":"=sourceY"}` for paths authored from x=0 to 540 around y=0. Otherwise each detail defaults to its own bounds.
- `reveal` trims visible length. `morph` interpolates compatible SVG verbs and conic weights. List further targets in `morph.also`, each with its own `to` and `progress`. Every target adds its own offset from the original, so a smile and a raised brow combine without undoing each other. Use `boolean` with `op` set to `union`, `intersect` or `difference` plus a second local `path` for static geometry. Boolean paths cannot morph. For SVG element motion, set the pivot in local SVG units and use the parent SVG space for its route.

## Nearest points

Supply a bare sibling ID and a query point in the same parent space. Queries use the whole transformed path before reveal. They skip gaps between contours and approximate curved segments with short straight pieces. A ribbon is a closed outline, so use an open guide for its centerline. A nearest point can jump between branches as the query moves. Use a driven fraction for continuous travel.

Here the gold dot moves horizontally. The white marker stays on the rail and grows as the dot approaches. Read the fraction in `x` and `y` because `follow.progress` cannot read siblings.

```json
{
  "width":320,"height":200,"duration":3,"background":"#102134",
  "nodes":[
    {"kind":"path","id":"rail","path":"M20 150Q160 10 300 150",
     "fill":"#00000000","stroke":"#87ADC9","stroke_width":2},
    {"kind":"ellipse","id":"probe","x":"=14+280*progress","y":54,
     "width":12,"height":12,"fill":"#FFC464"},
    {"kind":"ellipse","fill":"#FFFFFF",
     "vars":{"p":"=nearestU(rail,probe.centerX,probe.centerY)",
             "d":"=distanceToPath(rail,probe.centerX,probe.centerY)",
             "r":"=3+5*(1-smoothstep(15,60,d))"},
     "x":"=pointX(rail,p)-r","y":"=pointY(rail,p)-r","width":"=2*r","height":"=2*r"}
  ]
}
```

## SVG rigs and poses

This scene uses an SVG with a 64 × 64 viewBox and an element named `hand` centered at (30,20). Save the following as `arm.svg` beside the JSON.

```svg
<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">
  <circle id="hand" cx="30" cy="20" r="3" fill="orange"/>
  <path id="cloth" d="M10 32H30V42H10Z" fill="skyblue"/>
</svg>
```

```json
{
  "width":256,"height":256,"duration":2,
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

- **Rig.** List up to 256 bones, parents first. Pivots, tips and IK targets use root SVG user units in the original drawing. Bone x, y and clockwise rotation are local offsets. Limits are [minimum, maximum] degrees. Up to 64 IK chains solve in order after poses. Shared joints can move again. Use bend 1 or -1 to choose the elbow side and limits to forbid a fold. The opposite side is tried only when limits stop the chain bending the chosen way at all. A chain that bends the chosen way and meets a limit keeps that side, and its tip falls short smoothly. Set `strict: true` on a chain to fail `check` when its real tip misses by more than half a unit. The error names the cause: beyond the chain's full reach, inside its minimum reach, or a bone stopped at its joint limit.
- **Preferred angles.** A bone's `prefer` is a local rotation in degrees, within its limits. A chain without `bend` takes its elbow side from the shape its bones make at their `prefer` angles, with 0 for bones that have none. The side stays fixed for the whole clip. In chains of three or more bones, each joint keeps its preferred side and the bones share the distance as in that shape, so a target at the preferred tip gives the preferred pose. An explicit `bend` still sets the side. Without `prefer` the solver is unchanged. A straight preferred shape gives no side, so bend at least one joint.
- **Hands and feet.** A chain of two or more bones accepts `angle`, the clockwise degrees its tip bone keeps from the drawn direction. The other bones reach so the tip still lands on the target. Animate it to turn a wrist on its own.
- **Shared targets.** `outer: true` reads an IK `x` and `y` in the node's parent coordinates, the space of sibling `x` and `y`. Two characters that reach for `=handX` and `=handY` then meet without converting into each viewBox. This assumes the default `preserveAspectRatio`.
- **Native shapes.** A group takes the same `rig`, in its local pixels. A child with `"attach":{"bone":"lower"}` is carried by that bone about its anchor, with the same `at`, `weight` and `orient` as an SVG attachment. `at` is in the group's local pixels. Sibling references still read the child's unposed box.
- **Reading another rig.** `boneX(father, hand)` and `boneY(father, hand)` give the posed joint of bone `hand` on sibling `father` in the shared parent coordinates. `boneX(father, hand, 30, 64)` carries the rig point (30, 64), such as a fingertip, through the bone. Poses, IK and limits are included. Use them in x, y, rotation and IK `x` and `y`. For an IK target add `outer: true`. The reader resolves after the sibling, and a loop between two rigs is rejected as a dependency cycle. Bone names must be letters, digits or `_` to be read. A reader hides while its sibling is not drawn.
- **Poses.** Each clip maps bone names to [dx, dy, rotation] tracks. Entries in `rig.poses.clips` override matching `library.poses` names. Clips without layers stay idle. Layers blend in order from zero offset, or add weighted offsets with `additive: true`. Their weight runs from 0 to 1. Start is in SVG-local seconds and defaults to 0. Clip and weight clocks begin there, with progress reaching 1 at the SVG end. Pose offsets add to bone tracks before joint limits.
- **Attachments.** The element pivot is local. The optional `at` point is in root SVG units before the bone moves. Omit it to preserve the original offset. Animate weight from 1 to 0 to return to ordinary element motion. Set `orient: false` to follow position alone. A zero-scale element or ancestor hides the part until it reappears.
- **Mesh.** Supply a rectangular grid of 2–64 rows and columns, top to bottom and left to right. Each pin is a local [dx, dy] offset or a bone name in an object with optional `offset`. Set `bounds: [x,y,width,height]` to keep the grid fixed across morphs. Otherwise it spans the current path's control points. Bilinear interpolation moves endpoints and controls before reveal. Straight edges are split into rows plus columns pieces so they bend too.
- **Order.** An element `order` above 0 paints it in front of the whole SVG and below 0 behind it. At 0 it keeps its drawn place. Animate it to pass an arm in front of a body. Ordered elements draw in document order within each side. Do not nest them.
- **Relative order.** Add `"relative_to":"#torso"` to paint the element just above that element when `order` is positive and just below it when negative, for example an arm between the torso and the head. The other element must have a unique id and must not contain or sit inside the moved one. The SVG is then drawn in slices around it. A group that holds parts on both sides applies its own opacity, filter or blend to each slice separately, and content reused with `<use>` from outside `<defs>` can vanish in a slice.
- **Scope.** A rig and its attachments belong to one SVG or group. These constraints do not simulate collisions or physics joints. Mesh pins work on SVG paths. Other nodes bend with `deform`.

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

A planted foot stays still for a fraction d of each step cycle, then swings forward. `floor(p)+smoothstep(d,1,p%1)` is a staircase in cycles p with smooth risers. Here the foot sits on the ground under its x and the knee comes from `ik2X` and `ik2Y`. The hip advances 80 px/s, which matches a 64 px stride at 1.25 cycles per second.

```json
{
  "width":480,"height":240,"duration":4,"background":"#16222B",
  "library":{"functions":{
    "plant":{"args":["p","d"],"body":"floor(p)+smoothstep(d,1,p%1)"},
    "hipX":{"args":["t"],"body":"60+80*t"}}},
  "nodes":[
    {"kind":"path","id":"ground","path":"M0 200Q120 170 240 195T480 185",
     "fill":"#00000000","stroke":"#6F8C7A","stroke_width":3},
    {"kind":"curve","repeat":2,"fill":"#00000000","stroke":"#F3BD77","stroke_width":6,
     "stroke_join":"round","stroke_cap":"round",
     "vars":{"p":"=1.25*time+.5*index","hx":"=hipX(time)",
       "hy":"=pointY(ground,nearestU(ground,hx,190))-88",
       "fx":"=hx+64*(plant(p,.6)-p+.3)",
       "fy":"=pointY(ground,nearestU(ground,fx,190))-12*sin(PI*smoothstep(.6,1,p%1))",
       "kx":"=ik2X(hx,hy,fx,fy,50,50,1)","ky":"=ik2Y(hx,hy,fx,fy,50,50,1)"},
     "curve":{"samples":3,
       "x":"=lerp(hx,kx,min(2*u,1))+max(2*u-1,0)*(fx-kx)",
       "y":"=lerp(hy,ky,min(2*u,1))+max(2*u-1,0)*(fy-ky)"}},
    {"kind":"ellipse","width":30,"height":30,"fill":"#E26C58","vars":{"hx":"=hipX(time)"},
     "x":"=hx-15","y":"=pointY(ground,nearestU(ground,hx,190))-103"}
  ]
}
```

## Ballistics and impacts

Choose `ballistic` for flight from local time zero. Choose `release` for a moving object that detaches later. Give `release.at` a number of local seconds strictly between zero and the node duration. The engine freezes the independent `x` and `y` tracks at that instant, estimates incoming velocity from the preceding few milliseconds and keeps other tracks and children running. Set `release.velocity` to override the estimate, particularly at a jump or abrupt keyframe.

Use free layout for `release`. It cannot combine with `ballistic`, `follow`, `motion_path` or sibling-dependent `x` and `y`. To release from a moving attachment, drive both objects with the same library functions of time, accounting for their local clocks and anchor offsets.

In either mode, displacement after t seconds of flight is `v*t + 0.5*a*t*t` per axis. Supply velocity in pixels/s and acceleration in pixels/s² as constants or time-independent expressions. Positive y is downward. `floor` is the downward distance from launch and requires positive vertical acceleration. `restitution` in [0,1] sets bounce speed relative to arrival speed and requires a floor.

`on_impact` schedules one component at the first downward crossing of a fixed horizontal `boundary_y` in parent content coordinates. Use free layout with no route or slide transition. For `ballistic`, keep x/y fixed. For `release`, the compiler uses x/y at release. The optional constant `point` offset defaults to [0,0]. The response inherits repeat context and starts its own clock at contact. The emitter continues unless you stop or hide it.

Here the ball travels right at 44 px/s. It releases at 0.5 s with its bottom at (60,40). One second later the ring starts at (104,160). The floor distance is 120.

```json
{
  "width":320,"height":200,"duration":2,
  "library":{"components":{"ring":{"nodes":[
    {"kind":"ellipse","x":-40,"y":-6,"width":80,"height":12,"stroke":"#9DEEDD",
     "stroke_width":2,"fill":"#00000000","scale":"=.1+progress","opacity":"=1-progress"}
  ]}}},
  "nodes":[{"kind":"ellipse","x":"=30+44*time","y":24,"width":16,"height":16,
    "release":{"at":0.5,"acceleration":[0,240],"floor":120,"restitution":0.5},
    "on_impact":{"point":[8,16],"boundary_y":160,"use":"ring"}}]
}
```

`bounceTime` drives squash and stretch at each contact. Scale is uniform, so squash with `width` and `height` and shift the shape to keep its base on the floor. The group carries the flight. The child reads the shared contact clock.

```json
{
  "width":320,"height":240,"duration":3,"background":"#16222B",
  "nodes":[{"kind":"group","x":140,"y":20,"width":40,"height":40,
    "ballistic":{"acceleration":[0,900],"floor":160,"restitution":0.6},
    "children":[{"kind":"ellipse","fill":"#FFC464",
      "vars":{"k":"=.35*smoothstep(-.02,0,bounceTime)*exp(-14*max(bounceTime,0))"},
      "width":"=40*(1+k)","height":"=40*(1-k)","x":"=-20*k","y":"=40*k"}]}]
}
```

## Stepped state

Use `simulate` when the next position depends on the last one, such as particles bouncing off a drawn shape. `state` names one to eight values and where each starts. `step` gives a state's next value after one tick of `dt` seconds (1/120). Every rule reads the previous tick, so order does not matter. A state without a rule holds its value. The node's own fields, `vars` and rules read states by name. Children do not.

Rules can query sibling paths with `nearestU`, `distanceToPath`, `pointX`, `pointY`, `normalX` and `normalY`. Those siblings must hold still, because a rule sees them at their current pose on every tick. The node is placed by `x` and `y` outside row and column flow. A frame renders alone by replaying from tick zero, so keep clips at or under 120 seconds. `check` steps every frame and names the first rule that leaves the coordinate range. Measure contact from the true nearest point, as below: the direction from that point to the body is the surface normal, which also holds at corners and at the ends of an open path. A body that moves farther than its contact radius in one tick can jump the shape, so keep the radius above speed times `dt`. Compute the new velocity in `vars` and move with it in the same tick. That keeps springs and orbits from gaining energy and lets bodies roll off an edge. `x` and `y` place the top-left corner, so subtract half the size to centre a body on its state.

```json
{"width":320,"height":240,"fps":30,"duration":4,"background":"#101820","nodes":[
 {"kind":"path","id":"ramp","path":"M40 110 L200 200 L290 150","stroke":"#FFFFFF","stroke_width":2,"fill":"#00000000","width":320,"height":240},
 {"kind":"ellipse","repeat":40,"width":8,"height":8,"fill":"#40DDB0",
  "simulate":{
   "state":{"px":"=random(index,20,300)","py":"=random(index+99,-60,20)","vx":0,"vy":0},
   "step":{"vx":"=bx","vy":"=by","px":"=px+bx*dt","py":"=py+by*dt"}},
  "vars":{"fy":"=vy+900*dt","qx":"=px+vx*dt","qy":"=py+fy*dt",
          "uu":"=nearestU(ramp,qx,qy)",
          "ox":"=qx-pointX(ramp,uu)","oy":"=qy-pointY(ramp,uu)","dd":"=max(length(ox,oy),0.001)",
          "mX":"=ox/dd","mY":"=oy/dd","along":"=vx*mX+fy*mY",
          "hit":"=ceil(clamp(6-dd,0,1))*ceil(clamp(0-along,0,1))",
          "bx":"=vx-hit*1.5*along*mX","by":"=fy-hit*1.5*along*mY"},
  "x":"=px-4","y":"=py-4"}
]}
```

## Rigid bodies

Use `body` when solid objects should fall, stack, roll and push each other. Rapier steps the bodies of each group together at 120 Hz with gravity of 900 pixels/s² downward. Only siblings collide, so bodies in different groups pass through each other. A component is a group, so put `body` on the `use` node, not inside the component. A frame renders alone by replaying from tick zero, so keep clips at or under 120 seconds.

A body reads `x`, `y`, `width`, `height`, `rotation`, `scale` and `radius` once, when it starts. Give it a width and a height and keep those fields still. They may use `index`, `vars` and `random`, but not time or siblings. The body then moves its anchor point and rotation. It appears at its `start` with its starting velocity and stops colliding at its end. Use free layout. A body cannot combine with `ballistic`, `release`, `motion_path`, `follow` or `simulate`.

Rectangles, images, text and groups collide as boxes. A rectangle `radius` rounds the box and its weight follows the rounded outline. A radius of half the shorter side gives a capsule, or a circle when the sides are equal. Ellipses and `ball: true` collide as circles and need equal width and height. A path must be `fixed` and collides along its outline from both sides, without `morph`, `reveal` or `deform`. A fixed body with animated `x`, `y` or `rotation` follows its tracks and pushes moving bodies.

`bounce` (default 0.5) and `friction` (default 0.5) of a contact are the averages of the two bodies. `density` sets relative mass and `gravity` scales gravity per body. `velocity` in pixels/s and `spin` in clockwise degrees/s are read when the body starts. `drag` and `rolling` are linear and angular damping rates per second. They act in the air too, and `rolling` is not true rolling resistance. Boxes that land flat with a high `bounce` can start to spin. Joints are not available yet.

```json
{"width":320,"height":240,"fps":30,"duration":4,"background":"#101820","nodes":[
 {"kind":"path","path":"M20 60 L20 200 Q160 250 300 200 L300 60","stroke":"#C9D6DF","stroke_width":3,"fill":"#00000000","width":320,"height":240,"body":{"fixed":true,"friction":0.7}},
 {"kind":"rectangle","x":[{"time":0,"value":40},{"time":2,"value":140,"easing":"ease_in_out"},{"time":4,"value":40}],"y":176,"width":14,"height":30,"fill":"#E26C58","body":{"fixed":true}},
 {"kind":"rectangle","repeat":6,"x":"=150+index*18","y":"=40-index*24","width":16,"height":16,"radius":3,"rotation":"=random(index,-30,30)","fill":"#40DDB0","body":{"bounce":0.1}},
 {"kind":"ellipse","x":200,"y":10,"width":24,"height":24,"fill":"#FFD166","start":1,"body":{"velocity":[-120,0],"spin":"=0-200","rolling":0.5}}
]}
```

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

A rope replays from its first tick, so its pins cannot read siblings. Define shared motion once as library functions of time instead. Here the string runs from the hand to `kiteX(time)`, `kiteY(time)` with both ends pinned. Its initial sag sets the slack. The tail is a second rope pinned at the same point, and the kite path uses the same functions. Siblings can still read a rope, so the bows sit on the tail with `pointX` and `pointY`.

```json
{
  "width":480,"height":320,"duration":4,"background":"#9CC9E6",
  "library":{"functions":{
    "kiteX":{"args":["t"],"body":"300+40*sin(.9*t)"},
    "kiteY":{"args":["t"],"body":"90+25*sin(1.3*t+1)"}}},
  "nodes":[
    {"kind":"curve","fill":"#00000000","stroke":"#FFFFFF","stroke_width":1.5,
     "curve":{"samples":24,"smooth":true,
       "x":"=lerp(80,kiteX(time),u)","y":"=lerp(290,kiteY(time),u)+40*sin(PI*u)",
       "rope":{"acceleration":[0,240],"pin_end":true,"damping":0.06}}},
    {"kind":"curve","id":"tail","fill":"#00000000","stroke":"#E26C58","stroke_width":2,
     "curve":{"samples":16,"smooth":true,"x":"=kiteX(time)+20*u","y":"=kiteY(time)+40+90*u",
       "rope":{"acceleration":[70,120],"damping":0.05}}},
    {"kind":"ellipse","repeat":4,"width":10,"height":6,"fill":"#FCD881",
     "vars":{"p":"=(index+1)/5"},"x":"=pointX(tail,p)-5","y":"=pointY(tail,p)-3"},
    {"kind":"path","path":"M20 0L40 30L20 70L0 30Z","fill":"#E26C58","stroke":"#7A2E2E",
     "stroke_width":2,"x":"=kiteX(time)-20","y":"=kiteY(time)-30"}
  ]
}
```

## Color, texture and projection

- Use `#RRGGBB`, `#RRGGBBAA`, HSL or color keyframes. Color keyframes mix premultiplied linear RGB and linear alpha. Gradient `from`, `to` and stop colors can animate. Interior `at` values must increase strictly between 0 and 1. Use animated `angle` in degrees for linear gradients or a fixed `radial` center and positive radius.
- Shape `texture` modulates fill alpha. For grain try `{"frequency":[0.04,0.08],"octaves":3,"seed":7}`. Frequencies are cycles per local pixel in [0,1], with at least one positive. Use 1–8 octaves. `displacement` takes a `noise` object with the same settings and an animated `scale` in local pixels. It acts before blur. Use `mask` for alpha clipping and `blend` for compositing. Modes are `normal`, `multiply`, `screen`, `overlay`, `add`, `difference` and `destination_in`. These tools do not sample the background for physical refraction.
- `anchor_x` and `anchor_y` are normalized and default to 0.5. Scale is uniform. Use clockwise `rotation`, `tilt_x`, `tilt_y` in degrees and `z` in pixels toward the viewer. Check the whole tilted extent against `focal_distance`, including overshoot. A scene or group `camera` can follow a direct child's transformed bounds with fixed positive `zoom`. Depth preserves layer order.

For version differences, inspect `src/expression.rs` for functions and scope, `src/curve.rs` and `src/paths.rs` for geometry, `src/scene.rs` and `src/render.rs` for spatial resolution, and `src/physics.rs` and `src/director.rs` for motion and event scheduling.
