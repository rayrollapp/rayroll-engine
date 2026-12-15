# Choosing physics
Use for deciding between formulas, ballistics, collisions, simulation, constraints, bouncing, stacking and motion driven by previous state.

Ask what would change if the path were known in advance. If nothing visible depends on prior state, evaluate the motion directly at local time. Use the first method that preserves the interaction.

| Need | Use |
|---|---|
| Repeating flow, drifting pollen, background rain | [Seeded motion](../build-from-maths.md#motion) with an age phase |
| Launch under constant acceleration, simple floor or landing trigger | [Ballistics](impacts.md), optionally `release` or `on_impact` |
| A line bends under gravity with one or two pins | [Rope](secondary-motion.md) on an open curve |
| A hand must meet a target | [Rig and IK](../characters/rigging.md) |
| Several solids exchange momentum, stack or get pushed | Sibling [rigid bodies](collisions.md#rigid-bodies) |
| A drop changes velocity when it hits a still path | [Stepped state](collisions.md#stepped-state) |
| One property settles after a change | [Spring](secondary-motion.md) |

Use a shared clock and position formula to connect different phases. Coordinate fields run on local time. A contact effect can restart its own clock at zero. Match direction and speed across the boundary. A rig constraint does not create a Rapier joint. The stepped solvers have clip and dependency limits. Check [cost](../../references/performance.md) before multiplying a solver by the number of visible marks.
