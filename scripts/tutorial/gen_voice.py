#!/usr/bin/env python3
"""
Generates realistic tutorial narration in Chandan's own voice using the local
SpideyChandan Chatterbox Multilingual ONNX studio on the mounted Projects SSD.
Reads the SSD strictly read-only; writes all outputs into the project workspace.
"""

import gc
import json
import os
import re
import subprocess as sp
import sys
import time
import unicodedata
from pathlib import Path

SSD = Path("/run/media/chandan/Projects/SpideyChandan")
OUT_DIR = Path("/home/chandan/Documents/uninstall/media/frames/tutorial/audio")
OUT_DIR.mkdir(parents=True, exist_ok=True)

# Must run with SpideyChandan venv python
os.environ.setdefault("HF_HUB_OFFLINE", "1")
os.environ.setdefault("OMP_NUM_THREADS", "8")

import numpy as np
import onnxruntime as ort
import soundfile as sf
from tokenizers import Tokenizer

MODEL = SSD / "models" / "voice"
SR = 24000
START, STOP = 6561, 6562

# Crisp single-sentence tutorial lines — natural pacing, easy for Chatterbox ONNX.
SCRIPT = [
    ("ch01", "The Problem", "Have you ever tried removing an app on Ubuntu, only to see GNOME say it cannot determine how it was installed?"),
    ("ch01", "The Problem", "Untracked opt folders, leftover caches, and broken desktop shortcuts pile up fast."),
    ("ch01", "The Problem", "So I built Universal Linux Uninstaller, an offline open source Rust tool with a native GTK four interface."),
    ("ch02", "Install & Launch", "To install version zero point three, download the Debian package from the website or GitHub Releases."),
    ("ch02", "Install & Launch", "The package is under two megabytes, and installs cleanly with one apt command."),
    ("ch02", "Install & Launch", "Once installed, you can launch it straight from your Ubuntu application grid."),
    ("ch03", "App Discovery", "When it opens, it scans APT, Snap, Flatpak, AppImage, pip, npm, Cargo, and manual opt installs."),
    ("ch03", "App Discovery", "On Ubuntu twenty six point zero four, it indexes nearly three thousand records, including multi arch packages."),
    ("ch03", "App Discovery", "Notice the bottom status bar confirming that the graphical window never runs as root."),
    ("ch04", "Evidence & Details", "Let us search for AudioRelay so we can see both the APT package and the manual opt directory."),
    ("ch04", "Evidence & Details", "The details panel shows the exact path, disk size, and dpkg query ownership evidence."),
    ("ch04", "Evidence & Details", "It relies on verified package metadata instead of guessing by filename."),
    ("ch05", "Dry-Run Previews", "Before uninstalling anything, you can run a safe dry run preview in Normal, Complete, or Force mode."),
    ("ch05", "Dry-Run Previews", "Normal mode removes the app while preserving your personal data and cache folders."),
    ("ch05", "Dry-Run Previews", "Complete mode adds purge commands and lists probable cache folders for your review."),
    ("ch06", "Safe Removal", "When you click Uninstall, version zero point three displays the exact command it will run through Polkit."),
    ("ch06", "Safe Removal", "Optional cache folders stay unchecked by default so you never lose data by accident."),
    ("ch06", "Safe Removal", "After you authenticate, the helper removes the package and verifies with dpkg that it is really gone."),
    ("ch06", "Safe Removal", "If authentication is cancelled or nothing runs, it reports the real error instead of faking success."),
    ("ch07", "Cleaner & History", "The Residual Cleaner tab finds leftover configs, orphaned shortcuts, and broken links."),
    ("ch07", "Cleaner & History", "You can also save metadata backups before changes, and audit every dry run or removal under History."),
    ("ch08", "Safety & CLI", "The separate Polkit helper always blocks core packages like systemd and protected directories like slash etc."),
    ("ch08", "Safety & CLI", "If you prefer the terminal, the same Rust engine powers scan, info, dry run, and leftovers commands."),
    ("ch09", "Outro", "Whenever you want to remove the app itself, run sudo apt remove linux uninstaller."),
    ("ch09", "Outro", "Download version zero point three from the website or GitHub, and thank you for watching."),
]


def load_graph(name: str):
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 8
    opts.inter_op_num_threads = 1
    opts.log_severity_level = 3
    return ort.InferenceSession(
        str(MODEL / "onnx" / f"{name}.onnx"),
        opts,
        providers=["CPUExecutionProvider"],
    )


