"""The HTML report of the noise-suppression benchmark (#1028): Strong against Discord first, Off and Standard as baselines."""
import csv, html, os
import numpy as np

ORDER = ["input", "off", "standard", "strong", "strong-agc", "dfn-untuned", "discord", "clean"]
NAMES = {"input": "Input (noisy)", "off": "Morpheus Off", "standard": "Morpheus Standard", "strong": "Morpheus Strong",
         "discord": "Discord (Krisp)", "strong-agc": "Morpheus Strong, with AGC (as the apps run it)", "dfn-untuned": "DeepFilterNet 3, untuned (reference)", "clean": "Clean reference"}
METRICS = [("sig", "SIG", 2), ("bak", "BAK", 2), ("ovrl", "OVRL", 2), ("sisdr", "SI-SDR dB", 1), ("estoi", "ESTOI", 3),
           ("pesq", "PESQ-WB", 2), ("onset_db", "Onset dB", 1), ("pause_db", "Pause dB", 1)]


def num(v):
    try:
        f = float(v)
        return None if np.isnan(f) else f
    except (TypeError, ValueError):
        return None


def mean(rows, key):
    if key == "onset_db":  # only where the noise does not drown the estimate
        rows = [r for r in rows if r["kind"] == "clean_only" or (r["kind"] == "mix" and num(r["snr"]) is not None and num(r["snr"]) >= 10)]
    v = [num(r[key]) for r in rows if num(r[key]) is not None]
    return float(np.mean(v)) if v else None


def fmt(v, d):
    return "–" if v is None else f"{v:.{d}f}"


def order(systems):
    return [s for s in ORDER if s in systems and s not in ("discord", "clean")] + \
        sorted(s for s in systems if s not in ORDER) + [s for s in ("discord", "clean") if s in systems]


def label(s):
    return NAMES.get(s, "Morpheus " + s)



