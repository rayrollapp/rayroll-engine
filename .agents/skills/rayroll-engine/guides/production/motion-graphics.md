# Motion graphics and information design
Use for animated charts, maps, bars, diagrams, arrows, labels, counters, explainers, logo reveals or data visualization.

Pick the comparison to make legible. Use a shared scale, stable baseline and one driver for the marks and their numbers. Keep a hold long enough to read the result. For a second dataset, animate from the preceding values on the same scale unless a change of units is explicit.

In the bars below, `nth(index,...)` supplies each value once via a library function. A single time function drives height, y and label. Each repeated child inherits its group's index and local clock. Keep the repeat count within the data list. Anchor rising bars at the baseline by subtracting height from baseline y. Reserve room for the largest label, including any spring overshoot.

For drawn lines use transparent fill, a stroke and `reveal` on a path. Drive a marker's `follow.progress` with the same time function. Both sample the full path length. Put labels in a sibling overlay if they need to follow the marker's bounds. Text placeholders cannot sample sibling geometry. For typographic entrances see [split text](typography.md).

```json
{
  "width":480,"height":270,"duration":3,"fps":30,"background":"#E4E4E4",
  "library":{"functions":{
    "reading":{"args":["i","t"],"body":"nth(i,39,65,52,88)*smoothstep(0,1.1,t)"}
  }},
  "nodes":[
    {"kind":"group","repeat":4,"stagger":0.15,"x":"=54+100*index","width":72,"children":[
      {"kind":"rectangle","fill":"#606060","height":"=2*reading(index,time)","y":"=224-2*reading(index,time)"},
      {"kind":"text","font_size":21,"text":"{=reading(index,time)}","fill":"#202020","y":"=192-2*reading(index,time)"}
    ]},
    {"kind":"rectangle","x":36,"y":224,"width":408,"height":2,"fill":"#202020"}
  ]
}
```
