#!/usr/bin/env python3
"""Builds the noise-suppression benchmark corpus (#1028): real speech mixed with real noise.

Speech: VCTK 0.92 (CSTR, University of Edinburgh), CC BY 4.0, 48 kHz.
        https://datashare.ed.ac.uk/handle/10283/3443
Noise:  DEMAND (Thiemann, Ito and Vincent), CC BY 4.0, 48 kHz.
        https://zenodo.org/records/1227121

DEMAND: only the files used, by HTTP range requests on the zips. VCTK: one 11.7 GB download (a zip in a zip), deleted again after the clips are cut. The
audio goes under $NS_BENCH (default ~/morpheus-agent-scratch/ns-bench), never into git; MANIFEST.json
(committed) holds the licences, the recipe of every clip and its SHA-256.

    python3 corpus.py [--out DIR] [--seed N]
"""
import argparse, hashlib, io, json, os, random, shutil, struct, sys, urllib.request, zipfile
import numpy as np
import soundfile as sf

SR = 48000
VCTK_URL = "https://datashare.ed.ac.uk/download/DS_10283_3443.zip"
DEMAND_URL = "https://zenodo.org/records/1227121/files/{env}_48k.zip"

# 8 noise types from DEMAND. (key, DEMAND environment, what it is)
NOISES = [
    ("keyboard_office", "OOFFICE", "small office, typing and mouse clicks"),
    ("kitchen", "DKITCHEN", "a kitchen being used"),
    ("appliance_fan", "DWASHING", "a washing machine (steady motor and fan-like noise)"),
    ("traffic", "STRAFFIC", "a busy road"),
    ("car", "TCAR", "inside a driving car"),
    ("cafe_babble", "PCAFETER", "a university cafeteria (babble and cutlery)"),
    ("meeting_babble", "OMEETING", "a meeting room full of talking"),
    ("public_square", "SPSQUARE", "a public square (voices, steps, distant traffic)"),
]
SNRS = [0, 5, 10, 20]
# 4 women and 4 men: p225 F, p226 M, p227 M, p228 F, p232 M, p234 F, p236 F, p237 M.
SPEAKERS = ["p225", "p226", "p227", "p228", "p232", "p234", "p236", "p237"]
SPEECH_DBFS = -26.0   # active speech level of every clip
NOISE_ONLY_DBFS = -30.0
LEAD_S = 0.6          # noise alone before the first word, so an onset can be clipped
GAP_S = 0.25


class HttpFile(io.RawIOBase):
    """A seekable file over HTTP range requests (read-ahead cached), for zipfile."""

    def __init__(self, url):
        self.url, self.pos, self.cache = url, 0, {}
        req = urllib.request.Request(url, headers={"Range": "bytes=0-0"})
        with urllib.request.urlopen(req) as r:
            if r.status != 206:
                raise RuntimeError(f"{url}: no range requests ({r.status})")
            self.size = int(r.headers["Content-Range"].split("/")[1])

    def seekable(self): return True
    def readable(self): return True
    def tell(self): return self.pos

    def seek(self, off, whence=0):
        self.pos = off if whence == 0 else self.pos + off if whence == 1 else self.size + off
        return self.pos

    def read(self, n=-1):
        if n < 0 or self.pos + n > self.size:
            n = self.size - self.pos
        if n == 0:
            return b""
        block = 1 << 20
        out, pos, end = [], self.pos, self.pos + n
        while pos < end:
            b = pos // block
            if b not in self.cache:
                lo, hi = b * block, min((b + 1) * block, self.size) - 1
                req = urllib.request.Request(self.url, headers={"Range": f"bytes={lo}-{hi}"})
                with urllib.request.urlopen(req, timeout=120) as r:
                    self.cache[b] = r.read()
                if len(self.cache) > 64:
                    self.cache.pop(next(iter(self.cache)))
            chunk = self.cache[b][pos - b * block:]
            take = chunk[: end - pos]
            out.append(take)
            pos += len(take)
        self.pos = end
        return b"".join(out)

    def readinto(self, buf):
        data = self.read(len(buf))
        buf[: len(data)] = data
        return len(data)


def download(url, path, workers=12, chunk=64 << 20):
    """A big file by parallel range requests (the server gives about 2 MB/s a connection), written in place."""
    from concurrent.futures import ThreadPoolExecutor
    size = HttpFile(url).size
    fd = os.open(path, os.O_RDWR | os.O_CREAT)
    os.ftruncate(fd, size)

    def part(lo):
        hi = min(lo + chunk, size) - 1
        for attempt in range(6):
            try:
                req = urllib.request.Request(url, headers={"Range": f"bytes={lo}-{hi}"})
                with urllib.request.urlopen(req, timeout=120) as r:
                    data = r.read()
                if len(data) == hi - lo + 1:
                    os.pwrite(fd, data, lo)
                    return
            except OSError:
                pass
        raise RuntimeError(f"{url}: bytes {lo}-{hi} failed")

    with ThreadPoolExecutor(workers) as pool:
        list(pool.map(part, range(0, size, chunk)))
    os.close(fd)


