# Build anything from maths
Use for any subject, shape, material, crowd, effect or natural motion that has to be constructed: the geometry, arrangement, movement and light.

There is no page per subject. Nature, machines, weather, symbols and abstract work all come from the few constructions below. Derive the subject from how it is built and what acts on it.

## From a subject to formulas

1. **Name what makes it recognizable.** List the two or three facts a viewer would miss if they were gone: a proportion, a rhythm, a way of moving. Spend the detail there.
2. **Ask what generates each part.** Is it swept along a line, grown around a center, stacked from a height, spread over a surface or split from a parent? Pick the construction from that answer.
3. **Find the one number that drives the change.** Phase, distance travelled, age, load or angle. Put it in a library function and let every affected part read it.
4. **Construct for the viewpoint you chose.** Seen from the side, from below or very close, the same subject needs different generators. Project or foreshorten it instead of falling back to the flat front view.
5. **Make the variation explain something.** Vary size with age, spacing with speed or tilt with load. Use random seeds for what remains.

The numbers in the snippets make the mechanics visible. Choose your own proportions, counts, rates and framing.

## Constructions

`u` runs 0–1 along a curve and exists only in curve formulas. Use `index` for copies and `time` for motion.

| Generator | Core formula | The same maths makes |
|---|---|---|
| Spine and width | Ribbon on a `guide` with `width` as a function of `u` | an eel, a road, a brush stroke, a flame, a tie |
| Radius by angle | `x=cx+r(a)*cos(a)`, `y=cy+r(a)*sin(a)`, `a=TAU*u`, closed | a gear, a petal ring, a pebble, a splat, a cell |
| Height by position | `y=level(x,time)`, closed to a lower edge with `side` | dunes, a sound wave, a skyline, a quilt edge |
| Between two lines | `lerp(pointX(a,u),pointX(b,u),v)` and its y | a wing, a sail, a bridge deck, a curtain |
| Surface by two parameters | Quads whose corners are projected points | cloth, terrain, a globe, a petal, a folded letter |
| Split from a parent | Components nested by level, each turned and scaled at the tip | roots, lightning, a river delta, veins, an org chart |
| Distance to something | `smoothstep` or `exp` of a distance | a spotlight, parting grass, halftone, magnetism |

### Spine and width

Keep the spine as an invisible open curve with an ID. Place details by distance along it with `pointX`, `pointY` and offset them with `normalX`, `normalY`. The tangent is `(normalY,-normalX)`. Everything bends together because it reads one line. Use one width function for the body and for anything that must reach its edge.

```json
{
  "width":640,"height":360,"fps":30,"duration":4,
  "background":"#E4E4E4",
  "library":{"functions":{
    "girth":{"args":["q"],"body":"74*pow(sin(PI*pow(q,.62)),.8)+5*(1-q)"}
  }},
  "nodes":[
    {"kind":"curve","id":"spine","fill":"#00000000",
     "curve":{"samples":64,"smooth":true,"x":"=90+460*u","y":"=180+(6+44*u*u)*sin(TAU*(.9*u-progress*3))"}},
    {"kind":"curve","fill":"#4A4A4A",
     "curve":{"mode":"ribbon","guide":"spine","samples":96,"smooth":true,"x":"=0","y":"=0","width":"=girth(u)"}},
    {"kind":"curve","repeat":22,"fill":"#00000000","stroke":"#A0A0A0","stroke_width":2,
     "vars":{"p":"=lerp(.12,.9,index/(count-1))","half":"=.42*girth(p)"},
     "curve":{"samples":9,"smooth":true,
       "x":"=pointX(spine,p)+half*(2*u-1)*normalX(spine,p)+.3*half*(1-pow(2*u-1,2))*normalY(spine,p)",
       "y":"=pointY(spine,p)+half*(2*u-1)*normalY(spine,p)-.3*half*(1-pow(2*u-1,2))*normalX(spine,p)"}}
  ]
}
```

A ribbon is a closed outline. Measuring or following it runs up one side and back down the other, so always read the spine.

### Bending, curling and wrapping

To bend something without stretching it, work in distance `s=L*u` along a fixed length `L`. Keep it straight up to `b`, then turn on a circle of radius `R`. With `c=max(s-b,0)/R` the point is `x=min(s,b)+R*sin(c)`, `y=-R*(1-cos(c))`. Moving `b` from `L` toward the root rolls it up and the reverse unrolls it. Set `R` to an object's radius plus half the thickness to grip it. Past one full turn the coil covers itself, so shrink `R` along `c` and accept a small change in length. The same formula makes a tail, a scroll, a fern or a peeling label.

