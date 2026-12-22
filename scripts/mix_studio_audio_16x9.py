#!/usr/bin/env python3
"""
Studio audio mixer for media/linux-uninstaller-linkedin-16x9.mp4.
Replaces synthetic Python sine/noise SFX with real royalty-free Mixkit studio
music ("Deep Urban") + real recorded Mixkit interface/whoosh/typing SFX +
real Ubuntu Yaru desktop audio cues.

All Mixkit assets are used under the Mixkit Free License (no attribution required)
and Ubuntu Yaru sounds are installed locally on Ubuntu 26.04.
"""

import subprocess
import urllib.request
from pathlib import Path
import wave
import numpy as np

ROOT = Path(__file__).resolve().parent.parent
CACHE = ROOT / "media" / "frames" / "sfx_cache"
VIDEO = ROOT / "media" / "linux-uninstaller-linkedin-16x9.mp4"
OUT_WAV = ROOT / "media" / "frames" / "qc16x9" / "studio_mix_16x9.wav"
OUT_TMP = ROOT / "media" / "linux-uninstaller-linkedin-16x9.mux.mp4"

SR = 48000
DURATION = 30.0
N = int(SR * DURATION)

MIXKIT_ASSETS = {
    "deep_urban.mp3": "https://assets.mixkit.co/music/371/371.mp3",
    "sfx_1457_1457-preview.mp3": "https://assets.mixkit.co/active_storage/sfx/1457/1457-preview.mp3",
    "sfx_1491_1491-preview.mp3": "https://assets.mixkit.co/active_storage/sfx/1491/1491-preview.mp3",
    "sfx_1492_1492-preview.mp3": "https://assets.mixkit.co/active_storage/sfx/1492/1492-preview.mp3",
    "sfx_900_900-preview.mp3": "https://assets.mixkit.co/active_storage/sfx/900/900-preview.mp3",
    "sfx_2568_2568-preview.mp3": "https://assets.mixkit.co/active_storage/sfx/2568/2568-preview.mp3",
    "sfx_2575_2575-preview.mp3": "https://assets.mixkit.co/active_storage/sfx/2575/2575-preview.mp3",
    "sfx_2532_2532-preview.mp3": "https://assets.mixkit.co/active_storage/sfx/2532/2532-preview.mp3",
}


def ensure_assets():
    CACHE.mkdir(parents=True, exist_ok=True)
    for fname, url in MIXKIT_ASSETS.items():
        p = CACHE / fname
        if not p.exists() or p.stat().st_size < 1024:
            print(f"Downloading {fname}...")
            req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
            with urllib.request.urlopen(req, timeout=20) as r:
                p.write_bytes(r.read())


def load_stereo(path: Path, start: float = 0.0, dur: float | None = None, pitch: float = 1.0) -> np.ndarray:
    cmd = ["ffmpeg", "-v", "error"]
    if start > 0:
        cmd += ["-ss", f"{start:.3f}"]
    cmd += ["-i", str(path)]
    if dur is not None:
        cmd += ["-t", f"{dur:.3f}"]
    af = []
    if abs(pitch - 1.0) > 1e-3:
        af.append(f"asetrate={int(SR * pitch)},aresample={SR}")
    if af:
        cmd += ["-af", ",".join(af)]
    cmd += ["-ac", "2", "-ar", str(SR), "-f", "f32le", "-"]
    raw = subprocess.check_output(cmd)
    arr = np.frombuffer(raw, dtype=np.float32).reshape(-1, 2).copy()
    return arr


def fade(sig: np.ndarray, fi: float = 0.008, fo: float = 0.04) -> np.ndarray:
    out = sig.copy()
    a = min(len(out), int(SR * fi))
    b = min(len(out), int(SR * fo))
    if a > 1:
        out[:a] *= np.linspace(0.0, 1.0, a, dtype=np.float32)[:, None]
    if b > 1:
        out[-b:] *= np.linspace(1.0, 0.0, b, dtype=np.float32)[:, None]
    return out


