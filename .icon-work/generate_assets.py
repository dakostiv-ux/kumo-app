import io
import json
import math
import os
import shutil
import struct
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFont

ROOT = Path(r"D:\code-main")
MASTER_PATH = ROOT / "Modrinth_Midnight_Azure_1024.png"
SOURCE_SVG = ROOT / ".icon-work" / "source.svg"
WORK = ROOT / ".icon-work"

MASTER = Image.open(MASTER_PATH).convert("RGBA")
assert MASTER.size == (1024, 1024)
MASTER_ARR = np.asarray(MASTER)

FONT_DIR = Path(r"C:\Windows\Fonts")
FONT_BOLD = str(FONT_DIR / "segoeuib.ttf")
FONT_SEMI = str(FONT_DIR / "seguisb.ttf")
FONT_REG = str(FONT_DIR / "segoeui.ttf")

# ------------------------- snapshots -------------------------
targets = []
BACKUP = WORK / "before"


def backup_target(rel):
    dest = BACKUP / rel
    if dest.exists():
        return
    src = ROOT / rel
    if src.exists():
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dest)


def add_target(rel):
    backup_target(rel)
    if rel not in targets:
        targets.append(rel)


def describe_file(p: Path):
    if not p.exists():
        return None
    info = {"bytes": p.stat().st_size}
    try:
        with Image.open(p) as im:
            info["format"] = im.format
            info["size"] = list(im.size)
            info["mode"] = im.mode
            if im.format == "ICO":
                info["ico_sizes"] = sorted([list(x) for x in im.ico.sizes()])
    except Exception:
        pass
    if p.suffix.lower() == ".bmp":
        info["format"] = "BMP"
    return info


# ------------------------- helpers -------------------------
def resize_rgba(img: Image.Image, size: int) -> Image.Image:
    if img.size == (size, size):
        return img.copy()
    arr = np.asarray(img.convert("RGBA")).astype(np.float32) / 255.0
    a = arr[..., 3]
    rgb_p = [arr[..., c] * a for c in range(3)]
    chans = []
    for c in range(3):
        f = Image.fromarray(rgb_p[c], mode="F").resize((size, size), Image.Resampling.LANCZOS)
        chans.append(np.asarray(f))
    af = Image.fromarray(a, mode="F").resize((size, size), Image.Resampling.LANCZOS)
    an = np.clip(np.asarray(af), 0.0, 1.0)
    out_rgb = np.zeros((size, size, 3), dtype=np.float32)
    for c in range(3):
        raw = chans[c].astype(np.float32)
        out_rgb[..., c] = np.where(an > 1e-4, raw / np.maximum(an, 1e-4), 0.0)
    out_rgb = np.clip(out_rgb, 0.0, 1.0)
    out = np.dstack([out_rgb, an])
    return Image.fromarray((out * 255.0 + 0.5).astype(np.uint8), "RGBA")


def build_opaque_tile_rgb() -> Image.Image:
    rgb = MASTER_ARR[..., :3].astype(np.uint8).copy()
    alpha = MASTER_ARR[..., 3]
    last_left = rgb[0, 0].copy()
    last_right = rgb[0, -1].copy()
    for y in range(1024):
        xs = np.where(alpha[y] >= 250)[0]
        if len(xs) == 0:
            xs = np.where(alpha[y] > 0)[0]
        if len(xs) == 0:
            rgb[y, :] = rgb[y - 1, :]
            continue
        left, right = int(xs[0]), int(xs[-1])
        if left > 0:
            rgb[y, :left] = rgb[y, left]
        if right < 1023:
            rgb[y, right + 1 :] = rgb[y, right]
    return Image.fromarray(rgb, "RGB")


TILE_RGB = build_opaque_tile_rgb()


def resize_rgb_lanczos(img: Image.Image, size):
    if isinstance(size, int):
        size = (size, size)
    if img.size == size:
        return img.copy()
    return img.resize(size, Image.Resampling.LANCZOS)


def save_png(img: Image.Image, rel: str):
    p = ROOT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    add_target(rel)
    img.save(p, format="PNG", optimize=True)


def save_bytes(data, rel: str):
    if isinstance(data, str):
        data = data.encode("utf-8")
    p = ROOT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    add_target(rel)
    p.write_bytes(data)


