#!/usr/bin/env python3
"""Offline renderer for the X-Hundred's photo-realistic UI assets.

Everything is procedural: height fields are shaded with a key light, a studio environment for
reflections, Fresnel, ambient occlusion and soft cast shadows. Run it after changing the art:

    python3 plugins/x_hundred/art/render.py

It writes PNGs at 2x (one logical UI point = 2 pixels) to plugins/x_hundred/assets/. Positions
match the constants in src/editor.rs (logical points); keep the two in step.
Needs numpy, scipy and Pillow.
"""

import math
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy import ndimage as ndi

S = 2  # pixels per logical point
W, H = 1280, 900  # logical window size
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
OUT = os.path.join(HERE, "..", "assets")
FONT_LABEL = os.path.join(ROOT, "crates/rage-ui/assets/fonts/Oswald.ttf")
FONT_SCRIPT = os.path.join(ROOT, "crates/rage-ui/assets/fonts/Pacifico-Regular.ttf")

# ---- Layout (logical points), mirrored in src/editor.rs ----
BODY = (34, 96, 1246, 884)
PANEL = (112, 114, 1168, 292)
GRILLE = (78, 322, 1202, 838)
KNOB_Y = PANEL[1] + 74
LABEL_Y = PANEL[3] - 21
TOG_Y = PANEL[3] - 42
SMALL_Y = PANEL[3] - 68
LED_Y = PANEL[1] + 24
X = dict(
    INPUT=150, RHYTHM=224, DRIVE=293, LEAD=362, MASTER=431, BASS=514, MID=584, TREBLE=654,
    PRESENCE=734, REVERB=814, EQ0=900, EQ_STEP=29, EQ_ASSIGN=1046, OPERATE=1104, POWER=1144,
)
BOXES = [(188, 470), (478, 690), (698, 770), (778, 850), (858, 1068)]
EQ_TOP, EQ_BOT = PANEL[1] + 26, PANEL[3] - 44
# Top of the FS44L footswitch on the rear view (below the speaker magnets).
FS_TOP = GRILLE[1] + 24 + 176 + 154
KNOB_D = 56

L = np.array([-0.42, -0.62, 0.66])
L = L / np.linalg.norm(L)
V = np.array([0.0, 0.0, 1.0])
HV = (L + V) / np.linalg.norm(L + V)


def srgb_to_lin(c):
    c = np.asarray(c, dtype=np.float32) / 255.0
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def lin_to_srgb8(x):
    x = np.clip(x, 0.0, 1.0)
    y = np.where(x <= 0.0031308, x * 12.92, 1.055 * np.power(x, 1 / 2.4) - 0.055)
    return (y * 255.0 + 0.5).astype(np.uint8)


def tonemap(x):
    # Gentle shoulder so speculars roll off instead of clipping hard.
    return x / (1.0 + 0.25 * x) * 1.25


def normals(h, strength=1.0):
    gy, gx = np.gradient(h)
    n = np.dstack([-gx * strength, -gy * strength, np.ones_like(h)])
    return n / np.linalg.norm(n, axis=2, keepdims=True)


def env(r):
    """Studio environment: a big softbox above-left, a strip light right, dim floor."""
    rx, ry, rz = r[..., 0], r[..., 1], r[..., 2]
    sky = np.clip(-ry * 1.3, 0, 1) ** 1.4 * 0.55
    box = np.exp(-((rx + 0.30) / 0.38) ** 2 - ((ry + 0.62) / 0.22) ** 2) * 3.0
    strip = np.exp(-((rx - 0.78) / 0.10) ** 2 - ((ry + 0.15) / 0.45) ** 2) * 1.2
    front = np.clip(rz, 0, 1) ** 6 * 0.25
    floor = np.clip(ry, 0, 1) * 0.04
    return 0.035 + sky + box + strip + front + floor


def shade(albedo, h, strength=1.0, spec=0.3, gloss=40.0, metal=0.0, tint=(1, 1, 1), ao=None, f0=0.04, emit=None):
    """Shade a height field. albedo: HxWx3 linear; metal/spec/gloss scalars or HxW arrays."""
    n = normals(h, strength)
    ndl = np.clip(n @ L, 0, 1)
    ndh = np.clip(n @ HV, 0, 1)
    # Reflection of the view vector.
    r = 2 * n[..., 2:3] * n - V
    e = env(r)
    nz = np.clip(n[..., 2], 0, 1)
    fres = f0 + (1 - f0) * (1 - nz) ** 5
    metal = np.asarray(metal, dtype=np.float32)
    if metal.ndim == 2:
        metal = metal[..., None]
    spec = np.asarray(spec, dtype=np.float32)
    if spec.ndim == 2:
        spec = spec[..., None]
    gloss = np.asarray(gloss, dtype=np.float32)
    s = (ndh ** gloss)[..., None] if gloss.ndim == 0 else (ndh ** gloss)[..., None]
    if ao is None:
        ao = np.ones(h.shape, dtype=np.float32)
    ao3 = ao[..., None]
    diffuse = albedo * (0.10 + 0.95 * ndl[..., None]) * ao3
    tint = np.asarray(tint, dtype=np.float32)
    metal_col = tint * e[..., None] * 0.55 * ao3 + tint * s * 2.5
    diel = diffuse + spec * (fres[..., None] * e[..., None] * 0.3 + s * 0.6) * ao3
    col = diel * (1 - metal) + metal_col * metal
    if emit is not None:
        col = col + emit
    return col


def ao_from(h, sigma, k):
    return np.clip(1.0 - np.clip(ndi.gaussian_filter(h, sigma) - h, 0, None) * k, 0.35, 1.0).astype(np.float32)


def rounded_rect_mask(w, h, rect, radius, ss=1):
    img = Image.new("L", (w * ss, h * ss), 0)
    d = ImageDraw.Draw(img)
    x0, y0, x1, y1 = [v * ss for v in rect]
    d.rounded_rectangle([x0, y0, x1 - 1, y1 - 1], radius=radius * ss, fill=255)
    if ss > 1:
        img = img.resize((w, h), Image.LANCZOS)
    return np.asarray(img, dtype=np.float32) / 255.0


def polygon_mask(w, h, pts, ss=2):
    img = Image.new("L", (w * ss, h * ss), 0)
    ImageDraw.Draw(img).polygon([(x * ss, y * ss) for x, y in pts], fill=255)
    return np.asarray(img.resize((w, h), Image.LANCZOS), dtype=np.float32) / 255.0


def bevel(mask, width):
    d = ndi.distance_transform_edt(mask > 0.5)
    t = np.clip(d / width, 0, 1)
    return np.sqrt(1 - (1 - t) ** 2)


def font(size, weight="SemiBold"):
    f = ImageFont.truetype(FONT_LABEL, int(round(size * S)))
    try:
        f.set_variation_by_name(weight)
    except Exception:
        pass
    return f


def text_mask(w, h, items):
    """items: (x, y, text, size, anchor, weight) in logical points; returns float mask."""
    img = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(img)
    for x, y, t, size, anchor, *rest in items:
        weight = rest[0] if rest else "SemiBold"
        d.text((x * S, y * S), t, font=font(size, weight), fill=255, anchor=anchor)
    return np.asarray(img, dtype=np.float32) / 255.0