def source_audio() -> np.ndarray:
    raw = sp.check_output([
        "ffmpeg", "-nostdin", "-loglevel", "fatal",
        "-i", str(SSD / "audio" / "Standard recording 5.mp3"),
        "-t", "40", "-vn", "-ac", "1", "-ar", str(SR),
        "-af", "highpass=f=62", "-f", "f32le", "pipe:1",
    ])
    return np.frombuffer(raw, dtype="<f4").copy()


def spectral_envelope(x: np.ndarray):
    frames = np.lib.stride_tricks.sliding_window_view(x, 1200)[::600]
    levels = np.sqrt((frames ** 2).mean(1))
    frames = frames[levels > np.percentile(levels, 95) * 0.16]
    spec = np.abs(np.fft.rfft(frames * np.hanning(1200)[None, :])) ** 2
    spec /= np.maximum(1e-9, spec.sum(1, keepdims=True))
    m = np.mean(spec, axis=0)
    f = np.arange(len(m)) * 20
    centers = np.geomspace(100, 9800, 19)
    vals = np.array([
        np.sum(m * np.exp(-0.5 * ((np.log2(np.maximum(f, 30) / c)) / 0.36) ** 2))
        for c in centers
    ])
    return centers, 10 * np.log10(vals + 1e-10)


