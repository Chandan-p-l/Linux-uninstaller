#!/usr/bin/env python3
"""
Renders a 30s 1080x1350 (4:5) LinkedIn promo video for Universal Linux Uninstaller.
Follows /edit-reference-reels principles:
  - 006: open on problem/action, move to real proof, hold end card
  - 071: high-contrast numbered beats (01-04) with consistent divider geometry
  - 011/020: clean sans + mono hierarchy, pop-and-settle easing (94%->103%->100%)
  - 098: real headless-Chrome website screenshot inside Beat 03
  - 092/096: clean rhythmic pulse + short UI ticks/chimes, mastered to -14.5 LUFS
"""

import math
import os
import struct
import subprocess
import wave
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
MEDIA = ROOT / "media"
FRAMES_DIR = MEDIA / "frames"
OUT_WAV = MEDIA / "frames" / "audio_raw.wav"
OUT_MP4 = MEDIA / "linux-uninstaller-linkedin.mp4"

W, H = 1080, 1350
FPS = 30
DURATION = 30.0
TOTAL_FRAMES = int(FPS * DURATION)
SR = 48000

# Fonts
FONT_BOLD = "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf"
FONT_REG = "/usr/share/fonts/truetype/adwaita/AdwaitaSans-Regular.ttf"
FONT_MONO = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"
FONT_MONO_B = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"

def fnt(path, size):
    return ImageFont.truetype(path, size)

F_H1 = fnt(FONT_BOLD, 74)
F_H2 = fnt(FONT_BOLD, 56)
F_H3 = fnt(FONT_BOLD, 38)
F_NUM = fnt(FONT_MONO_B, 30)
F_BODY = fnt(FONT_REG, 30)
F_BODY_S = fnt(FONT_REG, 24)
F_LABEL = fnt(FONT_MONO_B, 22)
F_CODE = fnt(FONT_MONO, 24)
F_CODE_S = fnt(FONT_MONO, 20)
F_CODE_B = fnt(FONT_MONO_B, 25)
F_BIG_STAT = fnt(FONT_BOLD, 108)
F_TAG = fnt(FONT_MONO_B, 20)

# Palette (GNOME / Adwaita refined dark + crisp blue accent)
BG_TOP = (13, 16, 23)
BG_BOT = (18, 23, 33)
CARD = (25, 30, 41)
CARD_ALT = (19, 23, 32)
LINE = (44, 52, 68)
INK = (242, 245, 250)
MUTED = (158, 168, 188)
ACCENT = (74, 152, 245)
ACCENT_SOFT = (30, 56, 92)
OK = (58, 209, 132)
OK_BG = (20, 56, 40)
WARN = (247, 181, 66)
WARN_BG = (62, 46, 20)
BAD = (245, 92, 104)
BAD_BG = (64, 24, 30)

# Easing helpers
def clamp(x, a=0.0, b=1.0):
    return max(a, min(b, x))

def ease_out_cubic(t):
    t = clamp(t)
    return 1.0 - (1.0 - t) ** 3

def ease_in_out(t):
    t = clamp(t)
    return t * t * (3 - 2 * t)

def pop_scale(t_since, duration=0.22):
    """Reference 011/020 pop-and-settle: 94% -> 103% -> 100%."""
    if t_since <= 0:
        return 0.94
    if t_since >= duration:
        return 1.0
    p = t_since / duration
    if p < 0.55:
        return 0.94 + (1.03 - 0.94) * ease_out_cubic(p / 0.55)
    return 1.03 - (1.03 - 1.0) * ease_out_cubic((p - 0.55) / 0.45)

# Pre-build subtle vertical gradient background
def make_bg():
    img = Image.new("RGB", (W, H), BG_TOP)
    px = img.load()
    for y in range(H):
        t = y / (H - 1)
        r = int(BG_TOP[0] + (BG_BOT[0] - BG_TOP[0]) * t)
        g = int(BG_TOP[1] + (BG_BOT[1] - BG_TOP[1]) * t)
        b = int(BG_TOP[2] + (BG_BOT[2] - BG_TOP[2]) * t)
        for x in range(W):
            px[x, y] = (r, g, b)
    # Soft blue radial glow top-center
    glow = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse((140, -260, 940, 420), fill=(53, 132, 228, 38))
    glow = glow.filter(ImageFilter.GaussianBlur(90))
    img = Image.alpha_composite(img.convert("RGBA"), glow).convert("RGB")
    # Subtle grid dots
    d = ImageDraw.Draw(img)
    for y in range(60, H, 90):
        for x in range(60, W, 90):
            d.ellipse((x - 1, y - 1, x + 1, y + 1), fill=(40, 48, 64))
    return img