def write(root, rows, manifest, out, timing_csv):
    os.makedirs(out, exist_ok=True)
    systems = order({r["system"] for r in rows})
    mixes = [r for r in rows if r["kind"] == "mix"]
    cleans = [r for r in rows if r["kind"] == "clean_only"]
    noise_only = [r for r in rows if r["kind"] == "noise_only"]
    parts = []

    def by(system, sub):
        return [r for r in sub if r["system"] == system]

    # headline
    body = []
    for s in systems:
        sub = by(s, mixes)
        cls = "hl" if s in ("strong", "discord") else ""
        body.append([f"<b>{label(s)}</b>"] + [fmt(mean(sub, k), d) for k, _, d in METRICS] + [cls])
    head = ["System"] + [m[1] for m in METRICS]
    parts.append("<h2>Headline: mixes at 0, 5, 10 and 20 dB SNR, mean over all %d</h2>" % len({r["clip"] for r in mixes}))
    parts.append(rows_table(head, body))
    # per noise type, OVRL and BAK
    noises = sorted({r["noise"] for r in mixes})
    for key, title in (("ovrl", "DNSMOS OVRL"), ("bak", "DNSMOS BAK (background noise)"), ("sig", "DNSMOS SIG (the voice)")):
        parts.append(f"<h2>{title} per noise type</h2>")
        body = []
        for n in noises:
            vals = {s: mean(by(s, [r for r in mixes if r["noise"] == n]), key) for s in systems}
            body.append([n] + [fmt(vals[s], 2) for s in systems] + [""])
        head = ["Noise"] + [label(s) for s in systems]
        parts.append(rows_table(head, body, systems=systems))
    parts.append("<h2>DNSMOS OVRL / BAK per SNR</h2>")
    body = []
    for snr in sorted({r["snr"] for r in mixes}, key=float):
        body.append([f"{snr} dB"] + [f"{fmt(mean(by(s, [r for r in mixes if r['snr'] == snr]), 'ovrl'), 2)} / {fmt(mean(by(s, [r for r in mixes if r['snr'] == snr]), 'bak'), 2)}" for s in systems] + [""])
    parts.append(rows_table(["SNR"] + [label(s) for s in systems], body, systems=systems))
    if cleans:
        parts.append("<h2>Clean speech alone (what a suppressor must not damage)</h2>")
        body = [[f"<b>{label(s)}</b>"] + [fmt(mean(by(s, cleans), k), d) for k, _, d in METRICS] + ["hl" if s in ("strong", "discord") else ""] for s in systems if s not in ("clean",)]
        parts.append(rows_table(["System"] + [m[1] for m in METRICS], body))
    if noise_only:
        parts.append("<h2>Noise alone (level change out minus in, dB: lower is more removed; BAK)</h2>")
        body = []
        for n in sorted({r["noise"] for r in noise_only}):
            sub = [r for r in noise_only if r["noise"] == n]
            body.append([n] + [f"{fmt(mean(by(s, sub), 'resid_db'), 1)} dB / BAK {fmt(mean(by(s, sub), 'bak'), 2)}" for s in systems] + [""])
        parts.append(rows_table(["Noise"] + [label(s) for s in systems], body, systems=systems))
    # timing
    if timing_csv:
        t = list(csv.DictReader(open(timing_csv)))
        parts.append("<h2>Latency and CPU per 10 ms frame (this machine, one core)</h2>")
        body = []
        for lab in dict.fromkeys(r["label"] for r in t):
            sub = [r for r in t if r["label"] == lab]
            f = lambda k: float(np.mean([float(r[k]) for r in sub]))
            body.append([f"<b>{label(lab)}</b>", f"{f('delay_ms'):.0f} ms", f"{f('mean_us'):.0f} µs", f"{f('p50_us'):.0f} µs", f"{f('p99_us'):.0f} µs",
                         f"{max(float(r['max_us']) for r in sub):.0f} µs", f"{f('cpu_share') * 100:.1f} %", ""])
        parts.append(rows_table(["Mode", "Added delay", "Mean / frame", "Median", "p99", "Worst", "CPU share of a core", ""], body))
        parts.append("<p class='note'>Discord's own delay shows as its measured lag in the per-clip table (includes the loopback path).</p>")
    # per clip, with players
    parts.append("<h2>Every clip, to listen to</h2>")
    clips = [c for c in manifest["clips"]]
    for c in clips:
        name = c["name"]
        bits = []
        for s in ["input"] + [x for x in systems if x not in ("input", "clean")] + (["clean"] if c["clean"] else []):
            r = next((r for r in rows if r["clip"] == name and r["system"] == s), None)
            if r is None:
                continue
            src = {"input": f"../corpus/noisy/{name}.wav", "clean": f"../corpus/clean/{name}.wav"}.get(s, f"../systems/{s}/{name}.wav")
            sc = f"OVRL {fmt(num(r['ovrl']), 2)} · BAK {fmt(num(r['bak']), 2)} · SIG {fmt(num(r['sig']), 2)}"
            if num(r["sisdr"]) is not None:
                sc += f"<br>SI-SDR {fmt(num(r['sisdr']), 1)} · PESQ {fmt(num(r['pesq']), 2)} · ESTOI {fmt(num(r['estoi']), 2)}"
            if num(r["onset_db"]) is not None:
                sc += f"<br>onset {fmt(num(r['onset_db']), 1)} dB · pause {fmt(num(r['pause_db']), 1)} dB"
            bits.append(f"<div class='ab {'hl' if s in ('strong', 'discord') else ''}'><b>{label(s)}</b><audio controls preload='none' src='{src}'></audio><small>{sc}</small></div>")
        title = name.replace("_", " ")
        parts.append(f"<details><summary>{html.escape(title)}</summary><div class='abs'>{''.join(bits)}</div></details>")
    src = "".join(f"<li>{html.escape(s['name'])}: {html.escape(s['licence'])}, <a href='{s['url']}'>{s['url']}</a></li>" for s in manifest["sources"])
    page = f"""<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1">
<title>Noise suppression benchmark</title>
<style>
:root{{--bg:#fff;--fg:#1c1b1f;--mut:#6b6872;--line:#d9d6de;--hl:#efe9ff;--acc:#5b3dd6}}
@media(prefers-color-scheme:dark){{:root{{--bg:#141318;--fg:#e8e5ee;--mut:#9a95a6;--line:#37343f;--hl:#26203d;--acc:#b7a4ff}}}}
body{{background:var(--bg);color:var(--fg);font:15px/1.45 system-ui,sans-serif;max-width:1100px;margin:0 auto;padding:16px}}
h1{{font-size:1.5rem}}h2{{font-size:1.1rem;margin:28px 0 8px}}
table{{border-collapse:collapse;width:100%;font-variant-numeric:tabular-nums;display:block;overflow-x:auto}}
th,td{{border-bottom:1px solid var(--line);padding:5px 9px;text-align:right;white-space:nowrap}}
th:first-child,td:first-child{{text-align:left}}th{{color:var(--mut);font-weight:600}}
tr.hl td,.hl{{background:var(--hl)}}td.best{{font-weight:700;color:var(--acc)}}
details{{border:1px solid var(--line);border-radius:8px;margin:6px 0;padding:6px 10px}}summary{{cursor:pointer}}
.abs{{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:10px;margin-top:8px}}
.ab{{border:1px solid var(--line);border-radius:8px;padding:6px 8px}}.ab audio{{width:100%;margin:4px 0}}.ab small{{color:var(--mut)}}
.note,li{{color:var(--mut)}}
</style>
<h1>Noise suppression: Morpheus Strong against Discord</h1>
<p class=note>Higher is better for SIG, BAK, OVRL (DNSMOS P.835, 1–5), SI-SDR, ESTOI and PESQ. Onset: loss of the first 60 ms of each word (0 is none). Pause: level between words against the input (more negative is more noise removed). Off and Standard are baselines; Strong and Discord are the comparison.</p>
{''.join(parts)}
<h2>Sources and licences</h2><ul>{src}</ul><p class=note>Clips are derived works of these under the same licence; see MANIFEST.json.</p>
</html>"""
    with open(os.path.join(out, "index.html"), "w") as f:
        f.write(page)
    print("report:", os.path.join(out, "index.html"))


def rows_table(head, body, systems=None):
    """body rows end with a CSS class for the row; with `systems`, the best number of each row is marked."""
    out = []
    for r in body:
        cls = r[-1]
        cells = r[:-1]
        best = None
        if systems:
            nums = []
            for i, c in enumerate(cells[1:], 1):
                try:
                    nums.append((float(str(c).split()[0].replace("–", "nan")), i))
                except ValueError:
                    pass
            nums = [n for n in nums if not np.isnan(n[0]) and systems[n[1] - 1] not in ("input", "clean")]
            if nums:
                best = max(nums)[1]
        tds = "".join(f"<td{' class=best' if i == best else ''}>{c}</td>" for i, c in enumerate(cells))
        out.append(f"<tr class='{cls}'>{tds}</tr>")
    th = "".join(f"<th>{html.escape(h)}</th>" for h in head)
    return f"<table><thead><tr>{th}</tr></thead><tbody>{''.join(out)}</tbody></table>"
