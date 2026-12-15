# Performance and compact sources
Use for slow renders, token use, optimization, performance, simulation cost, memory, repeated nodes, size limits and large projects.

## Choose cost by what the viewer can see

- Reuse one open guide and a known fraction when motion follows a curve. `pointX/Y` and `normalX/Y` avoid the nearest-point search. `nearestU` and `distanceToPath` search measured segments and subdivide curves. A simpler invisible collider can help when it matches the contact silhouette.
- `simulate`, ropes and rigid bodies advance at 120 Hz. Approximate the workload of independent simulations by summing active seconds × 120 over instances. Four step expressions using the same expensive variable can evaluate it four times each tick. Bindings share work within one expression. Long seeks may replay earlier ticks.
- Repeated simple filled shapes avoid many layer allocations. Masks, non-normal blending, displacement and blur can isolate each layer. Use a shared group effect only if overlap and edges still look right. Give gradients a local box that fits the object. Use fixed samples for stable animated curves and `tolerance` for adaptive linear segments where appropriate.
- A repeated definition reduces authoring cost. Every expanded instance can still consume per-frame work. Draw a continuous mass as one surface and reserve independent copies for parts that visibly separate.

- Checking evaluates every node on every frame. Keep counts modest while writing and raise them in one place at the end.

## Preserve the requested result

For a byte target count the scene plus required authoring libraries and generators too. Distinguish source size, expanded JSON and encoded video. Preserve the frame rate, duration, resolution, placement, seeds, style, density, exceptions and visual continuity. Keep standalone requests self-contained. For heavy jobs, a release build can help if already available. Report actual measurements separately from estimates.
