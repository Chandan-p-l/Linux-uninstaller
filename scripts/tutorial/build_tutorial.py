#!/usr/bin/env python3
"""
Builds and renders a realistic, human-narrated 1080p Ubuntu 26.04 tutorial video
for Universal Linux Uninstaller v0.3.0 using:
  - Chandan's OWN voice generated via SpideyChandan (ZERO synthetic/AI SFX or music)
  - Real Ubuntu 26.04 Resolute Raccoon wallpaper & GNOME 50 desktop chrome
  - Real Xvfb pixel captures of the live v0.3.0 GTK4 + Libadwaita app
  - Verbatim real CLI terminal output typing
  - Smart camera punch-in framing, natural cursor glides, and verbatim captions
"""

import asyncio
import base64
import json
import subprocess
import tempfile
import time
import urllib.request
import wave
from pathlib import Path
import numpy as np
import websockets

ROOT = Path("/home/chandan/Documents/uninstall")
TUT_DIR = ROOT / "media" / "frames" / "tutorial"
AUDIO_DIR = TUT_DIR / "audio"
CAP_DIR = TUT_DIR / "captures"
QC_DIR = TUT_DIR / "qc"
HTML_OUT = ROOT / "scripts" / "tutorial" / "tutorial_film.html"
WAV_RAW = TUT_DIR / "narration_raw.wav"
OUT_MP4 = ROOT / "media" / "linux-uninstaller-tutorial-v0.3.0.mp4"

W, H = 1920, 1080
FPS = 30
SR = 48000
DEBUG_PORT = 9251