def line_mask(w, h, lines, width):
    img = Image.new("L", (w * 2, h * 2), 0)
    d = ImageDraw.Draw(img)
    for (x0, y0), (x1, y1) in lines:
        d.line([(x0 * S * 2, y0 * S * 2), (x1 * S * 2, y1 * S * 2)], fill=255, width=int(width * S * 2))
    return np.asarray(img.resize((w, h), Image.LANCZOS), dtype=np.float32) / 255.0


def rect_outline_mask(w, h, rects, width, radius):
    img = Image.new("L", (w * 2, h * 2), 0)
    d = ImageDraw.Draw(img)
    for x0, y0, x1, y1 in rects:
        d.rounded_rectangle([x0 * S * 2, y0 * S * 2, x1 * S * 2, y1 * S * 2], radius=radius * S * 2,
                            outline=255, width=int(width * S * 2))
    return np.asarray(img.resize((w, h), Image.LANCZOS), dtype=np.float32) / 255.0


def tube(w, h, pts, radius):
    """Height field and mask of a tube following a polyline (pixel coords)."""
    img = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(img)
    d.line(pts, fill=255, width=1)
    centre = np.asarray(img) > 0
    dist = ndi.distance_transform_edt(~centre)
    t = np.clip(dist / radius, 0, 1)
    hh = np.sqrt(np.clip(1 - t * t, 0, 1)) * radius
    mask = np.clip(radius - dist + 0.5, 0, 1)
    return hh.astype(np.float32), mask.astype(np.float32)


def cast_shadow(mask, dx, dy, blur, strength):
    m = ndi.shift(mask, (dy, dx), order=1, mode="constant")
    return np.clip(ndi.gaussian_filter(m, blur) * strength, 0, 1)


def comp(dst, src, a):
    a = np.clip(a, 0, 1)[..., None]
    return dst * (1 - a) + src * a


# ------------------------------------------------------------------------------------------------
# Materials


def tolex_height(w, h, seed=1):
    rng = np.random.default_rng(seed)
    n = ndi.gaussian_filter(rng.standard_normal((h, w)).astype(np.float32), 1.3 * S / 2)
    n /= n.std() + 1e-6
    # Leather grain: soft pebbles split by fine creases.
    n2 = ndi.gaussian_filter(rng.standard_normal((h, w)).astype(np.float32), 2.6 * S / 2)
    n2 /= n2.std() + 1e-6
    creases = -np.exp(-(n2 / 0.22) ** 2)
    pebble = np.tanh(n * 1.2) * 0.35 + creases * 0.9
    big = ndi.gaussian_filter(rng.standard_normal((h, w)).astype(np.float32), 18 * S)
    big /= big.std() + 1e-6
    return (pebble + big * 0.3).astype(np.float32)


def weave_height(w, h, x0, y0, period):
    """Basket-weave grille cloth height (and a thread-colour map)."""
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    u = (xx - x0) / period
    v = (yy - y0) / period
    cu, cv = np.floor(u * 2), np.floor(v * 2)
    fu, fv = (u * 2) % 1.0, (v * 2) % 1.0
    horizontal = ((cu + cv) % 2) == 0
    along = np.where(horizontal, fu, fv)
    across = np.where(horizontal, fv, fu)
    strands = 3
    t = (across * strands) % 1.0
    idx = np.floor(across * strands)
    round_ = np.sin(t * math.pi) ** 0.8
    dip = np.sin(np.clip(along, 0, 1) * math.pi) ** 0.35
    hgt = round_ * (0.55 + 0.45 * dip)
    # Thread colour: a lighter fleck every other strand, like salt-and-pepper weave.
    fleck = ((idx + cu + cv) % 3 == 0).astype(np.float32)
    return hgt.astype(np.float32), fleck


# ------------------------------------------------------------------------------------------------
# Backgrounds


def cabinet(rear=False):
    w, h = W * S, H * S
    # Backdrop.
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    g = 0.075 - 0.035 * (yy / h)
    vign = np.exp(-(((xx - w / 2) / (w * 0.62)) ** 2 + ((yy - h * 0.42) / (h * 0.75)) ** 2))
    back = (g * (0.55 + 0.45 * vign))[..., None] * np.array([1.0, 1.0, 1.02], dtype=np.float32)
    img = np.repeat(back, 1, axis=2)

    body = rounded_rect_mask(w, h, [v * S for v in BODY], 20 * S)
    top = polygon_mask(w, h, [(64 * S, 62 * S), (1216 * S, 62 * S), (1242 * S, 104 * S), (38 * S, 104 * S)])
    # Contact shadow on the floor and drop shadow of the cabinet.
    img *= (1 - cast_shadow(np.maximum(body, top), 0, 14 * S, 18 * S, 0.75))[..., None]

    tol = tolex_height(w, h)
    # Top surface (faces up: catches more light).
    top_only = np.clip(top - body, 0, 1)
    top_col = shade(np.full((h, w, 3), 0.020, np.float32), tol * 0.5, strength=0.8, spec=0.22, gloss=16)
    top_col *= 1.5
    img = comp(img, top_col, top_only)

    # Front tolex with rounded edges.
    bev = bevel(body, 14 * S) * 14 * S
    hgt = bev + tol * 0.55
    front_col = shade(np.full((h, w, 3), 0.011, np.float32), hgt, strength=0.8, spec=0.22, gloss=18,
                      ao=ao_from(tol, 3, 0.25))
    img = comp(img, front_col, body)

    # Corners.
    for cx, flip in [(BODY[0] + 30, 1), (BODY[2] - 30, -1)]:
        r = (cx + 10 * flip - 13, 64 - 1, cx + 10 * flip + 13, 64 + 13)
        r = tuple(v * S for v in r)
        m = rounded_rect_mask(w, h, r, 4 * S, ss=2)
        img *= (1 - cast_shadow(m, 2, 4, 3, 0.6))[..., None]
        hh = bevel(m, 4 * S) * 6 * S
        col = shade(np.zeros((h, w, 3), np.float32), hh, metal=1.0, tint=(0.82, 0.82, 0.86), strength=1.0)
        img = comp(img, col, m)
        img = screw(img, (cx + 10 * flip) * S, 70 * S, 2.8 * S)

    # Handle: chrome end caps and a leather strap arch.
    cx = W / 2
    for x0 in [cx - 150, cx + 150 - 46]:
        r = tuple(v * S for v in (x0, 58, x0 + 46, 74))
        m = rounded_rect_mask(w, h, r, 3 * S, ss=2)
        img *= (1 - cast_shadow(m, 3, 6, 4, 0.6))[..., None]
        hh = bevel(m, 4 * S) * 7 * S
        col = shade(np.zeros((h, w, 3), np.float32), hh, metal=1.0, tint=(0.85, 0.85, 0.88))
        img = comp(img, col, m)
        for k in (0.28, 0.72):
            img = screw(img, (x0 + 46 * k) * S, 66 * S, 3 * S)
    pts = []
    a, b = (cx - 150 + 32) * S, (cx + 150 - 32) * S
    for i in range(81):
        t = i / 80
        pts.append((a + (b - a) * t, (64 - 46 * math.sin(math.pi * t) ** 0.7) * S))
    th, tm = tube(w, h, pts, 6.5 * S)
    img *= (1 - cast_shadow(tm, 6, 16, 8, 0.45))[..., None]
    leather = shade(np.full((h, w, 3), 0.022, np.float32), th + tol * 0.4, strength=0.9, spec=0.45, gloss=26)
    img = comp(img, leather, tm)
    return img, tol


