# First scene and layer layout
Use for first scene, JSON structure, layout, units, layer order, masks, blend modes, color, gradients, texture and projection.

## Palette inputs

Colors follow from the [look you chose](../SKILL.md#choose-the-look): the light tints everything it reaches, shadows take the color of the surroundings, and surfaces of one material share a range. A material does not have to appear in its most familiar color.

Snippets in this skill use plain grey so they run unchanged. Replace every grey for the brief. To reuse a color, name it in top-level `params` and write `"${name}"`. Components take colors through `props`. SVG paints are set in the SVG itself.

```json
{
  "width": 640, "height": 360, "fps": 30, "duration": 2,
  "background": "#E4E4E4",
  "nodes": [
    {
      "kind": "ellipse", "id": "dot", "fill": "#4A4A4A",
      "width": 48, "height": 48, "y": 156,
      "x": [{"time": 0, "value": 40, "easing": "ease_in_out"}, {"time": 1.5, "value": 552}]
    }
  ]
}
```

Node kinds are `group`, `rectangle`, `ellipse`, `path`, `curve`, `text`, `image`, `video` and `svg`. See [every field](fields.md) for the rest.

Use pixels, seconds, clockwise degrees and #RRGGBB or #RRGGBBAA. Frames are zero-based. A node starts relative to its parent and disappears at its end. Keyframe times are local to the node. Easing belongs to the outgoing interval. Later siblings paint on top.

Only groups contain children. Free layout uses top-left offsets. In row and column layouts offsets apply after layout. Specify sizes for flex children. Unspecified dimensions fill the parent content area except for measured text. Paths use local SVG path coordinates. Shape gradients and strokes apply to rectangles, ellipses and paths. Media fills its box. Video holds the last decoded frame. Add sound explicitly in the scene audio array, including sound from a video. Font availability affects text metrics.

- `mask` takes one node whose alpha clips its layer. It uses the layer's box and clock. Wrap several shapes or a repeat in a group. `blend` is `normal`, `multiply`, `screen`, `overlay`, `add`, `difference` or `destination_in`.

## Color, texture and projection

```json
{
  "width": 320, "height": 180, "duration": 1, "background": "#E4E4E4",
  "nodes": [
    {"kind": "path", "x": 30, "y": 40, "width": 100, "height": 100, "path": "M0 100 L50 0 L100 100 Z",
     "gradient": {"from": "#A0A0A0", "to": "#303030", "angle": 90, "stops": [{"at": 0.4, "color": "#707070"}]}},
    {"kind": "ellipse", "x": 180, "y": 40, "width": 100, "height": 100,
     "gradient": {"from": "#FFFFFF", "to": "#505050", "radial": {"center": [35, 30], "radius": 80}}}
  ]
}
```

- **Give every path or curve a `width` and `height` if it has a gradient, rotates or scales.** They set the box for the gradient and the anchor and do not resize the drawing. Without them the box is the whole parent area, so the gradient spreads across the frame and the shape turns about the frame's center. `check` cannot notice. Start the drawing at 0,0 so it fills its box. Radial `center` and `radius` are in the node's local pixels.
- Use `#RRGGBB`, `#RRGGBBAA`, HSL or color keyframes. Color keyframes mix premultiplied linear RGB and linear alpha. Gradient `from`, `to` and stop colors can animate. Interior `at` values must increase strictly between 0 and 1. Linear `angle` is in clockwise degrees: 0 runs `from` at the left `to` the right and 90 runs top to bottom. Use an animated `angle` for linear gradients or a fixed `radial` center and positive radius.
- Shape `texture` modulates fill alpha. For grain try `{"frequency":[0.04,0.08],"octaves":3,"seed":7}`. Frequencies are cycles per local pixel in [0,1], with at least one positive. Use 1–8 octaves. `displacement` takes a `noise` object with the same settings and an animated `scale` in local pixels. It acts before blur. `blur` is a number in pixels on any node. It fades edges toward transparency, so extend a blurred backdrop past the frame by three times its value. These tools do not sample the background for physical refraction.
- `anchor_x` and `anchor_y` are normalized and default to 0.5. Scale is uniform. Use clockwise `rotation`, `tilt_x`, `tilt_y` in degrees and `z` in pixels toward the viewer. Check the whole tilted extent against `focal_distance`, including overshoot. A scene, shot or group `camera` can animate its center and positive `zoom`, or follow a direct child’s transformed bounds while zooming. Depth preserves layer order. Set `order` to repaint a node among its siblings. It takes any number or expression, defaults to 0, paints higher values later and keeps document order for ties. It cannot move a node out of its group.
