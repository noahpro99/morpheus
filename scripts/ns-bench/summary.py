#!/usr/bin/env python3
"""Prints the headline numbers of scores.csv as text: python3 summary.py [scores.csv] [system ...]"""
import csv, os, sys
import numpy as np

path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.environ.get("NS_BENCH", os.path.expanduser("~/morpheus-agent-scratch/ns-bench")), "scores.csv")
rows = list(csv.DictReader(open(path)))
want = sys.argv[2:] or list(dict.fromkeys(r["system"] for r in rows))


def f(v):
    try:
        x = float(v)
        return x if x == x else None
    except (TypeError, ValueError):
        return None


def mean(rs, k):
    v = [f(r[k]) for r in rs if f(r[k]) is not None]
    return float(np.mean(v)) if v else float("nan")


mix = [r for r in rows if r["kind"] == "mix"]
cols = ["sig", "bak", "ovrl", "sisdr", "estoi", "pesq", "pause_db", "dropout_pct", "flutter"]
print("%-22s" % "mixes (all 32)", *["%8s" % c for c in cols], "%8s" % "onset")
for s in want:
    rs = [r for r in mix if r["system"] == s]
    ons = [r for r in rs + [r for r in rows if r["kind"] == "clean_only" and r["system"] == s] if r["kind"] == "clean_only" or (f(r["snr"]) or 0) >= 10]
    print("%-22s" % s, *["%8.2f" % mean(rs, c) for c in cols], "%8.1f" % mean(ons, "onset_db"))
noises = sorted({r["noise"] for r in mix})
print("\nOVRL / BAK per noise type")
print("%-16s" % "", *["%12s" % s[:12] for s in want])
for n in noises:
    print("%-16s" % n, *["%5.2f/%5.2f" % (mean([r for r in mix if r["system"] == s and r["noise"] == n], "ovrl"), mean([r for r in mix if r["system"] == s and r["noise"] == n], "bak")) for s in want])
print("\nOVRL / BAK per SNR")
for snr in ["0", "5", "10", "20"]:
    print("%-16s" % ("%s dB" % snr), *["%5.2f/%5.2f" % (mean([r for r in mix if r["system"] == s and r["snr"] == snr], "ovrl"), mean([r for r in mix if r["system"] == s and r["snr"] == snr], "bak")) for s in want])
co = [r for r in rows if r["kind"] == "clean_only"]
no = [r for r in rows if r["kind"] == "noise_only"]
print("\nclean speech only: SIG / OVRL / PESQ / SI-SDR / onset")
for s in want:
    rs = [r for r in co if r["system"] == s]
    if rs:
        print("%-22s" % s, "%.2f %.2f %.2f %.1f %.1f" % (mean(rs, "sig"), mean(rs, "ovrl"), mean(rs, "pesq"), mean(rs, "sisdr"), mean(rs, "onset_db")))
print("\nnoise only: level change dB / BAK")
for s in want:
    rs = [r for r in no if r["system"] == s]
    if rs:
        print("%-22s" % s, "%.1f dB  BAK %.2f" % (mean(rs, "resid_db"), mean(rs, "bak")))