def screw(img, x, y, r):
    h, w = img.shape[:2]
    y0, y1, x0, x1 = int(y - r * 2), int(y + r * 2), int(x - r * 2), int(x + r * 2)
    yy, xx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
    d = np.sqrt((xx - x) ** 2 + (yy - y) ** 2)
    m = np.clip(r - d + 0.5, 0, 1)
    hh = np.sqrt(np.clip(1 - (d / r) ** 2, 0, 1)) * r * 0.5
    # Phillips slot.
    slot = (np.minimum(np.abs(xx - x), np.abs(yy - y)) < r * 0.13) & (d < r * 0.7)
    hh = hh - slot * r * 0.4
    col = shade(np.zeros((y1 - y0, x1 - x0, 3), np.float32), hh, metal=1.0, tint=(0.8, 0.8, 0.84))
    img[y0:y1, x0:x1] = comp(img[y0:y1, x0:x1], col, m)
    return img


def jack(img, x, y, r):
    """1/4 inch socket with a hex nut, pixel coords."""
    hgt_full = 3 * r
    y0, y1, x0, x1 = int(y - hgt_full), int(y + hgt_full), int(x - hgt_full), int(x + hgt_full)
    yy, xx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
    ang = np.arctan2(yy - y, xx - x)
    d = np.sqrt((xx - x) ** 2 + (yy - y) ** 2)
    hexr = r / np.cos(((ang + math.pi / 6) % (math.pi / 3)) - math.pi / 6)
    nut = np.clip(hexr - d + 0.5, 0, 1)
    hh = nut * 5.0 + np.clip(r * 0.75 - d, 0, None) * 0.6
    hole = np.clip(r * 0.38 - d + 0.5, 0, 1)
    hh = hh - hole * 6
    shadow = cast_shadow(nut, 2, 4, 3, 0.65)
    img[y0:y1, x0:x1] *= (1 - shadow)[..., None]
    col = shade(np.zeros((y1 - y0, x1 - x0, 3), np.float32), hh, metal=1.0, tint=(0.78, 0.78, 0.8), strength=0.9)
    col = col * (1 - hole[..., None] * 0.97)
    img[y0:y1, x0:x1] = comp(img[y0:y1, x0:x1], col, nut)
    return img