BASE_BG = make_bg()

# Load real website screenshots captured with headless Chrome
def load_shot(path, target_w):
    im = Image.open(path).convert("RGB")
    tw = target_w
    th = int(im.height * (tw / im.width))
    return im.resize((tw, th), Image.Resampling.LANCZOS)

SHOT_HERO = load_shot(FRAMES_DIR / "web_hero_light.png", 910)
SHOT_FULL = load_shot(FRAMES_DIR / "web_full_light.png", 910)

# Draw rounded app icon matching resources/icons/org.linuxuninstaller.App.svg
def make_icon(size=120):
    s = size
    im = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, s - 1, s - 1), radius=int(s * 0.22), fill=(35, 118, 220, 255))
    # Lid + bin
    d.rounded_rectangle((s * 0.30, s * 0.34, s * 0.70, s * 0.72), radius=int(s * 0.06), fill=(255, 255, 255, 255))
    d.rounded_rectangle((s * 0.26, s * 0.26, s * 0.74, s * 0.33), radius=int(s * 0.03), fill=(255, 255, 255, 255))
    d.rounded_rectangle((s * 0.40, s * 0.20, s * 0.60, s * 0.26), radius=int(s * 0.03), fill=(255, 255, 255, 255))
    for bx in (0.39, 0.48, 0.57):
        d.rounded_rectangle((s * bx, s * 0.43, s * (bx + 0.045), s * 0.64), radius=int(s * 0.02), fill=(28, 113, 216, 255))
    # Verified check badge
    cx, cy, r = s * 0.76, s * 0.76, s * 0.14
    d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=(46, 194, 126, 255))
    d.line(
        [(cx - r * 0.45, cy), (cx - r * 0.12, cy + r * 0.35), (cx + r * 0.48, cy - r * 0.32)],
        fill=(255, 255, 255, 255),
        width=max(3, int(s * 0.038)),
    )
    return im

APP_ICON_LG = make_icon(156)
APP_ICON_SM = make_icon(48)

def draw_top_chrome(d, step_label=None):
    # Subtle header bar inside mobile-safe margins (x >= 72, y >= 68)
    d.line((72, 132, W - 72, 132), fill=LINE, width=2)
    d.text((134, 79), "LINUX UNINSTALLER", font=F_LABEL, fill=INK)
    if step_label:
        bbox = d.textbbox((0, 0), step_label, font=F_NUM)
        tw = bbox[2] - bbox[0]
        d.rounded_rectangle((W - 72 - tw - 32, 68, W - 72, 116), radius=10, fill=ACCENT_SOFT, outline=ACCENT, width=2)
        d.text((W - 72 - tw - 16, 75), step_label, font=F_NUM, fill=ACCENT)

def draw_progress_bar(d, t):
    bar_y = H - 36
    d.line((72, bar_y, W - 72, bar_y), fill=(38, 46, 62), width=4)
    p = clamp(t / DURATION)
    end_x = int(72 + (W - 144) * p)
    d.line((72, bar_y, end_x, bar_y), fill=ACCENT, width=4)

def wrap_text(draw, text, font, max_w):
    words = text.split()
    lines, cur = [], ""
    for w in words:
        test = (cur + " " + w).strip()
        if draw.textlength(test, font=font) <= max_w:
            cur = test
        else:
            if cur:
                lines.append(cur)
            cur = w
    if cur:
        lines.append(cur)
    return lines

def draw_pill(d, x, y, text, fg, bg, outline=None, font=F_TAG):
    tw = d.textlength(text, font=font)
    px, py = 16, 8
    d.rounded_rectangle((x, y, x + tw + px * 2, y + 38), radius=19, fill=bg, outline=outline or fg, width=1)
    d.text((x + px, y + py), text, font=font, fill=fg)
    return x + tw + px * 2