Something wound around an object is partly behind it. A node has one paint order, so draw it twice. Around an upright form use `x=cx+R*sin(a)`, where `cos(a)` is positive on the near side. One copy has `order` above the object and keeps its width where `cos(a)>0`. The other has `order` below it and keeps the rest.

```json
{
  "width":640,"height":360,"fps":30,"duration":4,
  "background":"#E4E4E4",
  "library":{"functions":{
    "bend":{"args":["t"],"body":"lerp(300,70,smoothstep(.3,3.2,t))"},
    "past":{"args":["s","t"],"body":"max(s-bend(t),0)/40"},
    "reach":{"args":["u","t"],"body":"u*smoothstep(0,3,t)+.001*u"},
    "coil":{"args":["q"],"body":"TAU*(2.5*q-.25)"}
  }},
  "nodes":[
    {"kind":"curve","fill":"#4A4A4A",
     "curve":{"mode":"ribbon","samples":120,"smooth":true,"width":"=lerp(22,5,u)",
       "x":"=40+min(300*u,bend(time))+40*sin(past(300*u,time))",
       "y":"=250-40*(1-cos(past(300*u,time)))"}},
    {"kind":"rectangle","x":480,"y":60,"width":60,"height":250,"fill":"#A0A0A0"},
    {"kind":"curve","repeat":2,"fill":"#4A4A4A","order":"=2*index-1",
     "curve":{"mode":"ribbon","samples":240,
       "x":"=510+38*sin(coil(reach(u,time)))","y":"=270-170*reach(u,time)",
       "width":"=14*ceil(clamp((2*index-1)*cos(coil(reach(u,time))),0,1))"}}
  ]
}
```

A ribbon is flat. Where its line points at the viewer it collapses to a sliver, so use overlapping discs along the line for a round limb seen end-on.

### Radius by angle

Multiply simple factors. `abs(cos(k*a/2))` gives `k` evenly spaced lobes for whole `k`. Raising it to a power below 1 widens the lobes and above 1 narrows them. For an irregular edge multiply by `1+rough*noise2(f*cos(a)+seed,f*sin(a))`. Sampling noise around a circle closes without a seam, while `noise(a)` leaves a jump. Different x and y radii give ellipses. Here one formula gives four unrelated outlines.

```json
{
  "width":640,"height":200,"duration":2,"background":"#E4E4E4",
  "library":{"functions":{"radius":{"args":["a","k","sharp","deep","rough"],
    "body":"(1-deep+deep*pow(abs(cos(k*a/2)),sharp))*(1+rough*noise2(1.6*cos(a)+k,1.6*sin(a)))"}}},
  "nodes":[{"kind":"curve","repeat":4,"fill":"#4A4A4A",
    "vars":{"k":"=nth(index,5,12,6,4)","sharp":"=nth(index,.6,.12,3,.4)","deep":"=nth(index,.6,.2,.8,.2)",
      "rough":"=nth(index,0,0,0,.5)","r":"=56*radius(0,k,sharp,deep,0)","cx":"=80+160*index"},
    "curve":{"mode":"closed","samples":192,"smooth":true,
      "x":"=cx+r*radius(TAU*u,k,sharp,deep,rough)*cos(TAU*u)",
      "y":"=100+r*radius(TAU*u,k,sharp,deep,rough)*sin(TAU*u)"}}]
}
```

For a rounded box use `c=cos(a)`, `s=sin(a)` and `r=pow(pow(abs(c),n)+pow(abs(s),n),-1/n)`. `n=2` is a circle and larger `n` approaches a square. A spiral is an open curve with `r` growing along `u` and `a=turns*TAU*u`.

### Height by position

To fill the area under a line, run a closed curve along the top and back along the bottom: `x=lerp(left,right,1-abs(2*u-1))` and `y=lerp(level(x,t),bottom,ceil(clamp(u-.5,0,1)))`, where the `x` inside `level` is the same formula. Let `left` and `right` pass the frame edges by 20 pixels or more, because the two ends slant slightly.

Write `level(x,t)` once. The silhouette, a highlight on its rim and an object resting on it all call it. The slope is `(level(x+d,t)-level(x-d,t))/(2*d)` and the resting angle is `atan2(slope,1)*180/PI`. Add two or three frequencies with falling amplitude, such as `noise2(.008*x,t)+.35*noise2(.027*x,2*t)`.

