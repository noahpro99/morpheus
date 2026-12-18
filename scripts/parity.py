#!/usr/bin/env python3
"""Android/iOS parity by screenshots (#972, docs/IOS.md "Parity check"). Run through `just parity` (scripts/parity.sh).
The scenarios are named screens, each reached the way a person reaches it, from the same seeded account (alice, the dev homeserver) in the
same theme. The Android half is morpheus-e2e's tests/android_parity.rs (lane android-any); this file runs the iOS half in the Simbox
simulator (scripts/ios-sim.sh) and builds the side-by-side HTML report. Per scenario: <name>-android.png/.json, <name>-ios.png/.json
(the elements with frames: Android in px, iOS in points) in the run's folder, ~/morpheus-agent-scratch/parity/<date>/.
Usage: parity.py android|ios|report|all DIR| report DIR"""
import html, importlib.util, json, os, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCENARIOS = ["signin", "servers", "dms", "switcher", "settings-home", "settings-appearance", "settings-voicevideo",
             "settings-notifications", "settings-security", "settings-help"]
SETTINGS = ["appearance", "voicevideo", "notifications", "security", "help"]


def load_driver():
    spec = importlib.util.spec_from_file_location("sim", HERE / "ios-sim-check.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def ios(out):
    sim = load_driver()
    out.mkdir(parents=True, exist_ok=True)

    def capture(name):
        time.sleep(2)
        tree = sim.tree()
        rows = [{"id": e["id"], "text": e.get("label", ""), "x": e["frame"][0], "y": e["frame"][1], "w": e["frame"][2], "h": e["frame"][3],
                 "role": e.get("role")} for e in tree]
        (out / f"{name}-ios.json").write_text(json.dumps({"nodes": rows}, indent=2))
        subprocess.run(["simbox", "screenshot", sim.DEV, "-o", str(out / f"{name}-ios.png")], check=True, capture_output=True)
        print("parity ios:", name)

    def back():
        sim.swipe_pt(100, 400, 380, 400)  # the swipe a person goes back with (from the middle of the screen)
        time.sleep(1)

    subprocess.run([str(HERE / "ios-sim.sh"), "launch"], check=True, capture_output=True)
    time.sleep(6)
    capture("signin")
    sim.sign_in()
    capture("servers")
    sim.show_dms()
    capture("dms")
    sim.tap("search")  # (the DMs' search bar)
    time.sleep(1.5)
    capture("switcher")
    # (the palette is left by restarting the app: it keeps its session)
    subprocess.run([str(HERE / "ios-sim.sh"), "relaunch"], check=True, capture_output=True)
    sim.wait("server-menu", 90)
    time.sleep(2)
    sim.show_dms()
    sim.tap("account-menu")
    sim.wait("profile-row", 20)
    capture("settings-home")
    for group in SETTINGS:
        sim.tap(f"settings-group-{group}")
        time.sleep(1.5)
        capture(f"settings-{group}")
        back()
        sim.wait("profile-row", 20)


def report(folder):
    cards = []
    for name in SCENARIOS:
        a, i = folder / f"{name}-android.png", folder / f"{name}-ios.png"
        if not a.exists() and not i.exists():
            continue
        def img(p):
            return f'<img src="{html.escape(p.name)}">' if p.exists() else "<em>missing</em>"
        cards.append(f'<section><h2>{html.escape(name)}</h2><div class="pair"><figure>{img(a)}<figcaption>Android</figcaption></figure>'
                     f'<figure>{img(i)}<figcaption>iOS</figcaption></figure></div></section>')
    page = ("<!doctype html><meta charset=utf-8><title>Morpheus parity</title><style>"
            "body{font:14px system-ui;background:#111;color:#ddd;margin:16px}.pair{display:flex;gap:16px}"
            "img{height:720px;border-radius:8px}figure{margin:0}figcaption{text-align:center;padding:4px}h2{margin:24px 0 8px}"
            "</style><h1>Android / iOS parity</h1>" + "".join(cards))
    (folder / "report.html").write_text(page)
    print(folder / "report.html")


def android(folder):
    """The Android half through the lane runner (builds on envy or here, then the first free emulator), then its files fetched to `folder`."""
    folder.mkdir(parents=True, exist_ok=True)
    root = Path.home() / "repos" / "morpheus-work"
    subprocess.run([str(Path.home() / "morpheus-agent-scratch" / "local-run.sh"), "--repo", str(root), "--lane", "android-any", "--e2e", "android_parity"], check=True)
    local = Path.home() / "repos" / "morpheus-e2e-work" / "target" / "parity"
    remote = "envy-15:repos/jobs/morpheus-work/morpheus-e2e/target/parity/"
    # (the lane that ran it left the files there: on envy or here, the newer)
    newest = max(local.glob("*-android.png"), key=lambda p: p.stat().st_mtime, default=None)
    if newest is not None and time.time() - newest.stat().st_mtime < 900:
        for f in local.glob("*-android.*"):
            (folder / f.name).write_bytes(f.read_bytes())
    else:
        subprocess.run(f"scp -q '{remote}*-android.*' {folder}/", shell=True, check=True)


def everything(folder):
    android(folder)
    ios(folder)
    report(folder)


if __name__ == "__main__":
    cmd, folder = sys.argv[1], Path(sys.argv[2])
    {"ios": ios, "android": android, "report": report, "all": everything}[cmd](folder)
