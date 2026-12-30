#!/usr/bin/env python3
"""Writes the plain-.gr Tokyo night scenes in this folder.

.gr has no loops, so this unrolls what repeats: floors, windows, wires. Everything
the renderer sees is ordinary rndr-script syntax.

Usage: python3 generate.py [out_dir]     (standard library only)
"""
import math, random, sys
from pathlib import Path

BARE = {"surface", "canvas_face", "make", "pose", "facing", "align"}


def props(kw):
    out = []
    for k, v in kw.items():
        if v is None:
            continue
        if isinstance(v, bool):
            v = str(v).lower()
        elif isinstance(v, float):
            v = f"{v:.4f}".rstrip("0")
            v += "0" if v.endswith(".") else ""
        elif isinstance(v, str) and k not in BARE:
            v = f'"{v}"'
        out.append(f"{k}: {v}")
    return " ".join(out)


# ── artwork, in centimetres ─────────────────────────────────────────────────
ART = {}


def canvas(name, w, h, res, *lines, **kw):
    head = props(dict(width=float(w), height=float(h), resolution=float(res), font="Noto Sans CJK JP", **kw))
    ART[name] = (w / 100, h / 100, f"canvas3d {name} {{\n    " + "\n    ".join([head, *lines]) + "\n}\n")


def rect(x, y, w, h, **kw): return f"rect {x:.1f} {y:.1f} {w:.1f} {h:.1f} {{ {props(kw)} }}"
def circle(x, y, r, **kw): return f"circle {x:.1f} {y:.1f} {r:.1f} {{ {props(kw)} }}"
def line(a, b, c, d, **kw): return f"line {a:.1f} {b:.1f} {c:.1f} {d:.1f} {{ {props(kw)} }}"
def text(t, x, y, **kw): return f'text "{t}" at {x:.1f} {y:.1f} {{ {props(kw)} }}'


def blade(name, words, bg, fg, size=62, neon=0.0, edge=None, to=None, small=None):
    """An upright sign that sticks out of a wall."""
    n = len(words)
    w, h = size * 1.5, size * 1.12 * n + size * (1.5 if small else .8)
    art = [rect(0, 0, w, h, color=bg, to_color=to)]
    if edge:
        art.append(rect(6, 6, w - 12, h - 12, color=edge, stroke=3.0, round=8.0, neon=5.0))
    art.append(text(words, w / 2, size * .56 * n + size * .4, size=float(size), vertical=True, weight=900, color=fg, neon=neon or None))
    if small:
        art += [rect(8, h - size * .95, w - 16, size * .72, color=fg, round=4.0), text(small, w / 2, h - size * .59, size=size * .42, weight=900, color=bg)]
    canvas(name, w, h, 3.2, *art, "grime 0.18", roughness=.3)


def board(name, w, h, bg, *art, to=None, grime=.18):
    canvas(name, w, h, 3.0, rect(0, 0, w, h, color=bg, to_color=to), *art, f"grime {grime}", roughness=.3)


blade("Izakaya", "居酒屋", "#8a0f12", "#fff1d8", neon=2.0, small="2F")
blade("Karaoke", "カラオケ", "#12061f", "#ff4fa3", neon=6.0, edge="#46d8ff")
blade("Ramen", "ラーメン", "#ffb400", "#a30b0b", small="24H")
blade("Yakitori", "焼鳥", "#f4ead2", "#1a1410", size=74, small="炭火")
blade("Pharmacy", "薬", "#0c8f4a", "#ffffff", size=96, to="#0a6b86")
blade("Hotel", "ホテル", "#0b1a4a", "#dfe9ff", neon=4.0, edge="#8fb4ff", small="空室")
blade("Bar", "酒場", "#07060a", "#ff5a2a", neon=6.0, edge="#ff5a2a")
blade("Sushi", "寿司", "#fbf7ec", "#0c2f7a", size=84, small="江戸前")
blade("Manga", "漫画喫茶", "#0e5fc4", "#fff36b", small="個室")
blade("Pachinko", "パチンコ", "#d10a3c", "#fff6c2", neon=4.0, edge="#ffe45c", to="#7a12a8")
blade("Curry", "カレー", "#ff7a00", "#fffbe6", small="380円")
blade("Dentist", "歯科", "#eef6fb", "#1470b8", size=78, small="3F")
blade("Massage", "整体", "#12302a", "#9dffcf", neon=4.0, edge="#9dffcf")
blade("Soba", "そば", "#22314f", "#fff7e0", size=84, small="手打")

board("Konbini", 520, 62, "#f7f9f8", rect(0, 0, 520, 12, color="#e4002b"), rect(0, 50, 520, 12, color="#0a8f4d"),
      text("サンライズマート", 262, 31, size=30.0, weight=900, color="#0a5d38"), text("24", 484, 31, size=26.0, weight=900, color="#e4002b"))
board("RamenTop", 460, 80, "#b3130f", text("博多とんこつラーメン", 230, 40, size=44.0, weight=900, color="#ffe9b0"), to="#7c0808")
board("IzakayaTop", 460, 80, "#20130c", text("大衆酒場 まるよし", 230, 40, size=48.0, weight=900, color="#ffd28a", neon=3.0))
board("GameTop", 460, 90, "#130a36", text("GAME PALACE", 230, 45, size=58.0, weight=900, color="#ff3fd0", neon=6.0), rect(8, 8, 444, 74, color="#3fe6ff", stroke=3.0, round=12.0, neon=5.0))
board("DrugTop", 460, 80, "#ffe600", text("ドラッグストア 激安", 230, 40, size=46.0, weight=900, color="#d8002c"))
board("CafeTop", 460, 70, "#1b2a24", text("喫茶 ルノワール", 230, 35, size=40.0, color="#f3e6c4"))
board("Lcd", 640, 360, "#071a4d", circle(470, 170, 150, color="#ff6fb0", to_color="#ffb36b", blur=20.0), circle(520, 120, 60, color="#fff2c8", blur=8.0),
      text("東京", 160, 130, size=150.0, weight=900, color="#ffffff", neon=5.0), text("TOKYO NIGHT LIVE", 190, 245, size=40.0, weight=900, color="#7fe9ff"),
      text("今夜 20:00 新宿", 170, 300, size=34.0, weight=700, color="#ffd24a"), to="#5b1a8c", grime=.02)

FLOORS = ["2F 個室居酒屋 花", "3F カラオケ館", "4F BAR moon", "5F 麻雀 東風", "6F 占いの館"]
canvas("Directory", 110, 300, 3.4, *[a for i, (t, c) in enumerate(zip(FLOORS, ["#c8102e", "#0050b5", "#111111", "#0a7d3c", "#6a1b9a"]))
       for a in (rect(4, 4 + i * 59, 102, 55, color=c), text(t[:2], 18, 24 + i * 59, size=20.0, weight=900, color="#ffffff"), text(t[3:], 55, 43 + i * 59, size=min(20.0, 95 / len(t[3:]) * 1.05), weight=900, color="#ffffff"))],
       background="#e8e8e8", roughness=.3)

for i, (lit, warm) in enumerate(((.62, .75), (.45, .3), (.8, .15), (.34, .9))):
    canvas(f"Win{i}", 600, 190, 2.0, f"windows 5 1 {{ lit: {lit} warmth: {warm} seed: {11 + i * 7} fill_x: 0.9 fill_y: 0.93 frame_color: \"#23252a\" }}", "grime 0.35", background="#1b1c1f", roughness=.12)