### Surfaces, solids and viewpoint

Any point in space can be projected: `sx=cx+f*X/Z` and `sy=cy-f*Y/Z`, with depth `Z` kept positive. Turn around the vertical axis first with `X=a*cos(q)-b*sin(q)` and `Z=a*sin(q)+b*cos(q)`. To look down by angle `e`, use height `Y*cos(e)+Z*sin(e)` and depth `D+Z*cos(e)-Y*sin(e)` next. A point behind the viewer flips to the wrong side, so end surfaces before depth reaches zero.

A closed curve with `samples:4` is a quad. `nth(round(4*u),...)` picks each corner, so `repeat` builds a mesh from `index%columns` and `floor(index/columns)`. Paint far faces first with `"order":"=round(0-100*depth)"`. Stroke each face in its own fill color to hide hairline gaps. Small faces look smooth and large ones look cut. For a gentle surface one shaded curve is often enough. For a closed solid skip faces turned away by giving them zero opacity from the sign of their projected area. This mesh moves, turns and is lit from its own slope.

```json
{
  "width":640,"height":360,"fps":30,"duration":4,
  "background":"#E4E4E4",
  "library":{"functions":{
    "high":{"args":["a","b","t"],"body":".34*sin(2.1*a+1.3*t)*cos(1.7*b-.6*t)"},
    "turnX":{"args":["a","b","t"],"body":"a*cos(.35*t)-b*sin(.35*t)"},
    "turnZ":{"args":["a","b","t"],"body":"a*sin(.35*t)+b*cos(.35*t)"},
    "far":{"args":["a","b","t"],"body":"4.2+.9*turnZ(a,b,t)-.42*high(a,b,t)"},
    "sx":{"args":["a","b","t"],"body":"320+500*turnX(a,b,t)/far(a,b,t)"},
    "sy":{"args":["a","b","t"],"body":"165-500*(.9*high(a,b,t)+.42*turnZ(a,b,t))/far(a,b,t)"}
  }},
  "nodes":[
    {"kind":"curve","repeat":320,
     "vars":{
       "g":"=.15","a":"=(index%20-10)*g","b":"=(floor(index/20)-8)*g",
       "da":"=(high(a+g,b,time)-high(a,b,time))/g","db":"=(high(a,b+g,time)-high(a,b,time))/g",
       "facing":"=0-turnX(da,db,time)","toward":"=0-turnZ(da,db,time)",
       "lit":"=clamp((.75+.45*facing-.5*toward)/sqrt(1+da*da+db*db),0,1)"},
     "order":"=round(0-100*far(a+g/2,b+g/2,time))",
     "fill":"=hsl(0,0,lerp(18,88,lit))",
     "stroke":"=hsl(0,0,lerp(18,88,lit))","stroke_width":1,"stroke_join":"round",
     "curve":{"mode":"closed","samples":4,
       "x":"=sx(a+g*nth(round(4*u),0,1,1,0),b+g*nth(round(4*u),0,0,1,1),time)",
       "y":"=sy(a+g*nth(round(4*u),0,1,1,0),b+g*nth(round(4*u),0,0,1,1),time)"}}
  ]
}
```

For flat layers use the same division: `k=1/(depth-eyeZ)` scales size, spacing and speed together. For example `x=width/2+k*(at-eyeX)`, `y=horizon+k*eyeHeight` for the ground line and `width=k*realWidth`, with copies sorted far to near by `index`.

### Round things on a surface, seen at an angle

Build the shape flat first, including its turning, and squash it last. With the viewer `e` above the surface, `s=sin(e)` and `c=cos(e)`, a flat point `(X,Z)` lands at `x=cx+X`, `y=cy+s*Z` and height `H` moves it up by `c*H`. Never put `rotation` on a shape that is already squashed, because it wobbles like a loose plate.

- **Thickness** Stack copies one pixel apart, dark below and light on top. For a plain disc a rectangle between two ellipses is enough.
- **An upright wheel** turned by `q` from facing the viewer is `x=cx+X*cos(q)`, `y=cy+Y`. Its thickness moves x by `w*sin(q)`.
- **A lid hinged at the back edge** opens by angle `o` with `y=hingeY+Z*(s*cos(o)-c*sin(o))`, where `Z` is the distance from the hinge. Its face is widest at `o=90+e` degrees and a thin line at `o=e`. A hinge at the side turns to a sliver at 90 degrees and stays thin after it, so prefer the back hinge when the inside of the lid matters.

