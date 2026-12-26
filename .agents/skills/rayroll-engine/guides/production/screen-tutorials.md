# Screen tutorials

Start from the action and the supplied screen. Construct the visuals from geometry and layout by default. Choose colors, fonts and spacing for the brief. If a design repeats, put it in that project's own component or shot template.

## Derive the interaction

1. **Frame the target.** Measure its displayed rectangle in canvas pixels. For an image stretched to the canvas, multiply source x and width by canvas width divided by image width. Do the same for y and height. Aim at the rectangle center. The smaller of the two viewport-to-padded-target ratios fits both axes. Interpolate the camera from the canvas center and unit zoom. Keep the screen and pointing geometry together under that camera. Place captions outside it.
2. **Construct the pointer around its contact point.** Put the tip at local (0,0) with both anchors at zero. Choose a length and direction from the scene. Build the outline from the tip, one trailing corner, an inward notch and the other corner. The example samples four normalized vertices on a closed curve. Change the ratios or vertex count to design a different silhouette. Scale about the tip so pressing never moves the contact.
3. **Share one cue.** Glide both coordinates to the same target at `hit`. A symmetric pulse dips the scale at contact. Start a separate expanding ring there, subtracting its current radius from each center coordinate. Fade it on its own local clock. A shot audio entry can use `"start":"${hit}"` too. For a moving target, have the ring follow the same bounds or supply a fixed contact point.
4. **Derive outlines and captions from bounds.** Expand a rectangle by the same margin on opposite edges. For a pill, center the unsized text in a row, insert the background first and read the text bounds. Choose a radius at least half the padded height. Keep enough space for wrapping.
5. **Build typing from layout.** Stagger letters in a left-aligned row and place the caret last. Layout advances it as characters appear. Set blink period and visible fraction separately. Leave enough time for every letter. For joined scripts and combining marks, reveal a whole shaped line with a wipe.

## Worked construction

For the example below, copy `tutorial.json` from the installed skill folder to `library/tutorial.json` beside the scene if missing. The engine repository already includes it. This example uses only its math helpers. `glide(a,b,start,end,t)` eases between values, `pulse(t,peak,halfSpan)` rises to one and returns to zero, `spread(a,b,p)` eases out, `gate(t,period,duty)` cycles between zero and one, and `fitZoom(vw,vh,w,h,pad)` computes a scale. Use positive spans and periods and a duty fraction in [0,1]. If the project already has a library, merge only the functions it needs.

The example draws a field for clarity. For a supplied screen, place its image or video first under the camera and use a transparent guide rectangle for the field. Choose colors and proportions for the brief.

```json
{
  "width":640,"height":360,"fps":30,"library":"library/tutorial.json",
  "params":{"hit":1,"inset":32,"cx":250,"cy":154,"w":220,"h":44},
  "sequence":[{"duration":3,"background":"#14233C","nodes":[
    {"kind":"group","vars":{"p":"=smoothstep(0,.28,progress)"},
     "camera":{"x":"=lerp(width/2,${cx},p)","y":"=lerp(height/2,${cy},p)",
               "zoom":"=lerp(1,fitZoom(width,height,${w},${h},64),p)"},
     "children":[
       {"kind":"rectangle","id":"field","x":"=${cx}-${w}/2","y":"=${cy}-${h}/2",
        "width":"${w}","height":"${h}","radius":8,"fill":"#253B57"},
       {"kind":"rectangle","x":"=field.left-3","y":"=field.top-3",
         "width":"=field.width+6","height":"=field.height+6","radius":11,
         "fill":"#00000000","stroke":"#58DDBC","stroke_width":2,
         "opacity":"=smoothstep(${hit}-.12,${hit},time)"},
       {"kind":"group","layout":"row","align":"center","start":1.3,
        "x":"=field.left+12","y":"=field.top","height":"=field.height","children":[
          {"kind":"text","text":"Rayroll","font_size":19,"split":"letters","stagger":0.09},
          {"kind":"rectangle","x":2,"width":2,"height":20,"fill":"#58DDBC",
           "opacity":"=gate(time,.8,.6)"}
        ]},
       {"kind":"ellipse","id":"ring","start":"${hit}","duration":0.4,
        "vars":{"r":"=spread(3,22,progress)"},"width":"=2*r","height":"=2*r",
        "x":"=field.right-${inset}-r","y":"=field.centerY-r","opacity":"=1-progress",
        "fill":"#00000000","stroke":"#58DDBC","stroke_width":2},
       {"kind":"curve","id":"tip","anchor_x":0,"anchor_y":0,
        "x":"=glide(380,field.right-${inset},0,${hit},time)",
        "y":"=glide(210,field.centerY,0,${hit},time)",
        "scale":"=1-.16*pulse(time,${hit},.14)",
        "curve":{"mode":"closed","samples":4,"x":"=18*nth(round(4*u),0,1,.5,.25)",
                 "y":"=18*nth(round(4*u),0,.4,.55,1)"}}
     ]},
    {"kind":"group","layout":"row","align":"center","justify":"center","y":272,"height":80,
     "children":[
       {"kind":"rectangle","fill":"#253B57","radius":40,"x":"=label.left-16",
        "y":"=label.top-8","width":"=label.width+32","height":"=label.height+16"},
       {"kind":"text","id":"label","text":"Enter a project name","font_size":22}
     ]}
  ]}]
}
```

## Optional components

Follow the [first-principles rule](../../SKILL.md#decide). Only use the following pieces when explicitly requested or when they genuinely match the brief. The same library provides `cursor`, `click`, `caption`, `typing`, `highlight`, `loading`, `focus` and `tap`. The `step` template combines a focused screen and a caption. Supply the relevant palette roles through project parameters (`ink`, `edge`, `accent`, `surface` and transparent `clear`).

## Loading and review

For a loading state, end the previous shot at a hard cut and give the next shot an opaque background. To construct a rotating arc, center a square of side `2*r` in a row. Sample an open curve with `x=r*(1+cos(sweep*u))` and `y=r*(1+sin(sweep*u))`. Choose a sweep below `TAU` for a gap, use a transparent fill and a round stroke, then rotate the square by `360*time/period` degrees. Set radius, stroke and cycle length from the design.

Use `sequence` as the editable shot list. Retiming a shot with `speed` keeps its local cues together. Check the example with `inspect project.json --at 1.1 --diagnostics --visible tip --visible ring --visible label` and expect `--hidden ring` at 1.5 seconds. Layout diagnostics cannot prove occlusion. For requested videos review playback around contact, typing, loading and cuts. If playback is unavailable, say pacing is unverified. Never export a preview for a template edit.