def front():
    img, tol = cabinet()
    w, h = W * S, H * S
    silk = srgb_to_lin([232, 230, 224])
    outline_col = srgb_to_lin([128, 128, 132])

    # ---- Control panel, sunk into the tolex ----
    pr = [v * S for v in PANEL]
    lip = rounded_rect_mask(w, h, [pr[0] - 4 * S, pr[1] - 4 * S, pr[2] + 4 * S, pr[3] + 4 * S], 5 * S, ss=2)
    img = comp(img, np.full((h, w, 3), 0.004, np.float32), lip)
    pm = rounded_rect_mask(w, h, pr, 3 * S, ss=2)
    rng = np.random.default_rng(5)
    grain = ndi.gaussian_filter(rng.standard_normal((h, w)).astype(np.float32), 0.7) * 0.25
    ph = bevel(pm, 2 * S) * 2 * S + grain
    # Recess shadow along the top and left inner edges.
    inner_shadow = 1 - cast_shadow(1 - pm, 3 * S, 5 * S, 4 * S, 0.8) * pm
    alb = np.full((h, w, 3), 0.014, np.float32)

    # Silk screen.
    items = []
    lab = 12
    items.append((X["INPUT"], LABEL_Y, "INPUT", lab, "mm"))
    for k, t in [("RHYTHM", "RHYTHM"), ("DRIVE", "DRIVE"), ("LEAD", "LEAD"), ("MASTER", "MASTER")]:
        items.append((X[k] - 6, LABEL_Y, t, lab, "mm"))
    for k, t in [("RHYTHM", "BRIGHT"), ("DRIVE", "GAIN"), ("LEAD", "LEAD"), ("MASTER", "FS BOOST")]:
        items.append((X[k] + 30, SMALL_Y, t, 8.5, "mm"))
    for k, t in [("BASS", "BASS"), ("MID", "MID"), ("TREBLE", "TREBLE"), ("PRESENCE", "PRESENCE"), ("REVERB", "REVERB")]:
        items.append((X[k], LABEL_Y, t, lab, "mm"))
    for i, t in enumerate(["80", "240", "750", "2.2K", "5K"]):
        items.append((X["EQ0"] + X["EQ_STEP"] * i, LABEL_Y, t, 11, "mm"))
    eq_left = X["EQ0"] - 18
    eq_right = X["EQ0"] + 4 * X["EQ_STEP"] + 18
    for i, t in [(0, "+18"), (3, "0"), (6, "-18")]:
        y = EQ_TOP + (EQ_BOT - EQ_TOP) * i / 6
        items.append((eq_left - 4, y, t, 9, "rm"))
    items.append((X["EQ_ASSIGN"], KNOB_Y - 30, "ON", 9, "mm"))
    items.append((X["EQ_ASSIGN"], KNOB_Y + 30, "OFF", 9, "mm"))
    ty = KNOB_Y - 10
    items += [(X["OPERATE"], ty - 34, "OPERATE", 10.5, "mm"), (X["OPERATE"], ty + 34, "STANDBY", 10.5, "mm"),
              (X["POWER"], ty - 34, "I", 11, "mm"), (X["POWER"], ty + 34, "POWER", 10.5, "mm")]
    bx = (X["OPERATE"] + X["POWER"]) / 2
    items += [(bx, PANEL[3] - 30, "X-HUNDRED", 17, "mm", "Bold"), (bx, PANEL[3] - 15, "SERIES IV", 10, "mm")]
    tm = text_mask(w, h, items)

    lines = []
    for i in range(7):
        y = EQ_TOP + (EQ_BOT - EQ_TOP) * i / 6
        lines.append(((eq_left, y), (eq_right, y)))
    led_y = LED_Y
    lines += [((X["DRIVE"], led_y + 9), (X["DRIVE"], led_y)), ((X["DRIVE"], led_y), (X["LEAD"], led_y)),
              ((X["LEAD"], led_y), (X["LEAD"], led_y + 9))]
    lm = line_mask(w, h, lines, 1.1)
    boxes = rect_outline_mask(w, h, [(a, PANEL[1] + 8, b, PANEL[3] - 8) for a, b in BOXES], 1.2, 5)

    # Index triangles above each knob.
    tri = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(tri)
    for k in ["RHYTHM", "DRIVE", "LEAD", "MASTER", "BASS", "MID", "TREBLE", "PRESENCE", "REVERB"]:
        x, y = X[k] * S, (KNOB_Y - KNOB_D / 2 - 5) * S
        d.polygon([(x - 2.8 * S, y - 3.2 * S), (x + 2.8 * S, y - 3.2 * S), (x, y + 1.6 * S)], fill=255)
    trim = np.asarray(tri, dtype=np.float32) / 255.0

    paint = np.clip(tm + lm + trim, 0, 1)
    alb = comp(alb, np.broadcast_to(silk, alb.shape).astype(np.float32), paint)
    alb = comp(alb, np.broadcast_to(outline_col * 0.6, alb.shape).astype(np.float32), boxes)
    # EQ slots: dark cuts in the panel.
    slots = np.zeros((h, w), np.float32)
    for i in range(5):
        x = X["EQ0"] + X["EQ_STEP"] * i
        r = [(x - 2.6) * S, (EQ_TOP - 3) * S, (x + 2.6) * S, (EQ_BOT + 3) * S]
        slots = np.maximum(slots, rounded_rect_mask(w, h, r, 2 * S, ss=2))
    ph = ph - slots * 4 * S
    alb = comp(alb, np.zeros_like(alb), slots * 0.9)
    # LED bezels.
    bez = np.zeros((h, w), np.float32)
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    for lx in [X["RHYTHM"], (X["DRIVE"] + X["LEAD"]) / 2, X["MASTER"]]:
        dd = np.sqrt((xx - lx * S) ** 2 + (yy - led_y * S) ** 2)
        ring = np.clip(7.5 * S - dd, 0, 1) * np.clip(dd - 5.5 * S, 0, 1)
        bez = np.maximum(bez, ring)
        ph = ph + np.clip(1 - dd / (7.5 * S), 0, 1) * 3 * S * (dd < 7.5 * S)
    alb = comp(alb, np.full_like(alb, 0.03), bez)

    panel_col = shade(alb, ph, strength=1.0, spec=np.clip(0.12 + paint * 0.1, 0, 1), gloss=30) * inner_shadow[..., None]
    img = comp(img, panel_col, pm)
    img = jack(img, X["INPUT"] * S, (KNOB_Y + 6) * S, 13 * S)

    # ---- Grille ----
    gr = [v * S for v in GRILLE]
    gm = rounded_rect_mask(w, h, gr, 6 * S, ss=2)
    wh, fleck = weave_height(w, h, gr[0], gr[1], 10 * S)
    galb = (0.010 + fleck * 0.035)[..., None] * np.array([1, 1, 1.03], np.float32)
    # Speakers behind the cloth, lit through the weave: a real 3D cone (surround roll, conical
    # cone, dust-cap dome) shaded by the key light, so the upper-left of each cone catches light
    # and the lower-right of the surround and under the dust cap fall into shadow, as in the photo.
    spk_h = np.zeros((h, w), np.float32)
    for kx in (0.29, 0.71):
        cx = gr[0] + (gr[2] - gr[0]) * kx
        cy = (gr[1] + gr[3]) / 2 + 6 * S
        rr = (gr[3] - gr[1]) * 0.40
        spk_h += speaker_height(xx, yy, cx, cy, rr)
    behind = shade(np.full((h, w, 3), 0.065, np.float32), spk_h, strength=1.0, spec=0.08, gloss=10)
    gcol = shade(galb, wh * 1.2 * S / 2, strength=0.6, spec=0.15, gloss=14, ao=np.clip(0.45 + wh, 0, 1))
    # Light through the gaps of the weave (low points of the height map).
    trans = np.clip(1.0 - wh * 1.25, 0, 1) ** 1.5
    gcol = gcol * (1 - 0.6 * trans[..., None]) + behind * (1.15 * trans[..., None])
    # Recessed behind the frame: shadow along the top and left.
    gcol *= (1 - cast_shadow(1 - gm, 4 * S, 7 * S, 6 * S, 0.85) * gm)[..., None]
    img = comp(img, np.full((h, w, 3), 0.003, np.float32), rounded_rect_mask(w, h, [gr[0] - 3 * S, gr[1] - 3 * S, gr[2] + 3 * S, gr[3] + 3 * S], 8 * S, ss=2))
    img = comp(img, gcol, gm)

    # Piping.
    pr2 = [gr[0] + 6 * S, gr[1] + 6 * S, gr[2] - 6 * S, gr[3] - 6 * S]
    outer = rounded_rect_mask(w, h, [pr2[0] - 2.2 * S, pr2[1] - 2.2 * S, pr2[2] + 2.2 * S, pr2[3] + 2.2 * S], 12 * S, ss=2)
    inner = rounded_rect_mask(w, h, [pr2[0] + 2.2 * S, pr2[1] + 2.2 * S, pr2[2] - 2.2 * S, pr2[3] - 2.2 * S], 8 * S, ss=2)
    pipe = np.clip(outer - inner, 0, 1)
    pd = np.minimum(ndi.distance_transform_edt(pipe > 0.5), 2.2 * S) / (2.2 * S)
    ph2 = np.sqrt(np.clip(1 - (1 - pd) ** 2, 0, 1)) * 3 * S
    img *= (1 - cast_shadow(pipe, 2, 4, 3, 0.55))[..., None]
    pcol = shade(np.broadcast_to(srgb_to_lin([214, 208, 190]) * 0.85, (h, w, 3)).astype(np.float32), ph2, strength=1.0, spec=0.35, gloss=30)
    img = comp(img, pcol, pipe)

    # Chrome script badge.
    img = badge(img, (GRILLE[2] - 44) * S, (GRILLE[3] - 26) * S, "X-Hundred", 46)
    # Warm tube glow behind the grille top (baked faintly).
    glow = np.exp(-(((xx - w / 2) / (420 * S)) ** 2 + ((yy - (GRILLE[1] + 4) * S) / (60 * S)) ** 2))
    img += (glow * gm * 0.0)[..., None] * np.array([1.0, 0.45, 0.15], np.float32)
    return img