### Teeth that fit

Give every gear in a train the same size step `m`. A gear with `n` teeth has working radius `m*n`, and two touching gears sit `m*(n1+n2)` apart. If the first has phase `p` and the second, with `k` teeth, lies in direction `d`, its phase is `d+PI+PI/k-(p-d)*n/k`. That turns it the other way at the right speed and puts each tooth in a gap. Chain the same function for the next gear. Drive the first phase with an accumulated angle so the whole train starts and stops together. A toothed bar moves by `m*n` times the angle in radians.

This example has both: two thick gears and a back-hinged lid, seen from about 37 degrees above.

```json
{
  "width":640,"height":360,"fps":30,"duration":5,"background":"#E4E4E4",
  "library":{"functions":{
    "drive":{"args":["t"],"body":"TAU*.4*smoothstep(0,4,t)"},
    "mesh":{"args":["p","n","k","d"],"body":"d+PI+PI/k-(p-d)*n/k"},
    "rim":{"args":["a","n","p","m"],"body":"m*n+1.6*m*clamp(1.5*cos(n*(a-p))-.3,-1,1)"},
    "lid":{"args":["t"],"body":"2.2*smoothstep(.3,2.2,t)"}
  }},
  "nodes":[
    {"kind":"curve","repeat":20,"stroke_width":1,
     "vars":{"g":"=index%2","level":"=floor(index/2)","n":"=nth(g,24,14)","d":"=-.5",
       "p":"=nth(g,drive(time),mesh(drive(time),24,14,d))",
       "cx":"=250+g*4*(24+14)*cos(d)","cy":"=250-level+g*.6*4*(24+14)*sin(d)"},
     "fill":"=hsl(0,0,nth(floor(level/9),34,66))","stroke":"=hsl(0,0,nth(floor(level/9),34,78))",
     "curve":{"mode":"closed","samples":360,
       "x":"=cx+rim(TAU*u,n,p,4)*cos(TAU*u)","y":"=cy+.6*rim(TAU*u,n,p,4)*sin(TAU*u)"}},
    {"kind":"curve","fill":"#8A8A8A",
     "curve":{"mode":"closed","samples":96,"smooth":true,
       "x":"=500+60*cos(TAU*u)",
       "y":"=150+60*(1+sin(TAU*u))*(.6*cos(lid(time))-.8*sin(lid(time)))"}}
  ]
}
```

### Rods, cones and balls

A round solid is flat geometry with the right shading. Across a rod let `v` run −1 to 1. Its brightness is `sqrt(1-v*v)*front+v*side`, where `side` and `front` are the light's direction, so the bright band sits off center and the far edge turns dark. Use that curve as gradient stops across the axis, or as thin strips. Seen from an angle, each end is an ellipse with height `diameter*sin(e)`. Draw the hidden end first, then the body, then the visible end. Narrow the body toward one end for a cone. A ball is one ellipse with a radial gradient centered toward the light.

```json
{
  "width": 480, "height": 240, "duration": 2, "background": "#E4E4E4",
  "nodes": [
    {"kind": "ellipse", "x": 60, "y": 180, "width": 80, "height": 24, "fill": "#3A3A3A"},
    {"kind": "rectangle", "x": 60, "y": 60, "width": 80, "height": 132,
     "gradient": {"from": "#8C8C8C", "to": "#1C1C1C", "stops": [{"at": 0.25, "color": "#E0E0E0"}, {"at": 0.6, "color": "#707070"}]}},
    {"kind": "ellipse", "x": 60, "y": 48, "width": 80, "height": 24, "fill": "#B0B0B0"},
    {"kind": "ellipse", "x": 260, "y": 70, "width": 120, "height": 120,
     "gradient": {"from": "#F0F0F0", "to": "#262626", "radial": {"center": [38, 34], "radius": 100}}}
  ]
}
```

### Branching

Components cannot call themselves. Write one component per level and nest them, with `anchor_x` and `anchor_y` at 0 so each child turns about the parent's tip. Children inherit the sway of every ancestor, so small angles add up toward the ends. Copies double per level.

