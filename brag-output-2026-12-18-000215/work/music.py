"""Vaultpack v1.3.0 reel soundtrack: 120 BPM, F major, 21 s, music + effects on one grid."""
import numpy as np, wave, sys

SR = 44100
DUR = 21.0
N = int(SR * DUR)
BEAT = 0.5
rng = np.random.default_rng(7)

def midi(m): return 440.0 * 2 ** ((m - 69) / 12)
def tt(n): return np.arange(n) / SR

def fft_filter(x, lo=None, hi=None, slope=1.0):
    X = np.fft.rfft(x); f = np.fft.rfftfreq(len(x), 1 / SR); g = np.ones_like(f)
    if hi: g *= 1 / np.sqrt(1 + (f / hi) ** (4 * slope))
    if lo: g *= 1 / np.sqrt(1 + (lo / np.maximum(f, 1e-3)) ** (4 * slope))
    return np.fft.irfft(X * g, len(x))

def onepole(x, cut):  # time-varying lowpass, cut array or scalar (Hz)
    cut = np.broadcast_to(cut, x.shape); a = np.exp(-2 * np.pi * cut / SR)
    y = np.empty_like(x); s = 0.0
    for i in range(len(x)):
        s = (1 - a[i]) * x[i] + a[i] * s; y[i] = s
    return y

def place(buf, sig, t0, gain=1.0):
    i = int(round(t0 * SR)); j = min(N, i + len(sig))
    if i < N: buf[i:j] += gain * sig[: j - i]

music = np.zeros(N); drums = np.zeros(N); sfx = np.zeros(N)

# Chords per 2 s bar: F, Dm, Bb, C (+ C at the end of the hook leading into the reveal)
F, Dm, Bb, C = [53, 57, 60, 64], [50, 57, 60, 65], [46, 53, 58, 62], [48, 55, 60, 64]
prog = [F, Dm, Bb, C, F, Dm, Bb, C, F, Dm, F]          # 11 bars, the last one cut short
roots = [41, 38, 46, 36, 41, 38, 46, 36, 41, 38, 41]
END = 16.5   # outro: groove stops, the chord rings out

# --- pad: detuned saws, lowpassed, slow attack
pad = np.zeros(N)
for b, ch in enumerate(prog[:9]):
    t0 = b * 2.0
    L = int((min(2.4, END - t0 + 0.3)) * SR)
    t = tt(L)
    env = np.minimum(1, t / 0.35) * np.minimum(1, np.maximum(0, (L / SR - t) / 0.3))
    v = np.zeros(L)
    for m in ch:
        for d in (-0.08, 0.08):
            ph = (midi(m + d) * t) % 1.0; v += (2 * ph - 1) * 0.5
    place(pad, v * env, t0)
L = N - int(END * SR); t = tt(L); v = np.zeros(L)
for m in F + [65]:
    for d in (-0.08, 0.08):
        ph = (midi(m + d) * t) % 1.0; v += (2 * ph - 1) * 0.5
place(pad, v * np.minimum(1, t / 0.02) * np.exp(-t / 1.8), END)
pad = fft_filter(pad, hi=1400, slope=1.2)
music += 0.045 * pad

# --- bass: sine + soft saturation, eighth pattern from the reveal on
bass = np.zeros(N)
for b, r in enumerate(roots):
    if b == 0:
        continue
    for k in range(8):
        t0 = b * 2.0 + k * 0.25
        if t0 < 2.5 or t0 >= END:
            continue
        L = int(0.22 * SR); t = tt(L)
        f = midi(r + (12 if k % 2 else 0))
        env = np.minimum(1, t / 0.005) * np.exp(-t / 0.16)
        bass_note = np.tanh(1.6 * np.sin(2 * np.pi * f * t)) * env
        place(bass, bass_note, t0)
L = int(2.5 * SR); t = tt(L)
place(bass, np.tanh(1.6 * np.sin(2 * np.pi * midi(41) * t)) * np.minimum(1, t / 0.005) * np.exp(-t / 0.9), END)
music += 0.24 * fft_filter(bass, hi=900)

# --- pluck motif: brass-ish triangle+saw, chord-tone arpeggio in eighths
scale_arp = [0, 2, 1, 3, 2, 1, 3, 2]
pl = np.zeros(N)
for b, ch in enumerate(prog):
    for k in range(8):
        t0 = b * 2.0 + k * 0.25
        if t0 >= END:
            continue
        m = ch[scale_arp[k]] + 12
        L = int(0.35 * SR); t = tt(L); f = midi(m)
        ph = (f * t) % 1
        tri = 2 * np.abs(2 * ph - 1) - 1; saw = 2 * ph - 1
        env = np.minimum(1, t / 0.003) * np.exp(-t / 0.11)
        pl_note = (0.7 * tri + 0.3 * saw) * env
        place(pl, pl_note, t0, 0.8 if k % 2 else 1.0)
pl = fft_filter(pl, hi=2600)
music += 0.09 * pl