def speaker_back(img, xx, yy, cx, cy, rr, right_side):
    """Back of a 12-inch speaker: stamped steel basket, paper cone, spider, ferrite magnet."""
    h_, w_ = img.shape[:2]
    pad = int(rr * 1.12)
    y0, y1 = max(int(cy - pad), 0), min(int(cy + pad), h_)
    x0, x1 = max(int(cx - pad), 0), min(int(cx + pad), w_)
    X = xx[y0:y1, x0:x1] - cx
    Y = yy[y0:y1, x0:x1] - cy
    d = np.sqrt(X * X + Y * Y) / rr
    ang = np.arctan2(Y, X)
    sub = img[y0:y1, x0:x1].copy()
    hh = np.zeros(d.shape, np.float32)

    # Paper cone back: rises towards the centre (towards us), with faint radial fibres.
    cone = (d < 0.97).astype(np.float32)
    fib = ndi.gaussian_filter(np.random.default_rng(3).standard_normal(d.shape).astype(np.float32), (2, 2))
    radial = np.sin(ang * 90) * 0.15
    hh += cone * ((0.97 - np.clip(d, 0.3, 0.97)) * rr * 0.30 + (fib * 0.3 + radial) * cone)
    alb = np.broadcast_to(srgb_to_lin([34, 30, 27]), sub.shape).astype(np.float32) * (1 + 0.15 * fib[..., None])
    # Spider: corrugated tan fabric ring around the voice coil.
    spider = ((d > 0.30) & (d < 0.47)).astype(np.float32)
    hh = np.where(spider > 0, rr * 0.20 + np.sin((d - 0.30) / 0.17 * math.pi * 7) * rr * 0.006, hh)
    alb = comp(alb, np.broadcast_to(srgb_to_lin([150, 128, 88]) * 0.7, alb.shape).astype(np.float32), spider)

    # Stamped steel basket: rim flange plus four tapered arms, dark hammertone grey.
    metal = np.zeros(d.shape, np.float32)
    rim = ((d > 0.93) & (d < 1.05)).astype(np.float32)
    arms = np.zeros(d.shape, np.float32)
    for k in range(4):
        a = math.pi / 4 + k * math.pi / 2
        da = np.angle(np.exp(1j * (ang - a)))
        half = 0.035 + 0.07 * np.clip(d, 0, 1)  # wider at the rim
        across = np.abs(da) * np.clip(d, 0.05, None) / half
        arm = np.clip(1.0 - across, 0, 1) * ((d > 0.44) & (d < 0.98))
        arms = np.maximum(arms, (arm > 0).astype(np.float32))
        # Stamped rib along each arm.
        hh = np.where(arm > 0, rr * 0.30 * (1 - np.clip(d, 0.44, 1.0)) + rr * 0.06 + arm ** 0.5 * rr * 0.018, hh)
    hh = np.where(rim > 0, rr * 0.04 + np.sin((d - 0.93) / 0.12 * math.pi) * rr * 0.012, hh)
    basket = np.maximum(rim, arms)
    hammer = ndi.gaussian_filter(np.random.default_rng(8).standard_normal(d.shape).astype(np.float32), 1.6) * 0.5
    hh = hh + basket * hammer
    alb = comp(alb, np.broadcast_to(srgb_to_lin([46, 47, 50]) * 0.6, alb.shape).astype(np.float32), basket)
    metal = np.maximum(metal, basket * 0.3)
    # Mounting bolts on the rim.
    for k in range(8):
        a = math.pi / 8 + k * math.pi / 4
        bx, by = math.cos(a) * rr * 0.99, math.sin(a) * rr * 0.99
        bd = np.sqrt((X - bx) ** 2 + (Y - by) ** 2) / (rr * 0.035)
        bolt = np.clip(1.0 - bd, 0, 1) > 0
        hh = np.where(bolt, rr * 0.07 + np.sqrt(np.clip(1 - bd ** 2, 0, 1)) * rr * 0.02, hh)
        metal = np.where(bolt, 1.0, metal)

    # Ferrite magnet stack: steel back plate, black ferrite ring, steel top plate, pole vent.
    plate = d < 0.44
    ferr = d < 0.41
    top = d < 0.33
    vent = d < 0.045
    hh = np.where(plate, rr * 0.34, hh)
    hh = np.where(ferr, rr * 0.36 + np.sqrt(np.clip(1 - (d / 0.41) ** 2, 0, 1)) * rr * 0.03, hh)
    hh = np.where(top, rr * 0.42, hh)
    hh = np.where(vent, rr * 0.36, hh)
    edge = ndi.gaussian_filter(hh, 1.2)
    ferrite_col = np.broadcast_to(srgb_to_lin([22, 22, 24]), alb.shape).astype(np.float32)
    alb = comp(alb, ferrite_col, (ferr & ~top).astype(np.float32))
    metal = np.where(plate & ~ferr, 0.95, metal)
    metal = np.where(top, 0.95, metal)
    metal = np.where(ferr & ~top, 0.15, metal)
    alb = np.where(vent[..., None], 0.002, alb)
    metal = np.where(vent, 0.0, metal)
    # Round label on the top plate.
    lab = (d > 0.075) & (d < 0.2)
    alb = np.where(lab[..., None], srgb_to_lin([176, 166, 140]) * 0.45, alb)
    metal = np.where(lab, 0.0, metal)
    col = shade(alb.astype(np.float32), edge, strength=0.9, spec=0.25, gloss=30, metal=metal,
                tint=(0.40, 0.41, 0.43))
    # Label text.
    m = Image.new("L", (x1 - x0, y1 - y0), 0)
    dr = ImageDraw.Draw(m)
    lx, ly = cx - x0, cy - y0
    dr.text((lx, ly - rr * 0.12), "POWERG", font=font(7.5, "Bold"), fill=255, anchor="mm")
    dr.text((lx, ly + rr * 0.12), "8 OHM  75 W", font=font(6, "SemiBold"), fill=255, anchor="mm")
    tm = np.asarray(m, dtype=np.float32) / 255.0 * lab
    col = comp(col, np.full_like(col, 0.02), tm)

    # Speaker terminals and red / black leads heading up into the cabinet.
    tx = 0.82 if right_side else -0.82
    for k, (wc, off) in enumerate([([150, 20, 16], -0.06), ([16, 16, 18], 0.06)]):
        px, py = cx + tx * rr * 0.98, cy + (-0.30 + off) * rr
        pts = []
        for i in range(41):
            t = i / 40
            pts.append((px - x0 + (0 - tx * 0.12 * rr) * t * (1 - t) * 4, py - y0 - t * rr * 0.75 + math.sin(t * 3) * rr * 0.04))
        th, tmask = tube(x1 - x0, y1 - y0, pts, 3.2 * S)
        col *= (1 - cast_shadow(tmask, 3, 5, 3, 0.5))[..., None]
        wire = shade(np.broadcast_to(srgb_to_lin(wc) * 0.8, col.shape).astype(np.float32), th, strength=1.0, spec=0.6, gloss=40)
        col = comp(col, wire, tmask)
        tdd = np.sqrt((X - (px - cx)) ** 2 + (Y - (py - cy)) ** 2) / (rr * 0.03)
        term = np.clip(1.0 - tdd, 0, 1) > 0
        tcol = shade(np.zeros_like(col), np.sqrt(np.clip(1 - tdd ** 2, 0, 1)) * rr * 0.03, metal=1.0, tint=(0.8, 0.7, 0.45))
        col = comp(col, tcol, term.astype(np.float32))

    # Soft contact shadow of the whole speaker on the baffle.
    body = (d < 1.05).astype(np.float32)
    sub *= (1 - cast_shadow(body, 6 * S, 10 * S, 10 * S, 0.6))[..., None]
    sub = comp(sub, col, np.clip((1.05 - d) * rr * 0.5, 0, 1))
    # Self shadow of the magnet onto the cone (lower right).
    sub *= (1 - cast_shadow(plate.astype(np.float32), 10 * S, 16 * S, 10 * S, 0.55) * (d >= 0.44))[..., None]
    img[y0:y1, x0:x1] = sub
    return img


