# Drops, throws and impacts
Use for throw, launch, drop, release, detach, landing, ballistic flight, impact events and squash and stretch.

Choose `ballistic` for flight from local time zero. Choose `release` for a moving object that detaches later. Give `release.at` a number of local seconds strictly between zero and the node duration. The engine freezes the independent `x` and `y` tracks at that instant, estimates incoming velocity from the preceding few milliseconds and keeps other tracks and children running. Set `release.velocity` to override the estimate, particularly at a jump or abrupt keyframe.

Use free layout for `release`. It cannot combine with `ballistic`, `follow`, `motion_path` or sibling-dependent `x` and `y`. To release from a moving attachment, drive both objects with the same library functions of time, accounting for their local clocks and anchor offsets.

In either mode, displacement after t seconds of flight is `v*t + 0.5*a*t*t` per axis. Supply velocity in pixels/s and acceleration in pixels/s² as constants or time-independent expressions. Positive y is downward. `floor` is the downward distance from launch and requires positive vertical acceleration. `restitution` in [0,1] sets bounce speed relative to arrival speed and requires a floor.

`on_impact` schedules one component at the first downward crossing of a fixed horizontal `boundary_y` in parent content coordinates. Use free layout with no route or slide transition. For `ballistic`, keep x/y fixed. For `release`, the compiler uses x/y at release. The optional constant `point` offset defaults to [0,0]. The response inherits repeat context and starts its own clock at contact. The emitter continues unless you stop or hide it.

Here the ball travels right at 44 px/s. It releases at 0.5 s with its bottom at (60,40). One second later the ring starts at (104,160). The floor distance is 120.

```json
{
  "background":"#E4E4E4","width":320,"height":200,"duration":2,
  "library":{"components":{"ring":{"nodes":[
    {"kind":"ellipse","x":-40,"y":-6,"width":80,"height":12,"stroke":"#606060",
     "stroke_width":2,"fill":"#00000000","scale":"=.1+progress","opacity":"=1-progress"}
  ]}}},
  "nodes":[{"kind":"ellipse","fill":"#202020","x":"=30+44*time","y":24,"width":16,"height":16,
    "release":{"at":0.5,"acceleration":[0,240],"floor":120,"restitution":0.5},
    "on_impact":{"point":[8,16],"boundary_y":160,"use":"ring"}}]
}
```

`bounceTime` drives squash and stretch at each contact. Scale is uniform, so squash with `width` and `height` and shift the shape to keep its base on the floor. The group carries the flight. The child reads the shared contact clock.

```json
{
  "width":320,"height":240,"duration":3,"background":"#E4E4E4",
  "nodes":[{"kind":"group","x":140,"y":20,"width":40,"height":40,
    "ballistic":{"acceleration":[0,900],"floor":160,"restitution":0.6},
    "children":[{"kind":"ellipse","fill":"#202020",
      "vars":{"k":"=.35*smoothstep(-.02,0,bounceTime)*exp(-14*max(bounceTime,0))"},
      "width":"=40*(1+k)","height":"=40*(1-k)","x":"=-20*k","y":"=40*k"}]}]
}
```