def render_scene_hook(img, d, t):
    # 0.0 -> 3.8s: GNOME error -> I built the fix in Rust
    draw_top_chrome(d)
    img.paste(APP_ICON_SM, (72, 68), APP_ICON_SM)

    p1 = ease_out_cubic(t / 0.45)
    y_off = int((1 - p1) * 32)
    draw_pill(d, 72, 220 + y_off, "THE PROBLEM ON LINUX", BAD, BAD_BG, BAD)

    # Warning dialog card
    cy = 300 + y_off
    d.rounded_rectangle((72, cy, W - 72, cy + 250), radius=24, fill=CARD, outline=BAD, width=2)
    d.ellipse((112, cy + 44, 168, cy + 100), fill=BAD_BG, outline=BAD, width=2)
    d.text((133, cy + 50), "!", font=F_H3, fill=BAD)
    d.text((196, cy + 48), "Cannot Uninstall", font=F_H3, fill=INK)
    err_lines = wrap_text(d, "Could not determine how the application was installed.", F_BODY, W - 260)
    for i, ln in enumerate(err_lines):
        d.text((196, cy + 106 + i * 42), ln, font=F_BODY, fill=MUTED)

    # Punchline arrives at 1.45s
    if t >= 1.4:
        p2 = ease_out_cubic((t - 1.4) / 0.42)
        sc = pop_scale(t - 1.4)
        base_y = 665 + int((1 - p2) * 36)
        d.text((72, base_y), "So I built the fix", font=F_H1, fill=INK)
        d.text((72, base_y + 92), "in Rust.", font=F_H1, fill=ACCENT)
        sub_y = base_y + 205
        d.text((72, sub_y), "Offline. Open-source. Zero root GUI.", font=F_BODY, fill=MUTED)
        # Pill stack
        if t >= 2.1:
            x = 72
            for label in ["APT/DEB", "Flatpak", "Snap", "/opt", "AppImage"]:
                x = draw_pill(d, x, sub_y + 72, label, ACCENT, ACCENT_SOFT, ACCENT) + 12
        _ = sc

def render_scene_discovery(img, d, t):
    # 3.8 -> 9.5s: Beat 01 — Real Ubuntu 26.04 scan
    lt = t - 3.8
    draw_top_chrome(d, "01 / 04")
    img.paste(APP_ICON_SM, (72, 68), APP_ICON_SM)

    p = ease_out_cubic(lt / 0.4)
    y0 = int((1 - p) * 28)
    d.text((72, 178 + y0), "Universal Discovery", font=F_H2, fill=INK)
    d.text((72, 250 + y0), "Real read-only scan on Ubuntu 26.04.1 LTS", font=F_BODY_S, fill=MUTED)

    # Animated counter card
    count = int(2964 * ease_out_cubic(clamp((lt - 0.25) / 1.5)))
    d.rounded_rectangle((72, 315, W - 72, 488), radius=22, fill=CARD, outline=LINE, width=2)
    d.text((110, 344), f"{count:,}", font=F_BIG_STAT, fill=ACCENT)
    d.text((520, 368), "installed records", font=F_H3, fill=INK)
    d.text((520, 420), "cached in local SQLite (0600)", font=F_BODY_S, fill=MUTED)

    # Terminal window
    tx, ty, tw, th = 72, 526, W - 144, 650
    d.rounded_rectangle((tx, ty, tx + tw, ty + th), radius=20, fill=(12, 14, 19), outline=LINE, width=2)
    d.rounded_rectangle((tx, ty, tx + tw, ty + 54), radius=20, fill=(22, 26, 34))
    d.rectangle((tx, ty + 34, tx + tw, ty + 54), fill=(22, 26, 34))
    for i, c in enumerate(((245, 92, 104), (247, 181, 66), (58, 209, 132))):
        d.ellipse((tx + 24 + i * 24, ty + 20, tx + 38 + i * 24, ty + 34), fill=c)

    cmd = "linux-uninstaller scan"
    typed = cmd[: int(clamp(lt / 0.7) * len(cmd))]
    d.text((tx + 32, ty + 82), "$ " + typed, font=F_CODE_B, fill=OK)

    rows = [
        ("APT / DEB", "2907", ACCENT),
        ("Snap packages", "30", ACCENT),
        ("Python pip (user)", "13", ACCENT),
        ("Manual / /opt (AudioRelay, Resolve)", "9", WARN),
        ("Broken Desktop Entries", "3", BAD),
        ("Flatpak (System)", "1", ACCENT),
        ("NPM Global", "1", ACCENT),
    ]
    row_y = ty + 150
    for idx, (label, val, col) in enumerate(rows):
        appear = lt - (0.75 + idx * 0.28)
        if appear <= 0:
            continue
        rp = ease_out_cubic(appear / 0.25)
        rx = tx + 36 + int((1 - rp) * 20)
        d.text((rx, row_y + idx * 62), label, font=F_CODE, fill=INK)
        vw = d.textlength(val, font=F_CODE_B)
        d.text((tx + tw - 44 - vw, row_y + idx * 62), val, font=F_CODE_B, fill=col)
        d.line((tx + 36, row_y + idx * 62 + 44, tx + tw - 36, row_y + idx * 62 + 44), fill=(28, 33, 44), width=1)

    if lt >= 3.2:
        d.text((tx + 36, ty + th - 58), "✓  ~/.local/share/linux-uninstaller/state.db", font=F_CODE_S, fill=OK)

