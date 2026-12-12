"""Generate a Velora showreel project (reel.json)."""
import json
import math
import sys

W, H = 1920, 1080
SANS = "Avenir Next"
MONO = "Menlo"

BG = "#070A14"
INK = "#F5F7FF"
MUTED = "#9AA3C7"
VIOLET = "#7C5CFF"
CYAN = "#22D3EE"
PINK = "#FF4D8D"
LIME = "#B8FF36"
AMBER = "#FFB547"


def kf(*pairs, easing="ease_in_out"):
    return [{"time": t, "value": v, "easing": easing} for t, v in pairs]


def grid(step=80, color="#FFFFFF0B"):
    d = " ".join(f"M{x} 0 V{H}" for x in range(0, W + 1, step))
    d += " " + " ".join(f"M0 {y} H{W}" for y in range(0, H + 1, step))
    return {"kind": "path", "path": d, "fill": "#00000000", "stroke": color, "stroke_width": 1}


def orb(size, x0, y0, x1, y1, c0, c1, dur, opacity=0.55, blur=130):
    return {
        "kind": "ellipse", "width": size, "height": size,
        "gradient": {"from": c0, "to": c1, "angle": 45},
        "x": kf((0, x0), (dur, x1)), "y": kf((0, y0), (dur, y1)),
        "scale": kf((0, 0.9), (dur, 1.1)),
        "opacity": opacity, "blur": blur,
    }


def text(s, size, fill=INK, bold=False, font=SANS, **extra):
    node = {"kind": "text", "text": s, "font": font, "font_size": size, "fill": fill, "bold": bold}
    node.update(extra)
    return node


def fade_to_black(start, dur):
    return {"kind": "rectangle", "fill": "#000000", "start": start,
            "opacity": kf((0, 0), (dur, 1), easing="ease_in")}


# ---------- Shot 1: title ----------
D1 = 4.2
letters = [text(ch, 230, bold=True, motion="letter") for ch in "VELORA"]
shot1 = {
    "duration": D1,
    "background": BG,
    "nodes": [
        orb(1000, -260, -420, 60, -300, VIOLET, CYAN, D1),
        orb(900, 1280, 420, 1080, 300, PINK, VIOLET, D1, opacity=0.5, blur=150),
        grid(),
        {
            "kind": "group", "layout": "column", "align": "center", "justify": "center", "gap": 34,
            "children": [
                {"kind": "group", "layout": "row", "align": "center", "justify": "center", "gap": 14,
                 "width": 1500, "height": 300, "stagger": 0.09, "children": letters},
                {"kind": "rectangle", "height": 8, "radius": 4, "start": 0.9,
                 "gradient": {"from": CYAN, "to": VIOLET, "angle": 0},
                 "width": kf((0, 0), (0.9, 560), easing="ease_out")},
                text("Motion graphics from plain JSON. Rendered in Rust.", 44, MUTED,
                     start=1.2, motion="rise"),
            ],
        },
    ],
}

# ---------- Shot 2: cards ----------
D2 = 4.6
cards_spec = [
    ("Text", CYAN, VIOLET), ("Shapes", PINK, AMBER), ("Paths", LIME, CYAN),
    ("Layout", VIOLET, PINK), ("Video", AMBER, PINK),
]


def card(label, c0, c1):
    return {
        "kind": "group", "width": 270, "height": 380, "motion": "flip",
        "children": [
            {"kind": "rectangle", "radius": 30,
             "gradient": {"from": "#FFFFFF1C", "to": "#FFFFFF06", "angle": 70},
             "stroke": "#FFFFFF30", "stroke_width": 2},
            {"kind": "ellipse", "width": 120, "height": 120, "x": 20, "y": 20,
             "gradient": {"from": c0, "to": c1, "angle": 45}, "blur": 28, "opacity": 0.8},
            {"kind": "ellipse", "width": 76, "height": 76, "x": 42, "y": 42,
             "gradient": {"from": c0, "to": c1, "angle": 45}},
            {"kind": "rectangle", "width": 150, "height": 10, "radius": 5, "x": 34, "y": 230,
             "fill": "#FFFFFF22"},
            {"kind": "rectangle", "width": 100, "height": 10, "radius": 5, "x": 34, "y": 254,
             "fill": "#FFFFFF16"},
            text(label, 40, INK, bold=True, x=34, y=296),
        ],
    }