```json
{
  "width":640,"height":360,"duration":4,"background":"#E4E4E4",
  "library":{
    "functions":{"grown":{"args":["t","level"],"body":"smoothstep(.45*level,.45*level+.7,t)"}},
    "components":{
      "stem":{"nodes":[{"kind":"curve","fill":"#4A4A4A","curve":{"mode":"ribbon","samples":12,"smooth":true,
        "x":"=9*sin(PI*u)","y":"=-100*u","width":"=lerp(11,7,u)"}}]},
      "fork2":{"nodes":[{"use":"stem"},{"use":"stem","repeat":2,"y":-100,"anchor_x":0,"anchor_y":0,
        "scale":"=.7*grown(time,2)","rotation":"=lerp(-34,27,index)+3*sin(1.7*time+2)"}]},
      "fork1":{"nodes":[{"use":"stem"},{"use":"fork2","repeat":2,"y":-100,"anchor_x":0,"anchor_y":0,
        "scale":"=.74*grown(time,1)","rotation":"=lerp(-29,36,index)+2*sin(1.7*time+1)"}]}
    }
  },
  "nodes":[{"use":"fork1","x":320,"y":350,"anchor_x":0,"anchor_y":0,"scale":"=grown(time,0)"}]
}
```

### Lids, doors, pages and wings on a hinge

Put the part in a group whose box touches the hinge, set the anchor on that edge and turn it with `tilt_y`, or `tilt_x` for a hinge along the top or bottom. Past 90 degrees you see the other side, so draw both faces and switch them there. Whatever is drawn on the back appears mirrored.

```json
{
  "width":640,"height":360,"duration":3,"background":"#D8D8D8","focal_distance":2400,
  "library":{"functions":{
    "open":{"args":["t"],"body":"160*smoothstep(0.4,1.8,t)"},
    "back":{"args":["t"],"body":"ceil(clamp(open(t)-90,0,1))"}}},
  "nodes":[
    {"kind":"rectangle","x":260,"y":100,"width":160,"height":160,"fill":"#8A8A8A"},
    {"kind":"group","x":260,"y":100,"width":160,"height":160,"anchor_x":1,"anchor_y":0.5,"tilt_y":"=open(time)","children":[
      {"kind":"rectangle","width":160,"height":160,"fill":"#B4B4B4","opacity":"=1-back(time)"},
      {"kind":"rectangle","width":160,"height":160,"fill":"#5C5C5C","opacity":"=back(time)"}]}]
}
```

A part that swings toward the viewer looks larger than the part it covers. Raise `focal_distance` until the two still look like a pair. Give the edge some thickness with a second, slightly offset copy behind it.

## Arrangement

- **Even, both ends included** `index/max(1,count-1)`. **Around a loop** `index/count`. **Grid** `index%n` and `floor(index/n)`. Shift every other row by half a cell for hexagonal packing.
- **Natural but without clumps** `(index+random(index))/count` puts one copy in each slot.
- **Filling a disc evenly** `a=2.399963*index`, `r=spacing*sqrt(index+.5)`. Use `r=spacing*index` to crowd the center. To make copies part around a moving point, take `d=max(1,distance(hx,hy,px,py))` from each home position and add `push*(hx-px)/d` with `push=34*exp(-d*d/5000)`.
- **Clumped** Move an even layout by `noise2` of its own position. Squaring a random value crowds one end.
- **Mirrored** `side=2*(index%2)-1` with `pair=floor(index/2)`. Seed by `pair` for symmetry and by `index` to break it.
- **Mixed sizes** `small*pow(large/small,random(index+seed))` gives many small and few large. Uniform random sizes look manufactured.
- **Independent attributes** need separate seed ranges. Share a seed when two attributes should agree.

## Motion

| What happens | Formula |
|---|---|
| A pattern travels | Read the shape at `x-speed*time`, or the phase at `cycles*u-rate*time` |
| Something recycles | Age `q=(time/life+random(index))%1`, faded with `sin(PI*q)*sin(PI*q)` |
| A change spreads outward | Start each part at `distance/speed`: `smoothstep(0,d,time-r/speed)` |
| A stream accelerates | Time to fall `s` from speed `v` under `g` is `2*s/(sqrt(v*v+2*g*s)+v)`. Read detail at `time-thatTime` and it stretches by itself |
| A part trails its parent | Read the same function at `time-lag`, with a larger amplitude |
| A speed varies | Animate the accumulated phase. `rate(time)*time` jumps when `rate` changes |
| Something speeds up, runs, then slows to a stop | `ramp(t,a,b)=(b-a)*(pow(q,3)-pow(q,4)/2)+max(t-b,0)` with `q=clamp((t-a)/(b-a),0,1)`. The angle is `rate*(ramp(t,a,b)-ramp(t,c,d))`: it gains speed from `a` to `b` and stops exactly at `d` |
| Swaying from a fixed root | Multiply by `u*u`, with phase delayed by position so neighbors differ |
| Wheels, orbits, linkages | Add rotating vectors. A rolling wheel turns by distance/radius |
| Ringing after a hit | `exp(-k*t)*sin(w*t)`, or a [spring](physics/secondary-motion.md) |
| A machine pauses and moves | `floor(p)+smoothstep(d,1,p%1)` rests for fraction `d` of each cycle `p`, then advances one step |
| A crank drives a slider | `r*cos(a)+sqrt(l*l-pow(r*sin(a),2))` for crank `r` and rod `l` |
| A live part joins a row of copies | Give copy age 0 the live part's exact shape, so the change is invisible |
| Growing | Drive length by age and start each child when the parent's tip arrives |