canvas("Office", 800, 200, 2.0, 'windows 8 1 { lit: 0.7 warmth: 0.05 seed: 77 fill_x: 0.97 fill_y: 0.95 frame_color: "#14171c" }', background="#14171c", roughness=.08)

canvas("Store", 520, 230, 3.4, "shelves 5 { x: 0.0 y: 26.0 w: 520.0 h: 190.0 seed: 4 }", rect(0, 0, 520, 26, color="#ffffff"),
       *[rect(x - 3, 0, 6, 230, color="#c9ced2", metallic=.8, roughness=.3) for x in (3, 130, 260, 390, 517)], rect(196, 0, 128, 230, color="#dff2f5", opacity=.45),
       text("新発売", 60, 60, size=34.0, weight=900, color="#ffffff", rotate=-6.0), rect(0, 222, 520, 8, color="#50555a"), background="#f5f6ee", roughness=.08)
canvas("Eatery", 460, 230, 3.4, rect(0, 0, 460, 230, color="#f0a04a", to_color="#7a3a12"), *[rect(12 + i * 74, 78, 58, 120, color="#ffd89a", to_color="#c87a30") for i in range(6)],
       *[line(12 + i * 74, 138, 70 + i * 74, 138, color="#3a1c0c", stroke=4.0) for i in range(6)], *[line(41 + i * 74, 78, 41 + i * 74, 198, color="#3a1c0c", stroke=4.0) for i in range(6)],
       *[rect(20 + i * 62, 34, 44, 34, color="#fff6e2") for i in range(7)], *[text(t, 42 + i * 62, 51, size=15.0, weight=900, color="#7a0c0c") for i, t in enumerate(("醤油", "味噌", "塩", "餃子", "炒飯", "麦酒", "唐揚"))],
       rect(0, 0, 460, 22, color="#2a150b"), rect(0, 198, 460, 32, color="#2a150b"), *[rect(i * 74, 22, 9, 180, color="#2a150b") for i in range(7)], "grime 0.3", roughness=.2)
canvas("Arcade", 460, 230, 3.4, rect(0, 0, 460, 230, color="#ff5ac8", to_color="#4a1a9c"), *[rect(14 + i * 74, 60, 60, 140, color=c, to_color="#101030", round=6.0) for i, c in enumerate(("#ffe45c", "#46d8ff", "#ff7a3c", "#7dff8a", "#ff5a8a", "#c8a0ff"))],
       *[rect(20 + i * 74, 72, 48, 54, color="#fffef0", round=4.0) for i in range(6)], *[circle(34 + i * 74, 104, 10, color="#ff8ab8") for i in range(6)], *[circle(52 + i * 74, 108, 9, color="#ffd24a") for i in range(6)],
       text("クレーンゲーム", 230, 32, size=36.0, weight=900, color="#ffffff", neon=4.0), roughness=.1)
canvas("Cafe", 460, 230, 3.4, rect(0, 0, 460, 230, color="#d08a48", to_color="#3c1e10"), *[circle(70 + i * 108, 62, 15, color="#fff3cc", neon=22.0) for i in range(4)],
       *[rect(30 + i * 108, 140, 82, 8, color="#1c0e08") for i in range(4)], *[circle(50 + i * 108, 120, 11, color="#1c0e08") for i in range(4)], *[rect(38 + i * 108, 128, 26, 46, color="#1c0e08", round=8.0) for i in range(4)],
       *[rect(i * 112, 0, 7, 230, color="#120a06") for i in range(5)], rect(0, 194, 460, 36, color="#120a06"), "grime 0.2", roughness=.1)
canvas("Vending", 100, 183, 5.0, rect(6, 10, 88, 96, color="#f2f8ff", round=2.0),
       *[rect(10 + c * 10.2, 15 + r * 31, 7.4, 21, color=random.Random(r * 9 + c).choice(["#d3222a", "#1f6fd0", "#0f8f4f", "#f2c318", "#3a2416", "#f4f4f4", "#ff7a1a"]), to_color="#ffffff" if (r + c) % 3 == 0 else None, round=2.0) for r in range(3) for c in range(8)],
       *[rect(8, 38 + r * 31, 84, 5, color="#b9c4cc") for r in range(3)], *[rect(12 + c * 10.2, 39 + r * 31, 4, 2.6, color="#29d06a" if (r * c) % 5 else "#ff3030") for r in range(3) for c in range(8)],
       rect(62, 114, 30, 22, color="#22262b", round=2.0), rect(66, 118, 14, 6, color="#38e070"), rect(14, 148, 60, 22, color="#101215", round=3.0), text("つめた〜い", 32, 122, size=9.0, weight=900, color="#1f6fd0"),
       background="#e9edf0", roughness=.25)
canvas("Fan", 80, 60, 4.0, circle(30, 30, 24, color="#2a2b2c"), *[circle(30, 30, r, color="#a9a69a", stroke=.9) for r in (22, 18, 14, 10, 6)], *[line(30 - 23 * math.cos(a), 30 - 23 * math.sin(a), 30 + 23 * math.cos(a), 30 + 23 * math.sin(a), color="#a9a69a", stroke=.9) for a in (.3, 1.35, 2.4)],
       *[rect(60, 10 + i * 5, 15, 1.6, color="#6b685f") for i in range(8)], "grime 0.55", background="#b7b3a6", roughness=.5)
canvas("Lantern", 126, 56, 5.0, *[rect(0, y, 126, .8, color="#5c0705", opacity=.55) for y in range(6, 54, 6)], *[text("酒", x, 28, size=30.0, weight=900, color="#1a0503") for x in (31.5, 94.5)], rect(0, 0, 126, 4, color="#120a08"), rect(0, 52, 126, 4, color="#120a08"), background="#ff3a1c", roughness=.6)
canvas("Noren", 300, 60, 3.4, *[a for i, t in enumerate("らーめん") for a in (rect(i * 75 + 1, 0, 73, 60, color="#1c2f66"), text(t, i * 75 + 37, 31, size=42.0, weight=900, color="#f4efe0"))], background="#0a0f20", roughness=.9)
canvas("Menu", 60, 100, 5.0, rect(3, 3, 54, 94, color="#14251c", round=2.0), text("本日の", 30, 15, size=11.0, color="#ffffff"), text("おすすめ", 30, 29, size=12.0, weight=900, color="#ffe45c"),
       *[text(t, 30, 45 + i * 13, size=8.5, color="#f0f0f0") for i, t in enumerate(("刺身盛り 980", "焼鳥五本 650", "生ビール 390", "唐揚げ 480"))], background="#5a3a20", roughness=.7)