shot2 = {
    "duration": D2,
    "background": BG,
    "transition": "dissolve",
    "nodes": [
        orb(900, 1200, -380, 980, -260, CYAN, VIOLET, D2, opacity=0.45),
        orb(800, -200, 560, 40, 460, PINK, AMBER, D2, opacity=0.35, blur=150),
        grid(),
        {
            "kind": "group", "layout": "column", "align": "center", "justify": "center", "gap": 80,
            "children": [
                text("Flex layout. Real 3D. Keyframes.", 68, INK, bold=True, motion="rise"),
                {"kind": "group", "layout": "row", "align": "center", "justify": "center", "gap": 40,
                 "width": 1700, "height": 420, "start": 0.3, "stagger": 0.11,
                 "children": [card(*c) for c in cards_spec]},
            ],
        },
    ],
}

# ---------- Shot 3: vectors ----------
D3 = 4.4
cx, cy = W / 2, H / 2 - 30


def star(points, r_out, r_in, size):
    c = size / 2
    pts = []
    for i in range(points * 2):
        r = r_out if i % 2 == 0 else r_in
        a = math.pi * i / points - math.pi / 2
        pts.append((c + r * math.cos(a), c + r * math.sin(a)))
    return "M" + " L".join(f"{x:.2f} {y:.2f}" for x, y in pts) + " Z"


def orbit(radius, size, color, turns, phase, dur, steps=48):
    xs, ys = [], []
    for i in range(steps + 1):
        t = dur * i / steps
        a = phase + 2 * math.pi * turns * i / steps
        xs.append((round(t, 4), round(cx + radius * math.cos(a) - size / 2, 2)))
        ys.append((round(t, 4), round(cy + radius * 0.42 * math.sin(a) - size / 2, 2)))
    lin = lambda pairs: [{"time": t, "value": v} for t, v in pairs]
    glow = {"kind": "ellipse", "width": size * 3, "height": size * 3, "fill": color, "blur": 22,
            "opacity": 0.55,
            "x": [{"time": t, "value": round(v - size, 2)} for t, v in xs],
            "y": [{"time": t, "value": round(v - size, 2)} for t, v in ys]}
    dot = {"kind": "ellipse", "width": size, "height": size, "fill": color,
           "x": lin(xs), "y": lin(ys)}
    return [glow, dot]


def ring(d, color, delay, dur):
    return {"kind": "ellipse", "width": d, "height": d * 0.42, "x": cx - d / 2, "y": cy - d * 0.21,
            "fill": "#00000000", "stroke": color, "stroke_width": 2, "start": delay,
            "opacity": kf((0, 0), (0.6, 1), (dur - delay, 0.6)),
            "scale": kf((0, 0.7), (0.9, 1), easing="ease_out")}