Match rate to size. Large heavy things change slowly and small ones quickly. Natural frequency falls roughly with the square root of length.

A repeated pattern that moves more than half its spacing per frame appears to run backward. Slow it, widen the spacing or raise `fps`.

For a seamless loop every phase completes a whole number of cycles over the clip. Plain `noise2(x,time)` does not close. Use `noise2(x+r*cos(TAU*progress),r*sin(TAU*progress))`.

To carry marks along a moving or bent line give each one an age `q`, place it with `pointX(line,q)` and turn it with `tangentAngle(line,q)`. Slower lanes near an edge read as friction. Opacity cannot read the line, so fade from `q` alone.

There are no comparison operators. Use a narrow `smoothstep` for a switch, `nth(floor(...),...)` for choices and `%` for repetition.

## Light and material

Work out the light before choosing paint. Pick one direction and let geometry decide the values.

- For height slopes `da` and `db` the brightness is `dot(normal,light)` with normal `(-da,1,-db)` divided by its length. Map it to lightness in `=hsl(...)` through `vars`. On a path the normal comes from the slope of its formula.
- A matte surface follows that value. Shine is the same value raised to a high power, so it is narrow and moves when the object or viewpoint moves. Thin material also glows when lit from behind.
- A cast shadow is the object's own formula pushed along the light direction onto the receiving surface. It sharpens and darkens toward the contact. Give whatever lands its own shadow that closes in as it arrives, otherwise it looks pasted on.
- Metal is bands, not one soft gradient. Put a bright stop right beside a dark one, add a thin light line on the edge facing the light, and let the bands stay still while the object turns.
- Every outline needs a different brightness from what lies behind it, all the way round. If a rim sinks into a shadow, lighten its edge.
- Distance moves every color toward the color of the air and reduces contrast and detail. Drive all three from the same depth.

Colors and opacity cannot read sibling geometry. Compute the shared value in a library function and call it from both.

## What the engine will not do for you

- **Reflections** Place the same component a second time on the same clock. A copy with explicit height, `anchor_y:0.5` and `tilt_x:180` flips over its own box. Nothing samples the pixels behind a node, so refraction needs an explicit copy of the scenery inside a mask. For a clear container stack the far rim, the contents, the near wall at low opacity, then the near rim and highlights.
- **Moving distortion** `displacement` noise is fixed in place. Move the filtered group by `v*time` and its content by `-v*time`, with padding for the travel.
- **Radial gradients** have a fixed center and radius. Move the node that holds them. Set the node box to the extent the gradient needs.
- **Glow and haze** Blur the group once. Blurring every copy costs more and looks like separate discs.
- **Collisions** `on_impact` takes a fixed horizontal boundary, and `simulate` needs colliders that hold still. For a moving surface compute the contact from the shared formula.
- **Fluid and crowds** There is no pressure and no neighbor lookup. Move particles through a formula for the flow. Reserve solvers for contacts the viewer can see. See [choosing physics](physics/choosing-physics.md).
- **Changing a random seed over time** makes copies teleport. Change the input of `noise2` instead.

## When it looks wrong

| It looks | Usually because | Change |
|---|---|---|
| Generic | It could illustrate any brief | Return to step 1 and exaggerate one true fact |
| Mechanical | Parts share phase or size | Delay by position, then vary size by ratio |
| Boiling or nervous | Detail changes in place | Make it travel with the material, or slow it |
| Pasted together | Parts do not read one driver | Share the function for contact, light and sway |
| Like a toy | Speeds ignore size | Slow large parts and reduce the size of fine detail |
| Busy | Equal detail everywhere | Remove it away from the focus |