canvas("Gondola", 170, 130, 4.0, "shelves 3 { x: 0.0 y: 0.0 w: 170.0 h: 122.0 seed: 21 }", rect(0, 122, 170, 8, color="#7a8084"), background="#e6e8e4", roughness=.4)
canvas("PosterA", 60, 84, 5.0, rect(0, 0, 60, 84, color="#e4002b", to_color="#ff8a3c"), circle(30, 40, 19, color="#fff3d0"), circle(30, 40, 13, color="#c8702a"), text("肉まん", 30, 11, size=15.0, weight=900, color="#ffffff"), text("130円", 30, 72, size=15.0, weight=900, color="#fff36b"), roughness=.3)
canvas("PosterB", 60, 84, 5.0, rect(0, 0, 60, 84, color="#0a5fc4", to_color="#46d0ff"), rect(22, 26, 16, 38, color="#f4faff", to_color="#7ad0ff", round=4.0), text("冷たい", 30, 11, size=14.0, weight=900, color="#ffffff"), text("半額", 30, 74, size=15.0, weight=900, color="#fff36b"), roughness=.3)
for i, (a, b) in enumerate((("#fff0b8", "#ff8ac0"), ("#c8f4ff", "#7a8aff"), ("#ffe0f0", "#ffb060"))):
    r_ = random.Random(i)
    canvas(f"Claw{i}", 82, 166, 4.0, rect(5, 26, 72, 86, color=a, to_color=b, round=2.0), *[circle(12 + r_.random() * 58, 92 + r_.random() * 14, 7 + r_.random() * 4, color=r_.choice(["#ff8ab8", "#ffd24a", "#8ad0ff", "#ffffff", "#b08aff", "#7ddc8a"])) for _ in range(22)],
           line(41, 26, 41, 56, color="#8a8f94", stroke=1.6), line(41, 56, 33, 68, color="#c8ccd0", stroke=1.8), line(41, 56, 49, 68, color="#c8ccd0", stroke=1.8),
           text("1回 100円", 41, 13, size=11.0, weight=900, color="#ffffff"), rect(8, 120, 66, 9, color="#e8ecf0"), circle(24, 124, 3.4, color="#ff2a2a"), circle(56, 124, 3.0, color="#ffd200"), rect(24, 136, 34, 22, color="#101014", round=2.0), background=["#d02a7a", "#1f5fd0", "#e08a1a"][i], roughness=.12)
canvas("Hazard", 33, 90, 6.0, *[line(-20, y, 53, y - 34, color="#15140f", stroke=9.0) for y in range(10, 130, 24)], "grime 0.5", background="#d8a800", roughness=.5)
canvas("Stop", 260, 640, 4.0, text("止まれ", 130, 320, size=205.0, vertical=True, weight=900, color="#dcdad2", opacity=.88, roughness=.35, height=.15))
canvas("Hatch", 80, 80, 7.0, circle(40, 40, 38, color="#3a3a3c", metallic=.9, roughness=.35, height=.4), circle(40, 40, 33, color="#1f2022", stroke=2.5, metallic=.9, height=-.5),
       *[circle(40 + r * math.cos(a), 40 + r * math.sin(a), 2.3, color="#5a5a5c", metallic=.9, roughness=.3, height=.7) for r, n in ((9, 6), (17, 12), (25, 18)) for a in (k * math.tau / n for k in range(n))])
canvas("Plate", 34, 17, 10.0, text("新宿 500", 17, 4.5, size=4.6, weight=700, color="#1b5e34"), text("20-26", 17, 11.4, size=8.6, weight=900, color="#1b5e34"), background="#f2f5ee")
canvas("TaxiTop", 60, 16, 8.0, text("TAXI", 30, 8, size=12.0, weight=900, color="#123a8c"), background="#fff4c8")