def render_scene_safety(img, d, t):
    # 9.5 -> 15.0s: Beat 02 — Ownership Evidence & Safety Guardrails
    lt = t - 9.5
    draw_top_chrome(d, "02 / 04")
    img.paste(APP_ICON_SM, (72, 68), APP_ICON_SM)

    d.text((72, 178), "Evidence, not guessing.", font=F_H2, fill=INK)
    d.text((72, 250), "Every file classified + Polkit helper re-validates every request", font=F_BODY_S, fill=MUTED)

    tiers = [
        ("VERIFIED", "dpkg -L, Flatpak sandbox IDs, exact desktop -> binary link", OK, OK_BG),
        ("PROBABLE", "Exact XDG identifier matches — always requires user review", WARN, WARN_BG),
        ("UNCERTAIN", "Partial name matches — never auto-selected or auto-deleted", BAD, BAD_BG),
    ]
    for i, (tag, desc, fg, bg) in enumerate(tiers):
        ap = lt - i * 0.35
        if ap <= 0:
            continue
        p = ease_out_cubic(ap / 0.3)
        y = 324 + i * 130 + int((1 - p) * 20)
        d.rounded_rectangle((72, y, W - 72, y + 108), radius=18, fill=CARD, outline=LINE, width=2)
        draw_pill(d, 102, y + 35, tag, fg, bg, fg)
        lines = wrap_text(d, desc, F_BODY_S, W - 360)
        for j, ln in enumerate(lines[:2]):
            d.text((295, y + (38 if len(lines) == 1 else 22) + j * 30), ln, font=F_BODY_S, fill=INK)

    # Live Safety Block Proof
    if lt >= 1.35:
        p = ease_out_cubic((lt - 1.35) / 0.35)
        y = 758 + int((1 - p) * 24)
        d.text((72, y), "LIVE SAFETY VERDICT", font=F_LABEL, fill=MUTED)
        checks = [
            ("/etc", "BLOCKED", "Protected system root", BAD, BAD_BG),
            ("systemd", "BLOCKED", "Core init package", BAD, BAD_BG),
            ("/opt/audiorelay", "DELEGATED", "Owned by dpkg:audiorelay", OK, OK_BG),
            ("~/.cache/audiorelay", "REVIEW", "Probable XDG match", WARN, WARN_BG),
        ]
        for i, (target, badge, note, fg, bg) in enumerate(checks):
            cp = lt - (1.6 + i * 0.3)
            if cp <= 0:
                continue
            cy = y + 44 + i * 86
            d.rounded_rectangle((72, cy, W - 72, cy + 72), radius=14, fill=(14, 17, 23), outline=LINE, width=2)
            d.text((100, cy + 21), target, font=F_CODE_B, fill=INK)
            bw = d.textlength(badge, font=F_TAG) + 32
            draw_pill(d, W - 98 - bw, cy + 17, badge, fg, bg, fg)
            d.text((430, cy + 24), note, font=F_CODE_S, fill=MUTED)

