#!/usr/bin/env python3
"""Scores the processed clips of the noise-suppression benchmark (#1028) and writes scores.csv + report.

    python3 score.py [--root $NS_BENCH] [--systems off,standard,strong,discord] [--report DIR]

Layout under the root: corpus/{clean,noisy}/<clip>.wav (corpus.py), systems/<label>/<clip>.wav
(the ns_bench example for ours, ns-bench-discord.sh for Discord), models/sig_bak_ovr.onnx
(DNSMOS P.835, Microsoft's DNS-Challenge repo, fetched by run.sh).

Metrics, all at 16 kHz against the clean reference where there is one:
  DNSMOS P.835 SIG / BAK / OVRL  (non-intrusive, Microsoft's own ONNX model and polynomial fit)
  SI-SDR (dB), ESTOI, PESQ wide-band  (intrusive; mixes only)
  onset_db: how much the first 60 ms of each word onset lost against the speech 100-300 ms in (0 = kept,
            -6 = quartered); pause_db: how far the level between words fell against the input (more
            negative = more noise removed); resid_db (noise-only clips): level out minus level in.
"""
import argparse, csv, json, math, os, sys
import numpy as np
import soundfile as sf
import scipy.signal as sps

SR = 48000
R = 16000
P_SIG = np.poly1d([-0.08397278, 1.22083953, 0.0052439])
P_BAK = np.poly1d([-0.13166888, 1.60915514, -0.39604546])
P_OVR = np.poly1d([-0.06766283, 1.11546468, 0.04602535])


def load(path):
    x, sr = sf.read(path, dtype="float32")
    if x.ndim > 1:
        x = x[:, 0]
    if sr != SR:
        x = sps.resample_poly(x, SR, sr).astype(np.float32)
    return x


def to16(x):
    return sps.resample_poly(x, 1, 3).astype(np.float32)


def fine_align(x, ref, span=24):
    """Shifts `x` by up to +-span samples (48 kHz) to where it correlates best with `ref`; returns it and the shift."""
    best = (-1e30, 0)
    for k in range(-span, span + 1):
        seg = x[k:k + len(ref)] if k >= 0 else np.concatenate([np.zeros(-k, np.float32), x[:len(ref) + k]])
        m = min(len(seg), len(ref))
        c = float(seg[:m].astype(np.float64) @ ref[:m].astype(np.float64))
        if c > best[0]:
            best = (c, k)
    k = best[1]
    y = np.zeros(len(ref), np.float32)
    seg = x[k:k + len(ref)] if k >= 0 else np.concatenate([np.zeros(-k, np.float32), x[:len(ref) + k]])
    y[:len(seg)] = seg[:len(ref)]
    return y, k


def align(x, ref, max_ms):
    """Shifts `x` to line up with `ref` (cross-correlation of 16 kHz envelopes' signals), within +-max_ms.
    Returns (aligned x of len(ref), lag in ms; positive: x was late)."""
    a, b = to16(ref), to16(x)
    n = len(a) + len(b)
    nfft = 1 << (n - 1).bit_length()
    corr = np.fft.irfft(np.fft.rfft(b, nfft) * np.conj(np.fft.rfft(a, nfft)), nfft)
    m = int(max_ms * R / 1000)
    cand = np.concatenate([corr[:m + 1], corr[-m:]]) if m else corr[:1]
    lags = np.concatenate([np.arange(m + 1), -np.arange(m, 0, -1)]) if m else np.zeros(1, int)
    lag = int(lags[int(np.argmax(cand))]) * 3
    # refine at 48 kHz: the best of +-3 samples around it
    best = (-1e30, lag)
    for d in range(-3, 4):
        k = lag + d
        seg = x[max(k, 0):k + len(ref)] if k >= 0 else x[:len(ref) + k]
        r = ref[:len(seg)] if k >= 0 else ref[-k:-k + len(seg)]
        m = min(len(seg), len(r))
        c = float(seg[:m].astype(np.float64) @ r[:m].astype(np.float64))
        if c > best[0]:
            best = (c, k)
    lag = best[1]
    y = np.zeros(len(ref), np.float32)
    if lag >= 0:
        seg = x[lag:lag + len(ref)]
        y[:len(seg)] = seg
    else:
        seg = x[:len(ref) + lag]
        y[-lag:-lag + len(seg)] = seg
    return y, lag / SR * 1000


