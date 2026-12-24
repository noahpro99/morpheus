#!/usr/bin/env python3
"""The second part of the benchmark corpus (#1028): the noise types DEMAND lacks, and quiet and far-away speakers.

Noise:  MUSAN (Snyder, Chen, Povey 2015; CC BY 4.0, https://www.openslr.org/17/): music (FMA) and babble (6 LibriVox speakers
        mixed). FSD50K (Fonseca et al. 2022, https://zenodo.org/records/4060432): dog barks, breathing, chewing and a computer
        keyboard, only clips whose own licence is CC BY or CC0 (the clips' licences are in the metadata, and in MANIFEST-extra.json).
Speech: the clean speech of the core corpus (corpus.py: VCTK 0.92, CC BY 4.0), so this needs that corpus built first.
Cases:  <type>_snr00/05/10/20 for each noise type; `quiet10`/`quiet20`: kitchen or cafe babble at 10 dB SNR, the whole signal
        10 or 20 dB lower (a quiet speaker, or a mic that is far from the mouth); `far`: the voice through a synthetic room (RT60
        0.5 s, the direct sound 3 dB under the reverberant), noise at 10 dB SNR after it.

    corpus_extra.py [--out DIR]      (needs raw/musan/ from the tar stream, see ns-bench/fetch-musan.sh)
"""
import hashlib, io, json, os, random, sys, zipfile
import numpy as np
import soundfile as sf
import scipy.signal as sps

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus as C

SR = C.SR
FSD_ZIP = "https://zenodo.org/records/4060432/files/FSD50K.eval_audio.zip"
FSD_META = "https://zenodo.org/records/4060432/files/FSD50K.metadata.zip"
FSD_GT = "https://zenodo.org/records/4060432/files/FSD50K.ground_truth.zip"
OK_LICENCES = ("creativecommons.org/licenses/by/", "creativecommons.org/publicdomain/zero")
FSD_TYPES = [("dog_bark", "Bark"), ("breathing", "Breathing"), ("chewing", "Chewing_and_mastication"), ("keyboard_typing", "Computer_keyboard")]
SNRS = [0, 5, 10, 20]


def load_mono(path):
    x, sr = sf.read(path, dtype="float32")
    x = x if x.ndim == 1 else x.mean(1)
    return sps.resample_poly(x, SR, sr).astype(np.float32) if sr != SR else x


