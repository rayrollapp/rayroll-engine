# Holding hands and passing props
Use for holding hands, hand contact, handoffs, reaching, catching, grabbing, picking up a cup, a handshake or two characters touching.

This page covers jointed limbs. For a boneless arm, tail or tentacle use [bending and wrapping](../build-from-maths.md#bending-curling-and-wrapping).

For two characters with different local origins, let the first drive the meeting point. Move the second toward the posed fingertip and hold contact. Keep their hand shapes aligned to the same **physical point** through the hold.

1. Decide which controls the contact. For a fixed prop, drive both hands toward one shared point. For a moving partner, read a single leader. Draw order can change without changing dependency order.
2. Place both rigs under the same free-layout parent. `boneX(left,fore)` reads the elbow pivot. `boneX(left,fore,132,0)` carries the drawn fingertip through the pose. Use the matching y read. Account for half the size when placing a free prop by its top-left corner.
3. Give the follower IK `outer: true` for parent-space coordinates. Interpolate from its resting position to the shared target using a clamped reach phase. Test reachability with `strict: true`. Keep the wrist direction with `angle` on a chain that can still reach after fixing its last segment.
4. Anticipate, reach, close the grip, then transfer weight. Delay the receiver's reaction until contact. Keep the passing prop a single sibling and blend between two solved grip points only while they coincide. Avoid driving a hand from a prop that already depends on that hand.
5. For release into flight use [independent tracks](../physics/impacts.md). Direct `release` from bone-dependent x/y is unsupported. A shared independent hand trajectory can drive both IK and launch.

If contact drifts, check coordinate space, local clocks and tip offsets. If a limb passes through the torso, set native `order` or SVG `relative_to` at the crossing. For video inspect the last free, first touching and first separated frames. Strict IK checks the solved tip, so also check the artwork's pivot and overlap.