class Dnsmos:
    def __init__(self, path):
        import onnxruntime as ort
        o = ort.SessionOptions()
        o.intra_op_num_threads = 1
        self.sess = ort.InferenceSession(path, o, providers=["CPUExecutionProvider"])
        self.name = self.sess.get_inputs()[0].name

    def __call__(self, x48):
        x = to16(x48)
        need = int(9.01 * R)
        while len(x) < need:
            x = np.concatenate([x, x])
        hops = int(np.floor(len(x) / R) - 9.01) + 1
        out = []
        for i in range(max(hops, 1)):
            seg = x[i * R:i * R + need]
            if len(seg) < need:
                continue
            raw = self.sess.run(None, {self.name: seg[None, :].astype(np.float32)})[0][0]
            out.append((P_SIG(raw[0]), P_BAK(raw[1]), P_OVR(raw[2])))
        return np.mean(out, axis=0)


def si_sdr(est, ref):
    est, ref = est.astype(np.float64), ref.astype(np.float64)
    est, ref = est - est.mean(), ref - ref.mean()
    alpha = (est @ ref) / (ref @ ref + 1e-12)
    target = alpha * ref
    return 10 * np.log10((target @ target + 1e-12) / (((est - target) ** 2).sum() + 1e-12))


def speech_frames(clean, hop=480):
    """Per 10 ms frame of the clean reference: speech (within 35 dB of the loudest frame)."""
    n = len(clean) // hop
    e = (clean[: n * hop].reshape(n, hop).astype(np.float64) ** 2).mean(1)
    return e > e.max() * 10 ** (-3.5)


def onsets(speech):
    """Frame indices where speech starts after at least 20 frames (200 ms) of none."""
    idx, quiet = [], 20
    for f, s in enumerate(speech):
        if s and quiet >= 20 and f + 30 <= len(speech):
            idx.append(f)
        quiet = 0 if s else quiet + 1
    return idx


def proj_gain_db(est, ref):
    g = (est.astype(np.float64) @ ref) / (ref.astype(np.float64) @ ref + 1e-12)
    return 20 * np.log10(max(g, 1e-3))


def onset_loss_db(est, clean, speech):
    """Mean over word onsets of (gain of the clean speech in the first 60 ms) - (gain 100-300 ms in), dB."""
    loss = []
    for f in onsets(speech):
        a, b = f * 480, f * 480 + 60 * 48
        c, d = f * 480 + 100 * 48, f * 480 + 300 * 48
        if d > len(clean):
            continue
        loss.append(min(0.0, proj_gain_db(est[a:b], clean[a:b]) - proj_gain_db(est[c:d], clean[c:d])))
    return float(np.mean(loss)) if loss else float("nan")


def dropouts(est, ref):
    """Choppiness against the reference through the same pipeline: the share of speech frames (10 ms, within 30 dB of the
    loudest) whose gain (least-squares scale of the reference in the output) is under -10 dB, in percent, and the
    number of gain steps over 8 dB between neighbouring speech frames per second of speech (flutter)."""
    n = len(ref) // 480
    e = est[: n * 480].reshape(n, 480).astype(np.float64)
    r = ref[: n * 480].reshape(n, 480).astype(np.float64)
    er = (r ** 2).sum(1)
    speech = er > er.max() * 1e-3
    g = (e * r).sum(1) / (er + 1e-12)
    gdb = 20 * np.log10(np.clip(g, 1e-3, 10))
    drop = 100.0 * float(np.mean(gdb[speech] < -10)) if speech.any() else float("nan")
    steps = sum(1 for i in range(1, n) if speech[i] and speech[i - 1] and abs(gdb[i] - gdb[i - 1]) > 8)
    return drop, steps / max(speech.sum() / 100.0, 1e-3)


