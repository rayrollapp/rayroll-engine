# Collisions
Use for rigid bodies, Rapier, rolling, stacks, solid obstacles, bounce, friction and simulate step rules.

## Rigid bodies

Use `body` when solid objects should fall, stack, roll and push each other. Rapier steps the bodies of each group together at 120 Hz with gravity of 900 pixels/s² downward. Only siblings collide, so bodies in different groups pass through each other. A component is a group, so put `body` on the `use` node, not inside the component. A frame renders alone by replaying from tick zero, so keep the parent of the body siblings at or under 120 seconds.

A body reads `x`, `y`, `width`, `height`, `rotation`, `scale` and `radius` once, when it starts. Give it a width and a height and keep those fields still. They may use `index`, `vars` and `random`, but not time or siblings. The body then moves its anchor point and rotation. It appears at its `start` with its starting velocity and stops colliding at its end. Use free layout. A body cannot combine with `ballistic`, `release`, `motion_path`, `follow` or `simulate`.

Rectangles, images, text and groups collide as boxes. A rectangle `radius` rounds the box and its weight follows the rounded outline. A radius of half the shorter side gives a capsule, or a circle when the sides are equal. Ellipses and `ball: true` collide as circles and need equal width and height. A path must be `fixed` and collides along its outline from both sides, without `morph`, `reveal` or `deform`. A fixed body with animated `x`, `y` or `rotation` follows its tracks and pushes moving bodies.

`bounce` (default 0.5) and `friction` (default 0.5) of a contact are the averages of the two bodies. `density` sets relative mass and `gravity` scales gravity per body. `velocity` in pixels/s and `spin` in clockwise degrees/s are read when the body starts. `drag` and `rolling` are linear and angular damping rates per second. They act in the air too, and `rolling` is not true rolling resistance. Boxes that land flat with a high `bounce` can start to spin. Joints are not available yet.

```json
{
  "width":320,"height":240,"fps":30,"duration":4,"background":"#E4E4E4","nodes":[
 {"kind":"path","path":"M20 60 L20 200 Q160 250 300 200 L300 60","stroke":"#A0A0A0","stroke_width":3,"fill":"#00000000","width":320,"height":240,"body":{"fixed":true,"friction":0.7}},
 {"kind":"rectangle","x":[{"time":0,"value":40},{"time":2,"value":140,"easing":"ease_in_out"},{"time":4,"value":40}],"y":176,"width":14,"height":30,"fill":"#606060","body":{"fixed":true}},
 {"kind":"rectangle","repeat":6,"x":"=150+index*18","y":"=40-index*24","width":16,"height":16,"radius":3,"rotation":"=random(index,-30,30)","fill":"#606060","body":{"bounce":0.1}},
 {"kind":"ellipse","x":200,"y":10,"width":24,"height":24,"fill":"#202020","start":1,"body":{"velocity":[-120,0],"spin":"=0-200","rolling":0.5}}
]}
```

## Stepped state

Use `simulate` when the next position depends on the last one, such as particles bouncing off a drawn shape. `state` names one to eight values and where each starts. `step` gives a state's next value after one tick of `dt` seconds (1/120). Every rule reads the previous tick, so order does not matter. A state without a rule holds its value. The node's own fields, `vars` and rules read states by name. Children do not.

Rules can query sibling paths with `nearestU`, `distanceToPath`, `pointX`, `pointY`, `normalX` and `normalY`. Those siblings must hold still, because a rule sees them at their current pose on every tick. The node is placed by `x` and `y` outside row and column flow. A frame renders alone by replaying from tick zero, so keep the simulated node itself at or under 120 seconds. `check` steps every frame and names the first rule that leaves the coordinate range. Measure contact from the true nearest point, as below: the direction from that point to the body is the surface normal, which also holds at corners and at the ends of an open path. A body that moves farther than its contact radius in one tick can jump the shape, so keep the radius above speed times `dt`. Copies cannot see each other. Compute the new velocity in `vars` and move with it in the same tick. That keeps springs and orbits from gaining energy and lets bodies roll off an edge. `x` and `y` place the top-left corner, so subtract half the size to centre a body on its state.

```json
{
  "width":320,"height":240,"fps":30,"duration":4,"background":"#E4E4E4","nodes":[
 {"kind":"path","id":"ramp","path":"M40 110 L200 200 L290 150","stroke":"#A0A0A0","stroke_width":2,"fill":"#00000000","width":320,"height":240},
 {"kind":"ellipse","repeat":40,"width":8,"height":8,"fill":"#202020",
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
