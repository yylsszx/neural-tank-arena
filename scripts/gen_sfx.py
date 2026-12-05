#!/usr/bin/env python3
"""Procedurally synthesize the game's compact 16-bit mono SFX bank."""
import os
import wave

import numpy as np

SR = 44100
OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "sfx")
os.makedirs(OUT, exist_ok=True)
rng = np.random.default_rng(7)


def t(seconds):
    return np.arange(int(SR * seconds)) / SR


def env(n, attack=0.002, decay=1.0):
    a = max(1, int(SR * attack))
    e = np.ones(n)
    e[:a] = np.linspace(0.0, 1.0, a)
    return e * np.exp(-decay * np.linspace(0.0, 1.0, n))


def save(name, x, gain=0.85):
    x = np.nan_to_num(x)
    x = x / max(1e-6, np.max(np.abs(x))) * gain
    data = (np.clip(x, -1, 1) * 32767).astype(np.int16)
    with wave.open(os.path.join(OUT, name), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(SR)
        f.writeframes(data.tobytes())


def lowpass(x, alpha):
    out = np.empty_like(x)
    acc = 0.0
    for i, v in enumerate(x):
        acc += alpha * (v - acc)
        out[i] = acc
    return out


# Cannon shot: filtered noise + falling body tone + tail.
n = int(SR * 0.22)
tt = t(0.22)
noise = lowpass(rng.normal(0, 1, n), 0.28)
body = np.sin(2 * np.pi * np.cumsum(np.linspace(300, 70, n)) / SR) * 0.7
click = rng.normal(0, 1, n) * np.exp(-tt * 90) * 0.8
save("shot.wav", (noise * 0.9 + body) * env(n, 0.001, 6.5) + click, 0.8)

# Armor hit ping.
tt = t(0.14)
n = len(tt)
ping = (
    np.sin(2 * np.pi * 1180 * tt) * np.exp(-tt * 34) * 0.5
    + np.sin(2 * np.pi * 1790 * tt) * np.exp(-tt * 46) * 0.3
    + rng.normal(0, 1, n) * np.exp(-tt * 120) * 0.35
)
save("hit.wav", ping, 0.65)

# Explosion: brown noise, sub thump, long tail.
n = int(SR * 0.9)
tt = t(0.9)
brown = np.cumsum(rng.normal(0, 1, n))
brown = lowpass(brown, 0.05) * 2.2
sub = np.sin(2 * np.pi * np.cumsum(np.linspace(90, 38, n)) / SR) * np.exp(-tt * 5.0)
save("boom.wav", (brown + sub * 0.9) * env(n, 0.003, 5.0), 0.9)

# Respawn uplink chirp.
n = int(SR * 0.42)
tt = t(0.42)
freq = np.linspace(260, 1100, n)
chirp = np.sin(2 * np.pi * np.cumsum(freq) / SR)
shimmer = np.sin(2 * np.pi * 2200 * tt) * 0.18
save("spawn.wav", (chirp + shimmer) * env(n, 0.01, 3.2), 0.5)

# UI click.
n = int(SR * 0.07)
tt = t(0.07)
save("ui.wav", (np.sin(2 * np.pi * 1500 * tt) * 0.5 + rng.normal(0, 1, n) * 0.2) * env(n, 0.001, 70), 0.4)

# Brick/crate crack.
n = int(SR * 0.16)
tt = t(0.16)
save("brick.wav", lowpass(rng.normal(0, 1, n), 0.45) * env(n, 0.001, 30), 0.55)

# Shield deflect.
n = int(SR * 0.2)
tt = t(0.2)
save(
    "shield.wav",
    (np.sin(2 * np.pi * 880 * tt) + np.sin(2 * np.pi * 1320 * tt) * 0.6)
    * env(n, 0.002, 18),
    0.45,
)

print("sfx written to", os.path.abspath(OUT))