def speaker_height(xx, yy, cx, cy, rr):
    """Height field of a 12-inch speaker seen from the front (pixels; 0 = baffle)."""
    d = np.sqrt((xx - cx) ** 2 + (yy - cy) ** 2) / rr
    depth = rr * 0.28
    h = np.zeros_like(d)
    # Frame lip and gasket.
    lip = (d >= 1.0) & (d < 1.06)
    h = np.where(lip, rr * 0.02 * np.sin((d - 1.0) / 0.06 * math.pi), h)
    # Surround roll.
    sur = (d >= 0.86) & (d < 1.0)
    h = np.where(sur, rr * 0.035 * np.sin((d - 0.86) / 0.14 * math.pi), h)
    # Cone: falls towards the centre, slightly curved.
    cone = (d >= 0.17) & (d < 0.86)
    t = (0.86 - d) / (0.86 - 0.17)
    h = np.where(cone, -depth * t ** 0.85, h)
    # Dust cap dome.
    cap = d < 0.17
    h = np.where(cap, -depth + rr * 0.07 * np.sqrt(np.clip(1 - (d / 0.17) ** 2, 0, 1)), h)
    h = np.where(d >= 1.06, 0.0, h)
    return ndi.gaussian_filter(h.astype(np.float32), 1.5)


def badge(img, x_right, y_bottom, text, size):
    h, w = img.shape[:2]
    f = ImageFont.truetype(FONT_SCRIPT, int(size * S))
    m = Image.new("L", (w, h), 0)
    ImageDraw.Draw(m).text((x_right, y_bottom), text, font=f, fill=255, anchor="rd")
    mask = np.asarray(m, dtype=np.float32) / 255.0
    ys, xs = np.nonzero(mask > 0)
    y0, y1, x0, x1 = ys.min() - 40, ys.max() + 40, xs.min() - 40, xs.max() + 40
    sub = mask[y0:y1, x0:x1]
    hh = ndi.gaussian_filter(sub, 2.2 * S) * 10 * S
    sh = cast_shadow(sub, 3 * S, 5 * S, 3 * S, 0.8)
    img[y0:y1, x0:x1] *= (1 - sh)[..., None]
    col = shade(np.zeros(sub.shape + (3,), np.float32), hh, strength=1.0, metal=1.0, tint=(0.9, 0.9, 0.93))
    img[y0:y1, x0:x1] = comp(img[y0:y1, x0:x1], col, sub)
    return img


def rear():
    img, tol = cabinet(rear=True)
    w, h = W * S, H * S
    silk = srgb_to_lin([232, 230, 224])
    pr = [v * S for v in PANEL]
    pm = rounded_rect_mask(w, h, pr, 3 * S, ss=2)
    img = comp(img, np.full((h, w, 3), 0.004, np.float32), rounded_rect_mask(w, h, [pr[0] - 4 * S, pr[1] - 4 * S, pr[2] + 4 * S, pr[3] + 4 * S], 5 * S, ss=2))
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    rng = np.random.default_rng(9)
    brushed = ndi.gaussian_filter(rng.standard_normal((h, w)).astype(np.float32), (0.4, 40)) * 0.6
    ph = bevel(pm, 2 * S) * 2 * S + brushed
    alb = np.full((h, w, 3), 0.030, np.float32)
    mid_y = PANEL[1] + 70
    label_y = PANEL[3] - 28
    items = []
    cx = PANEL[0] + 66
    jacks = []
    for t1, t2 in [("SPEAKER", "OUTPUTS"), ("LINE", "OUT"), ("EFFECTS", "SEND"), ("EFFECTS", "RETURN")]:
        items += [(cx, label_y, t1, 9.5, "mm"), (cx, label_y + 13, t2, 9.5, "mm")]
        jacks.append((t1, cx))
        cx += 74
    sx = PANEL[0] + 410
    legends = [(["4 OHM", "8 OHM", "16 OHM"], "SPEAKER OHMS"), (["100 W", "50 W", "25 W"], "RMS POWER"), (["6L6", "EL34"], "POWER TUBE BIAS")]
    for i, (labels, title) in enumerate(legends):
        x = sx + 150 * i
        for k, l in enumerate(labels):
            y = mid_y - 20 + 20 * k if len(labels) == 3 else mid_y - 18 + 36 * k
            items.append((x + 22, y, l, 10, "lm"))
        items.append((x + 14, label_y + 6, title, 10.5, "mm"))
    fx = PANEL[2] - 150
    items += [(fx - 40, label_y + 6, "FS44L", 10.5, "mm"), (fx + 50, label_y + 6, "FS22", 10.5, "mm")]
    tm = text_mask(w, h, items)
    boxes = rect_outline_mask(w, h, [(PANEL[0] + 28, PANEL[1] + 10, PANEL[0] + 330, PANEL[3] - 10),
                                     (sx - 50, PANEL[1] + 10, sx + 400, PANEL[3] - 10),
                                     (fx - 90, PANEL[1] + 10, PANEL[2] - 28, PANEL[3] - 10)], 1.2, 5)
    alb = comp(alb, np.broadcast_to(silk * 0.8, alb.shape).astype(np.float32), tm)
    alb = comp(alb, np.broadcast_to(srgb_to_lin([128, 128, 132]) * 0.6, alb.shape).astype(np.float32), boxes)
    pcol = shade(alb, ph, strength=1.0, spec=0.35, gloss=24)
    img = comp(img, pcol, pm)
    for c in [(PANEL[0] + 12, PANEL[1] + 12), (PANEL[2] - 12, PANEL[1] + 12), (PANEL[0] + 12, PANEL[3] - 12), (PANEL[2] - 12, PANEL[3] - 12)]:
        img = screw(img, c[0] * S, c[1] * S, 4 * S)
    for t1, cx in jacks:
        if t1 == "LINE":
            img = socket(img, cx * S, mid_y * S, 16 * S, pins=3)
        else:
            img = jack(img, cx * S, (mid_y - 14) * S, 10 * S)
            if t1 == "SPEAKER":
                img = jack(img, cx * S, (mid_y + 18) * S, 10 * S)
    img = socket(img, (fx - 40) * S, mid_y * S, 14 * S, pins=5)
    img = jack(img, (fx + 50) * S, mid_y * S, 10 * S)

    # Open back: the inside of the cabinet with the backs of the two speakers.
    gr = [v * S for v in GRILLE]
    gm = rounded_rect_mask(w, h, gr, 8 * S, ss=2)
    rng2 = np.random.default_rng(21)
    # Baffle board, painted black, lit dimmer towards the bottom.
    cav = np.full((h, w, 3), 0.010, np.float32)
    cav *= (0.55 + 0.45 * (1 - (yy - gr[1]) / (gr[3] - gr[1])))[..., None]
    board = ndi.gaussian_filter(rng2.standard_normal((h, w)).astype(np.float32), (1.0, 12.0)) * 0.6
    ccol = shade(cav, board, strength=0.5, spec=0.05, gloss=10)
    for kx in (0.29, 0.71):
        cx = gr[0] + (gr[2] - gr[0]) * kx
        cy = (gr[1] + gr[3]) / 2 + 6 * S
        rr = (gr[3] - gr[1]) * 0.40
        ccol = speaker_back(ccol, xx, yy, cx, cy, rr, right_side=kx > 0.5)
    ccol *= (1 - cast_shadow(1 - gm, 5 * S, 9 * S, 10 * S, 0.9) * gm)[..., None]
    img = comp(img, ccol, gm)

    # Footswitch box (buttons are sprites; the LOOP button is baked, unused).
    fs = (W / 2 - 260, FS_TOP, W / 2 + 260, FS_TOP + 150)
    fr = [v * S for v in fs]
    fm = rounded_rect_mask(w, h, fr, 14 * S, ss=2)
    img *= (1 - cast_shadow(fm, 4 * S, 10 * S, 10 * S, 0.8))[..., None]
    fh = bevel(fm, 8 * S) * 8 * S + ndi.gaussian_filter(rng.standard_normal((h, w)).astype(np.float32), 0.8) * 0.4
    falb = np.full((h, w, 3), 0.02, np.float32)
    fitems = [(fs[0] + 18, fs[1] + 16, "FS44L", 12, "lm"), (fs[2] - 18, fs[1] + 16, "MAP TO MIDI IN YOUR DAW", 9.5, "rm")]
    for i, t in enumerate(["CHANNEL", "REVERB", "LOOP", "BOOST / MUTE"]):
        fitems.append((fs[0] + 80 + 120 * i, fs[3] - 16, t, 10.5, "mm"))
    falb = comp(falb, np.broadcast_to(silk * 0.8, falb.shape).astype(np.float32), text_mask(w, h, fitems))
    fcol = shade(falb, fh, strength=1.0, spec=0.3, gloss=28)
    img = comp(img, fcol, fm)
    return img


