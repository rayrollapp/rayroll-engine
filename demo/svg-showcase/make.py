"""Generate the Velora SVG showcase: artwork, music bed and project JSON.

Usage:  python3 make.py            (writes SVGs, music.m4a if missing, showcase.json)
Render: velora render showcase.json showcase.mp4
"""
import json
import math
import os
import random
import shutil
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
W, H, FPS = 1920, 1080, 30
SANS = "Avenir Next"
MONO = "Menlo"

# Palette
BG = "#0B1026"
BG2 = "#151B45"
INK = "#F6F1E7"
MUTED = "#A3A9CC"
TEAL = "#2EC4B6"
CORAL = "#FF7A59"
GOLD = "#FFC857"
LAVENDER = "#8C7CF0"
CLEAR = "#00000000"

# Shot lengths (seconds). Each later shot overlaps the previous by XF.
XF = 0.6
D_LOGO, D_WALK, D_OUTRO = 7.4, 5.2, 3.6
TOTAL = D_LOGO + D_WALK + D_OUTRO - 2 * XF


def kf(*pairs, easing="ease_in_out"):
    return [{"time": round(t, 4), "value": round(v, 4), "easing": easing} for t, v in pairs]


def lin(pairs):
    return [{"time": round(t, 4), "value": round(v, 4)} for t, v in pairs]


def fmt(points):
    return " ".join(f"{x:.2f} {y:.2f}" for x, y in points)


def text(s, size, fill=INK, bold=False, font=SANS, **extra):
    node = {"kind": "text", "text": s, "font": font, "font_size": size, "fill": fill, "bold": bold}
    node.update(extra)
    return node


def write(name, body):
    with open(os.path.join(HERE, name), "w", encoding="utf-8") as f:
        f.write(body)


# ------------------------------------------------------------------ logo.svg
# A ring (16 cubic arcs), a chevron and an orbiting arc with a moon dot.
CX = CY = 200.0
SEG = 16


def ring_path(r=150.0):
    k = 4 / 3 * math.tan(math.pi / (2 * SEG)) * r
    pts = []
    for i in range(SEG + 1):
        a = -math.pi / 2 + 2 * math.pi * i / SEG
        pts.append((a, CX + r * math.cos(a), CY + r * math.sin(a)))
    d = f"M {pts[0][1]:.2f} {pts[0][2]:.2f}"
    for i in range(SEG):
        a0, x0, y0 = pts[i]
        a1, x1, y1 = pts[i + 1]
        c1 = (x0 - k * math.sin(a0), y0 + k * math.cos(a0))
        c2 = (x1 + k * math.sin(a1), y1 - k * math.cos(a1))
        d += f" C {fmt([c1, c2, (x1, y1)])}"
    return d + " Z"


def badge_path(r_out=168.0, r_in=136.0, pull=0.10):
    """Eight-point rosette with gently concave edges: same verbs as ring_path."""
    pts = []
    for i in range(SEG + 1):
        a = -math.pi / 2 + 2 * math.pi * i / SEG
        r = r_out if i % 2 == 0 else r_in
        pts.append((CX + r * math.cos(a), CY + r * math.sin(a)))
    d = f"M {pts[0][0]:.2f} {pts[0][1]:.2f}"
    for i in range(SEG):
        (x0, y0), (x1, y1) = pts[i], pts[i + 1]
        c = []
        for t in (1 / 3, 2 / 3):
            x, y = x0 + (x1 - x0) * t, y0 + (y1 - y0) * t
            c.append((x + (CX - x) * pull, y + (CY - y) * pull))
        d += f" C {fmt([c[0], c[1], (x1, y1)])}"
    return d + " Z"


VEE = "M 130 142 L 200 266 L 270 142"
CHECK = "M 128 206 L 180 254 L 274 150"   # same verbs as VEE: M L L
RING = ring_path()
BADGE = badge_path()


def arc_point(r, deg):
    a = math.radians(deg)
    return CX + r * math.cos(a), CY + r * math.sin(a)


