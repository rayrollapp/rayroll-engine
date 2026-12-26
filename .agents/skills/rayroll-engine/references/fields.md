# Every field
Use for field names, allowed values, defaults and the shape of each object.

**Number** means a constant, a `"=formula"`, keyframes `[{"time":0,"value":1,"easing":"linear"}]` or a spring `{"from":0,"to":1,"spring":{"mass":1,"stiffness":160,"damping":16}}`. **Color** means `#RRGGBB`, `#RRGGBBAA`, `=hsl(h,s,l)` or color keyframes. Every other field is a constant and cannot animate, including both anchors. A default follows `=`. Unknown fields are errors.

**Scene** `duration` (required), `nodes`, `width`=1920, `height`=1080, `fps`=30, `speed`=1, `background` color, `camera` {`follow` or optional Number `x` and `y`, Number `zoom`=1}, `audio`, `library`, `params`, `focal_distance`=1200.

**Project** uses `sequence` in place of `nodes` and `duration`. Set `camera` on shots or groups. Positive `speed` defaults to 1 on projects, scenes and shots. Director emits shot speed on timed top-level groups and their audio tracks. **Library** `functions`, `components`, `poses`, `templates`, `motions`, `transitions`, `tokens`, `assets`.

## Node

- **Kind** `group`, `rectangle`, `ellipse`, `path`, `curve`, `text`, `image`, `video`, `svg`. A node with `use` has no `kind`.
- **Numbers** `x`, `y`, `width`, `height`, `rotation`, `scale`=1, `opacity`=1, `order`=0, `blur`=0, `radius`, `stroke_width`, `font_size`=48, `tilt_x`, `tilt_y`, `z`, `reveal`.
- **Paint** `fill` color, `stroke` color, `gradient`, `texture`, `displacement`, `blend`=normal, `mask` node, `stroke_cap` butt, round, square, `stroke_join` miter, round, bevel.
- **Box** `anchor_x`=0.5, `anchor_y`=0.5, `layout` free, row, column, `gap`, `padding`, `align` and `justify` start, center, end, `clip`=false, `children`, `camera`.
- **Time** `start`=0, `duration`, `stagger`, `trim`, `enter` and `exit` {`kind`, `duration`=0.5} with kind fade, slide_left, slide_right, slide_up, slide_down, wipe.
- **Reuse** `id`, `vars`, `repeat`, `use`, `props`, `motion`, `asset`, `src`.
- **Text** `text`, `font`=Arial, `bold`, `text_align` start, center, end, `split` letters, words.
- **Shape and motion** `path`, `curve`, `deform`, `morph`, `boolean`, `follow`, `motion_path`, `ballistic`, `release`, `on_impact`, `body`, `simulate`, `rig`, `attach`, `elements`.

## Objects

| Field | Contents |
|---|---|
| `curve` | `samples`, `x`, `y` required. `mode` open, closed, ribbon. `smooth`, `tolerance`, `guide`, `width` (ribbon), `rope` {`acceleration`, `damping`=0, `pin_end`} |
| `gradient` | `from`, `to` required. `angle`=0, `stops` [{`at`, `color`}], `radial` {`center`, `radius`} |
| `texture` | `frequency` [x,y], `octaves` 1–8, `seed`=0, both whole numbers |
| `displacement` | `noise` (as `texture`), `scale` number |
| `deform` | `x`, `y` formulas, `guide` |
| `morph` | `to`, `progress` required, `also` |
| `boolean` | `op` union, intersect, difference, `path` |
| `follow` | `target`, `progress` required, `orient` |
| `motion_path` | `path`, `progress` required, `orient` |
| `ballistic` | `velocity`, `acceleration` pairs, `floor`, `restitution`=0 |
| `release` | `at` required, then as `ballistic` |
| `on_impact` | `boundary_y`, `use`, `point`=[0,0], `props` |
| `body` | `fixed`, `ball`, `bounce`=.5, `friction`=.5, `density`=1, `gravity`=1, `drag`, `rolling`, `velocity`, `spin` |
| `simulate` | `state` of up to 8 names, `step` formulas |
| `rig` | `bones` [{`name`, `pivot`, `parent`, `x`, `y`, `rotation`, `limits`, `prefer`}], `ik` [{`root`, `bone`, `tip`, `x`, `y`, `bend`, `angle`, `outer`, `strict`}], `poses` {`clips`, `layers` [{`clip`, `weight`, `start`, `additive`}]} |
| `attach` | `bone` required, `at`, `weight`=1, `orient`=true |
| `elements` | `target` required, `pivot`, `x`, `y`, `rotation`, `scale`, `opacity`, `order`, `relative_to`, `reveal`, `morph`, `motion_path`, `deform`, `attach`, `mesh` {`pins`, `bounds`} |
| `audio` | [{`src` or `asset`, `start`, `trim`, `duration`, `volume`=1 (nonnegative number or keyframe array)}] |
| `functions` | name: {`args`, `body`} |
| `components` | name: {`props`, `nodes`} |