def socket(img, x, y, r, pins):
    y0, y1, x0, x1 = int(y - 2 * r), int(y + 2 * r), int(x - 2 * r), int(x + 2 * r)
    yy, xx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
    d = np.sqrt((xx - x) ** 2 + (yy - y) ** 2)
    m = np.clip(r - d + 0.5, 0, 1)
    hh = np.sqrt(np.clip(1 - (d / r) ** 2, 0, 1)) * r * 0.3 - (d < r * 0.68) * r * 0.4
    img[y0:y1, x0:x1] *= (1 - cast_shadow(m, 2, 4, 3, 0.6))[..., None]
    col = shade(np.zeros((y1 - y0, x1 - x0, 3), np.float32), hh, metal=1.0, tint=(0.78, 0.78, 0.8))
    hole = (d < r * 0.68).astype(np.float32)
    col = comp(col, np.full_like(col, 0.006), hole)
    for i in range(pins):
        a = math.pi * (1 + i / max(pins - 1, 1)) if pins == 5 else [-2.4, -0.7, 1.6][i]
        px, py = x + math.cos(a) * r * 0.36, y + math.sin(a) * r * 0.36
        pm = np.clip(r * 0.09 - np.sqrt((xx - px) ** 2 + (yy - py) ** 2) + 0.5, 0, 1)
        col = comp(col, np.broadcast_to(np.array([0.45, 0.33, 0.1], np.float32), col.shape), pm)
    img[y0:y1, x0:x1] = comp(img[y0:y1, x0:x1], col, m)
    return img


# ------------------------------------------------------------------------------------------------
# Sprites (RGBA, premultiplied later by egui; we write straight alpha)


def rgba(col, alpha, shadow):
    """Composite an object (col, alpha) over its soft shadow into straight-alpha RGBA."""
    a_obj = np.clip(alpha, 0, 1)
    a_sh = np.clip(shadow, 0, 1) * (1 - a_obj)
    a = a_obj + a_sh
    rgb = col * (a_obj / np.maximum(a, 1e-6))[..., None]
    out = np.dstack([lin_to_srgb8(tonemap(rgb)), (a * 255 + 0.5).astype(np.uint8)])
    return out


def knob_frame(norm, size):
    """One frame of the numbered skirt knob; size in pixels, knob diameter KNOB_D * S."""
    R = KNOB_D * S / 2
    c = size / 2
    yy, xx = np.mgrid[0:size, 0:size].astype(np.float32)
    dx, dy = xx - c, yy - c
    d = np.sqrt(dx * dx + dy * dy)
    skirt = np.clip(R - d + 0.5, 0, 1)
    # Skirt: shallow cone with a rounded rim.
    rim = np.clip((R - d) / (3.0 * S), 0, 1)
    hh = (np.sqrt(1 - (1 - rim) ** 2) * 3 * S + (1 - d / R) * 7 * S) * (d < R)
    # Numbers printed on the skirt, turning with the knob.
    img = Image.new("L", (size, size), 0)
    fnt = font(KNOB_D * 0.155, "SemiBold")
    sweep = 300.0
    for k in range(11):
        a = (norm - k / 10.0) * sweep  # degrees clockwise from the top
        rad = math.radians(a)
        px = c + math.sin(rad) * R * 0.78
        py = c - math.cos(rad) * R * 0.78
        g = Image.new("L", (40 * S, 40 * S), 0)
        ImageDraw.Draw(g).text((20 * S, 20 * S), str(k), font=fnt, fill=255, anchor="mm")
        g = g.rotate(-a, resample=Image.BICUBIC)
        img.paste(255, (int(px - 20 * S), int(py - 20 * S)), g)
    nums = np.asarray(img, dtype=np.float32) / 255.0 * (d < R * 0.95)
    # Index line on the skirt edge between 10 and 0 is not printed; real knobs have none.
    alb = np.full((size, size, 3), 0.016, np.float32)
    alb = comp(alb, np.broadcast_to(srgb_to_lin([236, 234, 226]) * 0.85, alb.shape).astype(np.float32), nums)
    # Polished metal cap: low dome with fine machining rings.
    cr = R * 0.53
    cap = np.clip(cr - d + 0.5, 0, 1)
    dome = np.sqrt(np.clip(1 - (d / cr) ** 2, 0, 1))
    hh = hh + cap * (6 * S + dome * 5 * S + np.sin(d * 1.1) * 0.025 * S)
    metal = cap
    col = shade(alb, hh, strength=1.0, spec=np.clip(0.55 - nums * 0.3, 0, 1), gloss=60, metal=metal,
                tint=(0.92, 0.92, 0.95), f0=0.05)
    alpha = np.maximum(skirt, cap)
    sh = cast_shadow(alpha, 4 * S, 6 * S, 4.5 * S, 0.75)
    return rgba(col, alpha, sh)


def knob_sheet(frames=128, cols=16):
    size = 76 * S
    rows = (frames + cols - 1) // cols
    sheet = np.zeros((rows * size, cols * size, 4), np.uint8)
    for i in range(frames):
        f = knob_frame(i / (frames - 1), size)
        r, cidx = divmod(i, cols)
        sheet[r * size:(r + 1) * size, cidx * size:(cidx + 1) * size] = f
        if i % 16 == 0:
            print(f"  knob frame {i}/{frames}", file=sys.stderr)
    return sheet