def copy_master_exact(rel: str):
    p = ROOT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    add_target(rel)
    shutil.copyfile(MASTER_PATH, p)


def png_bytes(img: Image.Image) -> bytes:
    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def write_ico(img: Image.Image, rel: str, sizes=(16, 24, 32, 48, 64, 128, 256)):
    add_target(rel)
    layers = []
    for s in sizes:
        layer = resize_rgba(img, s)
        if s >= 256:
            data = png_bytes(layer)
            layers.append((s, data, True))
        else:
            # 32-bit BGRA DIB + AND mask
            arr = np.asarray(layer)
            h = w = s
            xor = bytearray()
            for y in range(h - 1, -1, -1):
                row = arr[y]
                for x in range(w):
                    r, g, b, a = [int(v) for v in row[x]]
                    xor += bytes((b, g, r, a))
            and_mask = bytearray()
            row_bytes = ((w + 31) // 32) * 4
            for y in range(h - 1, -1, -1):
                row = arr[y]
                bits = bytearray(row_bytes)
                for x in range(w):
                    if int(row[x][3]) < 128:
                        bits[x // 8] |= 1 << (7 - (x % 8))
                and_mask += bits
            header = struct.pack(
                "<IiiHHIIiiII",
                40,
                w,
                h * 2,
                1,
                32,
                0,
                len(xor) + len(and_mask),
                0,
                0,
                0,
                0,
            )
            layers.append((s, bytes(header + xor + and_mask), False))
    count = len(layers)
    offset = 6 + 16 * count
    entries = []
    blobs = []
    for s, data, is_png in layers:
        wb = 0 if s >= 256 else s
        hb = 0 if s >= 256 else s
        entry = struct.pack("<BBBBHHII", wb, hb, 0, 0, 1, 32, len(data), offset)
        entries.append(entry)
        blobs.append(data)
        offset += len(data)
    out = struct.pack("<HHH", 0, 1, count) + b"".join(entries) + b"".join(blobs)
    p = ROOT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(out)


def write_icns(rel: str):
    add_target(rel)
    mapping = [
        ("icp4", 16),
        ("icp5", 32),
        ("icp6", 64),
        ("ic07", 128),
        ("ic08", 256),
        ("ic09", 512),
        ("ic10", 1024),
        ("ic11", 32),
        ("ic12", 64),
        ("ic13", 256),
        ("ic14", 512),
    ]
    cache = {}
    chunks = []
    for typ, s in mapping:
        if s not in cache:
            cache[s] = png_bytes(resize_rgba(MASTER, s))
        data = cache[s]
        chunks.append(typ.encode("ascii") + struct.pack(">I", len(data) + 8) + data)
    body = b"".join(chunks)
    out = b"icns" + struct.pack(">I", len(body) + 8) + body
    p = ROOT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(out)


def make_round_icon(size: int) -> Image.Image:
    icon = resize_rgba(MASTER, size)
    scale = 4
    mask = Image.new("L", (size * scale, size * scale), 0)
    d = ImageDraw.Draw(mask)
    d.ellipse((0, 0, size * scale - 1, size * scale - 1), fill=255)
    mask = mask.resize((size, size), Image.Resampling.LANCZOS)
    alpha = ImageChops.multiply(icon.getchannel("A"), mask)
    icon.putalpha(alpha)
    return icon


def gradient_rgb(size, top_left, bottom_right, diagonal=True):
    w, h = size
    x = np.linspace(0, 1, w, dtype=np.float32)[None, :]
    y = np.linspace(0, 1, h, dtype=np.float32)[:, None]
    if diagonal:
        t = np.clip((x * 0.62 + y * 0.38), 0, 1)
    else:
        t = np.broadcast_to(y, (h, w))
    c0 = np.array(top_left, dtype=np.float32)[None, None, :]
    c1 = np.array(bottom_right, dtype=np.float32)[None, None, :]
    arr = c0 * (1 - t[..., None]) + c1 * t[..., None]
    return Image.fromarray(np.clip(arr + 0.5, 0, 255).astype(np.uint8), "RGB")


def center_text(draw, xy_center_x, y, text, font, fill):
    bbox = draw.textbbox((0, 0), text, font=font)
    w = bbox[2] - bbox[0]
    draw.text((int(round(xy_center_x - w / 2)) - bbox[0], y - bbox[1]), text, font=font, fill=fill)
    return bbox


def paste_icon_on_rgb(bg: Image.Image, icon: Image.Image, xy):
    bg.paste(icon.convert("RGB"), xy, icon.getchannel("A"))


# ------------------------- 1. exact master copies -------------------------
for rel in [
    "kumo-icon.png",
    "kumo-logo.png",
    "packages/assets/branding/kumo-logo.png",
    "apps/installer/ui/kumo-icon.png",
    "apps/app-frontend/src/assets/kumo-icon-dark.png",
    "apps/app-frontend/src/assets/kumo-icon-light.png",
    "apps/frontend/src/assets/images/kumo-icon-dark.png",
    "apps/frontend/src/assets/images/kumo-icon-light.png",
]:
    copy_master_exact(rel)

# 512 social icon
save_png(resize_rgba(MASTER, 512), "apps/app-frontend/src/assets/welcome/modrinth-social-icon.png")

# ------------------------- 2. Tauri desktop/app icons -------------------------
for rel, s in [
    ("apps/app/icons/icon.png", 512),
    ("apps/app/icons/32x32.png", 32),
    ("apps/app/icons/64x64.png", 64),
    ("apps/app/icons/128x128.png", 128),
    ("apps/app/icons/128x128@2x.png", 256),
    ("apps/app/icons/256x256.png", 256),
    ("apps/app/icons/StoreLogo.png", 50),
    ("apps/app/icons/Square30x30Logo.png", 30),
    ("apps/app/icons/Square44x44Logo.png", 44),
    ("apps/app/icons/Square71x71Logo.png", 71),
    ("apps/app/icons/Square89x89Logo.png", 89),
    ("apps/app/icons/Square107x107Logo.png", 107),
    ("apps/app/icons/Square142x142Logo.png", 142),
    ("apps/app/icons/Square150x150Logo.png", 150),
    ("apps/app/icons/Square284x284Logo.png", 284),
    ("apps/app/icons/Square310x310Logo.png", 310),
]:
    save_png(resize_rgba(MASTER, s), rel)

write_ico(MASTER, "apps/app/icons/icon.ico")
write_ico(MASTER, "apps/app/icons/favicon.ico")
write_icns("apps/app/icons/icon.icns")

# Android
android_map = {
    "mdpi": (48, 108),
    "hdpi": (72, 162),
    "xhdpi": (96, 216),
    "xxhdpi": (144, 324),
    "xxxhdpi": (192, 432),
}
for density, (icon_s, fg_s) in android_map.items():
    base = f"apps/app/icons/android/mipmap-{density}"
    save_png(resize_rgba(MASTER, icon_s), f"{base}/ic_launcher.png")
    save_png(make_round_icon(icon_s), f"{base}/ic_launcher_round.png")
    save_png(resize_rgba(MASTER, fg_s), f"{base}/ic_launcher_foreground.png")

# iOS 18 full-bleed opaque icons (RGB, no alpha channel)
ios_map = {
    "AppIcon-20x20@1x.png": 20,
    "AppIcon-20x20@2x-1.png": 40,
    "AppIcon-20x20@2x.png": 40,
    "AppIcon-20x20@3x.png": 60,
    "AppIcon-29x29@1x.png": 29,
    "AppIcon-29x29@2x-1.png": 58,
    "AppIcon-29x29@2x.png": 58,
    "AppIcon-29x29@3x.png": 87,
    "AppIcon-40x40@1x.png": 40,
    "AppIcon-40x40@2x-1.png": 80,
    "AppIcon-40x40@2x.png": 80,
    "AppIcon-40x40@3x.png": 120,
    "AppIcon-512@2x.png": 1024,
    "AppIcon-60x60@2x.png": 120,
    "AppIcon-60x60@3x.png": 180,
    "AppIcon-76x76@1x.png": 76,
    "AppIcon-76x76@2x.png": 152,
    "AppIcon-83.5x83.5@2x.png": 167,
}
for name, s in ios_map.items():
    save_png(resize_rgb_lanczos(TILE_RGB, s), f"apps/app/icons/ios/{name}")

# ------------------------- 3. NSIS artwork -------------------------
nsis_dir = ROOT / "apps/app/icons/nsis"
nsis_dir.mkdir(parents=True, exist_ok=True)
write_ico(MASTER, "apps/app/icons/nsis/installerIcon.ico")
write_ico(MASTER, "apps/app/icons/nsis/uninstallerIcon.ico")


def make_header_bmp() -> Image.Image:
    bg = gradient_rgb((150, 57), (29, 42, 64), (14, 22, 37), diagonal=True)
    d = ImageDraw.Draw(bg)
    # subtle azure line on left edge accent
    d.rectangle((0, 0, 2, 56), fill=(49, 200, 242))
    icon = resize_rgba(MASTER, 43)
    paste_icon_on_rgb(bg, icon, (8, 7))
    f_title = ImageFont.truetype(FONT_BOLD, 15)
    f_sub = ImageFont.truetype(FONT_REG, 9)
    d.text((58, 12), "Kumo app", font=f_title, fill=(246, 249, 255))
    d.text((58, 32), "Minecraft Launcher", font=f_sub, fill=(159, 182, 212))
    return bg


def make_sidebar_bmp() -> Image.Image:
    bg = gradient_rgb((164, 314), (29, 42, 64), (14, 22, 37), diagonal=True)
    # soft azure glow near icon
    arr = np.asarray(bg).astype(np.float32)
    yy, xx = np.mgrid[0:314, 0:164]
    glow = np.exp(-(((xx - 82) / 86.0) ** 2 + ((yy - 100) / 110.0) ** 2))
    arr[..., 0] += glow * 14
    arr[..., 1] += glow * 26
    arr[..., 2] += glow * 38
    bg = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(bg)
    icon = resize_rgba(MASTER, 104)
    paste_icon_on_rgb(bg, icon, (30, 46))
    f_title = ImageFont.truetype(FONT_BOLD, 23)
    f_sub = ImageFont.truetype(FONT_REG, 11)
    center_text(d, 82, 178, "Kumo app", f_title, (246, 249, 255))
    d.rounded_rectangle((64, 214, 100, 217), radius=1, fill=(49, 200, 242))
    center_text(d, 82, 232, "Minecraft Launcher", f_sub, (159, 182, 212))
    f_foot = ImageFont.truetype(FONT_REG, 8)
    center_text(d, 82, 286, "Open source launcher", f_foot, (121, 145, 178))
    return bg


header = make_header_bmp()
sidebar = make_sidebar_bmp()
for rel, img in [
    ("apps/app/icons/nsis/headerImage.bmp", header),
    ("apps/app/icons/nsis/uninstallerHeaderImage.bmp", header),
    ("apps/app/icons/nsis/sidebarImage.bmp", sidebar),
]:
    add_target(rel)
    p = ROOT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    img.save(p, format="BMP")

# ------------------------- 4. Overlay surgical replacements -------------------------
# rinth.png
rel = "apps/frontend/src/assets/images/games/rinth.png"
add_target(rel)
p = ROOT / rel
base = Image.open(p).convert("RGBA")
old_bbox = (457, 453, 1564, 1560)
# clear old icon footprint
transparent = Image.new(
    "RGBA",
    (old_bbox[2] - old_bbox[0], old_bbox[3] - old_bbox[1]),
    (0, 0, 0, 0),
)
base.paste(transparent, (old_bbox[0], old_bbox[1]))
new_icon = resize_rgba(MASTER, old_bbox[2] - old_bbox[0])
base.paste(new_icon, (old_bbox[0], old_bbox[1]), new_icon)
base.save(p, format="PNG", optimize=True)

# DMG background
rel = "apps/app/dmg/dmg-background.png"
add_target(rel)
p = ROOT / rel
base = Image.open(p).convert("RGBA")
icon = resize_rgba(MASTER, 52)
base.paste(icon, (160, 56), icon)
base.save(p, format="PNG", optimize=True)

# .github/assets banners
banner_boxes = {
    "api_client_cover": (166, 118, 330, 282),
    "api_cover": (409, 118, 573, 282),
    "app_cover": (381, 118, 545, 282),
    "docs_cover": (346, 118, 510, 282),
    "meta_cover": (328, 118, 492, 282),
    "monorepo_cover": (466, 116, 659, 309),
    "social_preview": (195, 238, 359, 402),
    "ui_cover": (454, 118, 618, 282),
    "web_cover": (226, 118, 390, 282),
}
pad = 3
for f in sorted((ROOT / ".github/assets").glob("*.png")):
    stem = f.stem
    key = stem[:-6] if stem.endswith("_light") else stem
    if key not in banner_boxes:
        continue
    x0, y0, x1, y1 = banner_boxes[key]
    box_w = x1 - x0 + 1 + pad * 2
    box_h = y1 - y0 + 1 + pad * 2
    side = max(box_w, box_h)
    left = x0 - pad - (side - box_w) // 2
    top = y0 - pad - (side - box_h) // 2
    rel = str(f.relative_to(ROOT)).replace("\\", "/")
    add_target(rel)
    im = Image.open(f)
    mode = im.mode
    rgba = im.convert("RGBA")
    icon = resize_rgba(MASTER, side)
    # If base is RGB, paste blended RGB with alpha mask; if RGBA, same but keep alpha
    if mode == "RGBA":
        # preserve underlying alpha (banners are opaque)
        rgba.paste(icon, (left, top), icon)
        rgba.save(f, format="PNG", optimize=True)
    else:
        rgb = im.convert("RGB")
        rgb.paste(icon.convert("RGB"), (left, top), icon.getchannel("A"))
        rgb.save(f, format="PNG", optimize=True)

# ------------------------- 5. Web favicons & manifest assets -------------------------
front_pub = ROOT / "apps/frontend/src/public"
favicon_png_names = [
    "favicon-32x32.png",
    "favicon-light-32x32.png",
    "favicon-settings-32x32.png",
    "favicon-light-settings-32x32.png",
]
for name in favicon_png_names:
    save_png(resize_rgba(MASTER, 32), f"apps/frontend/src/public/{name}")
for name in [
    "favicon.ico",
    "favicon-light.ico",
    "favicon-settings.ico",
    "favicon-light-settings.ico",
]:
    write_ico(MASTER, f"apps/frontend/src/public/{name}")

# docs + labrinth favicons
write_ico(MASTER, "apps/docs/public/favicon.ico")
write_ico(MASTER, "apps/labrinth/assets/favicon.ico")

# web icons
save_png(resize_rgb_lanczos(TILE_RGB, 180), "apps/frontend/src/public/apple-touch-icon.png")
save_png(resize_rgb_lanczos(TILE_RGB, 192), "apps/frontend/src/public/android-chrome-192x192.png")
save_png(resize_rgb_lanczos(TILE_RGB, 512), "apps/frontend/src/public/android-chrome-512x512.png")
for rel, s in [
    ("apps/frontend/src/public/mstile-70x70.png", 70),
    ("apps/frontend/src/public/mstile-150x150.png", 150),
    ("apps/frontend/src/public/mstile-310x310.png", 310),
]:
    save_png(resize_rgb_lanczos(TILE_RGB, s), rel)


def make_wide_tile():
    bg = gradient_rgb((310, 150), (29, 42, 64), (14, 22, 37), diagonal=True)
    arr = np.asarray(bg).astype(np.float32)
    yy, xx = np.mgrid[0:150, 0:310]
    glow = np.exp(-(((xx - 132) / 150.0) ** 2 + ((yy - 75) / 95.0) ** 2))
    arr[..., 0] += glow * 14
    arr[..., 1] += glow * 25
    arr[..., 2] += glow * 38
    bg = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(bg)
    icon = resize_rgba(MASTER, 112)
    paste_icon_on_rgb(bg, icon, (22, 19))
    f_title = ImageFont.truetype(FONT_BOLD, 28)
    f_sub = ImageFont.truetype(FONT_REG, 13)
    d.text((150, 46), "Kumo app", font=f_title, fill=(246, 249, 255))
    d.rounded_rectangle((152, 84, 192, 87), radius=1, fill=(49, 200, 242))
    d.text((150, 96), "Minecraft Launcher", font=f_sub, fill=(159, 182, 212))
    return bg


save_png(make_wide_tile(), "apps/frontend/src/public/mstile-310x150.png")

# OpenGraph image 1200x630
def make_og_image():
    W, H = 1200, 630
    bg = gradient_rgb((W, H), (29, 42, 64), (14, 22, 37), diagonal=False)
    arr = np.asarray(bg).astype(np.float32)
    yy, xx = np.mgrid[0:H, 0:W]
    glow = np.exp(-(((xx - 730) / 430.0) ** 2 + ((yy - 165) / 260.0) ** 2))
    glow2 = np.exp(-(((xx - 275) / 260.0) ** 2 + ((yy - 325) / 230.0) ** 2))
    arr[..., 0] += glow * 12 + glow2 * 8
    arr[..., 1] += glow * 25 + glow2 * 16
    arr[..., 2] += glow * 40 + glow2 * 26
    bg = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(bg)
    icon = resize_rgba(MASTER, 292)
    paste_icon_on_rgb(bg, icon, (88, 169))
    f_title = ImageFont.truetype(FONT_BOLD, 96)
    f_sub = ImageFont.truetype(FONT_SEMI, 31)
    f_small = ImageFont.truetype(FONT_REG, 25)
    d.text((430, 186), "Kumo app", font=f_title, fill=(248, 250, 252))
    d.rounded_rectangle((434, 309, 558, 316), radius=3, fill=(49, 200, 242))
    d.text((432, 344), "Minecraft mods, modpacks, shaders,", font=f_sub, fill=(174, 196, 224))
    d.text((432, 384), "resource packs & servers", font=f_sub, fill=(174, 196, 224))
    d.text((434, 448), "The open source Minecraft launcher", font=f_small, fill=(127, 153, 189))
    return bg


save_png(make_og_image(), "apps/frontend/src/public/og-image.png")

# Manifest / browserconfig
save_bytes(
    json.dumps(
        {
            "name": "Kumo app",
            "short_name": "Kumo",
            "description": "The open source Minecraft launcher",
            "start_url": "/",
            "display": "standalone",
            "background_color": "#131A2A",
            "theme_color": "#131A2A",
            "icons": [
                {"src": "/android-chrome-192x192.png", "sizes": "192x192", "type": "image/png"},
                {
                    "src": "/android-chrome-512x512.png",
                    "sizes": "512x512",
                    "type": "image/png",
                    "purpose": "any maskable",
                },
            ],
        },
        indent=2,
        ensure_ascii=False,
    )
    + "\n",
    "apps/frontend/src/public/site.webmanifest",
)
save_bytes(
    """<?xml version="1.0" encoding="utf-8"?>
<browserconfig>
    <msapplication>
        <tile>
            <square70x70logo src="/mstile-70x70.png"/>
            <square150x150logo src="/mstile-150x150.png"/>
            <wide310x150logo src="/mstile-310x150.png"/>
            <square310x310logo src="/mstile-310x310.png"/>
            <TileColor>#131A2A</TileColor>
        </tile>
    </msapplication>
</browserconfig>
""".replace("\n", "\r\n"),
    "apps/frontend/src/public/browserconfig.xml",
)

# ------------------------- 6. SVG vector copies -------------------------
src_svg_bytes = SOURCE_SVG.read_bytes()
vector_copy_paths = [
    "kumo-icon.svg",
    "apps/frontend/src/assets/images/logo.svg",
    "packages/assets/branding/logo.svg",
    "apps/app/icons/apple.icon/Assets/Kumo logo.svg",
    "apps/frontend/src/public/favicon.svg",
    "apps/frontend/src/public/favicon-review.svg",
    "apps/frontend/src/public/favicon-light-review.svg",
]
for f in sorted((ROOT / "apps/frontend/src/public/dev-favicons").glob("*.svg")):
    vector_copy_paths.append(str(f.relative_to(ROOT)).replace("\\", "/"))
for rel in vector_copy_paths:
    add_target(rel)
    p = ROOT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(src_svg_bytes)

# ------------------------- snapshot before/after manifest -------------------------
def snapshot():
    out = {}
    for rel in targets:
        out[rel] = describe_file(ROOT / rel)
    return out


before = {}
for rel in targets:
    backup = BACKUP / rel
    before[rel] = describe_file(backup) if backup.exists() else None
after = snapshot()
print(f"updated {len(targets)} target files")
(WORK / "manifest_before.json").write_text(json.dumps(before, indent=2), encoding="utf-8")
(WORK / "manifest_after.json").write_text(json.dumps(after, indent=2), encoding="utf-8")