S = 460
shot3 = {
    "duration": D3,
    "background": "#0A0718",
    "transition": "push",
    "nodes": [
        orb(1100, cx - 550, cy - 550, cx - 550, cy - 520, VIOLET, PINK, D3, opacity=0.35, blur=160),
        grid(color="#FFFFFF08"),
        ring(1300, "#22D3EE55", 0.1, D3),
        ring(980, "#7C5CFF77", 0.25, D3),
        ring(680, "#FF4D8D66", 0.4, D3),
        {"kind": "path", "path": star(8, 230, 96, S), "width": S, "height": S,
         "x": cx - S / 2, "y": cy - S / 2, "blur": 40, "opacity": 0.6,
         "gradient": {"from": PINK, "to": VIOLET, "angle": 30},
         "rotation": kf((0, -30), (D3, 150), easing="linear"),
         "scale": kf((0, 0.2), (1.0, 1.0), easing="spring")},
        {"kind": "path", "path": star(8, 230, 96, S), "width": S, "height": S,
         "x": cx - S / 2, "y": cy - S / 2,
         "gradient": {"from": AMBER, "to": PINK, "angle": 30},
         "stroke": "#FFFFFFAA", "stroke_width": 2,
         "rotation": kf((0, -30), (D3, 150), easing="linear"),
         "scale": kf((0, 0.2), (1.0, 1.0), easing="spring")},
        *orbit(520, 22, CYAN, 0.75, 0.0, D3),
        *orbit(390, 18, LIME, -0.9, 2.0, D3),
        *orbit(650, 16, PINK, 0.55, 4.0, D3),
        {"kind": "group", "layout": "column", "align": "center", "justify": "end", "padding": 90,
         "children": [text("Vectors  ·  Gradients  ·  Blur  ·  Depth", 50, INK, bold=True,
                           start=0.5, motion="rise")]},
    ],
}

# ---------- Shot 4: outro ----------
D4 = 4.0
pill = {
    "kind": "group", "width": 900, "height": 84, "start": 1.1, "motion": "rise",
    "children": [
        {"kind": "rectangle", "radius": 42, "fill": "#FFFFFF0E", "stroke": "#FFFFFF2A",
         "stroke_width": 2},
        {"kind": "group", "layout": "row", "align": "center", "justify": "center",
         "children": [text("velora render reel.json reel.mp4", 32, CYAN, font=MONO)]},
    ],
}
shot4 = {
    "duration": D4,
    "background": BG,
    "transition": "dissolve",
    "nodes": [
        orb(1000, -300, 300, -100, 200, VIOLET, CYAN, D4, opacity=0.45),
        orb(900, 1300, -400, 1150, -300, PINK, VIOLET, D4, opacity=0.4, blur=150),
        grid(),
        {
            "kind": "group", "layout": "column", "align": "center", "justify": "center", "gap": 30,
            "children": [
                text("Made with", 40, MUTED, motion="rise"),
                text("VELORA", 190, INK, bold=True, start=0.2, motion="pop"),
                {"kind": "rectangle", "width": 420, "height": 8, "radius": 4, "start": 0.7,
                 "gradient": {"from": PINK, "to": VIOLET, "angle": 0},
                 "enter": {"kind": "wipe", "duration": 0.8}},
                {"kind": "rectangle", "width": 10, "height": 26, "fill": "#00000000"},
                pill,
            ],
        },
        fade_to_black(D4 - 0.8, 0.8),
    ],
}

project = {
    "width": W, "height": H, "fps": 30, "background": "#000000",
    "library": {
        "motions": {
            "rise": {"duration": 0.8, "easing": "ease_out",
                     "properties": {"opacity": [0, 1], "y": [50, 0]}},
            "letter": {"duration": 1.1, "easing": "spring",
                       "properties": {"opacity": [0, 1], "y": [140, 0], "tilt_x": [75, 0],
                                      "z": [-320, 0]}},
            "flip": {"duration": 1.2, "easing": "spring",
                     "properties": {"tilt_y": [-80, 0], "z": [-520, 0], "opacity": [0, 1]}},
            "pop": {"duration": 1.0, "easing": "spring",
                    "properties": {"scale": [0.6, 1], "opacity": [0, 1], "tilt_x": [-40, 0]}},
        },
        "transitions": {
            "dissolve": {"kind": "fade", "duration": 0.6},
            "push": {"kind": "slide_left", "duration": 0.6},
        },
    },
    "audio": [{"src": "pad.m4a", "volume": 0.9}],
    "sequence": [shot1, shot2, shot3, shot4],
}

json.dump(project, open(sys.argv[1], "w"), indent=1)
print("written")