def fetch_vctk(raw):
    """The big VCTK zip is a zip inside a deflated zip, so it cannot be read by ranges: download it (11.7 GB,
    resumable), take the inner zip out, and delete the outer. The inner zip is deleted again at the end."""
    tmp = os.path.join(raw, "_vctk")
    os.makedirs(tmp, exist_ok=True)
    inner = os.path.join(tmp, "VCTK-Corpus-0.92.zip")
    if not os.path.exists(inner):
        outer = os.path.join(tmp, "DS_10283_3443.zip")
        download(VCTK_URL, outer)
        with zipfile.ZipFile(outer) as z, z.open("VCTK-Corpus-0.92.zip") as src, open(inner + ".part", "wb") as dst:
            while chunk := src.read(1 << 24):
                dst.write(chunk)
        os.rename(inner + ".part", inner)
        os.remove(outer)
    return inner


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def rms_db(x):
    return 10 * np.log10(np.mean(x.astype(np.float64) ** 2) + 1e-12)


def active_rms_db(x):
    """RMS over the 20 ms frames within 30 dB of the loudest (a P.56-like active level)."""
    n = SR // 50
    f = x[: len(x) // n * n].reshape(-1, n).astype(np.float64)
    e = (f ** 2).mean(1)
    keep = e > e.max() * 1e-3
    return 10 * np.log10(e[keep].mean() + 1e-12)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=os.path.join(os.environ.get("NS_BENCH", os.path.expanduser("~/morpheus-agent-scratch/ns-bench"))))
    ap.add_argument("--seed", type=int, default=1028)
    args = ap.parse_args()
    raw = os.path.join(args.out, "raw")
    clips_dir = os.path.join(args.out, "corpus")
    os.makedirs(raw, exist_ok=True)
    os.makedirs(os.path.join(clips_dir, "clean"), exist_ok=True)
    os.makedirs(os.path.join(clips_dir, "noisy"), exist_ok=True)
    rng = random.Random(args.seed)

    # --- speech: pick utterances from the zip's directory
    print("VCTK: reading the zip directory...", flush=True)
    vz = zipfile.ZipFile(fetch_vctk(raw))
    names = {}
    for n in vz.namelist():
        if n.startswith("wav48_silence_trimmed/") and n.endswith("_mic1.flac"):
            names.setdefault(n.split("/")[-2], []).append(n)
    for spk in names:
        names[spk].sort()

    def speech_for(spk, k):
        """Utterances of `spk` from slot k on, joined to 6-10 s."""
        pool, i, out, parts = names[spk], 3 * k, [], []
        total = 0.0
        while total < 7.0 and i < len(pool):
            cache = os.path.join(raw, os.path.basename(pool[i]))
            if not os.path.exists(cache):
                with open(cache, "wb") as f:
                    f.write(vz.read(pool[i]))
            x, sr = sf.read(cache, dtype="float32")
            assert sr == SR, (cache, sr)
            if x.ndim > 1:
                x = x[:, 0]
            if total + len(x) / SR > 10.0 and parts:
                break
            parts.append(os.path.basename(pool[i]))
            out += [x, np.zeros(int(GAP_S * SR), np.float32)]
            total += len(x) / SR + GAP_S
            i += 1
        x = np.concatenate(out[:-1])
        return x, parts

    # --- noise: channel 1 of each DEMAND environment
    noise_wav = {}
    for key, env, _ in NOISES:
        cache = os.path.join(raw, f"{env}_ch01.wav")
        if not os.path.exists(cache):
            print(f"DEMAND {env}...", flush=True)
            nz = zipfile.ZipFile(HttpFile(DEMAND_URL.format(env=env)))
            member = next(n for n in nz.namelist() if n.endswith("ch01.wav"))
            with open(cache, "wb") as f:
                f.write(nz.read(member))
        x, sr = sf.read(cache, dtype="float32")
        assert sr == SR, (cache, sr)
        noise_wav[key] = x if x.ndim == 1 else x[:, 0]

    def noise_segment(key, n):
        x = noise_wav[key]
        start = rng.randrange(0, len(x) - n)
        return x[start:start + n].copy(), start

    clips, k_of = [], {}

    def save(sub, name, x):
        peak = np.abs(x).max()
        assert peak < 0.98, (name, peak)
        path = os.path.join(clips_dir, sub, name + ".wav")
        sf.write(path, x, SR, subtype="PCM_16")
        return os.path.relpath(path, args.out)

    i = 0
    for si, snr in enumerate(SNRS):
        for ni, (key, env, about) in enumerate(NOISES):
            spk = SPEAKERS[(ni + 3 * si) % len(SPEAKERS)]
            k = k_of[spk] = k_of.get(spk, -1) + 1
            sp, utts = speech_for(spk, k)
            sp = sp * 10 ** ((SPEECH_DBFS - active_rms_db(sp)) / 20)
            lead = np.zeros(int(LEAD_S * SR), np.float32)
            clean = np.concatenate([lead, sp, lead])
            nz, start = noise_segment(key, len(clean))
            nz = nz * 10 ** ((SPEECH_DBFS - snr - rms_db(nz)) / 20)
            name = f"{key}_snr{snr:02d}_{spk}"
            clips.append(dict(
                name=name, kind="mix", noise=key, snr_db=snr, speaker=spk, utterances=utts,
                noise_env=env, noise_offset_s=start / SR, seconds=len(clean) / SR,
                clean=save("clean", name, clean), noisy=save("noisy", name, clean + nz)))
            i += 1

    # 4 clean-speech-only clips (what a suppressor must not damage), 4 noise-only (what it must remove)
    for j, spk in enumerate(SPEAKERS[:4]):
        k = k_of[spk] = k_of.get(spk, -1) + 1
        sp, utts = speech_for(spk, k)
        sp = sp * 10 ** ((SPEECH_DBFS - active_rms_db(sp)) / 20)
        lead = np.zeros(int(LEAD_S * SR), np.float32)
        clean = np.concatenate([lead, sp, lead])
        name = f"cleanonly_{spk}"
        p = save("clean", name, clean)
        clips.append(dict(name=name, kind="clean_only", noise=None, snr_db=None, speaker=spk, utterances=utts,
                          seconds=len(clean) / SR, clean=p, noisy=save("noisy", name, clean)))
    for key in ["keyboard_office", "kitchen", "traffic", "cafe_babble"]:
        n = int(8 * SR)
        nz, start = noise_segment(key, n)
        nz = nz * 10 ** ((NOISE_ONLY_DBFS - rms_db(nz)) / 20)
        if np.abs(nz).max() > 0.9:  # a clatter: keep it below clipping
            nz = nz * (0.9 / np.abs(nz).max())
        name = f"noiseonly_{key}"
        clips.append(dict(name=name, kind="noise_only", noise=key, snr_db=None, speaker=None, utterances=[],
                          noise_env=dict((a, b) for a, b, _ in NOISES)[key], noise_offset_s=start / SR,
                          seconds=8.0, clean=None, noisy=save("noisy", name, nz)))

    for c in clips:
        for field in ("clean", "noisy"):
            if c[field]:
                c[field + "_sha256"] = sha256(os.path.join(args.out, c[field]))

    manifest = dict(
        about="Noise-suppression benchmark corpus (#1028). Rebuild with scripts/ns-bench/corpus.py; the audio is not in git.",
        sample_rate=SR, seed=args.seed, speech_active_dbfs=SPEECH_DBFS, noise_only_dbfs=NOISE_ONLY_DBFS,
        lead_in_seconds=LEAD_S,
        sources=[
            dict(name="VCTK Corpus 0.92", role="clean speech", url="https://datashare.ed.ac.uk/handle/10283/3443",
                 download=VCTK_URL, licence="CC BY 4.0", licence_url="https://creativecommons.org/licenses/by/4.0/",
                 citation="Yamagishi, Veaux, MacDonald. CSTR VCTK Corpus: English Multi-speaker Corpus for CSTR Voice Cloning Toolkit (version 0.92). University of Edinburgh. The Centre for Speech Technology Research (CSTR)."),
            dict(name="DEMAND: Diverse Environments Multichannel Acoustic Noise Database", role="noise",
                 url="https://zenodo.org/records/1227121", download=DEMAND_URL, licence="CC BY 4.0",
                 licence_url="https://creativecommons.org/licenses/by/4.0/",
                 citation="Thiemann, Ito, Vincent. The Diverse Environments Multi-channel Acoustic Noise Database (DEMAND). Proc. Meetings on Acoustics 19, 035081 (2013)."),
        ],
        noise_types=[dict(key=k, demand_environment=e, about=a) for k, e, a in NOISES],
        missing_noise_types="DEMAND has no dog, music or a mouth breath. Those come from the DNS Challenge noise set (per-file CC BY) and the user's own recordings: not in this version.",
        derived="Clips are excerpts, concatenated and level-scaled, mixed at the stated SNR (speech active level over noise RMS); a derived work under the same CC BY 4.0, with attribution above.",
        clips=clips)
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "MANIFEST.json"), "w") as f:
        json.dump(manifest, f, indent=1)
    shutil.rmtree(os.path.join(raw, "_vctk"), ignore_errors=True)
    print(f"{len(clips)} clips under {clips_dir}")


if __name__ == "__main__":
    main()