ORBIT_R = 182
o0 = arc_point(ORBIT_R, 15)
o1 = arc_point(ORBIT_R, 125)
ORBIT = f"M {o0[0]:.2f} {o0[1]:.2f} A {ORBIT_R} {ORBIT_R} 0 0 1 {o1[0]:.2f} {o1[1]:.2f}"

write("logo.svg", f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 400" width="400" height="400">
  <defs>
    <linearGradient id="ringInk" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="{TEAL}"/>
      <stop offset="1" stop-color="{LAVENDER}"/>
    </linearGradient>
  </defs>
  <path id="ring" d="{RING}" fill="none" stroke="url(#ringInk)" stroke-width="18" stroke-linecap="round" stroke-linejoin="round"/>
  <path id="vee" d="{VEE}" fill="none" stroke="{CORAL}" stroke-width="22" stroke-linecap="round" stroke-linejoin="round"/>
  <g id="orbit">
    <path id="arc" d="{ORBIT}" fill="none" stroke="{GOLD}" stroke-width="8" stroke-linecap="round"/>
    <circle id="moon" cx="{o1[0]:.2f}" cy="{o1[1]:.2f}" r="13" fill="{GOLD}"/>
  </g>
</svg>
""")

# ------------------------------------------------------------- playpause.svg
PLAY = ("M 92 66 L 136 91.3 L 136 148.7 L 92 174 Z "
        "M 136 91.3 L 186 120 L 186 120 L 136 148.7 Z")
PAUSE = ("M 78 66 L 110 66 L 110 174 L 78 174 Z "
         "M 130 66 L 162 66 L 162 174 L 130 174 Z")

write("playpause.svg", f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 240" width="240" height="240">
  <circle id="disc" cx="120" cy="120" r="104" fill="#FFFFFF" fill-opacity="0.05" stroke="{TEAL}" stroke-width="7"/>
  <path id="glyph" d="{PLAY}" fill="{CORAL}" stroke="{CORAL}" stroke-width="12" stroke-linejoin="round"/>
</svg>
""")

# ----------------------------------------------------------------- robot.svg
# Side view, facing right. Ground (soles) at y=318 of a 200x330 viewBox.
HIP = (100, 218)
SHOULDER = (100, 140)
NECK = (100, 110)
LEG_LEN = 100.0
FRONT, BACK = "#EDE3D3", "#B7AC9C"


def leg(gid, fill, foot):
    return (f'<g id="{gid}">'
            f'<rect x="89" y="208" width="22" height="96" rx="11" fill="{fill}"/>'
            f'<rect x="86" y="298" width="42" height="20" rx="10" fill="{foot}"/>'
            f'<circle cx="100" cy="218" r="13" fill="{fill}"/></g>')


def arm(gid, fill, hand):
    return (f'<g id="{gid}">'
            f'<rect x="91" y="130" width="18" height="70" rx="9" fill="{fill}" stroke="#7D7468" stroke-width="2.5"/>'
            f'<circle cx="100" cy="204" r="12" fill="{hand}"/>'
            f'<circle cx="100" cy="140" r="12" fill="{fill}" stroke="#7D7468" stroke-width="2.5"/></g>')