# --- drums (from the reveal at 2.5 s to the outro at 18.5 s)
def kick():
    L = int(0.35 * SR); t = tt(L)
    f = 45 + 85 * np.exp(-t / 0.035); ph = 2 * np.pi * np.cumsum(f) / SR
    return np.sin(ph) * np.exp(-t / 0.13) * np.minimum(1, t / 0.002)
def hat():
    L = int(0.05 * SR); t = tt(L)
    return fft_filter(rng.standard_normal(L), lo=7000) * np.exp(-t / 0.012)
def clap():
    L = int(0.2 * SR); t = tt(L)
    n = fft_filter(rng.standard_normal(L), lo=900, hi=4000) * np.exp(-t / 0.05)
    return n + 0.3 * np.sin(2 * np.pi * 190 * t) * np.exp(-t / 0.04)
K, Hh, Cl = kick(), hat(), clap()
for i in range(int(DUR / BEAT)):
    t0 = i * BEAT
    if 2.5 <= t0 < END:
        place(drums, K, t0, 0.42)
        place(drums, Hh, t0 + 0.25, 0.10)
        if i % 2 == 1:
            place(drums, Cl, t0, 0.10)
place(drums, K, END, 0.45)
for t0 in (0.0, 1.0, 2.0):
    place(drums, K, t0, 0.22)     # soft pulse under the hook

# --- effects (in key, on the grid)
def whoosh(L_s, rise=True):
    L = int(L_s * SR); t = tt(L); n = rng.standard_normal(L)
    p = t / L_s; cut = 300 + 5000 * (p ** 2 if rise else (1 - p) ** 2)
    env = (np.sin(np.pi * p) ** 2)
    return onepole(n, cut) * env
def tick(m, dur=0.06):
    L = int(dur * SR); t = tt(L)
    return np.sin(2 * np.pi * midi(m) * t) * np.exp(-t / 0.018) * np.minimum(1, t / 0.001)
def bell(ms, dur=1.6):
    L = int(dur * SR); t = tt(L); v = np.zeros(L)
    for j, m in enumerate(ms):
        f = midi(m); v += (np.sin(2 * np.pi * f * t) + 0.25 * np.sin(2 * np.pi * 2.76 * f * t) * np.exp(-t / 0.15)) * np.exp(-t / (0.9 - 0.1 * j))
    return v * np.minimum(1, t / 0.003)
def thump():
    L = int(0.5 * SR); t = tt(L)
    f = 38 + 60 * np.exp(-t / 0.05); return np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t / 0.2)

def riser(L_s, m0, m1):
    L = int(L_s * SR); t = tt(L); p = t / L_s
    f = midi(m0) * (midi(m1) / midi(m0)) ** p
    return np.sin(2 * np.pi * np.cumsum(f) / SR) * (p ** 1.5) * np.minimum(1, (L_s - t) / 0.03)

for c in (4.5, 12.0, END):                 # into each cut
    w = whoosh(0.5); place(sfx, w, c - 0.42, 0.07)
w = whoosh(0.45, rise=True); place(sfx, w, 2.5, 0.10)  # chips pulled into the logo
place(sfx, thump(), 2.95, 0.45)
place(sfx, bell([77, 81, 84], 1.2), 2.95, 0.035)
for d, m in zip((4.75, 5.0, 5.25), (72, 76, 79)):          # items drop in
    place(sfx, tick(m, 0.09), d, 0.07)
for c, m in zip((5.75, 6.25, 6.75), (77, 81, 84)):        # extras switch on
    place(sfx, tick(m, 0.06), c, 0.07)
place(sfx, riser(0.9, 60, 72), 7.5, 0.05)                   # holding Start backup
w = whoosh(0.4, rise=False); place(sfx, w, 8.4, 0.09)       # button flies into the bar
place(sfx, bell([72, 76, 79], 1.0), 10.7, 0.045)            # backup finished
for c in (12.5, 13.0, 13.5):                                # ticks and Restore click
    place(sfx, tick(84, 0.04), c, 0.05)
place(sfx, bell([77, 81, 84, 89], 1.6), 15.1, 0.05)         # restore finished
place(sfx, bell([65, 72, 77, 81], 2.4), END, 0.05)          # outro resolve
place(sfx, bell([84, 89], 1.6), 17.0, 0.03)                 # v1.3.0 pill

sfx = fft_filter(sfx, hi=9000)
mix = music + drums + sfx
# gentle bus glue + limiter
mix = np.tanh(mix * 1.4) / 1.4
fade = np.ones(N); fl = int(1.0 * SR); fade[-fl:] = np.linspace(1, 0, fl) ** 2
mix *= fade
mix /= np.max(np.abs(mix)) / 0.89
st = np.stack([mix, mix], 1)
# slight stereo width on the pad
w = 0.012 * fft_filter(pad, hi=1400) * fade / (np.max(np.abs(mix)) + 1e-9)
st[:, 0] += w; st[:, 1] -= w
st = np.clip(st, -1, 1)
with wave.open(sys.argv[1] if len(sys.argv) > 1 else 'music.wav', 'wb') as f:
    f.setnchannels(2); f.setsampwidth(2); f.setframerate(SR)
    f.writeframes((st * 32767).astype('<i2').tobytes())
print('ok', N / SR)
