# Ropes, springs and secondary motion
Use for dangling ropes, secondary motion, hair, cloth, tails, strings, flexible cables, springs and overshoot.

For one settling quantity such as a head turn or elastic scale, use `{"from":0,"to":1,"spring":{"mass":1,"stiffness":160,"damping":16}}`. Damping near `2*sqrt(mass*stiffness)` approaches the goal without ringing from rest. Lower damping allows overshoot. Delay follow-through on a child clock. Keep the root attached while the tip lags, then let motion settle after the driver stops.

Use an independent open curve with 2–64 distinct consecutive samples and a clip up to 120 seconds. Initial positions define rest lengths. The first pin follows the curve expression at `u=0`. `pin_end:true` also pins `u=1`. Acceleration is a constant pair, damping is velocity loss in [0,1] per 1/120 second, and adaptive sampling is unavailable. You can animate a pin with local time. Pin formulas cannot reference siblings. Share motion through a library function when a moving object and a rope need the same driver.

```json
{
  "background":"#E4E4E4","width":320,"height":240,"duration":3,
  "nodes":[
    {"kind":"curve","id":"cord","opacity":0,
     "curve":{"samples":18,"x":"=70+24*sin(3*time)+125*u","y":"=35+65*u",
              "rope":{"acceleration":[0,380],"damping":0.035}}},
    {"kind":"curve","fill":"#606060",
     "curve":{"mode":"ribbon","guide":"cord","samples":36,"smooth":true,
              "x":"=0","y":"=2*u*sin(4*PI*u-5*time)","width":"=14-10*u"}}
  ]
}
```

A rope replays from its first tick, so its pins cannot read siblings. Define shared motion once as library functions of time instead. Here the string runs from the hand to `kiteX(time)`, `kiteY(time)` with both ends pinned. Its initial sag sets the slack. The tail is a second rope pinned at the same point, and the kite path uses the same functions. Siblings can still read a rope, so the bows sit on the tail with `pointX` and `pointY`.

```json
{
  "width":480,"height":320,"duration":4,"background":"#E4E4E4",
  "library":{"functions":{
    "kiteX":{"args":["t"],"body":"300+40*sin(.9*t)"},
    "kiteY":{"args":["t"],"body":"90+25*sin(1.3*t+1)"}}},
  "nodes":[
    {"kind":"curve","fill":"#00000000","stroke":"#A0A0A0","stroke_width":1.5,
     "curve":{"samples":24,"smooth":true,
       "x":"=lerp(80,kiteX(time),u)","y":"=lerp(290,kiteY(time),u)+40*sin(PI*u)",
       "rope":{"acceleration":[0,240],"pin_end":true,"damping":0.06}}},
    {"kind":"curve","id":"tail","fill":"#00000000","stroke":"#606060","stroke_width":2,
     "curve":{"samples":16,"smooth":true,"x":"=kiteX(time)+20*u","y":"=kiteY(time)+40+90*u",
       "rope":{"acceleration":[70,120],"damping":0.05}}},
    {"kind":"ellipse","repeat":4,"width":10,"height":6,"fill":"#606060",
     "vars":{"p":"=(index+1)/5"},"x":"=pointX(tail,p)-5","y":"=pointY(tail,p)-3"},
    {"kind":"path","path":"M20 0L40 30L20 70L0 30Z","fill":"#606060","stroke":"#202020",
     "stroke_width":2,"x":"=kiteX(time)-20","y":"=kiteY(time)-30"}
  ]
}
```