def render_scene_website(img, d, t):
    # 15.0 -> 20.8s: Beat 03 — Dedicated Website Reveal (real headless-Chrome capture!)
    lt = t - 15.0
    draw_top_chrome(d, "03 / 04")
    img.paste(APP_ICON_SM, (72, 68), APP_ICON_SM)

    d.text((72, 178), "Dedicated Download Site", font=F_H2, fill=INK)
    d.text((72, 250), "GitHub Pages ready · Light & dark mode · Zero external CDNs", font=F_BODY_S, fill=MUTED)

    # Browser frame cropping real full screenshot and smoothly scrolling down
    bx, by, bw, bh = 85, 326, 910, 820
    d.rounded_rectangle((bx - 2, by - 2, bx + bw + 2, by + bh + 2), radius=22, fill=CARD, outline=LINE, width=2)
    # Browser bar
    d.rounded_rectangle((bx, by, bx + bw, by + 50), radius=20, fill=(26, 31, 41))
    d.rectangle((bx, by + 30, bx + bw, by + 50), fill=(26, 31, 41))
    for i, c in enumerate(((245, 92, 104), (247, 181, 66), (58, 209, 132))):
        d.ellipse((bx + 20 + i * 22, by + 18, bx + 32 + i * 22, by + 30), fill=c)
    d.rounded_rectangle((bx + 110, by + 10, bx + bw - 26, by + 40), radius=12, fill=(14, 17, 23))
    d.text((bx + 130, by + 14), "chandan-p-l.github.io/Linux-uninstaller", font=F_CODE_S, fill=MUTED)

    # Smooth vertical pan over real full website capture
    viewport_h = bh - 50
    max_scroll = max(0, SHOT_FULL.height - viewport_h)
    scroll_t = ease_in_out(clamp((lt - 0.8) / 4.2))
    scroll_y = int(max_scroll * scroll_t)
    crop = SHOT_FULL.crop((0, scroll_y, bw, scroll_y + viewport_h))

    # Rounded mask for bottom corners
    mask = Image.new("L", (bw, viewport_h), 255)
    md = ImageDraw.Draw(mask)
    md.rectangle((0, viewport_h - 22, 22, viewport_h), fill=0)
    md.rectangle((bw - 22, viewport_h - 22, bw, viewport_h), fill=0)
    md.pieslice((0, viewport_h - 44, 44, viewport_h), 90, 180, fill=255)
    md.pieslice((bw - 44, viewport_h - 44, bw, viewport_h), 0, 90, fill=255)
    img.paste(crop, (bx, by + 50), mask)

    # Caption pill below browser
    draw_pill(d, 85, 1178, "INTERACTIVE TERMINAL", ACCENT, ACCENT_SOFT, ACCENT)
    draw_pill(d, 385, 1178, "SAFETY INSPECTOR", OK, OK_BG, OK)
    draw_pill(d, 648, 1178, "INSTALL HUB", WARN, WARN_BG, WARN)

def render_scene_packaging(img, d, t):
    # 20.8 -> 25.8s: Beat 04 — Install without keeping source code
    lt = t - 20.8
    draw_top_chrome(d, "04 / 04")
    img.paste(APP_ICON_SM, (72, 68), APP_ICON_SM)

    d.text((72, 178), "Install. Delete the repo.", font=F_H2, fill=INK)
    d.text((72, 250), "Real .deb + portable tarball + GitHub Actions CI & Releases", font=F_BODY_S, fill=MUTED)

    # Big size comparison cards
    d.rounded_rectangle((72, 326, 520, 560), radius=22, fill=CARD, outline=ACCENT, width=2)
    d.text((108, 360), "1.8 MB", font=F_H1, fill=ACCENT)
    d.text((108, 456), ".deb package (amd64)", font=F_BODY, fill=INK)
    d.text((108, 498), "target: < 40 MB", font=F_CODE_S, fill=OK)

    d.rounded_rectangle((560, 326, W - 72, 560), radius=22, fill=CARD, outline=LINE, width=2)
    d.text((596, 360), "2.4 MB", font=F_H1, fill=INK)
    d.text((596, 456), "Portable .tar.gz", font=F_BODY, fill=INK)
    d.text((596, 498), "SHA256SUMS included", font=F_CODE_S, fill=MUTED)

    # Install / Remove commands
    cmds = [
        ("INSTALL (.DEB)", "sudo apt install ./linux-uninstaller_0.1.0-1_amd64.deb", OK),
        ("ONE-LINE SCRIPT", "curl -fsSL .../scripts/install.sh | bash", ACCENT),
        ("CLEAN UNINSTALL", "sudo apt remove linux-uninstaller", MUTED),
    ]
    for i, (label, cmd, col) in enumerate(cmds):
        ap = lt - (0.35 + i * 0.45)
        if ap <= 0:
            continue
        p = ease_out_cubic(ap / 0.3)
        y = 606 + i * 144 + int((1 - p) * 20)
        d.rounded_rectangle((72, y, W - 72, y + 116), radius=18, fill=(13, 16, 22), outline=LINE, width=2)
        d.text((102, y + 20), label, font=F_TAG, fill=col)
        d.text((102, y + 58), cmd, font=F_CODE_S, fill=INK)

    if lt >= 2.0:
        d.text((72, 1085), "Automated via GitHub Actions:", font=F_BODY_S, fill=MUTED)
        x = 72
        for lbl in ["CI: fmt + clippy + test", "Release: v* tag", "Pages: website/"]:
            x = draw_pill(d, x, 1134, lbl, OK, OK_BG, OK) + 12

