#!/usr/bin/env python3
"""The quality gate of Strong noise suppression (#1028): scores the gate clips' Strong output with DNSMOS P.835 and fails when the
mean OVRL or BAK is more than the tolerance under gate.json's, or SIG is. `--update` writes the current numbers as the baseline.

    gate.py SYSTEM_DIR [--update]      (SYSTEM_DIR holds the ns_bench output of the gate clips, e.g. systems/strong)
"""
import hashlib, json, os, sys
import numpy as np

here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, here)
import score

root = os.environ.get("NS_BENCH", os.path.expanduser("~/morpheus-agent-scratch/ns-bench"))
gate_path = os.path.join(here, "gate.json")
gate = json.load(open(gate_path))
out_dir = sys.argv[1]
mos = score.Dnsmos(os.path.join(root, "models", "sig_bak_ovr.onnx"))
rows = []
for name in gate["clips"]:  # (a dict: clip name to checksum)
    rows.append(mos(score.load(os.path.join(out_dir, name + ".wav"))))
now = dict(zip(("sig", "bak", "ovrl"), np.mean(rows, axis=0).round(3).tolist()))
print("gate clips:", len(rows), "now", now, "baseline", gate["baseline"], "tolerance", gate["tolerance"])
if "--update" in sys.argv:
    gate["baseline"] = now
    json.dump(gate, open(gate_path, "w"), indent=1)
    print("baseline written")
    sys.exit(0)
bad = [f"{k} {now[k]:.3f} is under {gate['baseline'][k]:.3f} - {gate['tolerance']}" for k in ("ovrl", "bak", "sig") if now[k] < gate["baseline"][k] - gate["tolerance"]]
if bad:
    sys.exit("noise suppression quality gate FAILED: " + "; ".join(bad))
print("gate ok")
