#!/usr/bin/env python3
"""
Renders scripts/linkedin_film.html through headless Google Chrome (CDP) into a
crisp 1080x1350 30fps H.264 LinkedIn launch film with studio-style numpy SFX audio.
"""

import asyncio
import base64
import json
import math
import subprocess
import tempfile
import time
import urllib.request
import wave
from pathlib import Path
import numpy as np
import websockets

ROOT = Path(__file__).resolve().parent.parent
HTML = ROOT / "scripts" / "linkedin_film.html"
MEDIA = ROOT / "media"
FRAMES_DIR = MEDIA / "frames"
WAV_PATH = FRAMES_DIR / "film_audio_v2.wav"
OUT_MP4 = MEDIA / "linux-uninstaller-linkedin.mp4"

W, H = 1080, 1350
FPS = 30
DURATION = 24.0
TOTAL_FRAMES = int(FPS * DURATION)
SR = 48000
DEBUG_PORT = 9223


def lowpass_1pole(sig, cutoff_hz):
    rc = 1.0 / (2.0 * math.pi * cutoff_hz)
    dt = 1.0 / SR
    alpha = dt / (rc + dt)
    out = np.empty_like(sig)
    y = 0.0
    for i in range(len(sig)):
        y += alpha * (sig[i] - y)
        out[i] = y
    return out