def render_scene_cta(img, d, t):
    # 25.8 -> 30.0s: Clean end card
    lt = t - 25.8
    p = ease_out_cubic(lt / 0.5)
    y_shift = int((1 - p) * 28)

    # Centered app icon
    ix = (W - APP_ICON_LG.width) // 2
    img.paste(APP_ICON_LG, (ix, 265 + y_shift), APP_ICON_LG)

    title = "Universal Linux Uninstaller"
    tw = d.textlength(title, font=F_H2)
    d.text(((W - tw) / 2, 470 + y_shift), title, font=F_H2, fill=INK)

    sub = "Open source · Rust · GPL-3.0 · 100% Offline"
    sw = d.textlength(sub, font=F_BODY)
    d.text(((W - sw) / 2, 548 + y_shift), sub, font=F_BODY, fill=MUTED)

    # GitHub CTA box
    box_w = 880
    bx = (W - box_w) // 2
    d.rounded_rectangle((bx, 665 + y_shift, bx + box_w, 815 + y_shift), radius=24, fill=CARD, outline=ACCENT, width=2)
    repo_lbl = "SOURCE & RELEASES ON GITHUB"
    rw = d.textlength(repo_lbl, font=F_TAG)
    d.text(((W - rw) / 2, 698 + y_shift), repo_lbl, font=F_TAG, fill=ACCENT)
    url = "github.com/Chandan-p-l/Linux-uninstaller"
    uw = d.textlength(url, font=F_CODE_B)
    d.text(((W - uw) / 2, 742 + y_shift), url, font=F_CODE_B, fill=INK)

    tag = "Star it, inspect the code, or grab the .deb."
    gw = d.textlength(tag, font=F_BODY)
    d.text(((W - gw) / 2, 875 + y_shift), tag, font=F_BODY, fill=MUTED)

    d.line((220, 990 + y_shift, W - 220, 990 + y_shift), fill=LINE, width=2)
    next_txt = "Next up: Phase 2 safe removal & Phase 3 GTK4/Libadwaita GUI"
    nw = d.textlength(next_txt, font=F_BODY_S)
    d.text(((W - nw) / 2, 1024 + y_shift), next_txt, font=F_BODY_S, fill=MUTED)

def render_frame(idx):
    t = idx / FPS
    img = BASE_BG.copy()
    d = ImageDraw.Draw(img)

    if t < 3.8:
        render_scene_hook(img, d, t)
    elif t < 9.5:
        render_scene_discovery(img, d, t)
    elif t < 15.0:
        render_scene_safety(img, d, t)
    elif t < 20.8:
        render_scene_website(img, d, t)
    elif t < 25.8:
        render_scene_packaging(img, d, t)
    else:
        render_scene_cta(img, d, t)

    draw_progress_bar(d, t)
    return img