class Scene:
    def __init__(self, name, head):
        self.name, self.out, self.n = name, [head.strip("\n")], 0

    def raw(self, s): self.out.append("    " + s)

    def ob(self, kind, p, s, r=(0, 0, 0), extra="", **kw):
        self.n += 1
        pos = dict(x=p[0], y=p[1], z=p[2], sx=s[0], sy=s[1], sz=s[2])
        turn = {k: float(v) for k, v in zip(("rx", "ry", "rz"), r) if abs(v) > .01}
        self.raw(f'object "o{self.n}" {kind} {{ {props({**{k: float(v) for k, v in pos.items()}, **turn, **kw})}{extra} }}')

    def cube(self, *a, **k): self.ob("cube", *a, **k)

    def rod(self, a, b, r, **kw):
        d = [b[i] - a[i] for i in range(3)]
        n = math.dist(a, b)
        self.ob("cylinder", [(a[i] + b[i]) / 2 for i in range(3)], (2 * r, n, 2 * r), (math.degrees(math.acos(d[1] / n)), math.degrees(math.atan2(d[0], d[2])), 0), **kw)

    def wire(self, a, b, sag, r=.011, n=10):
        pts = [[a[i] + (b[i] - a[i]) * t - (sag * 4 * t * (1 - t) if i == 1 else 0) for i in range(3)] for t in (k / n for k in range(n + 1))]
        for p, q in zip(pts, pts[1:]):
            self.rod(p, q, r, color="#0a0a0c", roughness=.6)

    def shape(self, p, pts, thick, r=(0, 0, 0), make="standing", soft=.0, holes=(), **kw):
        def corner(q, hole=None):
            return f" {'corner' if hole is None else f'hole_corner {hole}'} {q[0]:.4f} {q[1]:.4f}" + (f" {{ round: {q[2]:.2f} }}" if len(q) > 2 else "")
        extra = "".join(corner(q) for q in pts) + "".join(corner(q, i) for i, h in enumerate(holes) for q in h)
        self.ob("outline", p, (1, 1, 1), r, extra, make=make, thickness=float(thick), soft=float(soft), **kw)

    def person(self, who, x, z, ry, pose="walk", phase=0.0, umbrella=None, clear=None, scale=1.0):
        self.n += 1
        self.raw(f'place_character "p{self.n}" "{who}" at {x:.3f} 0.0 {z:.3f} {{ {props(dict(ry=float(ry), pose=pose, pose_phase=phase, umbrella=umbrella, umbrella_opacity=clear, scale=scale))} }}')

    # ── the street: `side` is -1 for the left, 1 for the right ──
    def sign(self, name, side, wall, y, z, k=1.0, glow=1.0, light=None, reach=7.0):
        w, h, _ = ART[name]
        w, h = w * k, h * k
        x = side * (wall - w / 2 - .22)
        self.cube((x, y, z), (w + .06, h + .06, .20), bevel=.02, color="#1a1b1e", roughness=.4, metallic=.6)
        self.cube((x, y, z), (w, h, .22), canvas=name, canvas_face="front_back", color="#d8d8d8", glow=glow, roughness=.25, cast_light=light, cast_range=reach if light else None)
        for dy in (-.32, .32):
            self.rod((side * (wall + .05), y + dy * h, z), (side * (wall - .24), y + dy * h, z), .025, color="#22242a", metallic=.8, roughness=.5)

    def fascia(self, name, side, wall, y, z, w, glow=1.0, light=None):
        a, b, _ = ART[name]
        h = w * b / a
        self.cube((side * (wall - .24), y, z), (.52, h, w), canvas=name, canvas_face="left" if side > 0 else "right", color="#26272b", glow=glow, cast_light=light, cast_range=8.0 if light else None)

    def building(self, side, wall, z0, z1, floors, look, wins, shop=None, top=None, rnd=random, shop_glow=.8, light=6.0, rise=3.1, ground=3.6, rooms=False):
        face = "left" if side > 0 else "right"
        z, d = (z0 + z1) / 2, abs(z0 - z1)
        high, deep = ground + floors * rise, 7.0
        X = lambda out: side * (wall - out)
        inside = shop if rooms else None
        base = ground - .3 if inside else 0
        self.cube((side * (wall + deep / 2), (high + base) / 2, z), (deep, high - base, d), color="#0d0d0f", roughness=.8)
        # street level
        if inside:
            self.room(side, wall, z, d, inside, light)
        elif shop:
            self.cube((X(-.03), 1.27, z), (.12, 2.5, d - .5), canvas=shop, canvas_face=face, color="#101114", glow=shop_glow, roughness=.12, cast_light=light, cast_range=8.5)
        else:
            self.cube((X(-.02), 1.35, z), (.14, 2.7, d - .5), surface="roller_shutter", grime=.55, tint="#8a9096", texture_size=1024)
        if top:
            self.fascia(top, side, wall + .02, 2.98, z, min(d - .5, 5.2), glow=.8, light=light * .5)
        self.cube((X(.02), ground - .16, z), (.30, .22, d), surface="concrete", grime=.6, wetness=.4)
        for e in (z0, z1):
            self.cube((X(.03), high / 2, e + (.16 if e == min(z0, z1) else -.16)), (.50, high, .36), **look)
        for f in range(floors):
            y = ground + f * rise
            self.cube((X(.03), y + 1.62, z), (.10, 1.95, d - .6), canvas=wins, canvas_face=face, color="#17181b", glow=1.15, roughness=.1)
            self.cube((X(.09), y + .30, z), (.30, .72, d - .3), **look)
            self.cube((X(.09), y + rise - .24, z), (.30, .50, d - .3), **look)
            self.cube((X(.20), y + .70, z), (.16, .07, d - .4), color="#6a6a68", roughness=.5, metallic=.3)
            for k in range(rnd.choice((0, 1, 1, 2))):
                self.ac(side, wall, y + .33, z + rnd.uniform(-.36, .36) * d)
        self.cube((X(.08), high + .10, z), (.30, .34, d), surface="concrete", grime=.7)
        px = z0 + (.55 if z1 > z0 else -.55)
        self.rod((X(.40), 2.6, px), (X(.40), high, px), .045, color="#4c4a47", roughness=.5, metallic=.4)

    def room(self, side, wall, z, d, kind, light):
        """A shop that goes back from its window: walls, ceiling, and what stands in it."""
        face, deep, w = ("left" if side > 0 else "right"), 2.7, d - .5
        X = lambda out: side * (wall - out)
        warm = kind in ("Eatery", "Cafe")
        paint, lamp = ("#6b4326", "#ffbe78") if warm else ("#e9eae6", "#eef6ff") if kind == "Store" else ("#5a2a78", "#ff9ae6")
        glow = {"Store": .50, "Eatery": .55, "Arcade": .55, "Cafe": .50}[kind]
        self.cube((X(-deep), 1.5, z), (.1, 3.0, w), canvas=kind, canvas_face=face, color=paint, glow=glow, roughness=.5)
        for e in (-1, 1):
            if kind == "Store":
                self.cube((X(-deep / 2), 1.5, z + e * w / 2), (deep, 3.0, .1), canvas="Store", canvas_face="front_back", color=paint, glow=.42)
            else:
                self.cube((X(-deep / 2), 1.5, z + e * w / 2), (deep, 3.0, .1), color=paint, roughness=.6, glow=.10)
        self.cube((X(-deep / 2), 3.04, z), (deep, .08, w), color=paint, glow=.12)
        self.cube((X(-deep / 2), .012, z), (deep, .024, w), surface="ceramic_tile", tint="#cfccc4" if not warm else "#6a4a34", tile=2.5, texture_size=512)
        for k in range(2 if not warm else 0):
            self.cube((X(-.7 - k * 1.2), 2.97, z), (.16, .05, w * .86), color=lamp, glow=3.2)
        if kind == "Store":
            for k in (-1, 0, 1):
                self.cube((X(-1.35), .68, z + k * w * .27), (1.7, 1.3, .42), canvas="Gondola", canvas_face="front_back", color="#d8dad6", glow=.36, roughness=.4)
            for k, (name, dz) in enumerate((("PosterA", -.36), ("PosterB", .37))):
                self.cube((X(.035), 1.9, z + dz * w), (.012, .84, .60), canvas=name, canvas_face=face, color="#ffffff", glow=.35)
        elif kind == "Arcade":
            n = int(w / 1.02)
            for k in range(n):
                q = z + (k - (n - 1) / 2) * 1.02
                self.cube((X(-.75), .98, q), (.86, 1.95, .92), bevel=.04, color=["#ff5a9e", "#3fc8ff", "#ffd23a", "#8a5cff"][k % 4], roughness=.2, clearcoat=.8)
                self.cube((X(-.30), 1.08, q), (.02, 1.66, .82), canvas=f"Claw{k % 3}", canvas_face=face, color="#ffffff", glow=.85, roughness=.08)
        else:
            self.cube((X(-1.75), .52, z), (.5, 1.04, w * .9), surface="wood_planks", tile=1.0, texture_size=512)
            self.cube((X(-1.70), 1.06, z), (.66, .05, w * .92), color="#7a4a26", roughness=.2, clearcoat=.6)
            for k in range(n := max(3, int(w / 1.1))):
                q = z + (k - (n - 1) / 2) * w / n
                self.ob("cylinder", (X(-1.2), .66, q), (.34, .06, .34), color="#8a2018", roughness=.4)
                self.rod((X(-1.2), 0, q), (X(-1.2), .64, q), .025, color="#8a8a8a", metallic=1.0, roughness=.3)
                self.rod((X(-1.45), 2.25, q), (X(-1.45), 3.0, q), .008, color="#0c0a08")
                self.shape((X(-1.45), 2.16, q), [(0, -.09), (.17, -.09), (.05, .09, .6), (0, .09)], .1, make="spun", color="#1a1410", roughness=.4)
                self.ob("sphere", (X(-1.45), 2.06, q), (.13, .13, .13), color="#ffd9a0", glow=5.0)
        # the front: frame, rail, and lattice where it is an old one
        n = max(3, round(w / (1.35 if not warm else .95)))
        steel = dict(color="#2a1a10", roughness=.45) if warm else dict(color="#b9bec2", metallic=.9, roughness=.3)
        for k in range(n + 1):
            self.cube((X(-.02), 1.28, z + (k / n - .5) * w), (.07, 2.56, .055), **steel)
        for y, h in ((.07, .14), (2.10 if warm else 2.2, .06), (2.54, .10)):
            self.cube((X(-.02), y, z), (.075, h, w), **steel)
        if warm:
            self.cube((X(-.02), .42, z), (.05, .62, w), surface="wood_planks", tile=.8, texture_size=512)
            for k in range(n * 5):
                if k % 5:
                    self.cube((X(-.02), 1.42, z + (k / n / 5 - .5) * w), (.022, 1.36, .016), **steel)
            self.cube((X(-.02), 1.42, z), (.022, .016, w), **steel)
        else:
            self.cube((X(-.02), 1.2, z), (.012, 2.1, w), color="#cfe6ee", opacity=.045, roughness=.05)
        if light:
            self.n += 1
            self.raw(f'light "s{self.n}" area at {X(-.15):.3f} 2.3 {z:.3f} {{ {props(dict(color=lamp, intensity=light * 1.5, range=9.0, width=w, height=.7, dx=-side * 1.0, dy=-.55))} }}')

    def ac(self, side, wall, y, z):
        x = side * (wall - .42)
        self.cube((x, y, z), (.30, .60, .80), bevel=.02, canvas="Fan", canvas_face="left" if side > 0 else "right", color="#aaa698", roughness=.5)
        self.cube((x, y - .33, z), (.36, .04, .74), color="#3a3a3a", metallic=.8, roughness=.5)
        self.rod((x + side * .16, y + .1, z + .44), (x + side * .16, y + 1.6, z + .44), .018, color="#c0bcae", roughness=.6)

    def lantern(self, x, y, z, k=1.0, light=None):
        pts = [(0, -.28), (.10, -.28), (.17, -.22, .8), (.20, 0, 1.0), (.17, .22, .8), (.10, .28), (0, .28)]
        self.shape((x, y, z), [tuple(c * k if i < 2 else c for i, c in enumerate(q)) for q in pts], .1, make="spun", canvas="Lantern", canvas_face="front", color="#ff4020", glow=1.1, cast_light=light, cast_range=4.0 if light else None)
        for s in (-1, 1):
            self.ob("cylinder", (x, y + s * .29 * k, z), (.20 * k, .05, .20 * k), color="#0c0a09", roughness=.4)

    def vending(self, x, z, ry, color="#d8dde0", light=5.0):
        self.cube((x, .95, z), (1.02, 1.86, .74), (0, ry, 0), bevel=.03, color=color, roughness=.3, clearcoat=.6)
        a = math.radians(ry)
        self.cube((x + .372 * math.sin(a), .95, z + .372 * math.cos(a)), (.98, 1.80, .02), (0, ry, 0), canvas="Vending", color="#e9edf0", glow=.55, roughness=.12, cast_light=light, cast_range=5.0)

    def pole(self, x, z, h=9.5):
        self.rod((x, 0, z), (x, h, z), .15, surface="concrete", grime=.5)
        self.cube((x, 1.4, z), (.33, .9, .33), canvas="Hazard", canvas_face="sides", color="#d8a800", roughness=.5)
        for y in (h - .5, h - 1.1):
            self.cube((x, y, z), (1.7, .09, .09), color="#5a5c5e", metallic=.8, roughness=.5)
            for d in (-.7, -.35, .35, .7):
                self.ob("cylinder", (x + d, y + .11, z), (.07, .14, .07), color="#d8d4c8", roughness=.2)
        self.ob("cylinder", (x + .38, h - 2.4, z), (.52, .95, .52), color="#7d8285", metallic=.5, roughness=.45)

    def cone(self, x, z):
        self.shape((x, .35, z), [(0, -.34), (.14, -.34), (.035, .34), (0, .34)], .1, make="spun", color="#ff4a12", roughness=.4)
        self.cube((x, .02, z), (.36, .04, .36), color="#d23a0c", roughness=.6)
        self.ob("cylinder", (x, .42, z), (.175, .10, .175), color="#f4f4f4", roughness=.3, glow=.05)

    def bike(self, x, z, ry, color="#7a1c22"):
        a = math.radians(ry)
        at = lambda u, y, v=0.0: (x + u * math.cos(a) + v * math.sin(a), y, z - u * math.sin(a) + v * math.cos(a))
        steel = dict(color="#9a9da0", metallic=1.0, roughness=.25)
        ring = lambda r: [(-r, -r, 1.0), (r, -r, 1.0), (r, r, 1.0), (-r, r, 1.0)]
        for u in (-.52, .52):
            self.shape(at(u, .33), ring(.33), .035, (0, ry, 0), soft=.6, holes=[ring(.295)], color="#0c0c0d", roughness=.7)
            self.shape(at(u, .33), ring(.292), .022, (0, ry, 0), holes=[ring(.278)], **steel)
            for k in range(8):
                t = k * math.pi / 8
                self.rod(at(u - .28 * math.cos(t), .33 - .28 * math.sin(t)), at(u + .28 * math.cos(t), .33 + .28 * math.sin(t)), .0016, **steel)
            self.shape(at(u, .35), [(-.36, .02, .6), (-.27, .27, .9), (0, .36, 1.0), (.27, .27, .9), (.36, .02, .6), (.34, .02), (.25, .25, .9), (0, .34, 1.0), (-.25, .25, .9), (-.34, .02)], .05, (0, ry, 0), **steel)
        paint = dict(color=color, roughness=.25, clearcoat=.8)
        for p, q in (((-.52, .33), (-.08, .28)), ((-.08, .28), (.36, .62)), ((-.08, .28), (-.20, .78)), ((-.52, .33), (-.18, .66)), ((.38, .78), (.52, .33))):
            self.rod(at(*p), at(*q), .016, **paint)
        self.rod(at(.38, .74), at(.34, 1.0), .014, **steel)
        self.rod(at(.30, 1.0, -.27), at(.30, 1.0, .27), .013, **steel)
        self.rod(at(-.20, .78), at(-.22, .90), .013, **steel)
        self.cube(at(-.24, .92), (.26, .06, .17), (0, ry, 0), bevel=.025, color="#141416", roughness=.5)
        for dy in (0, .07, .14, .21):       # a basket of wire
            for v in (-.17, .17):
                self.rod(at(.46, .80 + dy, v), at(.78, .80 + dy, v), .004, **steel)
            for u in (.46, .78):
                self.rod(at(u, .80 + dy, -.17), at(u, .80 + dy, .17), .004, **steel)
        for k in range(5):
            for v in (-.17, .17):
                self.rod(at(.46 + k * .08, .80, v), at(.46 + k * .08, 1.01, v), .003, **steel)

    def taxi(self, x, z, ry=0, body="#0e1420", light=9.0):
        """Coming towards +z when `ry` is 0."""
        a = math.radians(ry)
        at = lambda u, y, v: (x + u * math.cos(a) + v * math.sin(a), y, z - u * math.sin(a) + v * math.cos(a))
        turn = lambda yaw=0: (0, ry + yaw, 0)
        paint = dict(color=body, roughness=.22, clearcoat=1.0, metallic=.25)
        low = [(-2.2, -.28, .5), (2.18, -.28, .5), (2.24, .02, .6), (2.12, .20, .7), (1.15, .32, .6), (-1.75, .32, .5), (-2.18, .26, .6), (-2.26, .0, .6)]
        self.shape(at(0, .60, 0), low, 1.72, turn(-90), soft=.35, **paint)
        cab = [(-1.78, -.02, .4), (1.22, -.02, .3), (.42, .60, .6), (-1.02, .63, .7), (-1.55, .42, .7)]
        self.shape(at(0, .92, 0), cab, 1.46, turn(-90), soft=.5, color="#07090c", roughness=.06, clearcoat=1.0)
        roof = [(-1.02, 0, .6), (.40, 0, .6), (.32, .05, .8), (-.95, .05, .8)]
        self.shape(at(0, 1.52, 0), roof, 1.36, turn(-90), soft=.6, **paint)
        for u in (-.76, .76):
            for v in (-1.38, 1.36):
                self.rod(at(u - .11, .32, v), at(u + .11, .32, v), .32, color="#0a0a0b", roughness=.8)
                self.rod(at(u - .115, .32, v), at(u + .115, .32, v), .20, color="#a8abae", metallic=1.0, roughness=.25)
            self.cube(at(u * .87, .70, 2.12), (.36, .13, .16), turn(), bevel=.04, color="#fff4dc", glow=7.0, cast_light=light, cast_range=16.0)
            self.cube(at(u * .87, .47, 2.20), (.30, .06, .06), turn(), color="#ffb347", glow=.8)
            self.cube(at(u * .9, .78, -2.18), (.34, .16, .08), turn(), color="#ff1408", glow=2.0)
            self.cube(at(u * 1.27, 1.02, .95), (.20, .14, .10), turn(), bevel=.03, **paint)
        self.cube(at(0, .66, 2.20), (.86, .13, .08), turn(), color="#16181b", metallic=.9, roughness=.2)
        self.cube(at(0, .44, 2.245), (.34, .17, .02), turn(), canvas="Plate", color="#ffffff")
        self.cube(at(0, 1.66, -.2), (.60, .16, .22), turn(), bevel=.03, canvas="TaxiTop", canvas_face="front_back", color="#fff4c8", glow=1.3)
        self.cube(at(.34, 1.05, .92), (.20, .07, .02), turn(), color="#ff2a14", glow=2.0)

    def text(self): return f"scene3d {self.name} {{\n" + "\n".join(self.out) + "\n}\n"


