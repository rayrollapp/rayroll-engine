# Walking and running
Use for walk cycles, walking, running, foot plants, stride, gait, legs and preventing foot sliding.

For a side view, use a ground path with ID `ground`. Keep stride × duty / 2 comfortably below leg length. For a walk start near 0.6 duty. For running use a shorter stance near 0.3, higher lift and a visible flight phase. Use separate standing poses at stops.

For an articulated character, pin the ankle target through stance, transfer weight over the planted foot, then lift the heel and swing the opposite arm. Set cycles per second to travel speed divided by stride. Check consecutive stance positions against the ground before adding torso bob. A sliding foot often means horizontal travel and step phase disagree.

For a downward limb, positive bend puts the joint to the right. A fixed sign avoids elbow flips. The solver clamps unreachable distances for the middle joint. Keep the endpoint distance between `abs(l1-l2)` and `l1+l2` to maintain both lengths when drawing the endpoint itself. With three samples, the following piecewise linear interpolation visits the root, solved joint and tip exactly.

```json
{
  "background":"#E4E4E4","width":320,"height":240,"duration":2,
  "nodes":[
    {"kind":"ellipse","id":"tip","fill":"#202020","width":10,"height":10,"x":"=191+18*sin(TAU*progress)","y":160},
    {"kind":"curve","fill":"#00000000","stroke":"#606060","stroke_width":6,"stroke_join":"round",
     "vars":{"bx":"=tip.centerX","by":"=tip.centerY",
       "jx":"=ik2X(80,60,bx,by,94,90,1)","jy":"=ik2Y(80,60,bx,by,94,90,1)"},
     "curve":{"samples":3,
       "x":"=lerp(80,jx,min(2*u,1))+max(2*u-1,0)*(bx-jx)",
       "y":"=lerp(60,jy,min(2*u,1))+max(2*u-1,0)*(by-jy)"}}
  ]
}
```

A planted foot stays still for a fraction d of each step cycle, then swings forward. `floor(p)+smoothstep(d,1,p%1)` is a staircase in cycles p with smooth risers. Here the foot sits on the ground under its x and the knee comes from `ik2X` and `ik2Y`. The hip advances 80 px/s, which matches a 64 px stride at 1.25 cycles per second.

```json
{
  "width":480,"height":240,"duration":4,"background":"#E4E4E4",
  "library":{"functions":{
    "plant":{"args":["p","d"],"body":"floor(p)+smoothstep(d,1,p%1)"},
    "hipX":{"args":["t"],"body":"60+80*t"}}},
  "nodes":[
    {"kind":"path","id":"ground","path":"M0 200Q120 170 240 195T480 185",
     "fill":"#00000000","stroke":"#A0A0A0","stroke_width":3},
    {"kind":"curve","repeat":2,"fill":"#00000000","stroke":"#606060","stroke_width":6,
     "stroke_join":"round","stroke_cap":"round",
     "vars":{"p":"=1.25*time+.5*index","hx":"=hipX(time)",
       "hy":"=pointY(ground,nearestU(ground,hx,190))-88",
       "fx":"=hx+64*(plant(p,.6)-p+.3)",
       "fy":"=pointY(ground,nearestU(ground,fx,190))-12*sin(PI*smoothstep(.6,1,p%1))",
       "kx":"=ik2X(hx,hy,fx,fy,50,50,1)","ky":"=ik2Y(hx,hy,fx,fy,50,50,1)"},
     "curve":{"samples":3,
       "x":"=lerp(hx,kx,min(2*u,1))+max(2*u-1,0)*(fx-kx)",
       "y":"=lerp(hy,ky,min(2*u,1))+max(2*u-1,0)*(fy-ky)"}},
    {"kind":"ellipse","width":30,"height":30,"fill":"#202020","vars":{"hx":"=hipX(time)"},
     "x":"=hx-15","y":"=pointY(ground,nearestU(ground,hx,190))-103"}
  ]
}
```