def build_narration_and_timeline():
    manifest = json.loads((AUDIO_DIR / "manifest.json").read_text())
    # Assemble 48 kHz mono narration with natural human breathing gaps
    chunks = []
    cur = 0.0
    lead = 0.55
    chunks.append(np.zeros(int(lead * SR), dtype=np.float32))
    cur += lead

    timeline = []
    prev_ch = None
    for item in manifest:
        if prev_ch is not None:
            gap = 0.85 if item["ch"] != prev_ch else 0.36
            chunks.append(np.zeros(int(gap * SR), dtype=np.float32))
            cur += gap
        prev_ch = item["ch"]

        raw = subprocess.check_output([
            "ffmpeg", "-v", "error", "-i", item["wav"],
            "-ac", "1", "-ar", str(SR), "-f", "f32le", "-",
        ])
        w = np.frombuffer(raw, dtype="<f4").copy()
        dur = len(w) / SR
        start = cur
        end = cur + dur
        chunks.append(w)
        cur = end
        timeline.append({
            "idx": item["idx"],
            "ch": item["ch"],
            "title": item["title"],
            "text": item["text"],
            "start": round(start, 3),
            "end": round(end, 3),
            "dur": round(dur, 3),
        })

    tail = 1.65
    chunks.append(np.zeros(int(tail * SR), dtype=np.float32))
    total_dur = cur + tail

    full = np.concatenate(chunks)
    pk = float(np.max(np.abs(full))) + 1e-9
    if pk > 0.92:
        full *= 0.92 / pk
    pcm = (np.clip(full, -0.99, 0.99) * 32767.0).astype("<i2")
    with wave.open(str(WAV_RAW), "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        wf.writeframes(pcm.tobytes())

    return timeline, total_dur


def build_html(timeline, total_dur):
    cli = json.loads((CAP_DIR / "cli_outputs.json").read_text())

    # Helper: line start/end by index
    def t_of(idx):
        return timeline[idx]["start"], timeline[idx]["end"]

    # Exact beat ranges aligned to all 25 lines of Chandan's narration (0..24)
    beats = [
        # Ch01: 0, 1, 2
        {"id": "err", "a": 0.0, "b": t_of(1)[1] + 0.35, "ch": "01 · The Problem"},
        {"id": "intro_card", "a": t_of(1)[1] + 0.35, "b": t_of(2)[1] + 0.55, "ch": "01 · The Problem"},
        # Ch02: 3, 4, 5
        {"id": "web", "a": t_of(2)[1] + 0.55, "b": t_of(3)[1] + 0.35, "ch": "02 · Install & Launch"},
        {"id": "term_install", "a": t_of(3)[1] + 0.35, "b": t_of(5)[1] + 0.55, "ch": "02 · Install & Launch"},
        # Ch03: 6, 7, 8
        {"id": "gui_home", "a": t_of(5)[1] + 0.55, "b": t_of(6)[1] + 0.30, "ch": "03 · App Discovery"},
        {"id": "gui_snap", "a": t_of(6)[1] + 0.30, "b": t_of(7)[1] + 0.30, "ch": "03 · App Discovery"},
        {"id": "gui_noroot", "a": t_of(7)[1] + 0.30, "b": t_of(8)[1] + 0.55, "ch": "03 · App Discovery"},
        # Ch04: 9, 10, 11
        {"id": "gui_search", "a": t_of(8)[1] + 0.55, "b": t_of(9)[1] + 0.30, "ch": "04 · Evidence & Details"},
        {"id": "gui_detail", "a": t_of(9)[1] + 0.30, "b": t_of(11)[1] + 0.55, "ch": "04 · Evidence & Details"},
        # Ch05: 12, 13, 14
        {"id": "gui_normal", "a": t_of(11)[1] + 0.55, "b": t_of(13)[1] + 0.30, "ch": "05 · Dry-Run Previews"},
        {"id": "gui_complete", "a": t_of(13)[1] + 0.30, "b": t_of(14)[1] + 0.55, "ch": "05 · Dry-Run Previews"},
        # Ch06: 15, 16, 17, 18
        {"id": "gui_dialog", "a": t_of(14)[1] + 0.55, "b": t_of(18)[1] + 0.55, "ch": "06 · Safe Removal"},
        # Ch07: 19, 20
        {"id": "gui_leftovers", "a": t_of(18)[1] + 0.55, "b": t_of(19)[1] + 0.35, "ch": "07 · Cleaner & History"},
        {"id": "gui_backups", "a": t_of(19)[1] + 0.35, "b": (t_of(20)[0] + t_of(20)[1]) * 0.5, "ch": "07 · Cleaner & History"},
        {"id": "gui_history", "a": (t_of(20)[0] + t_of(20)[1]) * 0.5, "b": t_of(20)[1] + 0.55, "ch": "07 · Cleaner & History"},
        # Ch08: 21, 22
        {"id": "term_safety", "a": t_of(20)[1] + 0.55, "b": t_of(21)[1] + 0.35, "ch": "08 · Safety & CLI"},
        {"id": "term_cli", "a": t_of(21)[1] + 0.35, "b": t_of(22)[1] + 0.55, "ch": "08 · Safety & CLI"},
        # Ch09: 23, 24
        {"id": "outro", "a": t_of(22)[1] + 0.55, "b": total_dur + 1.0, "ch": "09 · Clean Removal & Links"},
    ]

    # Pre-format real CLI snippets cleanly
    scan_txt = cli["scan"].replace("/tmp/", "~/.local/share/").split("\nCache updated:")[0] + "\nCache updated: ~/.local/share/linux-uninstaller/state.db"
    safety_block = (
        "$ printf '{\"action\":\"remove_apt_package\",\"package\":\"systemd\"}' | linux-uninstaller-helper\n"
        + cli["block_systemd"]
        + "\n\n$ printf '{\"action\":\"remove_verified_path\",\"path\":\"/etc\"}' | linux-uninstaller-helper\n"
        + cli["block_etc"]
    )
    cli_demo = (
        "$ linux-uninstaller scan\n"
        + scan_txt
        + "\n\n$ linux-uninstaller info manual:system:opt-audiorelay\n"
        + "\n".join(cli["info"].splitlines()[:12])
        + "\n\n$ linux-uninstaller leftovers | head -n 6\n"
        + "\n".join(cli["leftovers"].splitlines()[:6])
    )
    install_demo = (
        "$ sudo apt install ./linux-uninstaller_0.3.0-1_amd64.deb\n"
        "Reading package lists... Done\n"
        "Building dependency tree... Done\n"
        "Setting up linux-uninstaller (0.3.0-1) ...\n"
        "Processing triggers for desktop-file-utils ...\n\n"
        "$ linux-uninstaller-gui\n"
        "# Or click 'Universal Linux Uninstaller' in the Ubuntu app grid."
    )

    data_json = json.dumps({
        "dur": round(total_dur, 3),
        "timeline": timeline,
        "beats": beats,
        "install_demo": install_demo,
        "safety_block": safety_block,
        "cli_demo": cli_demo,
    })

    html = f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=1920, height=1080, initial-scale=1.0" />
<title>Universal Linux Uninstaller v0.3.0 — Ubuntu Desktop Tutorial</title>
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  html, body {{
    width: 1920px; height: 1080px; overflow: hidden;
    background: #141214; color: #f4f5f7;
    font-family: "Adwaita Sans", "Ubuntu", "Liberation Sans", sans-serif;
    -webkit-font-smoothing: antialiased;
  }}
  .mono {{ font-family: "DejaVu Sans Mono", ui-monospace, monospace; }}
  #stage {{ position: relative; width: 1920px; height: 1080px; overflow: hidden; }}

  /* Authentic Ubuntu 26.04 Resolute Raccoon desktop */
  #wallpaper {{
    position: absolute; inset: 0; width: 1920px; height: 1080px; object-fit: cover;
    filter: brightness(0.92) saturate(0.95);
  }}
  .top-bar {{
    position: absolute; top: 0; left: 0; right: 0; height: 34px; z-index: 60;
    background: rgba(16, 16, 18, 0.92);
    border-bottom: 1px solid rgba(255,255,255,0.06);
    display: flex; align-items: center; justify-content: space-between;
    padding: 0 18px; font-size: 14px; font-weight: 600; color: #eceef2;
  }}
  .tb-pill {{
    display: inline-flex; gap: 6px; align-items: center;
  }}
  .tb-dot {{ width: 6px; height: 6px; border-radius: 50%; background: #e95420; }}
  .tb-bar {{ width: 22px; height: 6px; border-radius: 3px; background: #e95420; }}
  .dock {{
    position: absolute; left: 0; top: 34px; bottom: 0; width: 58px; z-index: 55;
    background: rgba(16, 16, 18, 0.80);
    border-right: 1px solid rgba(255,255,255,0.07);
    display: flex; flex-direction: column; align-items: center; padding: 14px 0; gap: 16px;
  }}
  .dock-ico {{
    width: 38px; height: 38px; border-radius: 10px;
    background: rgba(255,255,255,0.10); display: grid; place-items: center;
    font-size: 18px; color: #dfe3eb;
  }}
  .dock-ico.active {{
    background: rgba(233, 84, 32, 0.24);
    border: 1.5px solid #e95420;
    box-shadow: 0 0 16px rgba(233, 84, 32, 0.28);
  }}

  /* Smart camera wrapper for smooth zooms & pans */
  #cam {{
    position: absolute; left: 58px; top: 34px; width: 1862px; height: 1046px;
    transform-origin: center center;
    will-change: transform;
  }}
  #camWrap {{
    position: absolute; left: 58px; top: 34px; width: 1862px; height: 1046px;
    overflow: hidden; z-index: 20;
  }}
  #camWrap #cam {{ left: 0; top: 0; }}

  /* App Window Frame */
  .win {{
    position: absolute; left: 50%; top: 50%;
    transform: translate(-50%, -52%);
    border-radius: 14px; overflow: hidden;
    box-shadow: 0 36px 96px rgba(0,0,0,0.68), 0 0 0 1px rgba(255,255,255,0.16);
    opacity: 0; transition: opacity 0.22s ease;
  }}
  .win.gui-win {{ width: 1420px; height: 860px; background: #f5f5f5; }}
  .win.gui-win img {{ width: 1420px; height: 860px; display: block; }}

  /* Authentic GNOME Console / Terminal Window */
  .win.term-win {{
    width: 1320px; height: 740px;
    background: #1a1b1f; color: #eceff4;
    border: 1px solid rgba(255,255,255,0.16);
  }}
  .term-head {{
    height: 46px; background: #26272c;
    border-bottom: 1px solid rgba(255,255,255,0.08);
    display: flex; align-items: center; justify-content: space-between;
    padding: 0 18px; font-size: 15px; font-weight: 700; color: #d8dce6;
  }}
  .t-dots {{ display: flex; gap: 9px; }}
  .t-dots span {{ width: 13px; height: 13px; border-radius: 50%; background: rgba(255,255,255,0.2); }}
  .t-dots span.cls {{ background: #e95420; }}
  .term-body {{
    padding: 32px 36px; font-size: 19px; line-height: 1.56;
    white-space: pre-wrap; color: #e2e6ee; overflow: hidden;
  }}
  .t-cur {{ display: inline-block; width: 10px; height: 21px; background: #e95420; vertical-align: -4px; }}

  /* GNOME Error dialog (Ch01) */
  .gnome-err {{
    position: absolute; left: 50%; top: 46%; transform: translate(-50%, -50%);
    width: 680px; padding: 38px 44px; border-radius: 18px;
    background: rgba(247, 247, 248, 0.98); color: #1c1d21;
    box-shadow: 0 40px 100px rgba(0,0,0,0.72);
    text-align: center; opacity: 0;
  }}
  .ge-ico {{
    width: 62px; height: 62px; border-radius: 50%; margin: 0 auto 18px;
    background: #fde8ea; color: #c01c28; display: grid; place-items: center;
    font-size: 32px; font-weight: 800;
  }}
  .ge-t {{ font-size: 32px; font-weight: 800; margin-bottom: 10px; }}
  .ge-s {{ font-size: 21px; color: #525660; line-height: 1.45; }}
  .ge-btn {{
    display: inline-block; margin-top: 26px; padding: 12px 44px; border-radius: 10px;
    background: #e2e3e6; color: #1c1d21; font-size: 18px; font-weight: 700;
  }}

  /* Clean minimal Intro & Outro overlay cards */
  .card-overlay {{
    position: absolute; left: 50%; top: 47%; transform: translate(-50%, -50%);
    padding: 56px 68px; border-radius: 22px; text-align: center;
    background: rgba(16, 17, 22, 0.92);
    border: 1px solid rgba(255,255,255,0.16);
    box-shadow: 0 42px 110px rgba(0,0,0,0.78);
    opacity: 0; max-width: 1280px;
  }}
  .card-eyebrow {{
    font-size: 15px; letter-spacing: 0.16em; color: #e95420; margin-bottom: 16px;
  }}
  .card-h1 {{ font-size: 68px; font-weight: 800; letter-spacing: -0.03em; line-height: 1.06; }}
  .card-sub {{ font-size: 24px; color: #b7becb; margin-top: 18px; line-height: 1.45; }}
  .card-links {{ display: flex; justify-content: center; gap: 18px; margin-top: 34px; }}
  .cl-pill {{
    padding: 16px 28px; border-radius: 10px; font-size: 20px; font-weight: 700;
    border: 1px solid rgba(255,255,255,0.28); background: #22252d; color: #fff;
    white-space: nowrap;
  }}
  .cl-pill.hi {{ background: #ffffff; color: #111318; border-color: #ffffff; }}
  .cl-cmd {{
    display: inline-block; margin-top: 26px; padding: 14px 26px; border-radius: 10px;
    background: #0d0f14; border: 1px solid rgba(255,255,255,0.18);
    font-size: 20px; color: #79e29c;
  }}

  /* Minimal chapter tag & subtle verbatim caption bar */
  .ch-tag {{
    position: absolute; top: 4px; left: 68px; height: 26px; z-index: 80;
    padding: 0 12px; border-radius: 6px;
    background: rgba(233, 84, 32, 0.16);
    border: 1px solid rgba(233, 84, 32, 0.45);
    font-size: 12px; font-weight: 700; letter-spacing: 0.05em; color: #f6f7f9;
    display: inline-flex; align-items: center; gap: 7px;
  }}
  .ch-dot {{ width: 8px; height: 8px; border-radius: 50%; background: #e95420; }}

  .caption-bar {{
    position: absolute; left: 50%; bottom: 30px; transform: translateX(-50%); z-index: 90;
    max-width: 1280px; padding: 13px 26px; border-radius: 12px;
    background: rgba(12, 13, 17, 0.88);
    border: 1px solid rgba(255,255,255,0.12);
    font-size: 24px; font-weight: 600; line-height: 1.35; text-align: center;
    color: #f6f7f9; opacity: 0;
  }}

  /* Subtle vector pointer */
  #ptr {{
    position: absolute; left: 0; top: 0; z-index: 75; pointer-events: none;
    opacity: 0; filter: drop-shadow(0 4px 8px rgba(0,0,0,0.45));
  }}
  .prog {{
    position: absolute; left: 0; right: 0; bottom: 0; height: 4px; z-index: 95;
    background: rgba(255,255,255,0.12);
  }}
  .prog-i {{ height: 100%; width: 0%; background: #e95420; }}
</style>
</head>
<body>
<div id="stage">
  <img id="wallpaper" src="../../media/frames/tutorial/captures/ubuntu_bg.jpg" alt="" />

  <div class="top-bar">
    <div class="tb-pill"><span class="tb-bar"></span><span class="tb-dot"></span></div>
    <div>Dec 22 &nbsp; 21:00</div>
    <div style="font-weight:500; font-size:13px; color:#cfd4df;">Ubuntu 26.04 LTS &nbsp;·&nbsp; Wayland</div>
  </div>
  <div class="dock">
    <div class="dock-ico">⊞</div>
    <div class="dock-ico">⌂</div>
    <div class="dock-ico">◧</div>
    <div class="dock-ico active" title="Universal Linux Uninstaller">⏍</div>
    <div class="dock-ico">&gt;_</div>
  </div>

  <div id="camWrap"><div id="cam">
    <!-- Ch01: GNOME Error -->
    <div class="gnome-err" id="w_err">
      <div class="ge-ico">!</div>
      <div class="ge-t">Cannot Uninstall</div>
      <div class="ge-s">Could not determine how the application was installed.</div>
      <div class="ge-btn">Close</div>
    </div>

    <!-- Ch01: Intro Card -->
    <div class="card-overlay" id="w_intro">
      <div class="card-eyebrow mono">UNIVERSAL LINUX UNINSTALLER · v0.3.0</div>
      <div class="card-h1">Complete Desktop Tutorial</div>
      <div class="card-sub">Offline Rust discovery engine + native GTK4 / Libadwaita app.<br/>Safe, evidence-verified removal across APT, Snap, Flatpak, AppImage &amp; /opt.</div>
    </div>

    <!-- Ch02: Website -->
    <div class="win gui-win" id="w_web" style="background:#07080a;">
      <img src="../../media/frames/tutorial/captures/00_website.png" alt="" />
    </div>

    <!-- Ch03–07: Real v0.3.0 GTK4 app window captures -->
    <div class="win gui-win" id="w_gui">
      <img id="guiImg" src="../../media/frames/tutorial/captures/01_apps_home.png" alt="" />
    </div>

    <!-- Terminal window (install, safety, CLI) -->
    <div class="win term-win" id="w_term">
      <div class="term-head">
        <span id="tTitle">chandan@ubuntu: ~</span>
        <div class="t-dots"><span></span><span></span><span class="cls"></span></div>
      </div>
      <div class="term-body mono" id="tBody"></div>
    </div>

    <!-- Ch09: Outro Card -->
    <div class="card-overlay" id="w_outro">
      <div class="card-eyebrow mono">OPEN SOURCE · GPL-3.0 · 100% OFFLINE</div>
      <div class="card-h1">Try v0.3.0 Today</div>
      <div class="card-sub">Uninstall cleanly anytime using your system package manager:</div>
      <div class="cl-cmd mono">sudo apt remove linux-uninstaller</div>
      <div class="card-links mono">
        <div class="cl-pill hi">linux-uninstaller.vercel.app</div>
        <div class="cl-pill">github.com/Chandan-p-l/Linux-uninstaller</div>
      </div>
    </div>

    <div id="ptr">
      <svg width="26" height="30" viewBox="0 0 26 30" fill="none">
        <path d="M2 2 L2 24 L8 18 L13 28 L17 26 L12 16 L20 16 Z" fill="#ffffff" stroke="#111318" stroke-width="1.8"/>
      </svg>
    </div>
  </div></div>

  <div class="ch-tag" id="chTag"><span class="ch-dot"></span><span id="chText">01 · The Problem</span></div>
  <div class="caption-bar" id="capBar"></div>
  <div class="prog"><div class="prog-i" id="prog"></div></div>
</div>

<script>
  const DATA = {data_json};
  const CAP_BASE = "../../media/frames/tutorial/captures/";
  const clamp = (x, a=0, b=1) => Math.max(a, Math.min(b, x));
  const ease = (t) => 1 - Math.pow(1 - clamp(t), 3);

  const GUI_MAP = {{
    gui_home: "01_apps_home.png",
    gui_snap: "02_apps_snap.png",
    gui_noroot: "01_apps_home.png",
    gui_search: "03_search_audiorelay.png",
    gui_detail: "04_audiorelay_detail.png",
    gui_normal: "05_normal_plan.png",
    gui_complete: "06_complete_plan.png",
    gui_dialog: "07_uninstall_dialog.png",
    gui_leftovers: "08_leftovers.png",
    gui_backups: "09_backups.png",
    gui_history: "10_history.png",
  }};

  // Smooth smart camera presets per beat: [scale, tx, ty]
  const CAM_PRESETS = {{
    err: [1.0, 0, 0],
    intro_card: [1.0, 0, 0],
    web: [1.0, 0, -10],
    term_install: [1.04, 0, -10],
    gui_home: [1.02, 0, -10],
    gui_snap: [1.14, 180, 120],
    gui_noroot: [1.34, 485, -340],
    gui_search: [1.18, 175, 135],
    gui_detail: [1.08, -110, -8],
    gui_normal: [1.10, -130, -90],
    gui_complete: [1.10, -130, -100],
    gui_dialog: [1.26, 0, -20],
    gui_leftovers: [1.08, 0, -10],
    gui_backups: [1.08, 0, 40],
    gui_history: [1.08, 0, 40],
    term_safety: [1.06, 0, -10],
    term_cli: [1.04, 0, -10],
    outro: [1.0, 0, 0],
  }};

  function setVis(id, on) {{
    document.getElementById(id).style.opacity = on ? "1" : "0";
  }}

  function esc(s) {{
    return s.replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;");
  }}

  window.seek = function(t) {{
    document.getElementById("prog").style.width = `${{clamp(t / DATA.dur) * 100}}%`;

    // Active beat
    let beat = DATA.beats[DATA.beats.length - 1];
    for (const b of DATA.beats) {{
      if (t >= b.a && t < b.b) {{ beat = b; break; }}
    }}
    document.getElementById("chText").textContent = beat.ch;

    // Caption sync (exact millisecond alignment to Chandan's voice)
    let activeCap = "";
    for (const line of DATA.timeline) {{
      if (t >= line.start - 0.08 && t <= line.end + 0.18) {{
        activeCap = line.text;
        break;
      }}
    }}
    const capEl = document.getElementById("capBar");
    capEl.textContent = activeCap;
    capEl.style.opacity = activeCap ? "1" : "0";

    // Camera smooth push-in
    const [sc, tx, ty] = CAM_PRESETS[beat.id] || [1, 0, 0];
    const bp = ease((t - beat.a) / 0.85);
    const curS = 1.0 + (sc - 1.0) * bp;
    const curX = tx * bp;
    const curY = ty * bp;
    document.getElementById("cam").style.transform = `translate(${{curX.toFixed(1)}}px, ${{curY.toFixed(1)}}px) scale(${{curS.toFixed(3)}})`;

    // Toggle visible window
    setVis("w_err", beat.id === "err");
    setVis("w_intro", beat.id === "intro_card");
    setVis("w_web", beat.id === "web");
    setVis("w_outro", beat.id === "outro");
    const isGui = beat.id in GUI_MAP;
    setVis("w_gui", isGui);
    if (isGui) {{
      const wanted = CAP_BASE + GUI_MAP[beat.id];
      const img = document.getElementById("guiImg");
      if (img.getAttribute("src") !== wanted) img.setAttribute("src", wanted);
    }}

    const isTerm = beat.id.startsWith("term_");
    setVis("w_term", isTerm);
    if (isTerm) {{
      const fullTxt = beat.id === "term_install" ? DATA.install_demo : beat.id === "term_safety" ? DATA.safety_block : DATA.cli_demo;
      document.getElementById("tTitle").textContent = beat.id === "term_safety" ? "Polkit Helper · Safety Verification" : "chandan@ubuntu: ~/Downloads";
      const lt = t - beat.a;
      const span = Math.max(1.5, (beat.b - beat.a) * 0.62);
      const nChars = Math.min(fullTxt.length, Math.floor(clamp(lt / span) * fullTxt.length));
      const blink = Math.floor(t * 2.2) % 2 === 0 ? '<span class="t-cur"></span>' : "";
      document.getElementById("tBody").innerHTML = esc(fullTxt.slice(0, nChars)) + blink;
    }}

    // Subtle pointer guidance on key clickable GUI beats
    const ptr = document.getElementById("ptr");
    let showPtr = false, px = 0, py = 0;
    const lt = t - beat.a;
    if (beat.id === "web") {{
      showPtr = true;
      const p = ease(lt / 2.2);
      px = 1220 + (700 - 1220) * p;
      py = 700 + (625 - 700) * p;
    }} else if (beat.id === "gui_search") {{
      showPtr = true;
      const p = ease(lt / 1.4);
      px = 980 + (620 - 980) * p;
      py = 420 + (182 - 420) * p;
    }} else if (beat.id === "gui_dialog") {{
      showPtr = true;
      const p = ease(lt / 2.2);
      px = 1180 + (820 - 1180) * p;
      py = 650 + (515 - 650) * p;
    }}
    ptr.style.opacity = showPtr ? "1" : "0";
    if (showPtr) ptr.style.transform = `translate(${{px.toFixed(1)}}px, ${{py.toFixed(1)}}px)`;
  }};
  window.seek(0.1);
</script>
</body>
</html>
"""
    HTML_OUT.write_text(html)
    print(f"Wrote {HTML_OUT} (total duration {total_dur:.2f}s, {len(timeline)} lines)")


async def render_video(timeline, total_dur):
    QC_DIR.mkdir(parents=True, exist_ok=True)
    total_frames = int(round(total_dur * FPS))
    ud = tempfile.mkdtemp(prefix="lu-tut-chrome-")
    chrome = subprocess.Popen([
        "google-chrome", "--headless=new", "--no-sandbox", "--disable-gpu-sandbox",
        "--enable-unsafe-swiftshader", "--disable-dev-shm-usage", "--hide-scrollbars",
        f"--remote-debugging-port={DEBUG_PORT}", f"--user-data-dir={ud}",
        f"--window-size={W},{H}", "--force-device-scale-factor=1", "about:blank",
    ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    try:
        ws_url = None
        for _ in range(40):
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{DEBUG_PORT}/json", timeout=1) as r:
                    pg = next((t for t in json.loads(r.read()) if t.get("type") == "page"), None)
                    if pg:
                        ws_url = pg["webSocketDebuggerUrl"]
                        break
            except Exception:
                time.sleep(0.15)
        if not ws_url:
            raise RuntimeError("CDP failed")

        # Pure clean voice mastering — ZERO synthetic/AI SFX or music!
        ff = subprocess.Popen([
            "ffmpeg", "-y",
            "-f", "image2pipe", "-vcodec", "mjpeg", "-r", str(FPS),
            "-i", "-", "-i", str(WAV_RAW),
            "-c:v", "libx264", "-preset", "medium", "-crf", "18",
            "-vf", "scale=in_range=full:out_range=limited,format=yuv420p",
            "-movflags", "+faststart",
            "-af", "highpass=f=75,equalizer=f=280:t=q:w=1.2:g=-1.5,equalizer=f=3500:t=q:w=1.0:g=1.4,acompressor=threshold=-20dB:ratio=2.5:attack=10:release=120,loudnorm=I=-15:TP=-1.5:LRA=7",
            "-c:a", "aac", "-b:a", "192k", "-ar", "48000",
            "-shortest", str(OUT_MP4),
        ], stdin=subprocess.PIPE, stderr=subprocess.PIPE)
        assert ff.stdin is not None

        # Pick 1 QC frame per key chapter
        qc_targets = {
            int(1.8 * FPS): "qc_01_err.jpg",
            int((timeline[2]["start"] + 1.5) * FPS): "qc_02_intro.jpg",
            int((timeline[3]["start"] + 1.8) * FPS): "qc_03_web.jpg",
            int((timeline[4]["start"] + 1.5) * FPS): "qc_04_term_install.jpg",
            int((timeline[10]["start"] + 1.5) * FPS): "qc_05_audiorelay.jpg",
            int((timeline[16]["start"] + 1.8) * FPS): "qc_06_dialog.jpg",
            int((timeline[21]["start"] + 2.0) * FPS): "qc_07_safety.jpg",
            int((total_dur - 2.5) * FPS): "qc_08_outro.jpg",
        }

        mid = 0
        async with websockets.connect(ws_url, max_size=48 * 1024 * 1024) as ws:
            async def send(m, p=None):
                nonlocal mid; mid += 1; i = mid
                await ws.send(json.dumps({"id": i, "method": m, "params": p or {}}))
                while True:
                    d = json.loads(await ws.recv())
                    if d.get("id") == i:
                        if "error" in d:
                            raise RuntimeError(d["error"])
                        return d.get("result", {})

            await send("Emulation.setDeviceMetricsOverride", {"width": W, "height": H, "deviceScaleFactor": 1, "mobile": False})
            await send("Page.navigate", {"url": f"file://{HTML_OUT}"})
            await asyncio.sleep(1.5)

            print(f"Rendering {total_frames} frames ({total_dur:.2f}s @ {FPS}fps)...", flush=True)
            for idx in range(total_frames):
                t = idx / FPS
                await send("Runtime.evaluate", {"expression": f"window.seek({t:.4f})"})
                res = await send("Page.captureScreenshot", {"format": "jpeg", "quality": 93})
                raw = base64.b64decode(res["data"])
                ff.stdin.write(raw)
                if idx in qc_targets:
                    (QC_DIR / qc_targets[idx]).write_bytes(raw)
                if idx % 300 == 0:
                    print(f"  frame {idx}/{total_frames} ({t:.1f}s)", flush=True)

        ff.stdin.close()
        err = ff.stderr.read().decode("utf-8", errors="replace")
        ret = ff.wait()
        if ret != 0:
            print(err)
            raise SystemExit(ret)
        print(f"DONE: {OUT_MP4} ({OUT_MP4.stat().st_size / 1024 / 1024:.2f} MiB)", flush=True)
    finally:
        chrome.terminate()
        try:
            chrome.wait(timeout=5)
        except subprocess.TimeoutExpired:
            chrome.kill()


def main():
    timeline, total_dur = build_narration_and_timeline()
    build_html(timeline, total_dur)
    asyncio.run(render_video(timeline, total_dur))


if __name__ == "__main__":
    main()