PEOPLE = '''
character Haruka { preset: real man: 0.0 tall: 0.42 age: 0.35 weight: 0.4 asian: 1.0 european: 0.0 african: 0.0 hair: long hair_color: "#120d0b"
    wear turtleneck wool "#c9bfae" wear blazer wool "#8f7650" { length: 0.6 loose: 0.4 } wear skirt wool "#22242c" wear leggings cloth "#101114" wear boots leather "#17100c" }
character Kenji { preset: real man: 1.0 tall: 0.55 age: 0.5 asian: 1.0 european: 0.0 african: 0.0 hair: swept hair_color: "#0f0c0b"
    wear shirt cloth "#e8e8ea" wear tie silk "#5a1420" wear blazer wool "#15171d" { length: 0.8 loose: 0.4 } wear trousers wool "#15171d" wear shoes leather "#0c0a09" }
character Yuta { preset: real man: 1.0 tall: 0.5 age: 0.3 weight: 0.4 asian: 1.0 european: 0.0 african: 0.0 hair: short hair_color: "#1a120d"
    wear hoodie cloth "#3c4a44" { loose: 0.7 } wear trousers denim "#1c2740" wear shoes cloth "#d8d8d4" }
character Mei { preset: real man: 0.0 tall: 0.38 age: 0.3 asian: 1.0 european: 0.0 african: 0.0 hair: bob hair_color: "#1c100c"
    wear jacket leather "#121215" { loose: 0.4 } wear trousers denim "#20283a" wear boots leather "#0d0b0a" }
character Sato { preset: real man: 1.0 tall: 0.48 age: 0.7 weight: 0.6 asian: 1.0 european: 0.0 african: 0.0 hair: buzz hair_color: "#2c2a29"
    wear jacket cloth "#2a3344" { loose: 0.6 length: 0.8 } wear trousers wool "#33312e" wear shoes leather "#15100c" }
'''

