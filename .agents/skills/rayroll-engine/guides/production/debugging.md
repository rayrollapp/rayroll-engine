# What errors mean
Use for errors, failed checks, missing artwork, invisible shapes, wrong positions or an invalid frame.

For layout questions run `cargo run --release --quiet --locked -- inspect scene.json --at 1.2 --diagnostics --visible title --hidden spinner`. Omit or repeat the ID flags as needed. This samples the frame at that playback time and reports warnings for boxes outside the viewport, overflowing text, inactive camera targets and unmet expectations. A local ID matches any active copy. Visibility estimates use transformed bounds, opacity and rectangular clipping. Masks, transparent fills, effects and occlusion can change the final pixels. Warnings leave the exit status successful.

An error names the node, field and frame. Fix the formula there in the authored file.

| Symptom | Cause |
|---|---|
| Unknown field or value | The name is not in [every field](../../references/fields.md) |
| Unknown variable | A parent's `vars` do not reach its children. Repeat them or use a library function. `u` exists only inside a curve. |
| Reserved name | The engine already supplies that [name](../../references/components.md) |
| Not finite or out of range | Division by zero, a root or log of a negative, `asin` beyond 1, reversed `clamp` or `random` bounds, or opacity outside 0–1 at that frame |
| A follower disappears | Its target is inactive, has zero size or is not a sibling |
| A shape turns or shades from the wrong place | A path or curve has no `width` and `height`, so its box is the whole parent |
| A part is misplaced on a rig | The pivot is in the wrong space, or a tip is out of reach. `strict: true` names the reason |
| A straight edge instead of a curve | Too few samples, or `smooth` is missing |

A check proves values are valid on every frame. It does not judge the picture or decode audio and video.
