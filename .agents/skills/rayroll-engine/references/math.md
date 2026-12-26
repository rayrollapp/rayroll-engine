# rayroll-engine math reference
Use for trigonometry, expressions, math functions, formulas, easing, interpolation, noise, random seeds, vector operations and expression limits.

This page lists what is available. [Build from maths](../guides/build-from-maths.md) shows how to turn a subject into formulas.

## Expression functions

Use a string beginning with `=` in an animated field. Names are case sensitive. `time` and `duration` are local seconds, `progress` is their ratio, `width` and `height` are canvas pixels, `viewportWidth` and `viewportHeight` are local dimensions available in camera expressions only, and `index` and `count` refer to the nearest repeat. Without a repeat they are 0 and 1. `TAU` is 2 × `PI`. Positive y points down. Under a node with `ballistic.floor`, `bounceTime` is seconds since the latest floor contact and negative before the first. Children share it. Elsewhere it is invalid.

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
| `boneX(id,bone)`, `boneY(id,bone)`, `boneX(id,bone,px,py)`, `boneY(id,bone,px,py)` | Posed joint of a sibling's rig bone, or the rig point (px, py) carried by that bone, in parent pixels. See [rigging](../guides/characters/rigging.md). |
| `=hsl(h,s,l)` | Color fields only. Hue in degrees, saturation and lightness in [0,100]. Put transparency in opacity or hex alpha. |

Use `+ - * / %`, unary minus, parentheses and scientific notation. All intermediate values must be finite. Division or modulo by zero and reversed random bounds fail. There are no comparison or logical operators. `ceil(clamp(x,0,1))` is 1 for positive x and 0 otherwise. For an even distribution including both endpoints, use `index/max(1,count-1)`. For a closed loop, use `index/count` to avoid a duplicate endpoint.

- Keyframe easing applies to the outgoing interval. Options are `linear`, `step`, `ease_in`, `ease_out`, `ease_in_out` and `spring`. A physical spring instead takes `{"from":0,"to":1,"spring":{"mass":1,"stiffness":160,"damping":16,"velocity":0}}`. Mass and stiffness must be positive. Damping is nonnegative. Velocity is in property units per second.
- Node starts are parent-relative and ends exclusive. Springs and `ballistic` begin at local time zero. Use `release` to start free flight later on the same node. When switching nodes, match position and velocity across their separate clocks. Use index-based `stagger` for uniform delays and keep every start inside the parent.

- A computed value must be finite and stay within the range of a constant on every frame, for example opacity from 0 to 1 and scale of at least 0. Only `reveal` and path `progress` clamp to 0–1. `check` and `render` test every frame and name the first failing node and frame. `frame` tests time 0 and the frame it draws.

- Keep each authored numeric expression within 1,024 bytes including `=`, and each library function body within 1,024 bytes. Compiled numeric programs have a separate 16,384-byte budget. Allow 96 local variables per node, 96 bindings per program and 96 terms per statement. Split long source formulas with `vars`. If expansion exceeds the compiled budget, reuse identical calls or simplify the function body.
