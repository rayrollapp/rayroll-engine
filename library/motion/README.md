# Motion bases

`motion.json` is one library with four components and a few small maths helpers. Point a scene at it with `"library": "motion.json"` (the path is relative to the scene). A scene takes only one library, so to add your own functions, copy `motion.json` and extend the copy.

Choose colors from the project brief. Supply color inputs in the caller’s `props` or the project’s `params`. Examples use `${role}` slots. Bind every role before use, including a fully transparent `clear` for unfilled paths. HSL inputs are numeric.

| Component | Required palette inputs |
|---|---|
| `particles` | `hue`, `hue2`, `sat`, `light`, `light2` |
| `ball` | `fill`, `mark` |
| `wander` | `hue`, `huevar`, `sat`, `light` |
| `walker` | `limb`, `far`, `body`, `head`, `clear` |

## How the reuse works

A node inside a component cannot read a path that sits outside the component. So every component that touches a shape takes the shape as a prop: a whole path or curve node, passed in and drawn inside the component.

- Colliders must have `"id": "wall"`. The walker's ground must have `"id": "ground"`.
- To share one shape between two components, pass the visible copy to one and a copy with `"opacity": 0` to the other. You can also draw the shape yourself outside and pass invisible copies.
- The shape is drawn inside the component's group, so a `blur` on the `use` node blurs the shape too. Pass an invisible collider and draw the visible one outside if that matters.
- One path can hold several pieces (`M… M…`). All of them collide.
- Props that are expressions are worked out in the caller's scope. They cannot see values inside the component, such as a particle's age.

### Shared helpers

| Function | What it does |
|---|---|
| `pos(x)` | 1 if x > 0, else 0. Used as an "if". |
| `side(ax,ay,bx,by)` | −1 when the current and next positions sit on opposite sides of the nearest point (the body crossed the line this tick), else 1. |
| `bounce(al,e)` | Normal speed change on impact. `al` is speed along the contact normal. Restitution `e` fades out below about 15–60 px/s so resting bodies don't jitter. |
| `grip(slip,j,mu,k)` | Friction impulse, capped at `mu*j`. `k` is the spin inertia (0.4 = solid ball, 1000 = no spin). |
| `rad(d)` | Degrees to radians. |
| `launchX/Y(seed,speed,angle,spread)` | Random launch velocity in a cone. |
| `cycle(t,life)` | Lifetime cycle number, used for respawning. |
| `curlX/Y(x,y,t)` | Swirling, divergence-free drift from `noise2`. |
| `turnTo(h,x,y)` | Signed turn in radians from heading h toward direction (x,y). |
| `plant(p,d)`, `footDX(p,d,s)`, `lift(p,d,h)` | Foot staircase, foot offset from the hip, foot lift curve. |
| `bone(a,j,b,u)`, `bone3(a,b,c,e,u)` | Polylines through 3 or 4 points for limb curves. |

### The contact rule (particles, ball, wander)

Each tick: apply forces, predict the next position q, and find the nearest point on `wall` to q. The normal is the direction from that point to q, so corners and open ends act like real corners and ends, with no invisible extension of the line. If the step crossed the line, the normal flips back to the side the body came from. Inside the contact radius, the speed into the wall is reflected (`bounce`), friction is applied (`grip`), and the body is pushed back out to exactly the radius. The push-out stops bodies sinking, and the crossing test stops fast particles tunnelling through thin lines.

## 1. Particles: `particles`

Gravity, drag, noise wind, bounce and friction against one shape, fade over life. Emits from a point or along a line. Each particle respawns at the emitter every `life` seconds with a new random seed, so the stream runs for the whole clip.

Props: `collider`, `n` (count), `every` (seconds between first births), `life`, `seed`, `x0 y0 x1 y1` (emitter line; equal ends = point), `speed`, `angle` (degrees, 90 = down, −90 = up), `spread` (degrees), `g`, `drag` (per second), `wind` (px/s²), `e`, `mu`, `size`, `grow`, colour `hue hue2 sat light light2` (start → end of life), `alpha`, `fadein`, `fadeout` (fractions of life), `blend`, `curl`, `cscale`.

```json
{"use": "particles", "props": {
  "collider": {"kind": "path", "id": "wall", "path": "M60 150 L250 205", "stroke": "${obstacle}", "stroke_width": 2, "fill": "${clear}"},
  "hue": "${rainHue}", "hue2": "${rainHue2}", "sat": "${rainSat}", "light": "${rainLight}", "light2": "${rainLight2}",
  "n": 100, "every": 0.025, "life": 2.5, "x0": 40, "y0": -10, "x1": 600, "y1": -10,
  "speed": 260, "angle": 90, "g": 900, "e": 0.45, "mu": 0.15, "size": 5}}
```

Limits:
- Particles cannot see each other. They pile up on top of one another instead of stacking.
- `(n-1)*every` must be shorter than the clip, because every particle has to be born inside it. For a steady stream use `every ≈ life/n`.
- Colour is HSL numbers, not hex, because colour changes with age.
- Cost: 300 particles for 5 s took about 9 s to check and 18 s to render here.


## 2. Solid body: `ball`

One ball with a radius. It bounces, rolls, and spins with its travel. It rolls over step edges and around bowls without sticking or sinking. Spin is a real state: friction turns sliding into rolling, so the ball speeds up on slopes like a rolling ball, not a sliding block.