def synth_audio(path):
    """Creates a clean, royalty-free stereo 48kHz WAV with soft ambient pulse + UI SFX."""
    n = int(SR * DURATION)
    beat_times = [0.0, 3.8, 9.5, 15.0, 20.8, 25.8]
    tick_times = [1.4, 4.55, 4.83, 5.11, 5.39, 5.67, 5.95, 6.23, 9.85, 10.2, 10.55, 11.1, 11.4, 11.7, 12.0, 21.15, 21.6, 22.05]

    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        buf = bytearray()
        for i in range(n):
            t = i / SR
            # Soft warm harmonic bed (A minor / C major neutral tech feel)
            freq_root = 110.0 if t < 15.0 else (130.81 if t < 25.8 else 146.83)
            env_global = min(1.0, t / 0.6) * min(1.0, (DURATION - t) / 1.0)
            pad = (
                0.045 * math.sin(2 * math.pi * freq_root * t)
                + 0.025 * math.sin(2 * math.pi * (freq_root * 1.5) * t)
                + 0.015 * math.sin(2 * math.pi * (freq_root * 2.0) * t)
            )
            # Subtle 120 BPM soft pulse
            pulse_phase = (t * 2.0) % 1.0
            pulse = 0.032 * math.exp(-pulse_phase * 14.0) * math.sin(2 * math.pi * 65.0 * t)

            # Transition whoosh/hit on major beats
            sfx = 0.0
            for bt in beat_times:
                dt = t - bt
                if 0.0 <= dt < 0.25:
                    sfx += 0.09 * math.exp(-dt * 18.0) * math.sin(2 * math.pi * (220.0 + dt * 520.0) * dt)

            # Subtle dry mechanical tick on list reveals
            for tt in tick_times:
                dt = t - tt
                if 0.0 <= dt < 0.035:
                    sfx += 0.055 * math.exp(-dt * 130.0) * math.sin(2 * math.pi * 1180.0 * dt)

            # Final confirmation chime at 26.0s
            dt_end = t - 26.0
            if 0.0 <= dt_end < 1.2:
                sfx += 0.06 * math.exp(-dt_end * 3.5) * (
                    math.sin(2 * math.pi * 523.25 * dt_end) + 0.6 * math.sin(2 * math.pi * 659.25 * dt_end)
                )

            sample_l = (pad + pulse + sfx) * env_global
            sample_r = (pad * 0.96 + pulse + sfx * 1.02) * env_global
            il = int(max(-0.95, min(0.95, sample_l)) * 32767)
            ir = int(max(-0.95, min(0.95, sample_r)) * 32767)
            buf += struct.pack("<hh", il, ir)
        wf.writeframes(buf)

def main():
    FRAMES_DIR.mkdir(parents=True, exist_ok=True)
    print("Synthesizing clean stereo audio bed...")
    synth_audio(OUT_WAV)

    qc_frames = {75: "qc_01_hook.png", 230: "qc_02_discovery.png", 410: "qc_03_safety.png",
                 540: "qc_04_website.png", 720: "qc_05_packaging.png", 840: "qc_06_cta.png"}

    cmd = [
        "ffmpeg", "-y",
        "-f", "rawvideo", "-vcodec", "rawvideo",
        "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS),
        "-i", "-",
        "-i", str(OUT_WAV),
        "-c:v", "libx264", "-preset", "medium", "-crf", "18",
        "-pix_fmt", "yuv420p", "-movflags", "+faststart",
        "-af", "loudnorm=I=-14.5:TP=-1.2:LRA=7",
        "-c:a", "aac", "-b:a", "192k", "-ar", "48000",
        "-shortest",
        str(OUT_MP4),
    ]

    print(f"Rendering {TOTAL_FRAMES} frames to {OUT_MP4}...")
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stderr=subprocess.PIPE)
    assert proc.stdin is not None
    for idx in range(TOTAL_FRAMES):
        frame = render_frame(idx)
        if idx in qc_frames:
            frame.save(FRAMES_DIR / qc_frames[idx])
        proc.stdin.write(frame.tobytes())
    proc.stdin.close()
    stderr = proc.stderr.read().decode("utf-8", errors="replace")
    ret = proc.wait()
    if ret != 0:
        print(stderr)
        raise SystemExit(ret)
    print(f"Done: {OUT_MP4} ({OUT_MP4.stat().st_size / 1024 / 1024:.2f} MiB)")

if __name__ == "__main__":
    main()