def synth_studio_audio(path: Path):
    """Natural-feeling audio bed: filtered noise swooshes, tactile sub-thumps,
    soft mechanical clicks, warm chord swells, multi-tap reverb tail."""
    rng = np.random.default_rng(42)
    n = int(SR * DURATION)
    left = np.zeros(n, dtype=np.float32)
    right = np.zeros(n, dtype=np.float32)

    def add_stereo(start_s, seg_l, seg_r=None):
        if seg_r is None:
            seg_r = seg_l
        idx = int(start_s * SR)
        if idx >= n or idx < 0:
            return
        end = min(n, idx + len(seg_l))
        ln = end - idx
        left[idx:end] += seg_l[:ln]
        right[idx:end] += seg_r[:ln]

    def sub_hit(start_s, gain=0.45, dur=0.38, f0=115.0, f1=42.0):
        m = int(SR * dur)
        t = np.arange(m, dtype=np.float32) / SR
        freq = f1 + (f0 - f1) * np.exp(-t * 16.0)
        phase = 2.0 * np.pi * np.cumsum(freq) / SR
        env = np.exp(-t * 9.5) * np.minimum(1.0, t / 0.004)
        s = (np.sin(phase) + 0.25 * np.tanh(1.8 * np.sin(phase))) * env * gain
        add_stereo(start_s, s)

    def swoosh(start_s, dur=0.32, gain=0.22, pan=0.0):
        m = int(SR * dur)
        t = np.arange(m, dtype=np.float32) / SR
        noise = rng.standard_normal(m).astype(np.float32)
        env = np.sin(np.pi * np.clip(t / dur, 0, 1)) ** 2.2
        # Soft air sweep using two-pass smoothing
        smooth = lowpass_1pole(noise, 1400.0)
        air = (noise - lowpass_1pole(noise, 2600.0)) * 0.35 + smooth * 0.9
        s = air * env * gain
        add_stereo(start_s, s * (1.0 - max(0.0, pan)), s * (1.0 + min(0.0, pan)))

    def key_click(start_s, gain=0.14):
        m = int(SR * 0.022)
        t = np.arange(m, dtype=np.float32) / SR
        noise = rng.standard_normal(m).astype(np.float32)
        hp = noise - lowpass_1pole(noise, 1800.0)
        body = np.sin(2.0 * np.pi * (420.0 + rng.uniform(-60, 60)) * t) * np.exp(-t * 280.0)
        s = (hp * np.exp(-t * 240.0) * 0.7 + body * 0.5) * gain
        pan = rng.uniform(-0.18, 0.18)
        add_stereo(start_s, s * (1.0 - pan), s * (1.0 + pan))

    def warm_chord(start_s, dur, freqs, gain=0.10):
        m = int(SR * dur)
        t = np.arange(m, dtype=np.float32) / SR
        env = np.minimum(1.0, t / 0.18) * np.minimum(1.0, (dur - t) / 0.45)
        sig_l = np.zeros(m, dtype=np.float32)
        sig_r = np.zeros(m, dtype=np.float32)
        for f in freqs:
            sig_l += np.sin(2.0 * np.pi * f * 0.998 * t) + 0.25 * np.sin(4.0 * np.pi * f * t)
            sig_r += np.sin(2.0 * np.pi * f * 1.002 * t) + 0.25 * np.sin(4.0 * np.pi * f * t)
        norm = max(1.0, len(freqs))
        sig_l = lowpass_1pole(sig_l / norm, 900.0) * env * gain
        sig_r = lowpass_1pole(sig_r / norm, 900.0) * env * gain
        add_stereo(start_s, sig_l, sig_r)

    def glass_chime(start_s, gain=0.16):
        dur = 1.6
        m = int(SR * dur)
        t = np.arange(m, dtype=np.float32) / SR
        env = np.exp(-t * 2.7) * np.minimum(1.0, t / 0.008)
        s = (
            np.sin(2.0 * np.pi * 523.25 * t) * 0.55
            + np.sin(2.0 * np.pi * 659.25 * t) * 0.35 * np.exp(-t * 0.8)
            + np.sin(2.0 * np.pi * 1046.5 * t) * 0.22 * np.exp(-t * 1.8)
        ) * env * gain
        add_stereo(start_s, s * 0.95, s)

    # Warm minimal chord progression (A minor -> F -> C -> G -> Am resolve)
    warm_chord(0.0, 2.7, [110.0, 164.81, 220.0, 261.63], 0.085)
    warm_chord(2.6, 3.7, [130.81, 196.0, 246.94, 293.66], 0.085)
    warm_chord(6.2, 4.7, [110.0, 164.81, 220.0, 329.63], 0.09)
    warm_chord(10.8, 4.1, [87.31, 130.81, 174.61, 220.0], 0.085)
    warm_chord(14.8, 4.5, [130.81, 196.0, 261.63, 329.63], 0.10)
    warm_chord(19.2, 2.7, [98.0, 146.83, 196.0, 246.94], 0.09)
    warm_chord(21.8, 2.2, [110.0, 164.81, 220.0, 329.63], 0.095)

    # Subtle 125 BPM rhythmic kick pulse (quiet & tasteful)
    beat = 0.0
    while beat < 21.8:
        if beat >= 2.6:
            sub_hit(beat, gain=0.14, dur=0.18, f0=95.0, f1=44.0)
        beat += 0.48

    # Scene transitions: crisp air swoosh + sub hit
    for ts in [0.02, 1.05, 2.55, 6.15, 10.75, 14.75, 19.15, 21.75]:
        swoosh(ts, dur=0.28, gain=0.22)
    for ts in [1.15, 2.6, 6.2, 14.8, 19.2, 21.8]:
        sub_hit(ts, gain=0.34, dur=0.34)

    # Typing clicks for `$ linux-uninstaller scan` (6.2 -> 6.9s)
    for i in range(14):
        key_click(6.24 + i * 0.048, gain=0.10)

    # Format ticker subtle ticks (2.6 -> 5.8s)
    for i in range(8):
        key_click(2.65 + i * 0.4, gain=0.075)

    # Safety stamp hits (`BLOCKED`, `BLOCKED`, `-> APT`)
    sub_hit(11.82, gain=0.38, dur=0.26, f0=125.0, f1=38.0)
    sub_hit(12.24, gain=0.38, dur=0.26, f0=125.0, f1=38.0)
    glass_chime(12.68, gain=0.09)

    # Final brand lock-in chime
    glass_chime(22.0, gain=0.14)

    # Gentle stereo multi-tap ambience tail
    for delay_ms, g in [(110, 0.16), (235, 0.10), (390, 0.06)]:
        d = int(SR * delay_ms / 1000)
        left[d:] += right[:-d] * g
        right[d:] += left[:-d] * g

    # Fade in/out cleanly
    fi = int(SR * 0.08)
    fo = int(SR * 0.5)
    left[:fi] *= np.linspace(0, 1, fi)
    right[:fi] *= np.linspace(0, 1, fi)
    left[-fo:] *= np.linspace(1, 0, fo)
    right[-fo:] *= np.linspace(1, 0, fo)

    # Soft clip safety & write stereo 16-bit PCM WAV
    peak = max(1e-6, float(max(np.max(np.abs(left)), np.max(np.abs(right)))))
    scale = min(1.0, 0.9 / peak)
    stereo = np.stack([left * scale, right * scale], axis=1)
    pcm = (np.clip(stereo, -0.99, 0.99) * 32767.0).astype("<i2")

    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        wf.writeframes(pcm.tobytes())