Props: `collider`, `r`, `x y` (centre), `vx vy`, `spin` (rad/s, clockwise), `g`, `drag`, `e`, `mu`, `roll` (rolling resistance, 0 = none, about 0.02 hard floor, 0.07 grass), `k` (0.4 solid ball, 0.5 disc, 0.67 hollow), `fill`, `mark`.

```json
{"use": "ball", "props": {
  "collider": {"kind": "path", "id": "wall", "path": "M0 80 L120 80 L120 112 L185 112 L185 160 L300 160", "stroke": "${obstacle}", "stroke_width": 3, "fill": "${clear}"},
  "fill": "${ball}", "mark": "${mark}", "r": 16, "x": 30, "y": 63, "vx": 110, "e": 0.45, "mu": 0.6}}
```

Limits:
- One ball against fixed shapes only. Two balls pass through each other.
- Contact is measured to the line's centre, so the ball overlaps half the stroke width. Add half the stroke to `r` if that shows.
- The ball should move less than its radius per tick (`r*120` px/s). A crossing guard catches most faster cases.
- Children of the ball are drawn in a group placed by the state. Add your own markings by copying the component.


## 3. Flow: `particles` with curl, plus `wander`

### Smoke and fire

Use `particles` with negative `g` (rising), high `drag`, `curl` for swirling, and `grow` for puffs that swell (or shrink, for flames). Put `blur` on the `use` node for softness. Use `"blend": "add"` for fire. Flow still collides with the collider, so smoke pools under a ceiling and spills round its end.

```json
{"use": "particles", "blur": 6, "props": {
  "n": 170, "every": 0.026, "life": 4.6, "x0": 135, "y0": 312, "x1": 175, "y1": 312,
  "speed": 60, "angle": -90, "spread": 90, "g": -125, "drag": 1.2, "curl": 180, "cscale": 0.009,
  "e": 0, "size": 16, "grow": 2.2, "hue": "${smokeHue}", "hue2": "${smokeHue2}", "sat": "${smokeSat}", "light": "${smokeLight}", "light2": "${smokeLight2}",
  "alpha": 0.4, "fadein": 0.1, "fadeout": 0.7}}
```

`curl` is swirl strength in px/s². `cscale` is the swirl size (smaller = bigger eddies).

### Wander: `wander`

Many agents drift with noise steering, turn away from one shape before reaching it, and stay inside a soft oval region. A hard push-out keeps them from ever crossing the shape.

Props: `collider`, `n`, `seed`, spawn box `x0 y0 x1 y1`, region `cx cy rx ry`, `speed`, `turn` (noise turning), `look` (how early they turn away), `keep` (clearance), `steer` (how hard they turn), `size`, `hue huevar sat light`.

```json
{"use": "wander", "props": {
  "collider": {"kind": "path", "id": "wall", "path": "M240 120 C300 60 420 90 430 160 C440 230 340 260 280 240 C220 220 200 160 240 120 Z", "opacity": 0},
  "hue": "${wanderHue}", "huevar": "${wanderHuevar}", "sat": "${wanderSat}", "light": "${wanderLight}",
  "n": 40, "x0": 20, "y0": 20, "x1": 190, "y1": 340, "speed": 75, "look": 28, "keep": 8}}
```

Limits:
- No neighbour lookup, so no fluid pressure, no flocking and no crowd spacing. Smoke is a look, not a fluid. Agents overlap one another.
- Do not spawn agents inside a closed shape. The guard would keep them inside it.


## 4. Human rig: `walker`

A neutral mannequin made of strokes and an oval head. No simulation: everything is a formula of time. Feet stay planted while in stance, using the `plant` staircase. Knees and elbows come from `ik2X`/`ik2Y`. Hip height comes from the planted feet (the highest hip both stance legs can reach). That gives the natural rise and fall of walking and the flight phase of running. The feet and hip follow a ground path.

Props: `ground` (a path or curve with `"id": "ground"`), `gy` (rough ground height, used to find the ground under each foot), `x` (start hip x), `speed` (px/s, negative walks left), `stride` (px of travel per full gait cycle), `duty` (share of the cycle a foot is down: walk ≈ 0.6, run ≈ 0.3), `size` (height in px), `lift` (foot lift, fraction of size), `bob` (extra knee bend in stance, fraction of size, run ≈ 0.035), `lean` (degrees), `swing` (arm swing, fraction of size), `bend` (elbow bend 0–1), colours `limb`, `far`, `body`, `head`.

```json
{"use": "walker", "props": {
  "ground": {"kind": "path", "id": "ground", "path": "M-50 200 Q160 170 320 195 T700 185", "stroke": "${groundColor}", "stroke_width": 3, "fill": "${clear}"},
  "limb": "${limb}", "far": "${far}", "body": "${body}", "head": "${head}", "clear": "${clear}",
  "x": 40, "gy": 190, "speed": 96, "stride": 104, "size": 120}}
```

Run: `"speed": 230, "stride": 150, "duty": 0.3, "lift": 0.22, "bob": 0.035, "lean": 12, "swing": 0.16, "bend": 1`.

Limits:
- Keep `stride*duty/2` well under the leg length (0.52 × size), or the legs stretch at contact.
- Gentle slopes only. On steep ground the toe stays level and the hip may be out of reach.
- Side view only. Use the far limb color to separate overlapping limbs.
- Turning, stopping and starting are not built in. `speed` is constant and must not be 0 (direction is `speed/abs(speed)`). For standing, use another pose.