def fit(x, n, rng):
    """`x` looped (with a random start) to n samples."""
    if len(x) < n:
        x = np.tile(x, n // len(x) + 1)
    start = rng.randrange(0, len(x) - n + 1)
    return x[start:start + n].copy()


def main():
    out = os.path.join(os.environ.get("NS_BENCH", os.path.expanduser("~/morpheus-agent-scratch/ns-bench")))
    rng = random.Random(1029)
    raw = os.path.join(out, "raw")
    core = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "MANIFEST.json")))
    cleans = [c for c in core["clips"] if c["kind"] == "mix"]
    for sub in ("clean", "noisy"):
        os.makedirs(os.path.join(out, "corpus-extra", sub), exist_ok=True)

    # --- noises
    noises = {}
    meta = {}
    base = os.path.join(raw, "musan", "musan")
    music = sorted(f for f in os.listdir(os.path.join(base, "music", "fma")) if f.endswith(".wav"))
    noises["music"] = load_mono(os.path.join(base, "music", "fma", music[2]))
    meta["music"] = dict(source="MUSAN music/fma/" + music[2], licence="CC BY 4.0 (MUSAN)")
    lv = sorted(f for f in os.listdir(os.path.join(base, "speech", "librivox")) if f.endswith(".wav"))[:6]
    parts = [load_mono(os.path.join(base, "speech", "librivox", f)) for f in lv]
    n = min(len(p) for p in parts)
    noises["babble_musan"] = sum(p[:n] / (np.abs(p[:n]).max() + 1e-6) for p in parts).astype(np.float32)
    meta["babble_musan"] = dict(source="MUSAN speech/librivox " + ", ".join(lv), licence="CC BY 4.0 (MUSAN)")

    print("FSD50K: reading metadata...", flush=True)
    gt = zipfile.ZipFile(C.HttpFile(FSD_GT))
    eval_csv = next(n for n in gt.namelist() if n.endswith("eval.csv"))
    rows = [l.split(",", 3) for l in gt.read(eval_csv).decode().splitlines()[1:]]
    info = json.loads(zipfile.ZipFile(C.HttpFile(FSD_META)).read("FSD50K.metadata/eval_clips_info_FSD50K.json"))
    fz = zipfile.ZipFile(C.HttpFile(FSD_ZIP))
    names = {os.path.basename(n)[:-4]: n for n in fz.namelist() if n.endswith(".wav")}
    for key, label in FSD_TYPES:
        pick = []
        for fname, labels, *_ in rows:
            labels = labels.strip('"')
            if labels == label and fname in info and any(l in info[fname].get("license", "") for l in OK_LICENCES):
                pick.append(fname)
        rng.shuffle(pick)
        got = []
        for fname in pick:
            x, sr = sf.read(io.BytesIO(fz.read(names[fname])), dtype="float32")
            x = x if x.ndim == 1 else x.mean(1)
            if sr != SR:
                x = sps.resample_poly(x, SR, sr).astype(np.float32)
            if len(x) >= 2 * SR and np.abs(x).max() > 0.01:
                got.append((fname, x))
            if sum(len(g[1]) for g in got) >= 10 * SR or len(got) >= 6:
                break
        noises[key] = np.concatenate([g[1] for g in got])
        meta[key] = dict(source="FSD50K eval " + ", ".join(g[0] for g in got),
                         licences=sorted({info[g[0]]["license"] for g in got}),
                         uploaders=sorted({str(info[g[0]].get("uploader", "")) for g in got}))
        print(key, len(got), "clips", noises[key].shape[0] / SR, "s", flush=True)

    def room(x):
        n = int(0.6 * SR)
        t = np.arange(n) / SR
        tail = np.random.RandomState(7).randn(n) * np.exp(-6.9 * t / 0.5)  # RT60 0.5 s
        tail[: int(0.004 * SR)] = 0
        tail *= 0.7 / np.sqrt((tail ** 2).sum())  # reverberant energy 3 dB over the direct (DRR -3 dB)
        rir = tail.copy()
        rir[0] = 1.0
        y = sps.fftconvolve(x, rir)[: len(x)].astype(np.float32)
        return y * (np.sqrt((x ** 2).sum() / (y ** 2).sum()))

    clips = []

    def save(sub, name, x):
        peak = np.abs(x).max()
        if peak >= 0.98:
            x = x * (0.95 / peak)
        path = os.path.join(out, "corpus-extra", sub, name + ".wav")
        sf.write(path, x, SR, subtype="PCM_16")
        return os.path.relpath(path, out)

    def add(name, kind, noise, snr, level_db, reverb, base_clip, nz_full):
        clean = C.sf.read(os.path.join(out, base_clip["clean"]), dtype="float32")[0]
        speech = room(clean) if reverb else clean
        nz = fit(nz_full, len(clean), rng)
        nz = nz * 10 ** ((C.rms_db(speech) - snr - C.rms_db(nz)) / 20)
        gain = 10 ** (level_db / 20)
        clips.append(dict(name=name, kind="mix", noise=noise, snr_db=snr, speaker=base_clip["speaker"], level_db=level_db, reverb=reverb,
                          seconds=len(clean) / SR, clean=save("clean", name, clean * gain), noisy=save("noisy", name, (speech + nz) * gain)))

    i = 0
    for key in ["music", "babble_musan"] + [k for k, _ in FSD_TYPES]:
        for snr in SNRS:
            add(f"{key}_snr{snr:02d}", "mix", key, snr, 0.0, False, cleans[i % len(cleans)], noises[key])
            i += 1
    raw_demand = {k: C.sf.read(os.path.join(raw, f"{env}_ch01.wav"), dtype="float32")[0] for k, env, _ in C.NOISES for env in [env]}
    for noise in ("kitchen", "cafe_babble"):
        for level in (-10, -20):
            add(f"quiet{-level}_{noise}", "mix", noise, 10, float(level), False, cleans[i % len(cleans)], raw_demand[noise])
            i += 1
        add(f"far_{noise}", "mix", noise, 10, 0.0, True, cleans[i % len(cleans)], raw_demand[noise])
        i += 1
    for c in clips:
        for field in ("clean", "noisy"):
            c[field + "_sha256"] = C.sha256(os.path.join(out, c[field]))
    musan_licence = open(os.path.join(base, "LICENSE")).read() if os.path.exists(os.path.join(base, "LICENSE")) else ""
    manifest = dict(
        about="Second part of the noise-suppression benchmark corpus (#1028): noise types DEMAND lacks, quiet and far-mic speakers. Rebuild with scripts/ns-bench/corpus_extra.py; the audio is not in git.",
        sample_rate=SR,
        sources=[
            dict(name="MUSAN", role="music, babble", url="https://www.openslr.org/17/", licence="CC BY 4.0", licence_text=musan_licence[:600],
                 citation="Snyder, Chen, Povey. MUSAN: A Music, Speech, and Noise Corpus. arXiv:1510.08484 (2015)."),
            dict(name="FSD50K (eval set)", role="dog, breathing, chewing, keyboard", url="https://zenodo.org/records/4060432",
                 licence="per clip; only CC BY and CC0 clips are used", citation="Fonseca, Favory, Pons, Font, Serra. FSD50K: an Open Dataset of Human-Labeled Sound Events. IEEE/ACM TASLP 30 (2022)."),
            dict(name="VCTK Corpus 0.92", role="clean speech (the core corpus's clips)", url="https://datashare.ed.ac.uk/handle/10283/3443", licence="CC BY 4.0"),
        ],
        noise_sources=meta, clips=clips)
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "MANIFEST-extra.json"), "w") as f:
        json.dump(manifest, f, indent=1)
    print(len(clips), "clips under", os.path.join(out, "corpus-extra"))


if __name__ == "__main__":
    main()
