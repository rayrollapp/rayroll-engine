# Typography and counters
Use for text, animated titles, subtitles, captions, words, letters, counters and number formatting.

`"split":"letters"` or `"words"` turns one text node into a piece per letter or word. Each piece reads `index` and `count`, takes `stagger` and gets a scoped ID, like `repeat`. Place it in a `row` group so the pieces flow in order. Letters keep spaces as no-break spaces. Words drop whitespace, so space them with the row `gap`. Letters split by character, so use words for joined scripts such as Arabic and Urdu and for combining marks. A split node cannot repeat or contain placeholders.

In `text`, `{=expr}` shows a number rounded to an integer and `{=expr:N}` keeps N decimals from 0 to 6. Ties round away from zero. Placeholders use the node clock, `vars` and library functions. Sibling geometry is unavailable. Text without `{=` is unchanged.

```json
{
  "width":480,"height":160,"duration":2,"background":"#E4E4E4",
  "nodes":[
    {"kind":"group","layout":"row","x":20,"y":20,"children":[
      {"kind":"text","fill":"#202020","split":"letters","text":"Hello there","font_size":40,"stagger":0.04,
       "opacity":"=smoothstep(0,.3,time)","y":"=12*(1-smoothstep(0,.3,time))"}]},
    {"kind":"text","fill":"#202020","x":20,"y":90,"font_size":32,"vars":{"m":"=floor(12*progress)"},
     "text":"Month {=m+1}: {=nth(m,12,15,11,18,22,25,24,28,30,27,33,36):1}k"}
  ]
}
```

For a fixed-width paragraph use `"text_align":"center"` or `"end"`. To center a measured label in both axes, omit its dimensions and put it in a row with `align` and `justify` set to `center`. Put the background rectangle first with `x:"=label.left-12"`, `y:"=label.top-6"`, `width:"=label.width+24"` and `height:"=label.height+12"`. Sibling references take the rectangle out of flex layout. Give the text the ID `label` and leave padding for the background.

Keep captions outside the camera group for stable screen placement. Reserve room for the longest line and use the delivery font. A centered row can shift as staggered children enter layout. If earlier words must stay fixed, keep the row present from the start and delay opacity with `smoothstep(index*.06,index*.06+.2,time)`. End on a reading hold. Follow narration boundaries for subtitles.