def match_mic(a: np.ndarray, ref_freq, ref_lev) -> np.ndarray:
    freq, lev = spectral_envelope(a)
    adj = np.clip((ref_lev - lev - np.mean((ref_lev - lev)[2:12])) * 0.62, -2.6, 2.6)
    adj[:2] *= 0.45
    adj[-1] *= 0.45
    n = 4096
    amp = 10 ** (np.interp(np.fft.rfftfreq(n, 1 / SR), freq, adj) / 20)
    taps = np.fft.fftshift(np.fft.irfft(amp))[n // 2 - 256:n // 2 + 257] * np.hanning(513)
    return np.convolve(a, taps, mode="same").astype(np.float32)


def generate_tokens(ids, cond, emb, lm, excite=0.48, rep=1.2):
    positions = np.where(ids >= START, 0, np.arange(ids.shape[1])[None, :] - 1)
    tokens = [START]
    cache = {
        f"past_key_values.{i}.{p}": np.empty((1, 16, 0, 64), np.float32)
        for i in range(30) for p in ("key", "value")
    }
    length = 0
    for step in range(460):
        x, = emb.run(None, {
            "input_ids": ids,
            "position_ids": positions,
            "exaggeration": np.array([excite], np.float32),
        })
        if step == 0:
            x = np.concatenate((cond, x), axis=1)
        length += x.shape[1]
        logits, *kv = lm.run(None, {
            **cache, "inputs_embeds": x,
            "attention_mask": np.ones((1, length), np.int64),
        })
        scores = logits[0, -1].copy()
        seen = scores[tokens]
        scores[tokens] = np.where(seen < 0, seen * rep, seen / rep)
        tok = int(scores.argmax())
        if tok == STOP:
            if len(tokens) < 4:
                raise RuntimeError("too little speech generated")
            return np.array([tokens[1:]], np.int64)
        tokens.append(tok)
        ids = np.array([[tok]], np.int64)
        positions = np.array([[step + 1]], np.int64)
        cache = dict(zip(cache, kv, strict=True))
    raise RuntimeError("generation did not hit STOP token")


def main():
    t0 = time.time()
    print(f"Loading Chandan's English voice reference from {SSD}...", flush=True)
    src = source_audio()
    ref_freq, ref_lev = spectral_envelope(src[2 * SR:34 * SR])

    # Blend en1, en2, en4 speaker embeddings just like work/takes/worker.py
    ranges = [(2.46, 12.34), (13.55, 21.11), (26.30, 34.83)]
    enc = load_graph("speech_encoder")
    feats = []
    for a, b in ranges:
        clip = src[round(a * SR):round(b * SR)]
        clip = clip * (0.87 / max(1e-6, float(np.max(np.abs(clip)))))
        feats.append(enc.run(None, {"audio_values": clip[None, :].astype(np.float32)}))
    del enc
    gc.collect()

    def unit(v): return v / (np.linalg.norm(v) + 1e-9)
    cond, prompt, vec0, spk_feat = feats[0]
    cent = unit(np.mean([unit(f[2]) for f in feats], axis=0))
    target_vec = (vec0 * 0.65 + np.linalg.norm(vec0) * cent * 0.35).astype(np.float32)

    tok = Tokenizer.from_file(str(MODEL / "tokenizer.json"))
    manifest = []
    pending_tokens = []

    print(f"Generating tokens for {len(SCRIPT)} tutorial lines...", flush=True)
    emb = load_graph("embed_tokens")
    lm = load_graph("language_model_q4")
    for idx, (ch_id, ch_title, text) in enumerate(SCRIPT):
        out_wav = OUT_DIR / f"line_{idx:02d}.wav"
        norm_text = " ".join(unicodedata.normalize("NFKD", text.lower()).split())
        norm_text = norm_text.replace("–", ", ").replace("—", ", ")
        if norm_text[-1] not in ".!?":
            norm_text += "."
        if out_wav.exists() and out_wav.stat().st_size > 8000:
            dur = sf.info(str(out_wav)).duration
            print(f"  [{idx+1:02d}/{len(SCRIPT)}] cached ({dur:.2f}s) {ch_id}", flush=True)
            manifest.append({"idx": idx, "ch": ch_id, "title": ch_title, "text": text, "wav": str(out_wav), "dur": round(dur, 4)})
            continue
        ids = np.array([tok.encode(f"[en]{norm_text}").ids], dtype=np.int64)
        ts = time.time()
        print(f"  [{idx+1:02d}/{len(SCRIPT)}] tokenizing {ch_id}: {text[:55]}...", flush=True)
        tokens = None
        for ex, rp in ((0.47, 1.2), (0.52, 1.3), (0.40, 1.4)):
            try:
                tokens = generate_tokens(ids, cond, emb, lm, excite=ex, rep=rp)
                break
            except RuntimeError:
                print(f"      retry (excite={ex}, rep={rp})...", flush=True)
        if tokens is None:
            raise RuntimeError(f"failed STOP after retries on line {idx+1}: {text}")
        pending_tokens.append((idx, ch_id, ch_title, text, out_wav, tokens))
        print(f"      -> {tokens.size} tokens in {time.time()-ts:.1f}s", flush=True)

    del emb, lm
    gc.collect()

    if pending_tokens:
        print(f"Decoding {len(pending_tokens)} speech clip(s)...", flush=True)
        decoder = load_graph("conditional_decoder")
        for idx, ch_id, ch_title, text, out_wav, tokens in pending_tokens:
            wav = decoder.run(None, {
                "speech_tokens": np.concatenate((prompt, tokens), axis=1),
                "speaker_embeddings": target_vec,
                "speaker_features": spk_feat,
            })[0].reshape(-1).astype(np.float32)
            # Trim excess leading/trailing silence cleanly
            win = 480
            lv = np.sqrt(np.mean(wav[:len(wav) // win * win].reshape(-1, win) ** 2, axis=1))
            voiced = np.flatnonzero(lv > max(0.0015, float(lv.max()) * 0.02))
            if len(voiced) >= 6:
                s = max(0, (voiced[0] - 4) * win)
                e = min(len(wav), (voiced[-1] + 9) * win)
                wav = wav[s:e]
            # Match Chandan's real microphone spectral envelope
            wav = match_mic(wav, ref_freq, ref_lev)
            # Gentle micro-fades & level match
            fi, fo = min(len(wav), 200), min(len(wav), 420)
            wav[:fi] *= np.linspace(0, 1, fi, dtype=np.float32)
            wav[-fo:] *= np.linspace(1, 0, fo, dtype=np.float32)
            pk = float(np.max(np.abs(wav))) + 1e-9
            wav = wav * min(0.88 / pk, 0.14 / (float(np.sqrt(np.mean(wav ** 2))) + 1e-9))
            sf.write(str(out_wav), wav, SR, subtype="PCM_24")
            dur = len(wav) / SR
            print(f"  decoded [{idx+1:02d}/{len(SCRIPT)}] {dur:.2f}s -> {out_wav.name}", flush=True)
            manifest.append({"idx": idx, "ch": ch_id, "title": ch_title, "text": text, "wav": str(out_wav), "dur": round(dur, 4)})
        del decoder

    manifest.sort(key=lambda m: m["idx"])
    total_dur = sum(m["dur"] for m in manifest)
    (OUT_DIR / "manifest.json").write_text(json.dumps(manifest, indent=2))
    print(f"DONE: {len(manifest)} lines, {total_dur:.2f}s speech in {time.time()-t0:.1f}s", flush=True)


if __name__ == "__main__":
    main()