write("robot.svg", f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 330" width="200" height="330">
  <ellipse id="shadow" cx="104" cy="320" rx="62" ry="7" fill="#000000" fill-opacity="0.35"/>
  <g id="rig">
    {leg("leg_back", BACK, "#C9573C")}
    {arm("arm_back", BACK, "#1F8F85")}
    <g id="torso">
      <rect x="88" y="100" width="24" height="24" rx="6" fill="#8E86B8"/>
      <rect x="58" y="118" width="84" height="104" rx="28" fill="{FRONT}"/>
      <rect x="104" y="150" width="30" height="40" rx="12" fill="{TEAL}"/>
      <circle cx="119" cy="163" r="6" fill="{GOLD}"/>
    </g>
    <g id="head">
      <line x1="96" y1="26" x2="92" y2="6" stroke="#8E86B8" stroke-width="5" stroke-linecap="round"/>
      <circle cx="92" cy="6" r="6" fill="{GOLD}"/>
      <rect x="48" y="24" width="108" height="86" rx="30" fill="{FRONT}"/>
      <rect x="98" y="44" width="54" height="34" rx="17" fill="#1B2147"/>
      <circle cx="130" cy="61" r="8" fill="{TEAL}"/>
      <circle cx="133" cy="58" r="2.5" fill="#FFFFFF"/>
      <circle cx="78" cy="68" r="10" fill="#D9CDBA"/>
    </g>
    {leg("leg_front", FRONT, CORAL)}
    {arm("arm_front", FRONT, TEAL)}
  </g>
</svg>
""")

# ----------------------------------------------------------------- plane.svg
# Paper plane pointing along +x; the node centre is the motion anchor.
write("plane.svg", """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 80" width="120" height="80">
  <path id="wing_top" d="M 6 10 L 116 40 L 40 44 Z" fill="#F6F1E7"/>
  <path id="wing_low" d="M 40 44 L 116 40 L 26 72 Z" fill="#C3BBF2"/>
  <path id="fold" d="M 40 44 L 116 40 L 52 52 Z" fill="#8C7CF0"/>
</svg>
""")

# ------------------------------------------------------------------- music
music = os.path.join(HERE, "music.m4a")
if not os.path.exists(music):
    ff = os.environ.get("VELORA_FFMPEG") or shutil.which("ffmpeg")
    dur = math.ceil(TOTAL) + 1
    # Cmaj9 pad: soft sines with slow tremolo, a gentle bell motif, echo and fades.
    pad = ("0.16*sin(2*PI*130.81*t)*(0.8+0.2*sin(2*PI*0.25*t))"
           "+0.11*sin(2*PI*196.00*t)*(0.8+0.2*sin(2*PI*0.31*t+1))"
           "+0.09*sin(2*PI*246.94*t)*(0.75+0.25*sin(2*PI*0.21*t+2))"
           "+0.07*sin(2*PI*293.66*t)*(0.7+0.3*sin(2*PI*0.17*t+3))"
           "+0.05*sin(2*PI*329.63*t)*(0.7+0.3*sin(2*PI*0.27*t+4))")
    bell = ("0.10*sin(2*PI*659.25*t)*exp(-3*mod(t,1.875))*lt(mod(t,3.75),1.875)"
            "+0.08*sin(2*PI*783.99*t)*exp(-3*mod(t,1.875))*gte(mod(t,3.75),1.875)")
    subprocess.run([
        ff, "-y", "-loglevel", "error",
        "-f", "lavfi", "-i", f"aevalsrc='{pad}':s=48000:d={dur}",
        "-f", "lavfi", "-i", f"aevalsrc='{bell}':s=48000:d={dur}",
        "-filter_complex",
        "[1]aecho=0.8:0.7:420|780:0.35|0.22,lowpass=f=3000[b];"
        "[0][b]amix=inputs=2:normalize=0,lowpass=f=2400,"
        f"afade=t=in:d=1.5,afade=t=out:st={TOTAL - 2.2:.2f}:d=2.2,volume=1.4[out]",
        "-map", "[out]", "-ac", "2", "-c:a", "aac", "-b:a", "192k", "-t", f"{TOTAL:.2f}", music,
    ], check=True)


# ------------------------------------------------------------ shared pieces
def backdrop(c0, c1, d, glow=(TEAL, LAVENDER)):
    return [
        {"kind": "rectangle", "gradient": {"from": c0, "to": c1, "angle": 90}},
        {"kind": "ellipse", "width": 1100, "height": 1100, "blur": 160, "opacity": 0.22,
         "gradient": {"from": glow[0], "to": glow[1], "angle": 45},
         "x": kf((0, -380), (d, -300)), "y": kf((0, -520), (d, -460))},
        {"kind": "ellipse", "width": 900, "height": 900, "blur": 170, "opacity": 0.16,
         "gradient": {"from": CORAL, "to": LAVENDER, "angle": 30},
         "x": kf((0, 1300), (d, 1220)), "y": kf((0, 520), (d, 470))},
    ]


def eyebrow(label, title, start=0.0, x=0, y=96, width=W, align="center"):
    return {
        "kind": "group", "x": x, "y": y, "width": width, "height": 160, "start": start,
        "layout": "column", "align": align, "gap": 14,
        "children": [
            text(label, 26, GOLD, bold=True, motion="rise"),
            text(title, 58, INK, bold=True, start=0.12, motion="rise"),
        ],
    }


# ------------------------------------------------- Shot 1+2: reveal and morph
LOGO = 380
logo_x = kf((0, (W - LOGO) / 2), (3.9, (W - LOGO) / 2), (4.8, 610 - LOGO / 2))
logo_y = kf((0, 250), (3.9, 250), (4.8, 510 - LOGO / 2))

logo = {
    "kind": "svg", "src": "logo.svg", "width": LOGO, "height": LOGO,
    "x": logo_x, "y": logo_y,
    "elements": [
        {"target": "#ring", "reveal": kf((0.25, 0), (1.75, 1)),
         "morph": {"to": BADGE, "progress": kf((5.0, 0), (6.0, 1))}},
        {"target": "#vee", "reveal": kf((0.75, 0), (1.95, 1)),
         "morph": {"to": CHECK, "progress": kf((5.15, 0), (6.05, 1))}},
        {"target": "#arc", "reveal": kf((1.3, 0), (2.25, 1))},
        {"target": "#moon", "opacity": kf((2.1, 0), (2.35, 1)),
         "scale": kf((2.1, 0.2), (2.6, 1), easing="spring"), "pivot": [o1[0], o1[1]]},
        {"target": "#orbit", "pivot": [CX, CY],
         "rotation": kf((4.9, 0), (6.4, 360))},
    ],
}
logo_glow = {
    "kind": "ellipse", "width": 520, "height": 520, "blur": 90,
    "gradient": {"from": TEAL, "to": LAVENDER, "angle": 45},
    "x": kf((0, W / 2 - 260), (3.9, W / 2 - 260), (4.8, 610 - 260)),
    "y": kf((0, 440 - 260), (3.9, 440 - 260), (4.8, 510 - 260)),
    "opacity": kf((0, 0), (2.0, 0.22), (D_LOGO, 0.22)),
}

wordmark = {
    "kind": "group", "x": 0, "y": 660, "width": W, "height": 260,
    "start": 2.15, "duration": 2.35, "exit": {"kind": "fade", "duration": 0.45},
    "layout": "column", "align": "center", "gap": 10,
    "children": [
        text("Velora", 150, INK, bold=True, motion="rise"),
        text("SVG animation, rendered frame by frame", 38, MUTED, start=0.35, motion="rise"),
    ],
}

ICON = 380
icon = {
    "kind": "svg", "src": "playpause.svg", "width": ICON, "height": ICON,
    "x": 1310 - ICON / 2, "y": 510 - ICON / 2, "start": 4.3, "motion": "pop",
    "elements": [
        {"target": "#glyph", "morph": {"to": PAUSE, "progress": kf((1.15, 0), (1.85, 1))}},
        {"target": "#disc", "pivot": [120, 120],
         "scale": kf((1.15, 1), (1.5, 1.06), (1.85, 1))},
    ],
}


def caption(s, cx, start):
    return {"kind": "group", "x": cx - 350, "y": 760, "width": 700, "height": 60,
            "start": start, "layout": "column", "align": "center",
            "children": [text(s, 34, MUTED, motion="rise")]}


shot_logo = {
    "duration": D_LOGO,
    "background": BG,
    "nodes": [
        *backdrop(BG, BG2, D_LOGO),
        logo_glow,
        logo,
        wordmark,
        eyebrow("MORPH", "One path becomes another", start=4.35),
        icon,
        caption("ring → rosette   ·   vee → check", 610, 4.7),
        caption("play → pause", 1310, 4.85),
    ],
}

# ---------------------------------------------------- Shot 3: walk and fly
ROAD = "M -80 870 C 380 780, 760 950, 1160 870 S 1760 780, 2000 840"
PLANE_ROUTE = ("M -160 420 C 260 290, 640 470, 1000 380 "
               "C 1260 300, 1430 190, 1320 130 "
               "C 1200 70, 1110 250, 1250 330 "
               "C 1430 430, 1720 330, 2100 260")

rng = random.Random(11)
stars = []
for _ in range(70):
    s = rng.choice([2, 2, 3, 3, 4])
    x, y = rng.uniform(40, W - 40), rng.uniform(40, 640)
    phase = rng.uniform(0, 2)
    stars.append({"kind": "ellipse", "width": s, "height": s, "x": round(x, 1), "y": round(y, 1),
                  "fill": "#FFFFFF",
                  "opacity": kf((0, 0.25), (1.2 + phase, 0.8), (D_WALK, 0.3))})

hills = [
    {"kind": "path", "fill": "#18204E",
     "path": "M 0 760 C 260 650, 520 700, 760 640 C 1000 580, 1260 690, 1500 620 "
             "C 1700 570, 1840 610, 1920 600 L 1920 1080 L 0 1080 Z"},
    {"kind": "path", "fill": "#121839",
     "path": "M 0 820 C 300 760, 600 820, 900 780 C 1200 740, 1500 800, 1920 760 "
             "L 1920 1080 L 0 1080 Z"},
]
road = [
    {"kind": "path", "path": ROAD, "fill": CLEAR, "stroke": "#39407A", "stroke_width": 104},
    {"kind": "path", "path": ROAD, "fill": CLEAR, "stroke": "#262D63", "stroke_width": 92},
    {"kind": "path", "path": ROAD, "fill": CLEAR, "stroke": "#FFFFFF14", "stroke_width": 3},
]

# Walk cycle: legs swing around the hips, arms counter-swing at the shoulders,
# and the rig drops slightly as the legs spread so the soles stay grounded.
PERIOD, LEG_SWING, ARM_SWING = 1.2, 26.0, 30.0
SAMPLES = 16
legf, legb, armf, armb, bob, nod = [], [], [], [], [], []
n = int(D_WALK / PERIOD * SAMPLES)
for i in range(n + 1):
    t = min(D_WALK, i * PERIOD / SAMPLES)
    th = LEG_SWING * math.sin(2 * math.pi * t / PERIOD)
    legf.append((t, th))
    legb.append((t, -th))
    armf.append((t, -th / LEG_SWING * ARM_SWING))
    armb.append((t, th / LEG_SWING * ARM_SWING))
    bob.append((t, LEG_LEN * (1 - math.cos(math.radians(th)))))
    nod.append((t, 3 * math.sin(4 * math.pi * t / PERIOD + 0.6)))

ROBOT_W, ROBOT_H = 270, 445.5
robot = {
    "kind": "svg", "src": "robot.svg", "width": ROBOT_W, "height": ROBOT_H,
    "anchor_x": 0.5, "anchor_y": 318 / 330,
    "motion_path": {"path": ROAD, "progress": lin([(0, 0.14), (D_WALK, 0.60)])},
    "elements": [
        {"target": "#rig", "y": lin(bob)},
        {"target": "#leg_front", "pivot": list(HIP), "rotation": lin(legf)},
        {"target": "#leg_back", "pivot": list(HIP), "rotation": lin(legb)},
        {"target": "#arm_front", "pivot": list(SHOULDER), "rotation": lin(armf)},
        {"target": "#arm_back", "pivot": list(SHOULDER), "rotation": lin(armb)},
        {"target": "#head", "pivot": list(NECK), "rotation": lin(nod)},
    ],
}

plane_progress = kf((0.1, 0), (D_WALK - 0.1, 1))
plane_trail = {"kind": "path", "path": PLANE_ROUTE, "fill": CLEAR, "stroke": "#FFFFFF38",
               "stroke_width": 3, "reveal": plane_progress}
plane = {
    "kind": "svg", "src": "plane.svg", "width": 120, "height": 80,
    "motion_path": {"path": PLANE_ROUTE, "progress": plane_progress, "orient": True},
}

shot_walk = {
    "duration": D_WALK,
    "background": BG,
    "transition": "dissolve",
    "nodes": [
        {"kind": "rectangle", "gradient": {"from": "#0A0E24", "to": "#22285E", "angle": 90}},
        {"kind": "ellipse", "width": 900, "height": 900, "blur": 180, "opacity": 0.18,
         "gradient": {"from": LAVENDER, "to": TEAL, "angle": 45}, "x": 980, "y": -420},
        *stars,
        {"kind": "ellipse", "width": 120, "height": 120, "x": 1640, "y": 150,
         "fill": "#F6E7C8", "opacity": 0.9},
        {"kind": "ellipse", "width": 260, "height": 260, "x": 1570, "y": 80,
         "fill": GOLD, "opacity": 0.10, "blur": 40},
        *hills,
        *road,
        plane_trail,
        plane,
        robot,
        eyebrow("PIVOTS  +  MOTION PATHS", "Rig it. Walk it. Fly it.", start=0.3,
                x=140, y=96, width=1000, align="start"),
    ],
}

# ---------------------------------------------------------- Shot 4: outro
PILLS = [("reveal", 170), ("morph", 170), ("pivots", 170), ("motion paths", 250)]


def pill(label, width):
    return {
        "kind": "group", "width": width, "height": 62, "motion": "pop",
        "children": [
            {"kind": "rectangle", "radius": 31, "fill": "#FFFFFF0D",
             "stroke": "#FFFFFF33", "stroke_width": 2},
            {"kind": "group", "layout": "row", "align": "center", "justify": "center",
             "children": [text(label, 30, INK)]},
        ],
    }


MINI = 200
shot_outro = {
    "duration": D_OUTRO,
    "background": BG,
    "transition": "dissolve",
    "nodes": [
        *backdrop(BG, BG2, D_OUTRO),
        {"kind": "svg", "src": "logo.svg", "width": MINI, "height": MINI,
         "x": (W - MINI) / 2, "y": 170,
         "elements": [
             {"target": "#ring", "reveal": kf((0.1, 0), (0.9, 1))},
             {"target": "#vee", "reveal": kf((0.35, 0), (1.0, 1))},
             {"target": "#arc", "reveal": kf((0.6, 0), (1.1, 1))},
             {"target": "#moon", "opacity": kf((1.0, 0), (1.2, 1))},
         ]},
        {"kind": "group", "x": 0, "y": 410, "width": W, "height": 260,
         "layout": "column", "align": "center", "gap": 4,
         "children": [
             text("Made with", 40, MUTED, start=0.3, motion="rise"),
             text("Velora", 150, INK, bold=True, start=0.45, motion="rise"),
         ]},
        {"kind": "group", "x": 0, "y": 720, "width": W, "height": 62, "start": 0.9,
         "layout": "row", "align": "center", "justify": "center", "gap": 22, "stagger": 0.1,
         "children": [pill(*p) for p in PILLS]},
        {"kind": "group", "x": 0, "y": 830, "width": W, "height": 50, "start": 1.4,
         "layout": "column", "align": "center",
         "children": [text("SVG animation in plain JSON, rendered with Skia", 30, MUTED,
                           motion="rise")]},
        {"kind": "rectangle", "fill": "#000000", "start": D_OUTRO - 0.9,
         "opacity": kf((0, 0), (0.9, 1), easing="ease_in")},
    ],
}

project = {
    "width": W, "height": H, "fps": FPS, "background": "#000000",
    "library": {
        "motions": {
            "rise": {"duration": 0.8, "easing": "ease_out",
                     "properties": {"opacity": [0, 1], "y": [36, 0]}},
            "pop": {"duration": 0.7, "easing": "ease_out",
                    "properties": {"opacity": [0, 1], "scale": [0.85, 1]}},
        },
        "transitions": {"dissolve": {"kind": "fade", "duration": XF}},
    },
    "audio": [{"src": "music.m4a", "volume": 0.8}],
    "sequence": [shot_logo, shot_walk, shot_outro],
}

with open(os.path.join(HERE, "showcase.json"), "w", encoding="utf-8") as f:
    json.dump(project, f, indent=1, ensure_ascii=False)
print(f"wrote showcase.json ({TOTAL:.2f}s)")