async def capture_frames():
    FRAMES_DIR.mkdir(parents=True, exist_ok=True)
    print("Synthesizing tactile studio audio...")
    synth_studio_audio(WAV_PATH)

    user_data = tempfile.mkdtemp(prefix="lu-chrome-film-")
    chrome = subprocess.Popen(
        [
            "google-chrome",
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu-sandbox",
            "--enable-unsafe-swiftshader",
            "--disable-dev-shm-usage",
            "--hide-scrollbars",
            f"--remote-debugging-port={DEBUG_PORT}",
            f"--user-data-dir={user_data}",
            f"--window-size={W},{H}",
            "--force-device-scale-factor=1",
            "about:blank",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )

    try:
        # Wait for CDP target list
        ws_url = None
        for _ in range(40):
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{DEBUG_PORT}/json", timeout=1) as resp:
                    targets = json.loads(resp.read().decode())
                    page = next((t for t in targets if t.get("type") == "page"), None)
                    if page:
                        ws_url = page["webSocketDebuggerUrl"]
                        break
            except Exception:
                time.sleep(0.15)
        if not ws_url:
            raise RuntimeError("Could not connect to headless Chrome CDP")

        ff_cmd = [
            "ffmpeg", "-y",
            "-f", "image2pipe", "-vcodec", "png", "-r", str(FPS),
            "-i", "-",
            "-i", str(WAV_PATH),
            "-c:v", "libx264", "-preset", "medium", "-crf", "17",
            "-pix_fmt", "yuv420p", "-movflags", "+faststart",
            "-af", "loudnorm=I=-14.5:TP=-1.5:LRA=8",
            "-c:a", "aac", "-b:a", "192k", "-ar", "48000",
            "-shortest",
            str(OUT_MP4),
        ]
        ff = subprocess.Popen(ff_cmd, stdin=subprocess.PIPE, stderr=subprocess.PIPE)
        assert ff.stdin is not None

        qc_map = {
            15: "v2_01_err.png",
            58: "v2_02_slash.png",
            120: "v2_03_ticker.png",
            265: "v2_04_terminal.png",
            395: "v2_05_safety.png",
            515: "v2_06_website.png",
            615: "v2_07_size.png",
            695: "v2_08_cta.png",
        }

        msg_id = 0
        async with websockets.connect(ws_url, max_size=32 * 1024 * 1024) as ws:
            async def send(method, params=None):
                nonlocal msg_id
                msg_id += 1
                mid = msg_id
                await ws.send(json.dumps({"id": mid, "method": method, "params": params or {}}))
                while True:
                    raw = await ws.recv()
                    data = json.loads(raw)
                    if data.get("id") == mid:
                        if "error" in data:
                            raise RuntimeError(f"CDP error in {method}: {data['error']}")
                        return data.get("result", {})

            await send("Emulation.setDeviceMetricsOverride", {
                "width": W, "height": H, "deviceScaleFactor": 1, "mobile": False
            })
            await send("Page.navigate", {"url": f"file://{HTML}"})
            await asyncio.sleep(0.8)

            print(f"Capturing {TOTAL_FRAMES} CSS3D frames via Chrome CDP...")
            for idx in range(TOTAL_FRAMES):
                t = idx / FPS
                await send("Runtime.evaluate", {"expression": f"window.seek({t:.5f})"})
                res = await send("Page.captureScreenshot", {"format": "png"})
                png_bytes = base64.b64decode(res["data"])
                ff.stdin.write(png_bytes)
                if idx in qc_map:
                    (FRAMES_DIR / qc_map[idx]).write_bytes(png_bytes)
                if idx % 120 == 0:
                    print(f"  frame {idx}/{TOTAL_FRAMES} ({t:.1f}s)")

        ff.stdin.close()
        stderr = ff.stderr.read().decode("utf-8", errors="replace")
        ret = ff.wait()
        if ret != 0:
            print(stderr)
            raise SystemExit(ret)
        print(f"Done: {OUT_MP4} ({OUT_MP4.stat().st_size / 1024 / 1024:.2f} MiB)")
    finally:
        chrome.terminate()
        try:
            chrome.wait(timeout=5)
        except subprocess.TimeoutExpired:
            chrome.kill()


if __name__ == "__main__":
    asyncio.run(capture_frames())