def toggle_frame(pos):
    """Chrome bat toggle; pos -1 = up, 0 = centre, 1 = down. Logical size 32 x 56."""
    w, h = 32 * S, 56 * S
    c = np.array([w / 2, h / 2])
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    dx, dy = xx - c[0], yy - c[1]
    d = np.sqrt(dx * dx + dy * dy)
    ang = np.arctan2(dy, dx)
    hexr = 9 * S / np.cos(((ang + math.pi / 6) % (math.pi / 3)) - math.pi / 6)
    nut = np.clip(hexr - d + 0.5, 0, 1)
    hh = nut * 3 * S
    bush = np.clip(6.2 * S - d + 0.5, 0, 1)
    hh = hh + bush * (2 * S + np.sqrt(np.clip(1 - (d / (6.2 * S)) ** 2, 0, 1)) * 2 * S)
    alpha = np.maximum(nut, bush)
    if pos != 0:
        length = 18 * S
        t = np.clip(-dy * pos / length if pos < 0 else dy / length, 0, 1) if False else np.clip((dy * pos) / length, 0, 1)
        within = ((dy * pos) >= -2 * S) & ((dy * pos) <= length)
        half = (2.6 - 0.8 * t) * S
        across = np.abs(dx) / half
        bat = np.clip(half - np.abs(dx) + 0.5, 0, 1) * within
        bh = (8 * S + t * 4 * S) + np.sqrt(np.clip(1 - across ** 2, 0, 1)) * half
        hh = np.where(bat > 0.5, np.maximum(hh, bh), hh)
        alpha = np.maximum(alpha, bat)
        tip = c + np.array([0, pos * length])
        td = np.sqrt((xx - tip[0]) ** 2 + (yy - tip[1]) ** 2)
        ball = np.clip(3.8 * S - td + 0.5, 0, 1)
        hh = np.where(ball > 0.5, np.maximum(hh, 12 * S + np.sqrt(np.clip(1 - (td / (3.8 * S)) ** 2, 0, 1)) * 3.8 * S), hh)
        alpha = np.maximum(alpha, ball)
    else:
        ball = np.clip(4.4 * S - d + 0.5, 0, 1)
        hh = np.where(ball > 0.5, np.maximum(hh, 12 * S + np.sqrt(np.clip(1 - (d / (4.4 * S)) ** 2, 0, 1)) * 4.4 * S), hh)
        alpha = np.maximum(alpha, ball)
    col = shade(np.zeros((h, w, 3), np.float32), hh, strength=0.9, metal=1.0, tint=(0.86, 0.86, 0.9))
    sh = cast_shadow(alpha, 3 * S, 5 * S, 2.5 * S, 0.7) + cast_shadow(alpha * (hh > 10 * S), 6 * S, 9 * S, 4 * S, 0.35)
    return rgba(col, alpha, np.clip(sh, 0, 0.8))


def eq_cap():
    w, h = 30 * S, 22 * S
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    r = rounded_rect_mask(w, h, [4 * S, 4 * S, 26 * S, 18 * S], 2.5 * S, ss=4)
    hh = bevel(r, 2.5 * S) * 3 * S
    ribs = (np.abs(((yy - 11 * S) / (3.5 * S)) - np.round((yy - 11 * S) / (3.5 * S))) < 0.12) * r
    hh = hh - ribs * 0.8 * S
    alb = np.broadcast_to(srgb_to_lin([246, 244, 236]) * 0.85, (h, w, 3)).astype(np.float32)
    centre = (np.abs(yy - 11 * S) < 0.8 * S) * r
    alb = comp(alb, np.full_like(alb, 0.02), centre)
    col = shade(alb, hh, strength=1.0, spec=0.35, gloss=30)
    sh = cast_shadow(r, 2 * S, 4 * S, 2 * S, 0.7)
    return rgba(col, r, sh)


def led(on):
    w = 16 * S
    yy, xx = np.mgrid[0:w, 0:w].astype(np.float32)
    c = w / 2
    d = np.sqrt((xx - c) ** 2 + (yy - c) ** 2)
    r = 4.8 * S
    m = np.clip(r - d + 0.5, 0, 1)
    dome = np.sqrt(np.clip(1 - (d / r) ** 2, 0, 1)) * r
    base = srgb_to_lin([255, 50, 36]) if on else srgb_to_lin([70, 10, 8])
    alb = np.broadcast_to(base * (0.9 if on else 0.5), (w, w, 3)).astype(np.float32)
    emit = None
    if on:
        core = np.exp(-(d / (r * 0.75)) ** 2)[..., None]
        emit = core * np.array([3.2, 0.9, 0.6], np.float32) + 0.3 * np.array([1.0, 0.1, 0.05], np.float32) * m[..., None]
    col = shade(alb, dome, strength=0.8, spec=0.9, gloss=80, emit=emit, f0=0.06)
    return rgba(col, m, np.zeros_like(m))


def footswitch(down):
    w = 48 * S
    yy, xx = np.mgrid[0:w, 0:w].astype(np.float32)
    c = w / 2
    dx, dy = xx - c, yy - c
    d = np.sqrt(dx * dx + dy * dy)
    ang = np.arctan2(dy, dx)
    hexr = 19 * S / np.cos(((ang + math.pi / 6) % (math.pi / 3)) - math.pi / 6)
    nut = np.clip(hexr - d + 0.5, 0, 1)
    cr = (12.5 if down else 13.5) * S
    cap = np.clip(cr - d + 0.5, 0, 1)
    hh = nut * 4 * S + cap * ((7 if down else 9) * S + np.sqrt(np.clip(1 - (d / cr) ** 2, 0, 1)) * 5 * S)
    alpha = np.maximum(nut, cap)
    col = shade(np.zeros((w, w, 3), np.float32), hh, strength=0.9, metal=1.0, tint=(0.84, 0.84, 0.88))
    sh = cast_shadow(alpha, 3 * S, 6 * S, 4 * S, 0.7)
    return rgba(col, alpha, sh)


def save(arr, name):
    os.makedirs(OUT, exist_ok=True)
    path = os.path.join(OUT, name)
    Image.fromarray(arr).save(path, optimize=True)
    print(f"wrote {path} {arr.shape[1]}x{arr.shape[0]}", file=sys.stderr)


def main():
    what = sys.argv[1:] or ["front", "rear", "knob", "small"]
    if "front" in what:
        save(lin_to_srgb8(tonemap(front())), "front.png")
    if "rear" in what:
        save(lin_to_srgb8(tonemap(rear())), "rear.png")
    if "knob" in what:
        save(knob_sheet(), "knob.png")
    if "small" in what:
        save(np.concatenate([toggle_frame(-1), toggle_frame(0), toggle_frame(1)], axis=1), "toggle.png")
        save(eq_cap(), "eq_cap.png")
        save(np.concatenate([led(False), led(True)], axis=1), "led.png")
        save(np.concatenate([footswitch(False), footswitch(True)], axis=1), "footswitch.png")


if __name__ == "__main__":
    main()