def rms_db(x):
    return 10 * np.log10(np.mean(x.astype(np.float64) ** 2) + 1e-12)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=os.environ.get("NS_BENCH", os.path.expanduser("~/morpheus-agent-scratch/ns-bench")))
    ap.add_argument("--systems", default="")
    ap.add_argument("--report", default=None)
    ap.add_argument("--csv", default=None)
    ap.add_argument("--manifest", default="MANIFEST.json")
    ap.add_argument("--corpus", default="corpus")
    ap.add_argument("--sysdir", default="systems")
    args = ap.parse_args()
    root = args.root
    here = os.path.dirname(os.path.abspath(__file__))
    manifest = json.load(open(os.path.join(here, args.manifest)))
    clips = manifest["clips"]
    sysdir = os.path.join(root, args.sysdir)
    labels = [s for s in args.systems.split(",") if s] or sorted(d for d in os.listdir(sysdir) if os.path.isdir(os.path.join(sysdir, d)) and not d.startswith("_"))
    from pesq import pesq
    from pystoi import stoi
    mos = Dnsmos(os.path.join(root, "models", "sig_bak_ovr.onnx"))
    rows = []
    for c in clips:
        name = c["name"]
        noisy = load(os.path.join(root, args.corpus, "noisy", name + ".wav"))
        clean = load(os.path.join(root, args.corpus, "clean", name + ".wav")) if c["clean"] else None
        speech = speech_frames(clean) if clean is not None else None
        # Ours go through WebRTC's high-pass and band split, which shift phases: SI-SDR, PESQ and ESTOI are taken against
        # the clean clip through the same pipeline with no suppression (systems/_ref, made by run.sh), not the raw clean.
        refp = os.path.join(sysdir, "_ref", name + ".wav")
        pref = load(refp) if os.path.exists(refp) and clean is not None else clean
        systems = [("input", noisy)] + ([("clean", clean)] if clean is not None else [])
        for lab in labels:
            p = os.path.join(sysdir, lab, name + ".wav")
            if os.path.exists(p):
                systems.append((lab, load(p)))
        for lab, x in systems:
            lag = 0.0
            if lab.startswith("discord"):
                x, lag = align(x, noisy, 1500)
            if lab not in ("input", "clean") and clean is not None:
                # ours come out lined up by the runner to within a few samples (the delay it knows is approximate)
                x, shift = fine_align(x, pref)
                lag += shift / 48.0
            sig, bak, ovr = mos(x)
            row = dict(system=lab, clip=name, kind=c["kind"], noise=c["noise"] or "", snr=c["snr_db"] if c["snr_db"] is not None else "",
                       speaker=c["speaker"] or "", sig=sig, bak=bak, ovrl=ovr, lag_ms=lag,
                       sisdr="", estoi="", pesq="", dropout_pct="", flutter="", onset_db="", pause_db="", resid_db="")
            if clean is not None and lab != "clean":
                ref = clean if lab.startswith("discord") or lab == "input" or pref is None else pref
                n = min(len(x), len(ref))
                row["sisdr"] = si_sdr(to16(x[:n]), to16(ref[:n]))
                try:
                    row["estoi"] = stoi(to16(ref[:n]), to16(x[:n]), R, extended=True)
                except Exception:
                    pass
                try:
                    row["pesq"] = pesq(R, to16(ref[:n]), to16(x[:n]), "wb")
                except Exception:
                    pass
                row["onset_db"] = onset_loss_db(x[:n], clean[:n], speech[: n // 480])
                row["dropout_pct"], row["flutter"] = dropouts(x[:n], ref[:n])
                pause = np.repeat(~speech[: n // 480], 480)
                m = len(pause)
                # skip the first 100 ms: the model is still learning the room
                pause[:4800] = False
                if pause.sum() > 4800:
                    row["pause_db"] = rms_db(x[:m][pause]) - rms_db(noisy[:m][pause])
            if c["kind"] == "noise_only":
                row["resid_db"] = rms_db(x) - rms_db(noisy)
            rows.append(row)
        print(name, [r["system"] for r in rows if r["clip"] == name], file=sys.stderr, flush=True)
    csv_path = args.csv or os.path.join(root, "scores.csv")
    with open(csv_path, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        w.writeheader()
        w.writerows(rows)
    print("wrote", csv_path)
    timing = os.path.join(sysdir, "timing.csv")
    import report
    report.write(root, rows, manifest, args.report or os.path.join(root, "report"), timing if os.path.exists(timing) else None)


if __name__ == "__main__":
    main()