def mix_at(bus: np.ndarray, clip: np.ndarray, ts: float, gain: float = 1.0, pan: float = 0.0):
    i = int(ts * SR)
    if i >= N or i + len(clip) <= 0:
        return
    c = clip
    if i < 0:
        c = c[-i:]
        i = 0
    m = min(N - i, len(c))
    if m <= 0:
        return
    gl = gain * (1.0 - max(0.0, pan) * 0.45)
    gr = gain * (1.0 + min(0.0, pan) * 0.45)
    bus[i:i + m, 0] += c[:m, 0] * gl
    bus[i:i + m, 1] += c[:m, 1] * gr


def trim_silence(sig: np.ndarray, thresh: float = 0.01) -> np.ndarray:
    mag = np.max(np.abs(sig), axis=1)
    idx = np.where(mag > thresh)[0]
    if len(idx) == 0:
        return sig
    s = max(0, idx[0] - int(SR * 0.006))
    e = min(len(sig), idx[-1] + int(SR * 0.06))
    return sig[s:e]


def main():
    ensure_assets()
    OUT_WAV.parent.mkdir(parents=True, exist_ok=True)

    # 1. Real studio music bed: Mixkit "Deep Urban" 12.0s -> 42.0s
    #    Natural atmospheric intro (0-3.2s) -> sleek groove (3.2-18s) -> full drop (18-30s)
    music = load_stereo(CACHE / "deep_urban.mp3", start=12.0, dur=DURATION)
    if len(music) < N:
        pad = np.zeros((N - len(music), 2), dtype=np.float32)
        music = np.vstack([music, pad])
    music = music[:N]
    music = fade(music, fi=0.22, fo=1.65)
    # Normalize music RMS gently before layering SFX
    m_rms = float(np.sqrt(np.mean(music ** 2))) + 1e-9
    music *= (0.16 / m_rms)

    # Subtle ducking envelope around key foley cues so real SFX sit cleanly in pocket
    duck = np.ones(N, dtype=np.float32)
    for center, depth, width in [
        (0.32, 0.72, 0.45),   # S1 error
        (5.32, 0.78, 0.25),   # S2 Download click
        (11.75, 0.74, 0.30),  # S4 /etc BLOCKED
        (13.05, 0.74, 0.30),  # S4 systemd BLOCKED
        (14.35, 0.72, 0.45),  # S4 Verified APT
        (16.65, 0.68, 0.90),  # S5 real keyboard typing
    ]:
        t = np.arange(N, dtype=np.float32) / SR
        env = 1.0 - (1.0 - depth) * np.exp(-((t - center) / width) ** 2)
        duck = np.minimum(duck, env)
    music *= duck[:, None]

    sfx = np.zeros((N, 2), dtype=np.float32)

    # 2. Load real recorded SFX clips
    glitch = fade(trim_silence(load_stereo(CACHE / "sfx_1457_1457-preview.mp3", dur=0.45)), 0.004, 0.08)
    whoosh_fast = trim_silence(load_stereo(CACHE / "sfx_1491_1491-preview.mp3"), 0.008)
    whoosh_air = trim_silence(load_stereo(CACHE / "sfx_1492_1492-preview.mp3"), 0.008)
    click_ui = fade(trim_silence(load_stereo(CACHE / "sfx_900_900-preview.mp3"), 0.015), 0.002, 0.05)
    tap_block = fade(trim_silence(load_stereo(CACHE / "sfx_2568_2568-preview.mp3"), 0.01), 0.002, 0.03)
    chime_start = fade(trim_silence(load_stereo(CACHE / "sfx_2575_2575-preview.mp3"), 0.008), 0.006, 0.15)
    typing = fade(load_stereo(CACHE / "sfx_2532_2532-preview.mp3", start=1.1, dur=1.05), 0.02, 0.08)

    yaru_err = Path("/usr/share/sounds/Yaru/stereo/dialog-error.oga")
    yaru_ok = Path("/usr/share/sounds/Yaru/stereo/complete.oga")
    err_clip = fade(trim_silence(load_stereo(yaru_err), 0.01), 0.004, 0.05) if yaru_err.exists() else tap_block
    ok_clip = fade(trim_silence(load_stereo(yaru_ok), 0.008), 0.006, 0.12) if yaru_ok.exists() else chime_start

    # Normalize each SFX clip peak to 0.7 for predictable tasteful mixing
    def norm(c, pk_target=0.65):
        pk = float(np.max(np.abs(c))) + 1e-9
        return c * (pk_target / pk)

    glitch = norm(glitch, 0.45)
    whoosh_fast = norm(whoosh_fast, 0.48)
    whoosh_air = norm(whoosh_air, 0.42)
    click_ui = norm(click_ui, 0.55)
    tap_block = norm(tap_block, 0.55)
    chime_start = norm(chime_start, 0.50)
    typing = norm(typing, 0.52)
    err_clip = norm(err_clip, 0.42)
    ok_clip = norm(ok_clip, 0.44)

    # ---- Scene-locked real foley placement ----
    # S1: Cannot Uninstall (real GNOME error + subtle electric glitch) -> Solved in Rust whoosh
    mix_at(sfx, err_clip, 0.18, gain=0.44)
    mix_at(sfx, glitch, 0.34, gain=0.18, pan=0.15)
    mix_at(sfx, fade(load_stereo(CACHE / "sfx_1491_1491-preview.mp3", pitch=0.92), 0.01, 0.12), 1.38, gain=0.28)

    # S2: 3D Metallic Folder reveal + real click on Download .deb · 1.9 MB
    mix_at(sfx, whoosh_air, 3.05, gain=0.34, pan=-0.12)
    mix_at(sfx, click_ui, 5.30, gain=0.62)

    # S3: Cobalt x Orange Matrix transitions (subtle real clicks on filter pills)
    mix_at(sfx, whoosh_fast, 6.62, gain=0.30, pan=0.12)
    for i, ts in enumerate([7.55, 8.30, 9.05, 9.80, 10.55]):
        mix_at(sfx, click_ui, ts, gain=0.20, pan=(-0.25 + i * 0.12))

    # S4: Emerald Safety Pipeline (Polkit BLOCKED taps -> VERIFIED start chime)
    mix_at(sfx, whoosh_air, 11.20, gain=0.28)
    mix_at(sfx, tap_block, 11.75, gain=0.48, pan=0.18)
    mix_at(sfx, tap_block, 13.05, gain=0.48, pan=0.18)
    mix_at(sfx, chime_start, 14.35, gain=0.38, pan=-0.08)

    # S5: Real recorded laptop keyboard typing "$ linux-uninstaller scan" -> completion tone
    mix_at(sfx, whoosh_fast, 15.82, gain=0.28, pan=-0.1)
    mix_at(sfx, typing, 16.16, gain=0.58)
    mix_at(sfx, ok_clip, 18.12, gain=0.28)

    # S6: Halftone evidence cards
    mix_at(sfx, whoosh_air, 20.22, gain=0.30, pan=0.1)

    # S7: v0.2.0 Release 1.9 MB reveal
    mix_at(sfx, whoosh_fast, 23.60, gain=0.34)
    mix_at(sfx, chime_start, 23.92, gain=0.32)

    # S8: Wave finale soft air swell + subtle resolve
    mix_at(sfx, whoosh_air, 26.82, gain=0.26)
    mix_at(sfx, ok_clip, 27.28, gain=0.22)

    mix = music + sfx
    pk = float(np.max(np.abs(mix)))
    if pk > 0.92:
        mix *= (0.92 / pk)
    pcm = (np.clip(mix, -0.99, 0.99) * 32767.0).astype("<i2")
    with wave.open(str(OUT_WAV), "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        wf.writeframes(pcm.tobytes())

    print(f"Wrote {OUT_WAV} ({OUT_WAV.stat().st_size / 1024 / 1024:.2f} MiB)")

    if VIDEO.exists():
        print("Muxing studio audio onto video (lossless -c:v copy)...")
        subprocess.check_call([
            "ffmpeg", "-y", "-v", "warning",
            "-i", str(VIDEO),
            "-i", str(OUT_WAV),
            "-map", "0:v:0", "-map", "1:a:0",
            "-c:v", "copy",
            "-af", "highpass=f=32,acompressor=threshold=-18dB:ratio=2.4:attack=12:release=140,loudnorm=I=-14.5:TP=-1.5:LRA=9",
            "-c:a", "aac", "-b:a", "256k", "-ar", "48000",
            "-movflags", "+faststart",
            "-shortest",
            str(OUT_TMP),
        ])
        OUT_TMP.replace(VIDEO)
        print(f"Updated {VIDEO} ({VIDEO.stat().st_size / 1024 / 1024:.2f} MiB)")


if __name__ == "__main__":
    main()
