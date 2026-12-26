# Camera, cuts and pacing
Use for camera, pan, push in, pull back, tracking, follow, orbit, zoom, parallax, framing, shot order, cuts, continuity, story arc, reveals and pacing.

A locked camera is the default. Move or cut only when it shows something the current view cannot.

## Pacing

Keep the events and order the user gave. Find the moment the piece exists for and place it first. Work backward for enough time to see its cause and forward for its consequence. If time is short, remove an action before speeding up the important one. Merge neighboring shots that tell the viewer the same thing. A loop has no ending, so return every driver, light and camera to its opening value and speed.

## Native camera

`"camera":{"follow":"subject","zoom":1.2}` centers a unique direct child's transformed bounds. Zoom accepts a positive number, keyframes, a formula or a spring that stays positive. It works on a scene, shot or group. Shot backgrounds remain fixed. A camera inside a group leaves sibling captions outside its transforms. The target must be active with positive size and scale. If it disappears, tracking drops out. A repeated ID is ambiguous.

For an aim point `(cx,cy)` and zoom `z`, a world point `x` appears at `viewportWidth/2 + z*(x-cx)`. For look-ahead, early holds and handoffs follow an invisible aim instead of the subject: a transparent 2×2 rectangle with its own ID, `opacity: 0`, `x = subject.centerX + lead - 1` and `y = subject.centerY - 1`. To keep a contact steady, aim at the midpoint of both parts or at a fixed landmark.

## Keyframed moves

Set the camera center in local pixels. Inside camera formulas, `viewportWidth` and `viewportHeight` give the current frame of the camera in pixels, including when its group resizes. Use these for fitting a region inside a smaller group. Each omitted axis defaults to the viewport midpoint. Choose either an explicit aim or `follow`. The camera shares its owner’s clock. For a 640×360 shot, this move pushes from the full view to a point on the right and holds from 1.2 seconds onward.

```json
{"camera":{
  "x":[{"time":0,"value":320,"easing":"ease_in_out"},{"time":1.2,"value":440}],
  "y":180,
  "zoom":[{"time":0,"value":1,"easing":"ease_in_out"},{"time":1.2,"value":1.8}]
}}
```

Keep screen-space captions outside the camera group. Cover the exposed edges at the widest framing.

When the viewpoint itself moves, divide by depth so nearer layers shift, grow and spread more. An orbit also reveals hidden faces, so construct the solid with [projected surfaces](build-from-maths.md#surfaces-solids-and-viewpoint). A tilted picture remains a plane.

## Cuts

Change the information, distance or viewpoint clearly, otherwise the cut reads as a mistake. Compare the last active frame, just before local time `duration`, with the first frame of the next shot: where the eye is in screen pixels, direction and speed of movement, gaze and light. Match speed to continue a move and ease to rest before a hold. Keep successive views of a conversation or chase on the same side of the action.

In this matched cut an aim holds, then eases into tracking. The subject ends at screen center (320,180), and the closer second shot places it on the same pixel with `x=320-zoom*subjectX`.

```json
{
  "width":640,"height":360,"fps":30,
  "background":"#E4E4E4",
  "library":{"components":{"stage":{"nodes":[
    {"kind":"rectangle","x":560,"y":280,"width":60,"height":60,"fill":"#00000000","stroke":"#A0A0A0","stroke_width":4},
    {"kind":"rectangle","x":700,"y":280,"width":60,"height":60,"fill":"#A0A0A0"}
  ]}}},
  "sequence":[
    {"duration":3,"camera":{"follow":"aim"},"nodes":[
      {"use":"stage"},
      {"kind":"rectangle","id":"mark","width":40,"height":40,"fill":"#202020",
       "vars":{"p":"=smoothstep(.6,2.8,time)"},"x":"=lerp(100,570,p)","y":"=lerp(90,290,p*p)"},
      {"kind":"rectangle","id":"aim","width":2,"height":2,"opacity":0,
       "vars":{"track":"=smoothstep(1.1,2.8,time)"},
       "x":"=lerp(320,mark.centerX,track)-1","y":"=lerp(180,mark.centerY,track)-1"}
    ]},
    {"duration":2,"nodes":[
      {"kind":"group","anchor_x":0,"anchor_y":0,"scale":1.6,"x":"=320-1.6*590","y":"=180-1.6*310","children":[
        {"use":"stage"},
        {"kind":"rectangle","x":570,"y":290,"width":40,"height":40,"fill":"#202020"},
        {"kind":"rectangle","x":710,"y":290,"width":40,"height":40,"fill":"#202020","opacity":"=smoothstep(.5,.9,time)"}
      ]}
    ]}
  ]
}
```

Recompose for each aspect ratio. Uniform shrinking can make the key contact too small to read. Use [sequence timing](production/sequences.md) for several shots.
