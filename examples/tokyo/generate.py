#!/usr/bin/env python3
"""Authoring helper: emits the plain-.gr Tokyo night scenes in this folder.

.gr has no loops, so repetitive geometry (windows, kanji strokes, rain) is
unrolled here. Everything the renderer sees is ordinary rndr-script syntax.

Usage: python3 generate.py [out_dir]     (needs Pillow, numpy, Noto Sans CJK)
"""
import math, random, sys
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw, ImageFont

FONT = "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"
ENUMS = {"surface"}


def glyph_rects(ch, res, cache={}):
    """Cover a glyph bitmap with as few (overlapping) rectangles as possible."""
    if (ch, res) in cache:
        return cache[ch, res]
    big = res * 8
    font = ImageFont.truetype(FONT, big, index=0)
    im = Image.new("L", (big * 2, big * 2))
    ImageDraw.Draw(im).text((big // 2, big // 4), ch, font=font, fill=255)
    box = im.getbbox()
    if not box:
        return []
    cx, cy = (box[0] + box[2]) / 2, (box[1] + box[3]) / 2
    if ch in "ー、。・":
        cx, cy = big, big * 0.98
    im = im.crop((int(cx - big / 2), int(cy - big / 2), int(cx + big / 2), int(cy + big / 2)))
    ink = np.asarray(im.resize((res, res), Image.BOX)) > 118
    todo, out = ink.copy(), []
    while todo.any():
        best, top = 0, None
        for r0 in range(res):
            if not todo[r0].any():
                continue
            wall = np.ones(res, bool)
            for r1 in range(r0, res):
                wall &= ink[r1]
                if not wall.any():
                    break
                c = 0
                while c < res:
                    if wall[c]:
                        e = c
                        while e < res and wall[e]:
                            e += 1
                        gain = int(todo[r0:r1 + 1, c:e].sum())
                        if gain > best:
                            best, top = gain, (r0, r1 + 1, c, e)
                        c = e
                    else:
                        c += 1
        r0, r1, c0, c1 = top
        todo[r0:r1, c0:c1] = False
        # x, y centre from the middle of the em box, then width and height, in ems
        out.append((((c0 + c1) / 2) / res - .5, .5 - ((r0 + r1) / 2) / res, (c1 - c0) / res, (r1 - r0) / res))
    cache[ch, res] = out
    return out


class Scene:
    def __init__(self, name, mirror=True):
        self.name, self.mirror, self.items, self.lights, self.n, self.head = name, mirror, [], [], 0, ""

    def raw(self, line):
        self.items.append("    " + line)

    def _put(self, kind, p, s, r, look):
        self.n += 1
        bits = [f"x: {p[0]:.3f} y: {p[1]:.3f} z: {p[2]:.3f} sx: {s[0]:.3f} sy: {s[1]:.3f} sz: {s[2]:.3f}"]
        bits += [f"{k}: {v:.1f}" for k, v in zip(("rx", "ry", "rz"), r) if abs(v) > .05]
        for k, v in look.items():
            bits.append(f'{k}: "{v}"' if isinstance(v, str) and k not in ENUMS else f"{k}: {v}")
        self.items.append(f'    object "o{self.n}" {kind} {{ {" ".join(bits)} }}')

    def ob(self, kind, p, s, r=(0, 0, 0), m=True, **look):
        """One object, and (m) its upside-down twin below the street."""
        self._put(kind, p, s, r, look)
        if m and self.mirror and p[1] > 0:
            flip = (-r[0], r[1], -r[2])
            if look.get("glow", 0) >= .1 and p[1] > .9:
                self.smear(kind, p, s, flip, look)
            else:
                self._put(kind, (p[0], -p[1], p[2]), s, flip, look)

    def smear(self, kind, p, s, r, look, k=5):
        """Rough wet asphalt: a light's reflection spreads with its height, mostly up and down."""
        soft = {a: b for a, b in look.items() if a in ("color", "glow", "material")}
        tall = max(s[1] * (1 + .08 * p[1] / max(s[1], .4)), .135 * p[1])    # copies always overlap
        dim = min(1, (s[1] / tall) ** .55)
        for i in range(k):
            t = (i / (k - 1) - .5) * 2
            w = 1 + .10 * (k // 2 - abs(i - k // 2))
            q = (p[0] + .018 * p[1] * math.sin(9.1 * i + p[2]), -p[1] * (1 + .20 * t), p[2] + .01 * i)
            self._put(kind, q, (s[0] * w, tall, s[2]), r, {**soft, "opacity": round(.30 * dim, 3)})

    def cube(self, *a, **k): self.ob("cube", *a, **k)
    def cyl(self, *a, **k): self.ob("cylinder", *a, **k)
    def ball(self, *a, **k): self.ob("sphere", *a, **k)

    def beam(self, a, b, t, m=True, **look):
        d = [b[i] - a[i] for i in range(3)]
        n = math.dist(a, b)
        self.cube([(a[i] + b[i]) / 2 for i in range(3)], (t, t, n),
                  (math.degrees(-math.asin(d[1] / n)), math.degrees(math.atan2(d[0], d[2])), 0), m=m, **look)

    def light(self, x, y, z, color, power, reach, shadows=False):
        self.lights.append(f'    light "L{len(self.lights)}" point at {x:.2f} {y:.2f} {z:.2f} '
                           f'{{ color: "{color}" intensity: {power} range: {reach} shadows: {str(shadows).lower()} }}')

    # ── things on a surface that faces `ry` degrees from +z ──
    def on(self, o, ry, dx, dy, dn):
        a = math.radians(ry)
        return (o[0] + dx * math.cos(a) + dn * math.sin(a), o[1] + dy, o[2] - dx * math.sin(a) + dn * math.cos(a))

    def panel(self, o, ry, dx, dy, dn, w, h, t, m=True, **look):
        self.cube(self.on(o, ry, dx, dy, dn), (w, h, t), (0, ry, 0), m=m, **look)

    def text(self, o, ry, dn, text, size, vertical=True, res=18, m=True, squash=1.0, **look):
        step = size * (1.04 if vertical else 1.0 * squash)
        for i, ch in enumerate(text):
            off = (i - (len(text) - 1) / 2) * step
            cx, cy = (0, -off) if vertical else (off, 0)
            for real in ((True, False) if m and self.mirror and o[1] < 2 else (True,)):
                for x, y, w, h in glyph_rects(ch, res if real else max(9, res * 2 // 3)):
                    if vertical and ch == "ー":
                        x, y, w, h = -y, x, h, w
                    p = self.on(o, ry, cx + x * size * squash, cy + y * size, dn)
                    if not real:
                        p = (p[0], -p[1], p[2])
                    self._put("cube", p, (w * size * squash, h * size, .02), (0, ry, 0), look)

    def sign(self, o, ry, text, size, bg, fg, vertical=True, gbg=.34, gfg=0.0, pad=.18, res=18, back=True, m=True, depth=.24, squash=1.0):
        """A light box: dark case, glowing sheet, lettering. gfg > 0 makes the letters neon."""
        n = len(text) * size * (1.04 if vertical else squash)
        w, h = (size * squash + 2 * pad, n + 2 * pad) if vertical else (n + 2 * pad, size + 2 * pad)
        self.panel(o, ry, 0, 0, 0, w + .07, h + .07, depth, m=False, color="#17181c", roughness=.35, metallic=.6)
        self.panel(o, ry, 0, 0, depth / 2, w, h, .03, m=m, color=bg, roughness=.25, **({"glow": gbg} if gbg else {}))
        if gbg:     # tubes inside: brighter towards the middle of the sheet
            for k in (.72, .40):
                self.panel(o, ry, 0, 0, depth / 2 + .012 + .004 * (1 - k), w * k, h * (.94 if vertical else .8), .02, m=False, color=bg, glow=round(gbg * 1.12, 2), opacity=.30, roughness=.3)
        if gbg and res >= 26:
            for dx, tall in ((-.37, .30), (.21, .16), (.41, .42)):
                self.panel(o, ry, dx * w, h * (.5 - tall / 2), depth / 2 + .021, w * .05, h * tall, .006, m=False, color="#3a2c1c", opacity=.16, roughness=.8)
            for dy in ((h / 6, -h / 6) if h > 1.4 and vertical else ()):
                self.panel(o, ry, 0, dy, depth / 2 + .018, w, .012, .012, m=False, color="#4a4640", roughness=.6)
        if back:    # sheets on both flanks, seen from the pavement
            self.panel(o, ry, 0, 0, 0, w + .09, h * .985, depth * .62, m=False, color=bg, glow=round(gbg * .5, 2), roughness=.3)
        self.text(o, ry, depth / 2 + .025, text, size, vertical, res, m, squash,
                  color=fg, roughness=.4, **({"glow": gfg} if gfg else {}))
        if gfg:
            for dx, dy, a, b in ((0, h / 2 - .06, w - .1, .035), (0, -h / 2 + .06, w - .1, .035),
                                 (w / 2 - .06, 0, .035, h - .1), (-w / 2 + .06, 0, .035, h - .1)):
                self.panel(o, ry, dx, dy, depth / 2 + .03, a, b, .03, m=m and a > b, color=fg, glow=gfg)
        return w, h

    def dump(self, prelude=""):
        body = "\n".join(self.lights + self.items)
        return f"{prelude}\nscene3d {self.name} {{\n{self.head}\n{body}\n}}\n"


MATERIALS = '''
material Asphalt { preset: custom bump_strength: 2.2
  layer "Tar" { color: "#0b0c0e" roughness: 0.34 metallic: 0.0 color_variation: 0.35 variation_scale: 9.0 mask: full }
  layer "Stone" { color: "#1b1c1f" roughness: 0.46 metallic: 0.0 height: 0.55 mask: triplanar_noise scale: 46.0 threshold: 0.54 sharpness: 9.0 }
  layer "Wear" { color: "#121317" roughness: 0.20 metallic: 0.0 height: -0.2 mask: triplanar_noise scale: 4.0 threshold: 0.58 sharpness: 5.0 opacity: 0.8 }
}
material Concrete { preset: custom bump_strength: 1.0
  layer "Base" { color: "#6d6a66" roughness: 0.78 metallic: 0.0 color_variation: 0.22 variation_scale: 7.0 mask: full }
  layer "Stain" { color: "#2b2826" roughness: 0.6 metallic: 0.0 mask: triplanar_noise scale: 3.0 threshold: 0.56 sharpness: 3.5 opacity: 0.8 }
  layer "Pit" { color: "#3a3836" roughness: 0.9 metallic: 0.0 height: -0.4 mask: triplanar_noise scale: 38.0 threshold: 0.64 sharpness: 9.0 }
}
material Plaster { preset: custom bump_strength: 0.8
  layer "Base" { color: "#8a8174" roughness: 0.7 metallic: 0.0 color_variation: 0.18 variation_scale: 5.0 mask: full }
  layer "Soot" { color: "#33302d" roughness: 0.7 metallic: 0.0 mask: triplanar_noise scale: 4.0 threshold: 0.52 sharpness: 3.0 opacity: 0.75 }
}
material Tile { preset: custom bump_strength: 1.4
  layer "Grout" { color: "#1c1b1c" roughness: 0.8 metallic: 0.0 mask: full }
  layer "Glaze" { color: "#50484a" roughness: 0.16 metallic: 0.0 height: 0.5 color_variation: 0.3 variation_scale: 12.0 mask: fabric_weave scale: 14.0 }
}
material Shelf { preset: custom
  layer "Back" { color: "#f2ead8" roughness: 0.6 metallic: 0.0 mask: full }
  layer "Red" { color: "#c8402c" roughness: 0.5 metallic: 0.0 mask: triplanar_noise scale: 13.0 threshold: 0.56 sharpness: 14.0 seed: 3 }
  layer "Green" { color: "#2f8a58" roughness: 0.5 metallic: 0.0 mask: triplanar_noise scale: 15.0 threshold: 0.60 sharpness: 14.0 seed: 9 }
  layer "Dark" { color: "#2a2320" roughness: 0.5 metallic: 0.0 mask: triplanar_noise scale: 11.0 threshold: 0.60 sharpness: 14.0 seed: 17 }
}
material CarPaint { preset: custom clearcoat: 1.0 clearcoat_roughness: 0.05
  layer "Coat" { color: "#0d1420" roughness: 0.22 metallic: 0.2 mask: full } }
material CarGlass { preset: custom clearcoat: 1.0 clearcoat_roughness: 0.04
  layer "Glass" { color: "#050608" roughness: 0.06 metallic: 0.0 mask: full } }
material Vinyl { preset: custom clearcoat: 0.6 clearcoat_roughness: 0.12
  layer "Film" { color: "#14161c" roughness: 0.28 metallic: 0.0 mask: full } }
'''


def lathe(name, mat, pts, quality="standard"):
    body = " ".join(f"pt {x} {y}" + (f" {{ round: {r} }}" if r else "") for x, y, r in pts)
    return f'asset {name} {{ quality: {quality} material: "{mat}" auto_smooth: 45.0\n  poly lathe {{ {body} }}\n}}\n'


def extrude(name, mat, pts, thick, soft):
    body = " ".join(f"pt {x} {y}" + (f" {{ round: {r} }}" if r else "") for x, y, r in pts)
    return f'asset {name} {{ quality: standard material: "{mat}" auto_smooth: 40.0\n  poly extrude {{ thick: {thick} soft: {soft} {body} }}\n}}\n'


UMB = [(.004, .30, 0), (.16, .285, .7), (.36, .21, .7), (.52, .08, .5), (.56, 0, 0), (.55, 0, 0), (.5, .075, .5), (.35, .195, .7), (.16, .27, .7), (.004, .285, 0)]
ASSETS = lathe("Umbrella", "Vinyl", UMB)
FOLK = [  # one stride, right hand up at the umbrella
    ("ell", (0, 1.30, 0), (.205, .17, .125)), ("ell", (0, 1.05, 0), (.175, .26, .125)),
    ("limb", (-.06, 1.0, 0), (-.085, .60, .01, .13, .135)), ("limb", (.06, 1.0, 0), (.085, .60, -.01, .13, .135)),
    ("limb", (-.19, 1.37, 0), (-.245, 1.08, -.02, .068, .056)), ("limb", (-.245, 1.08, -.02), (-.235, .85, -.07, .054, .043)),
    ("limb", (.19, 1.37, 0), (.255, 1.12, -.05, .068, .056)), ("limb", (.255, 1.12, -.05), (.17, 1.20, -.25, .054, .043)),
    ("limb", (0, 1.40, 0), (0, 1.49, -.01, .085, .062)),
    ("limb", (-.085, .60, 0), (-.09, .40, -.07, .078, .062)), ("limb", (-.09, .40, -.07), (-.095, .08, -.13, .060, .048)),
    ("limb", (.085, .60, 0), (.09, .40, .0, .078, .062)), ("limb", (.09, .40, .0), (.095, .12, .16, .060, .048)),
    ("ell", (-.095, .045, -.18), (.048, .045, .13)), ("ell", (.095, .085, .15), (.048, .05, .115))]


def folk(name, mat, k):
    out = [f'asset {name} {{ quality: standard voxel_size: 0.026 retopo_triangles: 7000 bake_size: 256 ao_samples: 8 smooth_iterations: 2 auto_smooth: 60.0 material: "{mat}"']
    for i, (kind, (x, y, z), v) in enumerate(FOLK):
        q = f"x: {x} y: {round(k * y, 3)} z: {z}"
        if kind == "ell":
            q, kind = q + f" sx: {v[0]} sy: {v[1]} sz: {v[2]}", "ellipsoid"
        else:
            q, kind = q + f" ex: {v[0]} ey: {round(k * v[1], 3)} ez: {v[2]} thickness: {v[3]} tip_thickness: {v[4]}", "tapered_limb"
        out.append(f"  sdf {'smooth_union' if i else 'union'} {kind} {{ {q}{' blend: 0.05' if i else ''} }}")
    return "\n".join(out) + "\n}\n"


COATS = {"Black": "#17181d", "Trench": "#7d6a50", "Navy": "#1b2438", "Red": "#6a1c22"}
PEOPLE = "".join(f"""material Wool{c} {{ preset: custom bump_strength: 1.0 sheen_color: "#30343c" sheen_roughness: 0.6
  layer "W" {{ color: "{h}" roughness: 0.62 metallic: 0.0 color_variation: 0.2 variation_scale: 20.0 mask: full }} }}
""" + folk("Folk" + c, "Wool" + c, 1) + folk("Folk" + c + "R", "Wool" + c, -1) for c, h in COATS.items())


def person(s, coat, x, z, ry, scale=1.0, hair="short", clear=False, umbrella=True):
    """Seen from behind at ry 0. Models are centred on their own box and dropped to the floor, hence the offsets."""
    a = math.radians(ry)
    def at(dx, y, dz):
        return (x + scale * (dx * math.cos(a) + dz * math.sin(a)), y * scale, z + scale * (-dx * math.sin(a) + dz * math.cos(a)))
    cx, _, cz = at(.005, 0, -.022)
    s.raw(f'place_asset "P{len(s.items)}" "Folk{coat}" at {cx:.3f} 0.0 {cz:.3f} {{ ry: {ry} scale: {scale} }}')
    s.raw(f'place_asset "P{len(s.items)}" "Folk{coat}R" at {cx:.3f} {-1.555 * scale:.3f} {cz:.3f} {{ ry: {ry} scale: {scale} }}')
    def egg(p, r, **look):
        s.ball(at(*p), [2 * scale * q for q in r], (0, ry, 0), **look)
    egg((0, 1.55, -.015), (.052, .09, .052), color="#a87c60", roughness=.55)
    egg((0, 1.655, -.045), (.076, .108, .080), color="#b0846a", roughness=.5)
    egg((0, 1.685, .008), (.090, .108, .102), color="#0d0a09", roughness=.38)
    if hair == "long":
        egg((0, 1.55, .055), (.092, .17, .055), color="#120d0b", roughness=.35)
    if hair == "bun":
        egg((0, 1.74, .10), (.05, .05, .05), color="#0f0b0a", roughness=.35)
    egg((.165, 1.215, -.285), (.042, .05, .045), color="#b0846a", roughness=.5)
    egg((-.232, .80, -.085), (.038, .06, .042), color="#b0846a", roughness=.5)
    if not umbrella:
        return
    top = at(.10, 1.86, -.20)
    low = at(.165, 1.08, -.285)
    s.beam(low, top, .013, color="#b4b8c0", metallic=.9, roughness=.25)
    if clear:
        s.ball(top, (1.16, .56, 1.16), color="#8fa0b0", opacity=.10, roughness=.10)
        for k in range(8):
            t, rib = math.radians(45 * k + 10), None
            for j in range(4):
                u = j / 3 * 1.35
                q = (top[0] + .57 * math.sin(u) * math.cos(t), top[1] + .28 * math.cos(u), top[2] + .57 * math.sin(u) * math.sin(t))
                if rib:
                    s.beam(rib, q, .007, m=False, color="#d8dde4", metallic=.8, roughness=.3)
                rib = q
    else:
        s.raw(f'place_asset "U{len(s.items)}" "Umbrella" at {top[0]:.2f} {top[1] - .22:.2f} {top[2]:.2f} {{ ry: 0.0 }}')
        s._put("sphere", (top[0], -top[1], top[2]), (1.1, .4, 1.1), (0, 0, 0), {"color": "#0c0d10", "roughness": .4})


def lantern(s, x, y, z, text="酒", size=.42, color="#ff3a1c"):
    s.ball((x, y, z), (size, size * 1.3, size), color="#e03a18", glow=.22, roughness=.7)
    for k in (-1, 1):
        s.cyl((x, y + k * size * .62, z), (size * .5, size * .1, size * .5), color="#0c0a09", roughness=.5)
    for k in range(-3, 4):
        r = math.sqrt(max(0, 1 - (k / 4.3) ** 2))
        s.cyl((x, y + k * size * .155, z), (size * r * 1.02, .011, size * r * 1.02), color="#7a1408", glow=.12, m=False)
    s.text((x, y, z), 0, size * .5, text, size * .5, res=30, m=False, color="#100605", roughness=.7)
    s.cyl((x, y + size * .95, z), (.012, size * .6, .012), color="#0a0a0a", m=False)


def vending(s, rng, x, z, ry, body="#e8ecf2"):
    o = (x, 0, z)
    s.panel(o, ry, 0, .95, 0, 1.05, 1.86, .7, color=body, roughness=.28, clearcoat=.6)
    s.panel(o, ry, 0, 1.32, .345, .93, .96, .03, color="#eef3fa", glow=.17, roughness=.2)
    cans = ["#c81e24", "#1d4fa8", "#e8b021", "#1c7a44", "#eeeeee", "#5a2f1c", "#e06a1c", "#20242c", "#7ac0e0"]
    for row in range(3):
        y = 1.02 + row * .30
        s.panel(o, ry, 0, y - .035, .39, .92, .022, .08, color="#aeb6c0", metallic=.7, roughness=.3)
        s.panel(o, ry, 0, y - .055, .432, .92, .035, .012, color="#eaf2ff", glow=.26)
        for c in range(9):
            dx = -.41 + c * .1025
            col = rng.choice(cans)
            s.cyl(s.on(o, ry, dx, y + .075, .39), (.062, .165 if row else .195, .062), m=row == 0, color=col, roughness=.22, metallic=.35, glow=.06)
            s.cyl(s.on(o, ry, dx, y + .08, .39), (.064, .05, .064), m=False, color="#f2f2f2", roughness=.3, glow=.06)
            s.panel(o, ry, dx, y - .055, .441, .05, .017, .008, m=False, color=rng.choice(["#ff3a30", "#2a7dff"]), glow=.5)
    s.panel(o, ry, 0, .42, .355, .70, .22, .02, color="#0a0b0d", roughness=.2)
    s.panel(o, ry, .36, .74, .36, .16, .13, .02, color="#22262c", metallic=.7, roughness=.3)
    s.panel(o, ry, .36, .77, .372, .10, .03, .01, color="#37ff9a", glow=.8)
    s.panel(o, ry, -.14, .74, .355, .7, .12, .015, color="#d21f2a", glow=.18)
    s.text(s.on(o, ry, -.14, .74, 0), ry, .37, "つめたい", .085, False, 14, m=False, color="#ffffff", glow=.4)


def car(s, x, z, ry=-90):
    """Nose toward +z. Body and cabin are extruded assets, flipped by hand for the reflection."""
    for part, y, h, off in (("CarBody", .28, .67, -.01), ("CarCab", .93, .56, -.265)):
        s.raw(f'place_asset "{part}1" "{part}" at {x} {y} {z + off} {{ ry: {ry} }}')
        s.raw(f'place_asset "{part}2" "{part}R" at {x} {-(y + h):.2f} {z + off} {{ ry: {ry} }}')
    for dx in (-.76, .76):
        for dz in (-1.35, 1.42):
            s.cyl((x + dx, .32, z + dz), (.64, .2, .64), (0, 0, 90), color="#08080a", roughness=.75)
            s.cyl((x + dx * 1.14, .32, z + dz), (.40, .03, .40), (0, 0, 90), color="#9aa2ac", metallic=.9, roughness=.25)
    f = z + 2.24
    for dx in (-.62, .62):
        s.cube((x + dx, .66, f - .06), (.36, .13, .10), color="#f4f8ff", glow=1.0)
        s.ball((x + dx, .66, f), (.13, .13, .06), color="#ffffff", glow=1.0)
        for r, a in ((.30, .10), (.38, .07), (.48, .055), (.60, .045), (.76, .035), (.96, .025), (1.2, .018), (1.5, .012)):
            s._put("sphere", (x + dx, .66, f + .1), (r, r, r), (0, 0, 0), {"color": "#e6eeff", "glow": .8, "opacity": round(a * .8, 3)})
        s.cube((x + dx, .43, f - .02), (.16, .06, .05), color="#ffb347", glow=.8)
    s.cube((x, .60, f), (.78, .13, .03), color="#15171b", metallic=.8, roughness=.2)
    s.cube((x, .40, f + .03), (.34, .17, .02), color="#d8efd8", roughness=.5, glow=.12)
    s.cube((x, 1.56, z - .15), (.46, .16, .2), color="#ffd27a", glow=.55)
    s.text((x, 1.56, z - .15), 0, .11, "TAXI", .13, False, 12, squash=.72, color="#1a1208")
    s.cube((x - .3, 1.12, z + .92), (.24, .09, .03), color="#ff2a18", glow=.9)   # "for hire" lamp
    s.light(x, .7, z + 3.6, "#dfeaff", 34.0, 13.0)


CAR = ""
_b = [(-2.2, .28, 0), (2.16, .28, 0), (2.24, .5, .4), (2.16, .76, .6), (1.15, .92, .5), (-1.5, .95, .5), (-2.18, .9, .5), (-2.26, .55, .4)]
_c = [(-1.75, .0, 0), (1.22, .0, 0), (.42, .52, .6), (-1.1, .56, .6)]
for sfx, k in (("", 1), ("R", -1)):
    b = [(x, round(k * (y - .28), 3), r) for x, y, r in _b]
    c = [(x, round(k * y, 3), r) for x, y, r in _c]
    if k < 0:
        b, c = b[::-1], c[::-1]
    CAR += extrude("CarBody" + sfx, "CarPaint", b, 1.68, .14) + extrude("CarCab" + sfx, "CarGlass", c, 1.40, .16)


# ─────────────────────────────── the street ────────────────────────────────

LIT = ["#ffd9a0", "#ffe7c4", "#ffc987", "#dfeaff", "#eef4ff", "#ffdcae"]
WALL = 4.3


def facade(s, rng, side, z0, wide, floors, mat, ground=True, kind=None):
    """One building on one side, its front at x = side * WALL, from z0 to z0 - wide."""
    ry = -90 * side
    zc, fh = z0 - wide / 2, 3.15
    top = 3.6 + floors * fh
    s.cube((side * (WALL + 4.05), top / 2, zc), (8, top, wide - .06), color="#1a1a1e", roughness=.85)
    bays = max(1, round(wide / 2.8))
    bw = wide / bays
    o = (side * WALL, 0, zc)
    near = z0 > -26
    style = rng.choice(["ribbon", "punched", "punched", "balcony"])
    for f in range(floors):
        y = 3.6 + (f + .5) * fh
        office = rng.random() < .45
        for b in range(bays):
            dx = (b + .5) * bw - wide / 2
            s.panel(o, ry, dx, y, -.02, bw - .02, fh - .02, .12, m=f < 2, material=mat)
            ww, wh = (bw * .94, 1.5) if style == "ribbon" else (bw * .62, 1.45)
            lit = rng.random() < (.62 if office else .40)
            s.panel(o, ry, dx, y + .1, .05, ww + .12, wh + .12, .08, m=False, color="#24262b", metallic=.7, roughness=.4)
            if lit:
                col = rng.choice(LIT[3:5] if office else LIT)
                s.panel(o, ry, dx, y + .1, .08, ww, wh, .05, color=col, glow=round(rng.uniform(.05, .26), 2), roughness=.12)
                if rng.random() < .6:
                    k = rng.uniform(.25, .7)
                    s.panel(o, ry, dx, y + .1 + wh * (1 - k) / 2, .11, ww, wh * k, .02, m=False, color="#cbb89a", glow=.05, roughness=.8)
            else:
                s.panel(o, ry, dx, y + .1, .08, ww, wh, .05, m=False, color="#0b1016", roughness=.06, metallic=.25, clearcoat=1.0)
            for k in ((0,) if style != "ribbon" else (-.25, 0, .25)):
                s.panel(o, ry, dx + k * ww, y + .1, .125, .05, wh, .03, m=False, color="#15161a", metallic=.6, roughness=.4)
            if near and rng.random() < .42:       # air conditioner
                p = s.on(o, ry, dx + rng.uniform(-.5, .5) * .5 * bw, y - .98, .30)
                s.cube(p, (.78, .56, .34), (0, ry, 0), m=False, color="#b9b6ac", roughness=.55)
                s.cyl(s.on(p, ry, -.12, 0, .175), (.42, .02, .42), (90, ry, 0), m=False, color="#2b2c2e", roughness=.6)
                s.cube(s.on(p, ry, 0, -.34, -.02), (.9, .05, .4), (0, ry, 0), m=False, color="#4a4643", metallic=.6, roughness=.6)
        s.panel(o, ry, 0, 3.6 + f * fh, .06, wide, .16, .22, m=f < 2, color="#3a3838", roughness=.7)
        if style == "balcony" and near:
            s.panel(o, ry, 0, y - .75, .42, wide * .96, .06, .06, m=False, color="#77777c", metallic=.8, roughness=.35)
            for k in range(int(wide / .32)):
                s.panel(o, ry, -wide * .47 + k * .32, y - 1.15, .42, .025, .8, .025, m=False, color="#5a5a60", metallic=.8, roughness=.4)
    s.panel(o, ry, 0, top + .25, .0, wide, .6, .3, m=False, color="#2a292c", roughness=.8)
    if near:
        for k in (-.48, .47):
            s.cyl(s.on(o, ry, k * wide, top / 2 + 1.5, .16), (.1, top - 3, .1), m=False, color="#5a5450", roughness=.5, metallic=.4)
    if ground:
        shop(s, rng, o, ry, wide, z0, kind)


def shop(s, rng, o, ry, wide, z0, kind=None):
    kind = kind or rng.choice(["store", "izakaya", "ramen", "shutter", "store"])
    s.panel(o, ry, 0, 1.75, -.1, wide - .1, 3.5, .1, color="#121215", roughness=.7)
    if kind == "store":
        s.panel(o, ry, 0, 1.45, -.02, wide * .92, 2.6, .04, color="#f3f0e6", glow=.13, roughness=.6)
        goods = ["#c9382c", "#e4b23a", "#2f7d52", "#2c56a0", "#f1ede2", "#d9772c", "#7a4a2c", "#e7dccb", "#a02c50", "#8fb8c8", "#20242a"]
        for k in range(4 if z0 > -20 else 0):
            y = .42 + k * .52
            s.panel(o, ry, 0, y, .03, wide * .9, .035, .10, m=False, color="#d8dade", glow=.06, roughness=.4)
            dx = -wide * .44
            while dx < wide * .43:
                c, n, w, h = rng.choice(goods), rng.randint(1, 4), rng.uniform(.10, .22), rng.uniform(.16, .40)
                for j in range(n):
                    if dx < wide * .43:
                        s.panel(o, ry, dx + w / 2, y + .02 + h / 2, .03, w * .9, h, .06, m=False, color=c, glow=.09, roughness=.45)
                    dx += w
        n = max(2, int(wide / 1.3))
        for k in range(n + 1):
            s.panel(o, ry, -wide * .45 + k * wide * .9 / n, 1.45, .12, .06, 2.6, .08, color="#1c1e22", metallic=.8, roughness=.3)
        c = rng.choice(["#16a05a", "#1766d6", "#e8641a"])
        s.panel(o, ry, 0, 3.1, .22, wide * .94, .62, .34, color="#f4f3ec", glow=.22)
        s.panel(o, ry, 0, 3.22, .40, wide * .94, .10, .02, color=c, glow=.24)
        s.panel(o, ry, 0, 2.98, .40, wide * .94, .14, .02, color=c, glow=.24)
    elif kind in ("izakaya", "ramen"):
        n = max(3, int(wide / .85))
        for k in range(n):
            for y, h, g in ((1.05, .82, .8), (1.86, .80, 1.2), (2.4, .28, .9)):
                s.panel(o, ry, (k + .5) / n * wide * .84 - wide * .42, y, .0, wide * .84 / n, h, .06, m=y < 2, color=rng.choice(["#ffb464", "#ffc07a", "#f7a552"]), glow=round(g * rng.uniform(.055, .15), 3), roughness=.5)
        s.panel(o, ry, 0, .33, .04, wide * .86, .64, .08, color="#2b170c", roughness=.5)
        for k in range(int(wide / .28)):
            s.panel(o, ry, -wide * .41 + k * .28, 1.4, .05, .045, 2.3, .05, m=k % 2 == 0, color="#2a1509", roughness=.6)
        for k in (.25, 1.15, 2.05, 2.5):
            s.panel(o, ry, 0, k, .06, wide * .84, .06, .06, color="#24120a", roughness=.6)
        cols = 4
        for k in range(cols):
            s.panel(o, ry, -wide * .15 + k * .52, 2.2, .34, .49, .62, .02, color="#1a2c66" if kind == "ramen" else "#7c1717", roughness=.9)
        s.text(s.on(o, ry, -wide * .15 + 1.5 * .52, 2.2, 0), ry, .36, "らーめん" if kind == "ramen" else "やきとり", .34, False, 30 if z0 > -8 else 12, squash=1.53, color="#f0e8d8", glow=.05)
        s.panel(o, ry, 0, 3.05, .2, wide * .92, .7, .3, color="#3a1d0e", roughness=.55)
        s.text(s.on(o, ry, 0, 3.05, 0), ry, .37, rng.choice(["味自慢本店", "大衆酒場", "炭火串焼"]), .5, False, 34 if z0 > -8 else 14, squash=1.3, color="#ffe2a8", glow=.32)
        for k in range(int(wide / .75)):
            p = s.on(o, ry, -wide * .43 + k * .75, 2.55, .62)
            s.ball(p, (.30, .40, .30), color="#e03a18", glow=.20)
            for j in ((-2, -1, 0, 1, 2) if z0 > -8 else ()):
                r = .30 * math.sqrt(1 - (j / 2.9) ** 2) * 1.03
                s.cyl((p[0], p[1] + j * .069, p[2]), (r, .009, r), m=False, color="#7a1408", glow=.10)
            s.cyl((p[0], p[1] + .21, p[2]), (.15, .035, .15), m=False, color="#0b0908")
            s.cyl((p[0], p[1] - .21, p[2]), (.15, .035, .15), m=False, color="#0b0908")
    else:
        for k in range(16):
            s.panel(o, ry, 0, .2 + k * .17, .03 + .015 * (k % 2), wide * .85, .16, .04, m=k % 2 == 0, color="#7b8088", metallic=.6, roughness=.45)


TENANTS = ["居酒屋", "焼肉", "麻雀", "カラオケ", "寿司", "占い", "喫茶", "酒場", "餃子", "歯科", "漫画", "鍋", "生ビール", "質", "ホテル", "バー", "整体", "薬"]
PAL = [("#f4efe2", "#b3141a"), ("#f1ead8", "#1a1614"), ("#f6f4ee", "#17306a"), ("#e9b32c", "#17120c"), ("#b3161c", "#f7efe2"), ("#f4efe2", "#b3141a"),
       ("#183f94", "#eef2f8"), ("#0f6b40", "#f2f4ec"), ("#f1ead8", "#3a1a10"), ("#d9641c", "#fff4e4"), ("#f6f4ee", "#0e6a4a"), ("#8c1f58", "#f8ecf2")]
NEON = ["#ff2a3a", "#ff5a2a", "#4ac8ff", "#ff4aa0", "#ffb648", "#ff2a3a"]


def ground(s, rng, z_near, z_far, half=WALL, clear=(.66, .74)):
    """Wet asphalt: a see-through textured skin over the mirrored world, with drier streaks between."""
    z = z_near
    while z > z_far:
        d = z_near - z
        t = 1.0 if d < 12 else 2.0 if d < 36 else 4.0
        n = math.ceil(2 * half / t)
        for i in range(n):
            x = -n * t / 2 + (i + .5) * t
            s._put("plane", (x, 0, z - t / 2), (t, 1, t), (0, 90 * rng.randrange(4), 0), {"material": "Asphalt", "opacity": clear[0]})
        z -= t
    # Drier asphalt just below: scanline strips that leave puddle-shaped gaps.
    puddles = [(rng.uniform(-half, half), rng.uniform(z_far * .55, z_near), rng.uniform(.5, 1.5), rng.uniform(.5, 2.2), rng.uniform(0, 9)) for _ in range(34)]
    puddles += [(-.9, 1.6, 1.25, 1.5, 1.), (1.9, -.6, 1.3, 1.4, 4.), (-.4, -5.5, 1.7, 2.4, 2.), (1.4, -10.5, 1.6, 3., 6.)]
    z, step = z_near, .05
    while z > z_far * .55:
        cuts = []
        for px, pz, a, b, ph in puddles:
            v = (z - pz) / b
            if abs(v) < 1:
                w = a * math.sqrt(1 - v * v) * (1 + .22 * math.sin(3.1 * z + ph) + .12 * math.sin(8.3 * z + 2 * ph))
                sh = .22 * math.sin(2.1 * z + ph)
                cuts.append((px - w + sh, px + w + sh))
        x = -half
        for a, b in sorted(cuts) + [(half, half)]:
            if a > x + .02:
                e, u = min(a, half), x
                while u < e - .01:
                    v = e if step > .12 else min(e, u + rng.uniform(.35, 1.9))
                    s._put("plane", ((u + v) / 2, -.03, z - step / 2), (v - u, 1, step * 1.02), (0, 0, 0),
                           {"color": "#0b0b0d", "opacity": round(min(.94, clear[1] * rng.uniform(.80, 1.15)), 2), "roughness": .9})
                    u = v
            x = max(x, b)
            if x >= half:
                break
        z -= step
        step = .05 if z_near - z < 9 else min(.8, step * 1.045)


def street(name="ShinjukuRain", eye=(-.35, 1.45, 6.2), at=(.15, 3.35, -14), fov=47, dof=(11.0, .10, 5.0)):
    rng = random.Random(11)
    s = Scene(name)
    # buildings down both sides
    plan = {-1: ["izakaya", "ramen", "store", "shutter"], 1: ["ramen", "izakaya", "shutter", "store"]}
    for side in (-1, 1):
        z = 9.0
        while z > -74:
            wide = rng.uniform(5.2, 8.2)
            facade(s, rng, side, z, wide, rng.randint(2, 6) if z > -40 else rng.randint(4, 8), rng.choice(["Concrete", "Plaster", "Tile", "Concrete"]), ground=z > -46, kind=plan[side].pop(0) if plan[side] else None)
            z -= wide
    # projecting signs
    for side in (-1, 1):
        z = 2.0
        while z > -66:
            far = z < -24
            y = rng.uniform(3.9, 4.6)
            x = side * (WALL - rng.uniform(.62, .95))
            for _ in range(rng.choice([1, 2, 2, 3])):
                txt = rng.choice(TENANTS)
                size = rng.uniform(.40, .78)
                h = len(txt) * size * 1.04 + .36
                if y + h > 17:
                    break
                res = 10 if far else 46 if z > -7 else 22
                if rng.random() < .22:
                    s.sign((x, y + h / 2, z), 0, txt, size, "#0b0b10", rng.choice(NEON), gbg=0.0, gfg=.7, res=res, back=False)
                else:
                    bg, fg = rng.choice(PAL)
                    s.sign((x, y + h / 2, z), 0, txt, size, bg, fg, gbg=round(rng.uniform(.13, .30), 2), res=res)
                s.beam((x, y + h / 2, z), (side * WALL, y + h / 2, z), .06, m=False, color="#33353a", metallic=.7, roughness=.5)
                y += h + rng.uniform(.12, .5)
            z -= rng.uniform(1.9, 3.4) if not far else rng.uniform(3, 5.5)
    # tenant ladders, one small box per floor
    for x, z in ((-3.25, -1.2), (3.3, -7.8), (-3.3, -13.5), (3.35, -19)):
        for k, name in enumerate(rng.sample(["焼肉", "麻雀", "寿司", "占い", "喫茶", "酒場", "餃子", "歯科", "漫画", "整体"], 7)):
            bg, fg = rng.choice(PAL)
            s.sign((x, 5.0 + k * .62, z), 0, name, .44, bg, fg, False, gbg=.22, res=26 if z > -10 else 13, pad=.07, back=False)
    gate(s, -17.0)
    # hero pieces around the lens
    vending(s, rng, -3.72, .9, 62)
    vending(s, rng, -3.80, -.35, 62, "#c8202a")
    for i, z in enumerate((-.6, -1.4, -2.2, -3.0)):
        lantern(s, 3.35, 2.72, z, "酒処肴酒"[i], .44)
    s.sign((2.95, .62, -1.9), -14, "本日営業", .235, "#fff3d6", "#b01016", gbg=.22, res=40, pad=.12)
    person(s, "Trench", .75, -3.4, 8, .96, "long")
    person(s, "Black", -1.25, -5.6, -6, 1.03)
    person(s, "Navy", -.55, -5.9, 10, .97, "bun", clear=True)
    person(s, "Black", 2.1, -9.4, 172, 1.0)
    person(s, "Red", -2.3, -10.5, 14, .95, "long", clear=True)
    person(s, "Navy", -.75, -13.2, -4, 1.02)
    person(s, "Black", 2.6, -15.4, 168, 1.0, clear=True)
    person(s, "Trench", -1.6, -19.0, 5, 1.0)
    car(s, 1.0, -21.6)
    clutter(s, rng)
    for x, z in ((-3.75, -4.6), (3.75, -13), (-3.75, -24)):
        pole(s, x, z)
    wires(s, rng)
    road_marks(s)
    towers(s, rng)
    ground(s, rng, 6.0, -74)
    rain(s, rng, eye, 420)
    # coloured spill from the signage
    glow = ["#ff4a6a", "#ffd9a0", "#38c8ff", "#ff9a3a", "#ff3ac0", "#eaf2ff", "#ffcf70", "#5a7cff"]
    for i in range(20):
        side = -1 if i % 2 else 1
        s.light(side * 2.7, 3.1 + (i % 3) * 1.6, 3.0 - i * 2.35, glow[(i * 5) % 8], 14.0 + (i % 4) * 5, 11.0)
    s.light(-2.6, 1.25, 1.9, "#dfeaff", 7.0, 6.0, True)
    s.light(2.7, 2.5, -1.8, "#ff5a28", 13.0, 8.0, True)
    s.light(0, 5.4, -14.6, "#ff2a3a", 34.0, 15.0, True)
    s.head = camera(eye, at, fov) + LOOK % dof
    return s


def bay():
    """Tokyo Bay from the water, at 1 unit = 10 m so the city fits the 200-unit far plane."""
    rng = random.Random(5)
    s = Scene("TokyoBay")
    # city: near blocks low, far blocks tall, a gap for the tower
    blocks = []
    for row, (z, n, lo, hi) in enumerate(((-44, 30, 1.6, 4.6), (-54, 26, 3.5, 9.5), (-68, 24, 6, 15.5), (-86, 22, 9, 21))):
        span = 74 + row * 22
        for i in range(n):
            w = rng.uniform(1.7, 3.3) * (1 + row * .16)
            x = -span / 2 + span * (i + rng.uniform(.2, .8)) / n
            if abs(x + 9) < 4.2 and row < 3:
                continue
            blocks.append((x, z + rng.uniform(-3, 3), w, rng.uniform(lo, hi), row))
    for x, z, w, h, row in blocks:
        tint = rng.choice(["#1b1e2a", "#20222c", "#171b26", "#252430"])
        s.cube((x, h / 2, z), (w, h, w * .8), color=tint, roughness=.35, metallic=.3)
        if rng.random() < .5:
            s.cube((x + w * .1, h + .15, z), (w * .4, .5, w * .3), m=False, color=tint, roughness=.6)
        fl = (.27, .30, .36, .44)[row]
        cols, rows = max(4, int(w / .22)), int(h / fl)
        kind = rng.choice(["home", "office", "office", "hotel"])
        for r in range(1, rows):
            if kind == "office" and rng.random() < .30:
                continue
            c = 0
            while c < cols:
                n = min(cols - c, rng.randint(3, 9) if kind == "office" else rng.choice([1, 1, 2]))
                if rng.random() < {"home": .30, "office": .50, "hotel": .40}[kind]:
                    col = rng.choice(LIT[3:5] + LIT[:1]) if kind == "office" else rng.choice(LIT[:3])
                    s.cube((x - w / 2 + (c + n / 2) * w / cols, r * fl, z + w * .4 + .02), (n * w / cols - .07, fl * .42, .03), m=False, color=col, glow=round(rng.uniform(.05, 1) ** 2 * .60 + .03, 2))
                c += n
        # its windows melt into a few upright streaks in the water
        for _ in range(int(w * (1.6 if row < 2 else .8)) + 1):
            ln = rng.uniform(.4, 1.0) * h * 1.1 + 1
            s._put("cube", (x + rng.uniform(-.5, .5) * w, -ln / 2 - rng.uniform(0, .8), -40.4), (rng.uniform(.05, .22), ln, .02), (0, 0, 0),
                   {"color": rng.choice(["#ffc98a", "#ffd9a8", "#d4e2ff"]), "glow": .35, "opacity": round(rng.uniform(.05, .22), 2)})
        if h > 8:
            for dx in (-.42, .42):
                s.ball((x + dx * w, h + .12, z + w * .4), (.17, .17, .17), m=False, color="#ff2a18", glow=1.0)
    tower(s, -9, -58)
    bridge(s, rng)
    # quay, lamps and their streaks
    s.cube((0, .16, -41), (150, .32, 1.6), color="#15161a", roughness=.8)
    for i in range(64):
        x = -63 + i * 2
        c = "#ffc37a" if i % 5 else "#dfeaff"
        s.ball((x, .62, -40.1), (.13, .13, .13), m=False, color=c, glow=1.0)
        for k, (ln, wd, a) in enumerate(((.8, .10, .55), (2.2, .16, .22), (4.6, .24, .10))):
            s._put("cube", (x, -.35 - ln / 2, -40.05 + k * .01), (wd, ln, .02), (0, 0, 0), {"color": c, "glow": .8, "opacity": a})
    for x, z, n in ((1.2, -18, 12), (-15.5, -27, 9)):
        boat(s, x, z, n)
    # the bay: long see-through dashes, darker and calmer far away
    z, step = 4.0, .05
    while z > -41:
        x, reach = -(6 + abs(z - 6) * .62) + 1, (6 + abs(z - 6) * .62) + 1
        while x < reach:
            wide = rng.uniform(.25, 1.9) * (.35 + abs(z - 6) * .11)
            s._put("plane", (x + wide / 2, -.01, z - step / 2), (wide, 1, step * 1.05), (0, 0, 0),
                   {"color": rng.choice(["#0a0e18", "#0c111d", "#080b13"]), "opacity": round(rng.uniform(.50, .88), 2), "roughness": .3})
            x += wide
        z -= step
        step = min(.62, step * 1.045)
    s.light(-9, 9, -52, "#ff7a30", 120.0, 26.0)
    s.head = camera((3.0, 1.9, 6.0), (-1.6, 8.0, -50), 35) + LOOK % (56.0, .02, 2.0)
    s.head = s.head.replace("sky: night", "sky: day").replace("fog: 0.27", "fog: 0.24").replace("#43303f", "#4a3440").replace("#0a0b14", "#0b0c16").replace("ambient: 0.09", "ambient: 0.22").replace("ao: 1.0", "ao: 0.5")
    return s


def tower(s, x, z):
    """A 330 m lattice tower in floodlit orange and white."""
    def half(y): return 3.9 * (1 - y / 27) ** 2.3 + .28
    levels = [0, 1.5, 2.9, 4.2, 5.4, 6.5, 7.5, 8.5, 9.4, 10.3, 11.2, 12.0, 12.8, 13.6, 14.3, 15.0, 15.7, 16.4, 17.0, 17.6, 18.2, 18.8, 19.4, 20.0, 20.6, 21.2, 21.8, 22.4, 23.0, 23.6]
    for i, (a, b) in enumerate(zip(levels, levels[1:])):
        col = "#fff0dc" if i in (11, 12, 13, 18, 19, 24, 25) else "#ff6a1a"
        p, q, g = half(a), half(b), .30 - .16 * math.sin(min(a, 11) / 11 * 3.1) if a < 11 else .34
        near = {"color": col, "glow": g, "roughness": .5}
        t = .17 - i * .0035
        for sx, sz in ((-1, 1), (1, 1), (-1, -1), (1, -1)):
            s.beam((x + sx * p, a, z + sz * p), (x + sx * q, b, z + sz * q), t, m=False, **near)
        for u, v in (((-1, 1), (1, 1)), ((1, 1), (1, -1)), ((-1, 1), (-1, -1))):
            s.beam((x + u[0] * q, b, z + u[1] * q), (x + v[0] * q, b, z + v[1] * q), t * .55, m=False, **near)
            if i:
                s.beam((x + u[0] * p, a, z + u[1] * p), (x + v[0] * q, b, z + v[1] * q), t * .42, m=False, **near)
                s.beam((x + v[0] * p, a, z + v[1] * p), (x + u[0] * q, b, z + u[1] * q), t * .42, m=False, **near)
    for y, w, h in ((11.2, 3.0, 1.0), (19.2, 1.35, .55)):
        s.cube((x, y, z), (w, h, w), m=False, color="#f2ede4", glow=.10, roughness=.5)
        for k in (-.22, .22):
            s.cube((x, y + k * h, z), (w + .05, h * .22, w + .05), m=False, color="#ffe2b0", glow=.85)
    for k in range(6):
        s.cyl((x, 24.2 + k * 1.05, z), (.34 - k * .045, 1.05, .34 - k * .045), m=False, color="#fff0dc" if k % 2 else "#ff6a1a", glow=.5)
    s.ball((x, 30.6, z), (.3, .3, .3), m=False, color="#ff2010", glow=1.0)
    for i in range(46):      # its long streak in the water
        u = random.Random(i).gauss(0, 1.5)
        s._put("cube", (x * .82 + u, -(13 + i % 9) / 2 - .15 - i % 3 * .5, -40.2), (.10 + .05 * (i % 5), 13 + i % 9, .02), (0, 0, 0), {"color": "#ff7424", "glow": .5, "opacity": round(.20 * math.exp(-u * u / 5) + .02, 3)})


def bridge(s, rng):
    z0, z1, y = -36.0, -30.0, 3.1
    def at(t): return (4 + t * 44, z0 + (z1 - z0) * t)
    for t in (.20, .72):
        x, z = at(t)
        for dz in (-.8, .8):
            for j in range(12):
                s.cube((x, .38 + j * .77, z + dz), (.34, .77, .30), m=j < 9, color="#e4eaf4", glow=round(.10 + .07 * math.cos(j / 11 * 6.28), 3), roughness=.5)
        for yy in (4.4, 6.8, 9.0):
            s.cube((x, yy, z), (.30, .28, 1.9), m=False, color="#e9eef6", glow=.14)
        s.ball((x, 9.5, z), (.2, .2, .2), m=False, color="#ff2a18", glow=1.0)
    for lv, c, g in ((0, "#8d98ab", .06), (.55, "#aab4c6", .10)):
        a, b = at(-.1), at(1.1)
        s.beam((a[0], y + lv, a[1]), (b[0], y + lv, b[1]), .20, color=c, glow=g)
    marks = [(-.1, 3.9), (.20, 9.1), (.72, 9.1), (1.1, 3.9)]
    for (ta, ya), (tb, yb) in zip(marks, marks[1:]):
        last, n = None, 22
        for i in range(n + 1):
            u = i / n
            sag = 20.0 * (tb - ta) * u * (1 - u) * (1 if yb == ya else .35)
            x, z = at(ta + (tb - ta) * u)
            p = (x, ya + (yb - ya) * u - sag * 1.02, z + .8)
            if last:
                s.beam(last, p, .07, m=False, color="#dfe8f6", glow=.30)
                s.cube((p[0], (p[1] + y + .55) / 2, p[2]), (.022, max(.05, p[1] - y - .55), .022), m=False, color="#aebbd0", glow=.16)
                s.ball(p, (.12, .12, .12), m=False, color=["#9fe8c8", "#ffffff", "#ffd2e4"][i % 3], glow=1.0)
            last = p
    for i in range(70):         # traffic
        x, z = at(rng.uniform(-.1, 1.1))
        s.ball((x, y + .74, z + (.95 if i % 2 else .6)), (.10, .08, .10), m=i % 4 == 0, color="#ff3018" if i % 2 else "#fff2dc", glow=1.0)


def boat(s, x, z, n):
    """A low yakatabune with paper lanterns along the eaves."""
    s.cube((x, .16, z), (2.6, .30, .62), color="#1a1310", roughness=.6)
    s.cube((x, .44, z), (2.0, .30, .50), color="#ffb25a", glow=.28)
    s.cube((x, .64, z), (2.25, .08, .66), color="#2a1a12", roughness=.6)
    for i in range(n + 1):
        s.cube((x - 1 + i * 2 / n, .44, z + .26), (.03, .30, .02), m=False, color="#23140c")
        s.ball((x - 1.05 + i * 2.1 / n, .57, z + .36), (.085, .11, .085), color="#ff4a1c", glow=.8)
    for k in range(9):
        s._put("cube", (x - .95 + k * .235, -1.0 - .2 * (k % 3), z + .4), (.13, 1.1 + .3 * (k % 2), .02), (0, 0, 0), {"color": "#ff8a3a", "glow": .5, "opacity": .16})


def camera(eye, at, fov, extra=""):
    d = [eye[i] - at[i] for i in range(3)]
    n = math.dist(eye, at)
    return (f"    camera {{ yaw: {math.atan2(d[0], d[2]):.5f} pitch: {math.asin(d[1] / n):.5f} distance: {n:.4f} "
            f"fov: {fov} tx: {at[0]} ty: {at[1]} tz: {at[2]} }}\n")


LOOK = '''    sky: night floor: none ssr: 0.0 ao: 1.0 exposure: 0.32 tonemap: agx contact_shadow: 0.7 shadow_resolution: 2048 soft_penumbra: 1.4
    sun { dx: 0.15 dy: 0.95 dz: 0.35 color: "#a9b6ff" intensity: 0.03 ambient: 0.09 softness: 0.05 }
    sky_palette { top: "#0a0b14" horizon: "#43303f" fog: 0.27 }
    post_fx { vignette: 0.32 contrast: 1.12 saturation: 0.94 dof_focus_distance: %s dof_aperture: %s dof_max_blur: %s }
    taa { enabled: true }'''


def gate(s, z):
    red, top = "#ff1c2c", 6.6
    for x in (-3.75, 3.75):
        s.cyl((x, 3.3, z), (.26, 6.6, .26), color="#8a1016", roughness=.3, clearcoat=.8)
        s.cyl((x, 3.0, z + .15), (.05, 5.4, .05), color=red, glow=.9)
    s.cube((0, 6.0, z), (7.9, 1.55, .5), color="#16080a", roughness=.3, metallic=.3)
    s.text((0, 6.0, z), 0, .30, "夢見町一番街", 1.02, False, 40, squash=.98, color="#fff4ee", glow=.62)
    for dy in (.72, -.72, .62, -.62):
        s.cube((0, 6.0 + dy, z + .28), (7.7, .045, .05), m=dy == -.72, color=red, glow=1.0)
    for dx in (-3.84, 3.84):
        s.cube((dx, 6.0, z + .28), (.05, 1.45, .05), color=red, glow=1.0)
    for i in range(33):
        for dy in (.86, -.86):
            s.ball((-3.84 + i * .24, 6.0 + dy, z + .2), (.1, .1, .1), color="#ffd890", glow=.9, m=False)
    # rays that fan above the gate
    for i in range(-6, 7):
        a = math.radians(i * 13)
        s.beam((math.sin(a) * .6, 6.9 + .1 * math.cos(a), z + .1), (math.sin(a) * 2.5, 6.9 + math.cos(a) * 1.45, z + .1), .05, color=NEON[abs(i) % 2 * 3], glow=.9)


def pole(s, x, z):
    s.cyl((x, 5.5, z), (.30, 11, .30), color="#77736c", roughness=.8)
    for y in (8.6, 9.5, 10.3):
        s.cube((x, y, z), (1.9, .09, .09), m=False, color="#4c4a48", metallic=.6, roughness=.6)
        for k in (-.85, -.45, .45, .85):
            s.cyl((x + k, y + .12, z), (.08, .17, .08), m=False, color="#c8c4ba", roughness=.3)
    s.cyl((x - math.copysign(.42, x), 7.6, z), (.52, .95, .52), m=False, color="#8c8c88", roughness=.5, metallic=.3)
    s.cube((x - math.copysign(.02, x), 1.7, z + .16), (.26, .7, .02), color="#f0f2f4", roughness=.6)
    s.cube((x, 1.0, z), (.32, .5, .32), color="#d8b400", roughness=.6)


def wires(s, rng):
    spans = [((-3.75, 6), (-3.75, -4.6)), ((-3.75, -4.6), (3.75, -13)), ((3.75, -13), (-3.75, -24)), ((3.75, 6), (3.75, -13)), ((-3.75, -4.6), (-3.75, -24))]
    for (x0, z0), (x1, z1) in spans:
        for k, y in ((-.85, 8.75), (-.45, 9.65), (.45, 8.75), (.85, 10.4)):
            sag, n, last = rng.uniform(.35, .8), 7, None
            for i in range(n + 1):
                t = i / n
                p = (x0 + (x1 - x0) * t + k, y - sag * 4 * t * (1 - t), z0 + (z1 - z0) * t)
                if last:
                    s.beam(last, p, .026, m=False, color="#050506", roughness=.7)
                last = p


def road_marks(s):
    for x in (-3.05, 3.05):
        for k in range(38):
            z = 5 - k * 1.25
            s._put("cube", (x, .004, z), (.11, .006, 1.17), (0, 0, 0), {"color": "#a9a9a2", "roughness": .5, "opacity": round(.20 + .22 * abs(math.sin(k * 2.7 + x)), 2)})
    for x, z in ((-1.7, 2.3), (1.2, -7.5)):
        s._put("cylinder", (x, .003, z), (.66, .012, .66), (0, 0, 0), {"color": "#3c3a38", "metallic": .85, "roughness": .32})
        for k in range(-3, 4):
            r = math.sqrt(1 - (k / 4) ** 2)
            s._put("cube", (x, .012, z + k * .085), (.62 * r, .008, .028), (0, 0, 0), {"color": "#6a665f", "metallic": .9, "roughness": .28})


def clutter(s, rng):
    for i, (x, y, z, c) in enumerate(((3.72, 0, -3.3, "#c79a16"), (3.70, .33, -3.32, "#c79a16"), (3.74, .66, -3.28, "#a81c1c"), (3.35, 0, -3.5, "#a81c1c"), (3.76, 0, -3.75, "#c79a16"))):
        r = rng.uniform(-9, 9)
        s.cube((x, y + .155, z), (.44, .30, .34), (0, r, 0), color=c, roughness=.45)
        for k in (.08, .20):
            s.cube((x, y + k, z), (.36, .07, .355), (0, r, 0), m=False, color="#120d08", roughness=.8)
            s.cube((x, y + k, z), (.455, .07, .26), (0, r, 0), m=False, color="#120d08", roughness=.8)
        for k in range(12):
            s.cyl((x - .15 + (k % 4) * .1, y + .32, z - .1 + (k // 4) * .1), (.055, .06, .055), m=False, color="#2a1808", roughness=.15, clearcoat=1.0)
    for x, z, r in ((-3.55, -5.25, .30), (-3.25, -5.5, .26), (-3.7, -5.65, .28), (-3.42, -5.35, .22)):     # rubbish bags
        for k in range(5):
            s.ball((x + rng.uniform(-.09, .09), r * .72 + rng.uniform(-.03, .07), z + rng.uniform(-.09, .09)), (r * rng.uniform(1.2, 1.8), r * 1.45, r * rng.uniform(1.2, 1.8)), (0, 0, rng.uniform(-20, 20)), m=k < 2, color="#101215", roughness=.22, clearcoat=.7)
        s.cyl((x, r * 1.5, z), (.05, .12, .05), color="#101215", roughness=.3)
    for x, z in ((-3.62, -2.05), (-3.60, -2.55), (3.72, 1.0)):       # potted shrubs
        s.cyl((x, .16, z), (.32, .32, .32), color="#5a2f1e", roughness=.75)
        for _ in range(26):
            a, u, v = rng.uniform(0, 6.28), rng.uniform(0, .24), rng.uniform(.34, .86)
            s.ball((x + u * math.cos(a), v, z + u * math.sin(a)), (.15, .035, .07), (rng.uniform(-50, 50), rng.uniform(0, 360), rng.uniform(-50, 50)), m=False, color=rng.choice(["#1c3a1e", "#28502a", "#16301c"]), roughness=.35)
        s._put("sphere", (x, -.58, z), (.5, .5, .5), (0, 0, 0), {"color": "#10200f", "roughness": .8})
    for x, z in ((2.75, -5.8), (-2.85, -8.2)):      # cones
        s.cube((x, .02, z), (.36, .04, .36), (0, 14, 0), color="#c4401a", roughness=.5)
        for k in range(12):
            r = .25 - k * .0175
            s.cyl((x, .06 + k * .05, z), (r, .052, r), color="#e8e4dc" if k in (5, 6, 7) else "#c8421a", roughness=.45)


def towers(s, rng):
    for x, z, w, h, d in ((-5.5, -98, 13, 58, 10), (6.5, -112, 15, 92, 12), (-8, -140, 18, 128, 12)):
        s.cube((x, h / 2, z), (w, h, d), color="#20222b", roughness=.35, metallic=.3)
        cols, rows = int(w / 1.5), int(h / 3.4)
        for r in range(6, rows):
            c, tone = 0, rng.choice(LIT)
            full = rng.random() < .22
            while c < cols:
                n = min(rng.randint(1, 3), cols - c)
                if full or rng.random() < .42:
                    s.cube((x - w / 2 + (c + n / 2) * w / cols, r * 3.4, z + d / 2 + .05), (n * w / cols - .35, 1.25, .1), m=False, color=tone if full else rng.choice(LIT), glow=round(rng.uniform(.16, .55), 2))
                c += n
        for dx in (-.46, .46):
            s.ball((x + dx * w, h + .4, z + d / 2), (.8, .8, .8), m=False, color="#ff2418", glow=1.0)


def rain(s, rng, eye, count):
    for _ in range(count):
        d = rng.uniform(1.6, 13) ** 1.0
        x = eye[0] + rng.uniform(-.75, .75) * d
        y = eye[1] + rng.uniform(-.42, .62) * d
        if y < .1:
            continue
        s._put("cube", (x, y, eye[2] - d), (.0016 + .0006 * d, rng.uniform(.16, .42), .003), (0, 0, 5.0),
               {"color": "#cfdcf2", "opacity": round(rng.uniform(.08, .24), 2), "glow": .13})
    for _ in range(170):
        z = rng.uniform(-9, 3.6)
        x = rng.uniform(-3.4, 3.4)
        for k in range(2):
            a = rng.uniform(0, 6.28)
            s._put("sphere", (x + .022 * math.cos(a), rng.uniform(.012, .05), z + .022 * math.sin(a)), (.009, .013, .009), (0, 0, 0), {"color": "#dfe8f6", "roughness": .1, "glow": .10, "opacity": .55})


if __name__ == "__main__":
    out = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).parent)
    out.mkdir(parents=True, exist_ok=True)
    scenes = (("shinjuku_rain", street()),
              ("shinjuku_closeup", street("ShinjukuCloseup", (1.0, 1.50, 1.5), (2.5, 2.05, -3.0), 40, (4.6, .7, 13.0))))
    scenes += (("tokyo_bay", bay()),)
    for name, sc in scenes:
        text = "// Generated by generate.py. Every line below is plain rndr-script.\n" + sc.dump("" if name == "tokyo_bay" else MATERIALS + ASSETS + CAR + PEOPLE)
        (out / f"{name}.gr").write_text(text)
        print(name, sc.n, "objects", len(text) // 1024, "KiB", len(sc.lights), "lights")