GRADE = '''    sky: night
    floor: none
    tonemap: aces
    ao: 0.9
    taa { enabled: true }
'''


def street(name="ShinjukuRain", lens="yaw: 0.06 pitch: -0.085 distance: 6.0 fov: 42.0 tx: 0.25 ty: 2.05 tz: 1.6", post="", hers=("#e6f0f6", .26), other="#b01226"):
    rnd = random.Random(8)
    s = Scene(name, GRADE + '''    exposure: 0.55
    sun { dx: 0.2 dy: -1.0 dz: -0.35 color: "#8f9cff" intensity: 0.12 ambient: 0.60 }
    camera { LENS }
    fog { density: 0.019 height_falloff: 0.04 inscattering: 0.35 color: "#40385f" }
    post_fx { vignette: 0.28 film_grain: 0.018 contrast: 1.06 saturation: 1.05 POST }
    mirror { strength: 4.0 ripples: 0.22 samples: 64 }
    rain { drops: 3600 width: 9.0 height: 8.0 depth: 26.0 z: -4.0 slant: 4.0 splashes: 420 opacity: 0.35 }
'''.replace("LENS", lens).replace("POST ", post))
    W = 4.3
    for i in range(9):      # the road, 8 m at a time, and what is painted on it
        z = 4 - i * 8
        s.cube((0, -.05, z), (5.6, .1, 8), surface="asphalt", wetness=1.0, texture_size=2048 if i < 4 else 1024)
        for side in (-1, 1):
            s.cube((side * 3.62, -.05, z), (1.44, .1, 8), surface="pavers", wetness=.8, grime=.35, texture_size=1024)
            s.cube((side * 2.86, -.045, z), (.12, .1, 8), surface="concrete", wetness=.5, grime=.4)
            s.cube((side * 2.55, -.0485, z), (.11, .1, 8), color="#b8b6ae", roughness=.35)
    s.cube((.9, -.0480, -3.2), (1.5, .1, 3.7), canvas="Stop", canvas_face="top", surface="asphalt", wetness=1.0)
    s.ob("cylinder", (-1.2, -.0475, .8), (.72, .1, .72), canvas="Hatch", canvas_face="top", surface="asphalt", wetness=1.0)
    tile = lambda tint, g=.5: dict(surface="ceramic_tile", tint=tint, grime=g, wetness=.35)
    wall = lambda kind, tint, g=.6: dict(surface=kind, tint=tint, grime=g, wetness=.3)
    left = [(6.2, 0.6, 5, tile("#b9a892"), "Win0", "Eatery", "RamenTop"), (0.4, -5.4, 7, wall("concrete", "#a8a49c"), "Win1", "Arcade", "GameTop"), (-5.6, -10.6, 4, tile("#7d4a3c"), "Win3", "Eatery", "IzakayaTop"),
            (-10.8, -17.6, 8, wall("plaster", "#9c9a94"), "Office", "Store", "DrugTop"), (-17.8, -24.0, 6, tile("#8c9296"), "Win2", "Cafe", "CafeTop"), (-24.2, -32, 9, wall("concrete", "#8e8a84"), "Win1", "Arcade", "GameTop"), (-32.2, -41, 7, tile("#a08a74"), "Win0", "Eatery", "RamenTop")]
    right = [(6.2, 1.2, 4, wall("plaster", "#a39a8a"), "Win3", None, None), (1.0, -5.0, 6, tile("#c4bdb0"), "Win2", "Store", "Konbini"), (-5.2, -11.2, 8, wall("concrete", "#94918a"), "Office", "Cafe", "CafeTop"),
             (-11.4, -16.8, 5, tile("#5c6a72"), "Win0", "Eatery", "IzakayaTop"), (-17, -24.4, 9, wall("plaster", "#8d8880"), "Win1", "Arcade", "GameTop"), (-24.6, -31, 6, tile("#a89684"), "Win3", "Store", "DrugTop"), (-31.2, -41, 8, wall("concrete", "#8a8782"), "Office", "Eatery", "RamenTop")]
    for side, lots in ((-1, left), (1, right)):
        for i, (a, b, floors, look, wins, shop, top) in enumerate(lots):
            s.building(side, W, a, b, floors, look, wins, shop, top, rnd, light=4.5 if i < 4 else 0.0, rooms=i < 4)
    for name, side, y, z, k, glow, light in (
            ("Ramen", -1, 5.6, 1.2, .82, 1.0, 7.0), ("Karaoke", -1, 7.9, -1.7, 1.05, 1.5, 8.0), ("Directory", -1, 4.75, -4.6, .8, .75, 3.0), ("Bar", -1, 5.1, -7.2, .9, 1.7, 5.0), ("Pachinko", -1, 9.4, -10.2, 1.4, 1.4, 9.0),
            ("Izakaya", -1, 5.5, -12.6, 1.0, 1.1, 5.0), ("Hotel", -1, 10.8, -16.6, 1.5, 1.4, 6.0), ("Curry", -1, 5.6, -18.8, 1.0, 1.0, 0), ("Manga", -1, 8.4, -23.0, 1.3, 1.0, 0), ("Soba", -1, 5.4, -27.0, 1.1, 1.0, 0), ("Pharmacy", -1, 11.5, -31, 1.7, 1.0, 0),
            ("Yakitori", 1, 5.0, -.4, .9, .95, 5.0), ("Hotel", 1, 8.8, -3.6, 1.1, 1.4, 7.0), ("Directory", 1, 5.0, -5.6, .85, .75, 0), ("Izakaya", 1, 6.2, -8.4, 1.1, 1.1, 6.0), ("Massage", 1, 9.6, -11.0, 1.1, 1.6, 6.0),
            ("Sushi", 1, 5.4, -13.4, 1.0, .9, 4.0), ("Karaoke", 1, 9.6, -17.2, 1.5, 1.5, 7.0), ("Dentist", 1, 5.6, -19.6, 1.1, .9, 0), ("Ramen", 1, 8.0, -24.0, 1.3, 1.0, 0), ("Bar", 1, 5.4, -27.6, 1.2, 1.7, 0), ("Pachinko", 1, 12.0, -31, 1.8, 1.4, 0)):
        s.sign(name, side, W, y, z, k, glow, light or None)
    # where the street ends: a wide screen over a crossing
    s.cube((1.0, 13, -52), (22, 26, 6), surface="concrete", tint="#77767a", grime=.5, canvas=None)
    s.cube((.4, 11.5, -48.85), (9.6, 5.4, .3), canvas="Lcd", color="#0a0a0c", glow=1.3, cast_light=40.0, cast_range=26.0)
    for f in range(3):
        s.cube((.4, 3.4 + f * 1.5, -48.9), (11, 1.1, .3), canvas="Office", color="#0a0a0c", glow=.6)
    for k in range(26):
        s.cube(((k % 13 - 6) * .8, .02, -44 - 2 * (k // 13)), (.45, .01, 1.7), color="#c8c6be", roughness=.4)
    # things on the pavement
    s.vending(3.72, 1.95, -90, "#c61e26")
    s.vending(3.72, 3.05, -90, "#dfe4e8", light=3.0)
    s.bike(2.95, .35, 78)
    s.bike(3.05, -.5, 84, "#2c4c6a")
    for z, l in ((4.4, 2.0), (3.5, None), (2.6, 2.0), (1.7, None)):
        s.lantern(-3.88, 2.42, z, 1.0, l)
    for z in (-6.2, -7.1, -8.0, -8.9, -9.8):
        s.lantern(-3.62, 2.36, z, 1.15)
    for z in (-6.0, -7.0, -8.0, -9.0, -10.0, -12.0, -13.2, -14.4, -15.6):
        s.lantern(3.62, 2.36, z, 1.15)
    s.cube((-3.93, 2.02, 3.3), (.02, .46, 2.3), canvas="Noren", canvas_face="left_right", color="#1c2f66", roughness=.9)
    s.cube((-2.95, .52, 2.0), (.62, 1.02, .05), (-9, 28, 0), canvas="Menu", color="#4a2e18", glow=.25, roughness=.7)
    s.cone(2.3, -5.9); s.cone(2.3, -7.1)
    s.pole(-3.1, -5.5); s.pole(3.2, -14.5, 10); s.pole(-3.1, -25, 10)
    for dx in (-.7, -.35, .35, .7):
        for h in (9.1, 8.5):
            s.wire((-3.1 + dx, h, -5.5), (3.2 + dx, h + .5, -14.5), .55)
            s.wire((3.2 + dx, h + .5, -14.5), (-3.1 + dx, h + .5, -25), .6)
            s.wire((-3.1 + dx, h, -5.5), (-2.6 + dx, h + .8, 9), .5)
    for y0, y1, z0, z1 in ((6.6, 7.3, -2.5, -3.6), (7.7, 7.0, -8.8, -7.4), (6.2, 6.6, 1.5, .2)):
        s.wire((-W, y0, z0), (W, y1, z1), .4, .014)
    s.taxi(-1.25, -13.0, 3)
    # and who is out tonight
    s.person("Haruka", -.75, .55, 176, "walk", .10, *hers)
    s.person("Kenji", 1.55, -2.2, -8, "walk", .55, "#0c0d10")
    s.person("Mei", -2.75, -2.6, 12, "walk", .30, other)
    s.person("Yuta", 3.1, -4.0, -120, "idle", .4)
    s.person("Sato", 2.35, -8.6, 175, "walk", .8, "#15233f")
    s.person("Kenji", -2.3, -8.4, 178, "walk", .2, "#101216")
    s.person("Haruka", .9, -11.5, 5, "walk", .7, "#e6eef4", .28)
    s.person("Mei", 2.9, -13.0, 10, "walk", .05, "#7a1a4a")
    s.person("Sato", 1.3, -19.0, 176, "walk", .35, "#0d0e12")
    # light from the arcade on her shoulder, and a soft one from behind the lens
    s.raw('light "Rim" area at -2.6 2.1 -0.7 { color: "#ff7ad0" intensity: 9.0 range: 6.0 width: 1.6 height: 1.6 dx: 0.85 dy: -0.15 dz: 0.5 }')
    s.raw('light "Fill" area at 1.6 2.7 3.6 { color: "#cfe0ff" intensity: 3.5 range: 8.0 width: 1.4 height: 1.0 dx: -0.55 dy: -0.3 dz: -0.8 }')
    s.raw('emitter "Vent" steam at -2.7 0.02 -3.9 { extent: 0.25 opacity: 0.9 rate: 40.0 }')
    s.raw('emitter "Kitchen" steam at -3.7 2.7 -8.0 { extent: 0.3 dx: 0.5 dy: 0.8 opacity: 0.8 }')
    s.raw('emitter "Grate" steam at 2.4 0.02 -10.5 { extent: 0.4 size: 1.4 opacity: 0.9 rate: 40.0 }')
    return s


BLOCKS = 9
for i in range(BLOCKS):
    c, r, lit, warm = ((8, 24, .55, .1), (6, 18, .38, .85), (10, 30, .62, .05), (7, 22, .34, .7), (5, 16, .45, .9), (12, 26, .5, .2), (9, 34, .58, .3), (6, 20, .3, .95), (11, 28, .66, .0))[i]
    canvas(f"Block{i}", c * 30, r * 34, 1.6, f'windows {c} {r} {{ lit: {lit} warmth: {warm} seed: {40 + i} fill_x: {.94 if warm < .4 else .62} fill_y: {.66 if warm < .4 else .5} frame_color: "#15171d" }}', background="#1a1c24", roughness=.35)


def bay():
    """Tokyo Bay from the water, at 1 unit = 10 m so the city fits the 200-unit far plane."""
    rng = random.Random(5)
    s = Scene("TokyoBay", GRADE + '''    exposure: 0.45
    sun { dx: 0.2 dy: -1.0 dz: -0.4 color: "#8f9cff" intensity: 0.10 ambient: 0.35 }
    camera { yaw: 0.07 pitch: -0.105 distance: 56.4 fov: 33.0 tx: -1.2 ty: 7.6 tz: -50.0 }
    fog { density: 0.0065 height_falloff: 0.03 inscattering: 0.3 color: "#4a3448" }
    post_fx { vignette: 0.30 film_grain: 0.015 contrast: 1.05 saturation: 1.06 }
    mirror { strength: 1.6 ripples: 1.0 samples: 96 }
''')
    s.cube((0, -.05, -20), (170, .1, 60), color="#05080e", roughness=.05)
    s.cube((0, .16, -51), (170, .32, 3), color="#15161a", roughness=.8)
    for row, (z, n, lo, hi) in enumerate(((-54, 30, 1.6, 4.6), (-62, 27, 3.5, 9.5), (-74, 25, 6, 15.5), (-90, 23, 9, 21))):
        span = 78 + row * 20
        for i in range(n):
            w = rng.uniform(1.9, 3.4) * (1 + row * .16)
            x = -span / 2 + span * (i + rng.uniform(.2, .8)) / n
            if abs(x + 9) < 4.6 and row < 3:
                continue
            h, q = rng.uniform(lo, hi), z + rng.uniform(-2, 2)
            s.cube((x, h / 2, q), (w, h, w * .8), canvas=f"Block{rng.randrange(BLOCKS)}", canvas_face="sides", color="#1a1c24", glow=round(rng.uniform(.7, 1.5), 2), roughness=.35)
            s.cube((x + w * .1, h + .2, q), (w * .4, .5, w * .3), color="#1b1d25", roughness=.6)
            if h > 8:
                for dx in (-.42, .42):
                    s.ob("sphere", (x + dx * w, h + .12, q + w * .4), (.18, .18, .18), color="#ff2a18", glow=5.0)
    for i in range(64):
        s.ob("sphere", (-63 + i * 2, .70, -49.6), (.14, .14, .14), color="#ffc37a" if i % 5 else "#dfeaff", glow=5.0)
    x, z = -9, -62      # a 330 m lattice tower, floodlit
    half = lambda y: 3.9 * (1 - y / 27) ** 2.3 + .28
    levels = [0, 1.5, 2.9, 4.2, 5.4, 6.5, 7.5, 8.5, 9.4, 10.3, 11.2, 12.0, 12.8, 13.6, 14.3, 15.0, 15.7, 16.4, 17.0, 17.6, 18.2, 18.8, 19.4, 20.0, 20.6, 21.2, 21.8, 22.4, 23.0, 23.6]
    for i, (a, b) in enumerate(zip(levels, levels[1:])):
        look = dict(color="#fff0dc" if i in (11, 12, 13, 18, 19, 24, 25) else "#ff5a14", glow=round(.85 - .4 * math.sin(min(a, 11) / 11 * 3.1), 2), roughness=.5)
        p, q, t = half(a), half(b), .085 - i * .0017
        for u in ((-1, 1), (1, 1), (-1, -1), (1, -1)):
            s.rod((x + u[0] * p, a, z + u[1] * p), (x + u[0] * q, b, z + u[1] * q), t, **look)
        for u, v in (((-1, 1), (1, 1)), ((1, 1), (1, -1)), ((-1, 1), (-1, -1)), ((-1, -1), (1, -1))):
            s.rod((x + u[0] * q, b, z + u[1] * q), (x + v[0] * q, b, z + v[1] * q), t * .55, **look)
            if i:
                s.rod((x + u[0] * p, a, z + u[1] * p), (x + v[0] * q, b, z + v[1] * q), t * .42, **look)
                s.rod((x + v[0] * p, a, z + v[1] * p), (x + u[0] * q, b, z + u[1] * q), t * .42, **look)
    for y, w, h in ((11.2, 3.0, 1.0), (19.2, 1.35, .55)):
        s.cube((x, y, z), (w, h, w), color="#f2ede4", glow=.25)
        for k in (-.22, .22):
            s.cube((x, y + k * h, z), (w + .05, h * .2, w + .05), color="#ffe2b0", glow=2.2)
    for k in range(6):
        s.ob("cylinder", (x, 24.2 + k * 1.05, z), (.34 - k * .045, 1.05, .34 - k * .045), color="#fff0dc" if k % 2 else "#ff5a14", glow=.9)
    s.ob("sphere", (x, 30.6, z), (.3, .3, .3), color="#ff2010", glow=6.0)
    y = 3.1             # the bridge
    at = lambda t: (4 + t * 44, -40 + 6 * t)
    for t in (.20, .72):
        bx, bz = at(t)
        for dz in (-.8, .8):
            s.cube((bx, 4.8, bz + dz), (.34, 9.4, .30), color="#e4eaf4", glow=.38, roughness=.5)
        for yy in (4.4, 6.8, 9.0):
            s.cube((bx, yy, bz), (.30, .28, 1.9), color="#e9eef6", glow=.45)
        s.ob("sphere", (bx, 9.7, bz), (.2, .2, .2), color="#ff2a18", glow=5.0)
    for lv, c, g in ((0, "#8d98ab", .16), (.55, "#aab4c6", .28)):
        a, b = at(-.1), at(1.1)
        s.rod((a[0], y + lv, a[1]), (b[0], y + lv, b[1]), .10, color=c, glow=g)
    marks = [(-.1, 3.9), (.20, 9.1), (.72, 9.1), (1.1, 3.9)]
    for (ta, ya), (tb, yb) in zip(marks, marks[1:]):
        last, n = None, 22
        for i in range(n + 1):
            u = i / n
            sag = 20.0 * (tb - ta) * u * (1 - u) * (1 if yb == ya else .35)
            bx, bz = at(ta + (tb - ta) * u)
            p = (bx, ya + (yb - ya) * u - sag * 1.02, bz + .8)
            if last:
                s.rod(last, p, .03, color="#dfe8f6", glow=.7)
                s.cube((p[0], (p[1] + y + .55) / 2, p[2]), (.022, max(.05, p[1] - y - .55), .022), color="#aebbd0", glow=.4)
                s.ob("sphere", p, (.12, .12, .12), color=["#9fe8c8", "#ffffff", "#ffd2e4"][i % 3], glow=3.5)
            last = p
    for i in range(70):
        bx, bz = at(rng.uniform(-.1, 1.1))
        s.ob("sphere", (bx, y + .74, bz + (.95 if i % 2 else .6)), (.10, .08, .10), color="#ff3018" if i % 2 else "#fff2dc", glow=4.0)
    for bx, bz, n in ((1.2, -18, 12), (-15.5, -27, 9)):     # low boats with paper lanterns
        s.shape((bx, .15, bz), [(-1.5, .16), (-1.2, -.15), (1.2, -.15), (1.55, .20)], .62, color="#1a1310", roughness=.5)
        s.cube((bx, .44, bz), (2.0, .30, .50), color="#ffb25a", glow=.8)
        s.shape((bx, .66, bz), [(-1.2, -.04), (1.2, -.04), (1.05, .07), (-1.05, .07)], .70, color="#2a1a12", roughness=.6)
        for i in range(n + 1):
            s.cube((bx - 1 + i * 2 / n, .44, bz + .26), (.03, .30, .02), color="#23140c")
            s.ob("sphere", (bx - 1.05 + i * 2.1 / n, .57, bz + .36), (.085, .11, .085), color="#ff4a1c", glow=2.6)
    s.raw('light "Flood" point at -9.0 9.0 -54.0 { color: "#ff7a30" intensity: 90.0 range: 26.0 shadows: false }')
    return s


def write(path, scene, note, size="--width 3840 --height 2160"):
    body = scene.text()
    art = "".join(t for n, (_, _, t) in ART.items() if f'canvas: "{n}"' in body)
    folk = "\n".join(c for c in PEOPLE.strip().split("\ncharacter ") for c in ["character " + c.removeprefix("character ")] if f'"{c.split()[1]}"' in body)
    path.write_text(f"// {note}\n// Written by generate.py. Render it with:\n//   rndr-script render {path.name} {size}\n\n{art}\n{folk}\n\n{body}")
    print(path, scene.n, "objects")


if __name__ == "__main__":
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent
    write(out / "shinjuku_rain.gr", street(), "A Shinjuku side street in the rain.")
    close = street("ShinjukuCloseup", "yaw: 0.30 pitch: 0.035 distance: 2.9 fov: 33.0 tx: -0.42 ty: 1.62 tz: 0.40", "dof_focus_distance: 2.95 dof_aperture: 1.0 dof_max_blur: 13.0 ", hers=("#a80f22", None), other="#d9d2c2")
    write(out / "tokyo_bay.gr", bay(), "Tokyo Bay from the water, at 1 unit = 10 m.")
    write(out / "shinjuku_closeup.gr", close, "The same street through a long lens, wide open.", "--width 1920 --height 1080 --supersample 2")
