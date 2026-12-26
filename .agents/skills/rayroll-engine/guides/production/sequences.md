# Sequences and audio
Use for multi-shot projects, transitions, chapters, templates, sequencing, long videos, music, narration, audio and caching.

Existing Core scenes still work. Define the template and transition inline. Project `params` hold the shared colors.

```json
{
  "params": {"canvas": "#E4E4E4", "titleInk": "#202020"},
  "library": {
    "transitions": {"dissolve":{"kind":"fade","duration":0.4}},
    "templates": {
      "title":{"duration":2,"background":"${canvas}","nodes":[
        {"kind":"text","text":"${title}","fill":"${titleInk}"}
      ]}
    }
  },
  "sequence": [
    {"template": "title", "params": {"title": "Opening"}},
    {"template": "title", "params": {"title": "Closing"}, "transition": "dissolve"}
  ]
}
```

- `inspect project.json` reports shot times, overlaps and assets. `compile project.json` emits Core JSON to stdout. Named assets resolve to absolute paths on the compiling machine. Share the authoring files and media for portability. The existing check, frame and render commands accept either format.
- A library may be inline. Asset entries have a kind, src and optional metadata. Paths in catalogs are relative to the file declaring the catalog. Direct src values are relative to the project. Project assets override the library catalog by name. Reference an entry using `"asset": "logo"` instead of src.
- Use `${name}` in template values. Whole slots preserve JSON types. Parameters on a shot override project parameters, which override library tokens. Repeated IDs are scoped by shot index.
- A named motion supplies keyframes or transitions. Avoid explicit properties that the motion already sets. Stagger on a group or shot delays siblings by index times the delay in seconds. A shot transition overlaps the previous shot, with incoming content painted on top. Set a shot background for full-frame dissolves. Shot audio starts locally and ends at the shot boundary.

## Timing and delivery

Plan the [story beats](../camera-and-story.md#pacing) against narration. Keep durations, keyframes and cues in authored seconds. Each shot contributes `(duration - incoming overlap) / shot speed` seconds. Divide their sum by project `speed` for playback length. A 2 s shot at 0.5 takes 4 s, or 5 s with project speed 0.8. The incoming shot owns the transition. Project tracks follow project speed only. Put a sound in the shot to track a local edit. Use `progress` for motion that stretches when duration changes. The first shot cannot overlap. A transition must fit the incoming duration and remaining previous duration. A hard cut suits continuous action. A dissolve can imply elapsed time but overlapping silhouettes can obscure a contact. Keep narration continuous on the project clock and put local effects in shot audio. Video sound needs a separate audio entry. Trim and start are seconds. Volume accepts a nonnegative multiplier or ordinary keyframes measured from the start of that cue, after trim. To duck under speech, use `"volume":[{"time":0,"value":0.7},{"time":1,"value":0.7},{"time":1.2,"value":0.2},{"time":3,"value":0.2},{"time":3.4,"value":0.7}]` on a track lasting at least 3.4 authored seconds. Use zero for fades to silence. Ducking is authored. Tempo changes use FFmpeg to preserve pitch. Inspection and partial exports use playback seconds.

For long projects, `{"include":"act1.json"}` in a sequence reads a local file containing its own sequence of shots. Keep chapter files inside the project tree and resolve component paths from the project. Use `inspect project.json --at 3` for a specific instant. See [a matched cut](../camera-and-story.md#cuts). With the dissolve above, the second shot starts at 1.6 s and the sequence ends at 3.6 s.

For requested exports only, `--from` and `--to` select a half-open time range without resetting the scene clock. `--cache DIR` reuses five-second video segments in a trusted local directory. Audio is remixed. Change cache directories if system fonts or external codecs change. Caching helps retries, while stateful motion can still require replay.
