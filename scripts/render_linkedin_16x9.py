#!/usr/bin/env python3
"""
Renders scripts/linkedin_film_16x9.html via headless Google Chrome (CDP) into a
1920x1080 16:9 30fps H.264 LinkedIn launch film with numpy tactile audio.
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
HTML = ROOT / "scripts" / "linkedin_film_16x9.html"
MEDIA = ROOT / "media"
FRAMES_DIR = MEDIA / "frames" / "qc16x9"
WAV_PATH = FRAMES_DIR / "audio_16x9.wav"
OUT_MP4 = MEDIA / "linux-uninstaller-linkedin-16x9.mp4"

W, H = 1920, 1080
FPS = 30
DURATION = 30.0
TOTAL_FRAMES = int(FPS * DURATION)
SR = 48000
DEBUG_PORT = 9235


def lp(sig, cutoff):
    rc = 1.0 / (2.0 * math.pi * cutoff)
    dt = 1.0 / SR
    a = dt / (rc + dt)
    out = np.empty_like(sig)
    y = 0.0
    for i in range(len(sig)):
        y += a * (sig[i] - y)
        out[i] = y
    return out


def synth_audio(path: Path):
    rng = np.random.default_rng(7)
    n = int(SR * DURATION)
    L = np.zeros(n, dtype=np.float32)
    R = np.zeros(n, dtype=np.float32)

    def add(ts, sl, sr=None):
        if sr is None:
            sr = sl
        i = int(ts * SR)
        if i >= n or i < 0:
            return
        e = min(n, i + len(sl))
        m = e - i
        L[i:e] += sl[:m]
        R[i:e] += sr[:m]

    def sub(ts, gain=0.38, dur=0.36, f0=118.0, f1=42.0):
        m = int(SR * dur)
        t = np.arange(m, dtype=np.float32) / SR
        f = f1 + (f0 - f1) * np.exp(-t * 15.0)
        ph = 2.0 * np.pi * np.cumsum(f) / SR
        s = (np.sin(ph) + 0.22 * np.tanh(1.6 * np.sin(ph))) * np.exp(-t * 9.0) * np.minimum(1.0, t / 0.004) * gain
        add(ts, s)

    def swoosh(ts, dur=0.32, gain=0.22):
        m = int(SR * dur)
        t = np.arange(m, dtype=np.float32) / SR
        noise = rng.standard_normal(m).astype(np.float32)
        env = np.sin(np.pi * np.clip(t / dur, 0, 1)) ** 2.1
        s = lp(noise, 1300.0) * env * gain
        add(ts, s * 0.95, s * 1.05)

    def click(ts, gain=0.11):
        m = int(SR * 0.022)
        t = np.arange(m, dtype=np.float32) / SR
        noise = rng.standard_normal(m).astype(np.float32)
        hp = noise - lp(noise, 1750.0)
        s = (hp * np.exp(-t * 250.0) * 0.65 + np.sin(2 * np.pi * 430 * t) * np.exp(-t * 270.0) * 0.45) * gain
        add(ts, s)

    def chord(ts, dur, freqs, gain=0.085):
        m = int(SR * dur)
        t = np.arange(m, dtype=np.float32) / SR
        env = np.minimum(1.0, t / 0.22) * np.minimum(1.0, (dur - t) / 0.55)
        sl = np.zeros(m, dtype=np.float32)
        sr = np.zeros(m, dtype=np.float32)
        for f in freqs:
            sl += np.sin(2 * np.pi * f * 0.998 * t) + 0.2 * np.sin(4 * np.pi * f * t)
            sr += np.sin(2 * np.pi * f * 1.002 * t) + 0.2 * np.sin(4 * np.pi * f * t)
        k = max(1.0, len(freqs))
        add(ts, lp(sl / k, 860.0) * env * gain, lp(sr / k, 860.0) * env * gain)

    def chime(ts, gain=0.14):
        m = int(SR * 1.8)
        t = np.arange(m, dtype=np.float32) / SR
        env = np.exp(-t * 2.4) * np.minimum(1.0, t / 0.01)
        s = (np.sin(2 * np.pi * 523.25 * t) * 0.55 + np.sin(2 * np.pi * 659.25 * t) * 0.35 + np.sin(2 * np.pi * 1046.5 * t) * 0.2) * env * gain
        add(ts, s * 0.95, s)

    # Nocturnal minimal chord arc matching website mood (synced to 8 live-animated scenes)
    chord(0.0, 3.3, [110.0, 164.81, 220.0, 261.63], 0.085)
    chord(3.2, 3.7, [130.81, 196.0, 246.94, 293.66], 0.085)
    chord(6.8, 4.7, [110.0, 164.81, 220.0, 329.63], 0.095)
    chord(11.4, 4.7, [87.31, 130.81, 174.61, 220.0], 0.09)
    chord(16.0, 4.5, [130.81, 196.0, 261.63, 329.63], 0.09)
    chord(20.4, 3.5, [98.0, 146.83, 196.0, 246.94], 0.09)
    chord(23.8, 3.3, [130.81, 196.0, 261.63, 329.63], 0.10)
    chord(27.0, 3.0, [110.0, 164.81, 220.0, 329.63], 0.095)

    # Subtle 120 BPM pulse
    b = 3.2
    while b < 27.0:
        sub(b, gain=0.13, dur=0.18, f0=92.0, f1=44.0)
        b += 0.5

    # Transitions
    for ts in [0.02, 1.62, 3.16, 6.76, 11.36, 15.96, 20.36, 23.76, 26.96]:
        swoosh(ts, 0.30, 0.22)
    for ts in [1.62, 3.2, 6.8, 11.4, 16.0, 20.4, 23.8, 27.0]:
        sub(ts, 0.34, 0.32)

    # S2 cursor click + S4 Polkit stamp hits + S5 typing ticks + S7/S8 chimes
    click(5.32, 0.18)
    sub(11.75, 0.38, 0.24, 125.0, 38.0)
    sub(13.05, 0.38, 0.24, 125.0, 38.0)
    chime(14.35, 0.11)
    for i in range(18):
        click(16.18 + i * 0.055, 0.065)
    for i in range(7):
        click(18.10 + i * 0.14, 0.09)
    chime(23.95, 0.13)
    chime(27.25, 0.15)

    # Stereo multi-tap ambience
    for ms, g in [(115, 0.15), (245, 0.09), (400, 0.05)]:
        d = int(SR * ms / 1000)
        L[d:] += R[:-d] * g
        R[d:] += L[:-d] * g

    fi, fo = int(SR * 0.08), int(SR * 0.55)
    L[:fi] *= np.linspace(0, 1, fi); R[:fi] *= np.linspace(0, 1, fi)
    L[-fo:] *= np.linspace(1, 0, fo); R[-fo:] *= np.linspace(1, 0, fo)

    pk = max(1e-6, float(max(np.max(np.abs(L)), np.max(np.abs(R)))))
    sc = min(1.0, 0.9 / pk)
    pcm = (np.clip(np.stack([L * sc, R * sc], axis=1), -0.99, 0.99) * 32767.0).astype("<i2")
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(2); wf.setsampwidth(2); wf.setframerate(SR)
        wf.writeframes(pcm.tobytes())


async def main():
    FRAMES_DIR.mkdir(parents=True, exist_ok=True)
    print("Synthesizing 16:9 studio audio...")
    synth_audio(WAV_PATH)

    ud = tempfile.mkdtemp(prefix="lu-chrome-16x9-")
    chrome = subprocess.Popen([
        "google-chrome", "--headless=new", "--no-sandbox", "--disable-gpu-sandbox",
        "--enable-unsafe-swiftshader", "--disable-dev-shm-usage", "--hide-scrollbars",
        f"--remote-debugging-port={DEBUG_PORT}", f"--user-data-dir={ud}",
        f"--window-size={W},{H}", "--force-device-scale-factor=1", "about:blank"
    ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    try:
        ws_url = None
        for _ in range(40):
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{DEBUG_PORT}/json", timeout=1) as r:
                    p = next((t for t in json.loads(r.read()) if t.get("type") == "page"), None)
                    if p: ws_url = p["webSocketDebuggerUrl"]; break
            except Exception:
                time.sleep(0.15)
        if not ws_url:
            raise RuntimeError("CDP connection failed")

        ff = subprocess.Popen([
            "ffmpeg", "-y",
            "-f", "image2pipe", "-vcodec", "png", "-r", str(FPS),
            "-i", "-", "-i", str(WAV_PATH),
            "-c:v", "libx264", "-preset", "medium", "-crf", "17",
            "-pix_fmt", "yuv420p", "-movflags", "+faststart",
            "-af", "loudnorm=I=-14.5:TP=-1.5:LRA=8",
            "-c:a", "aac", "-b:a", "192k", "-ar", "48000",
            "-shortest", str(OUT_MP4)
        ], stdin=subprocess.PIPE, stderr=subprocess.PIPE)
        assert ff.stdin is not None

        qc = {
            24: "s1_err.png", 68: "s1_fix.png", 164: "s2_hero.png",
            250: "s3_wb.png", 448: "s4_pipe.png", 568: "s5_term.png",
            665: "s6_ht.png", 760: "s7_rel.png", 865: "s8_wave.png",
        }
        mid = 0
        async with websockets.connect(ws_url, max_size=48 * 1024 * 1024) as ws:
            async def send(m, p=None):
                nonlocal mid; mid += 1; i = mid
                await ws.send(json.dumps({"id": i, "method": m, "params": p or {}}))
                while True:
                    d = json.loads(await ws.recv())
                    if d.get("id") == i:
                        if "error" in d: raise RuntimeError(d["error"])
                        return d.get("result", {})

            await send("Emulation.setDeviceMetricsOverride", {"width": W, "height": H, "deviceScaleFactor": 1, "mobile": False})
            await send("Page.navigate", {"url": f"file://{HTML}"})
            await asyncio.sleep(1.0)

            print(f"Capturing {TOTAL_FRAMES} 1920x1080 frames...")
            for idx in range(TOTAL_FRAMES):
                t = idx / FPS
                await send("Runtime.evaluate", {"expression": f"window.seek({t:.5f})"})
                res = await send("Page.captureScreenshot", {"format": "png"})
                raw = base64.b64decode(res["data"])
                ff.stdin.write(raw)
                if idx in qc:
                    (FRAMES_DIR / qc[idx]).write_bytes(raw)
                if idx % 150 == 0:
                    print(f"  frame {idx}/{TOTAL_FRAMES} ({t:.1f}s)")

        ff.stdin.close()
        err = ff.stderr.read().decode("utf-8", errors="replace")
        ret = ff.wait()
        if ret != 0:
            print(err)
            raise SystemExit(ret)
        print(f"Done: {OUT_MP4} ({OUT_MP4.stat().st_size / 1024 / 1024:.2f} MiB)")
        print("Applying real studio music + recorded SFX mix...")
        subprocess.check_call(["python3", str(ROOT / "scripts" / "mix_studio_audio_16x9.py")])
    finally:
        chrome.terminate()
        try: chrome.wait(timeout=5)
        except subprocess.TimeoutExpired: chrome.kill()


if __name__ == "__main__":
    asyncio.run(main())
