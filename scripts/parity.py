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
SCENARIOS = ["signin", "servers", "dms", "switcher", "inbox", "room-menu", "server-menu", "room-general", "room-info", "room-search", "room-pins",
             "message-sheet", "reactions-sheet", "profile-card", "call-screen", "settings-home", "account-switcher", "settings-appearance", "settings-voicevideo", "settings-notifications", "settings-security",
             "settings-help", "onboarding-theme", "onboarding-layout", "onboarding-profile", "onboarding-notifications"]
OWN_MESSAGE = "parity own message"  # sent by alice in #general by both halves; the message sheet is opened on it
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
        time.sleep(1.2)

    def fresh():
        """The app again with its session: the lists, nothing open (what a scenario starts from)."""
        subprocess.run([str(HERE / "ios-sim.sh"), "relaunch"], check=True, capture_output=True)
        sim.wait("server-button", 90)
        time.sleep(2)
        sim.dismiss_save_password()

    def long_press(ident):
        e = sim.wait(ident)
        x, y, w, h = e["frame"]
        sim.swipe_pt(x + w / 2, y + h / 2, x + w / 2, y + h / 2, 900)
        time.sleep(1.2)

    subprocess.run([str(HERE / "ios-sim.sh"), "launch"], check=True, capture_output=True)
    time.sleep(6)
    capture("signin")
    sim.sign_in()
    capture("servers")
    sim.show_dms()
    capture("dms")
    sim.tap("list-search")  # (the DMs' search bar)
    time.sleep(1.5)
    capture("switcher")
    fresh()
    sim.tap("bell")
    time.sleep(1.5)
    capture("inbox")
    fresh()
    sim.tap("server-Rooms")
    time.sleep(1.5)
    long_press("room-general")
    capture("room-menu")
    fresh()
    sim.tap("server-Projects")
    time.sleep(1.5)
    sim.tap("server-button")  # (the server's own picture in the list bar: its menu; Android opens it by a long press on the rail tile)
    time.sleep(1.5)
    capture("server-menu")
    # #general: the timeline with its composer, Room Info, Search, Pins, a message's sheet.
    fresh()
    sim.tap("server-Rooms")
    time.sleep(1.5)
    sim.tap("room-general")
    sim.wait("room-info-button", 30)
    time.sleep(2)
    capture("room-general")
    for button, name in [("room-info-button", "room-info"), ("search-button", "room-search"), ("pinned-button", "room-pins")]:
        sim.tap(button)
        time.sleep(1.5)
        capture(name)
        back()
        sim.wait("room-info-button", 20)
    # The message sheet is on alice's own message (#995: Edit message shows): the same text both halves send, then press.
    fresh()  # (the room again from the lists: the timeline at its newest message, as a person finds it)
    sim.tap("server-Rooms")
    time.sleep(1.5)
    sim.tap("room-general")
    sim.wait("room-info-button", 30)
    time.sleep(3)
    sim.type_into("composer", OWN_MESSAGE)
    time.sleep(1)
    sim.tap("send")
    end = time.time() + 30
    msg = None
    while time.time() < end and not msg:
        time.sleep(1)
        msg = next((e for e in reversed(sim.tree()) if e["id"] == "message" and (e.get("label") or "").startswith(OWN_MESSAGE)), None)
    if not msg:
        print("parity ios: the message sent for the sheet never showed:", [e.get("label") for e in sim.tree() if e["id"] == "message"][-3:])
    if msg:
        x, y, w, h = msg["frame"]
        sim.swipe_pt(x + w / 2, y + h / 2, x + w / 2, y + h / 2, 900)
        time.sleep(1.2)
        capture("message-sheet")
        if not any(e["id"] == "menu-Edit message" for e in sim.tree()):
            sys.exit("parity ios: Edit message is missing from the sheet on alice's own message (#995)")
        # Who reacted: a quick reaction on the message, then a long press on its chip (#963 people sheet).
        sim.tap("react-\U0001F44D")
        sim.wait("reaction", 20)
        time.sleep(1.5)
        chip = max((e for e in sim.tree() if e["id"] == "reaction" and 120 < e["frame"][1] < 800), key=lambda e: e["frame"][1])  # (the newest chip on screen)
        x, y, w, h = chip["frame"]
        sim.swipe_pt(x + w / 2, y + h / 2, x + w / 2, y + h / 2, 900)
        time.sleep(2)
        capture("reactions-sheet")
        # A person's profile card: the picture of alice's own message (the card of yourself, with the name and picture to change).
        fresh()
        sim.tap("server-Rooms")
        time.sleep(1.5)
        sim.tap("room-general")
        sim.wait("room-info-button", 30)
        time.sleep(3)
        avatar = next(e for e in sim.tree() if e["id"] == "msg-avatar" and 120 < e["frame"][1] < 650)
        ax, ay, aw, ah = avatar["frame"]
        sim.sb("tap", sim.DEV, "--x", str(int((ax + aw / 2) * sim.PX)), "--y", str(int((ay + ah / 2) * sim.PX)))  # (a touch: the picture's own gesture)
        time.sleep(2)
        capture("profile-card")
        if not sim.find("card-name"):
            sys.exit("parity ios: the profile card did not open from the picture")
    fresh()
    sim.show_dms()
    sim.tap("me-button")
    sim.wait("profile-row", 20)
    capture("settings-home")
    sim.tap("account-switch")
    sim.wait("account-add", 20)
    time.sleep(1.5)
    capture("account-switcher")
    sim.swipe_pt(200, 430, 200, 800, 300)  # (the sheet is swiped down)
    sim.wait("profile-row", 20)
    for group in SETTINGS:
        sim.tap(f"settings-group-{group}")
        time.sleep(1.5)
        capture(f"settings-{group}")
        back()
        sim.wait("profile-row", 20)
    # The first-run setup, reopened from Help (#990): each step in turn, as a person goes through it.
    sim.tap("settings-group-help")
    time.sleep(1.5)
    sim.tap("help-onboarding")
    sim.wait("onboarding-title", 20)
    for step in ["theme", "layout", "profile", "notifications"]:
        sim.wait(sim.STEP_MARK[step], 20)
        capture(f"onboarding-{step}")
        if step != "notifications":
            sim.tap("onboarding-next")
            time.sleep(1.2)

    # The call screen (#963): a voice channel's row, the controls on the sheet as they come up (the call may still be connecting).
    fresh()
    sim.tap("server-Rooms")
    time.sleep(1.5)
    row = max((e for e in sim.tree() if e["id"] == "room-hangout"), key=lambda e: e["frame"][2])
    rx, ry, rw, rh = row["frame"]
    sim.sb("tap", sim.DEV, "--x", str(int((rx + 80) * sim.PX)), "--y", str(int((ry + rh / 2) * sim.PX)))  # (the row, not its call badge)
    time.sleep(3)
    capture("call-screen-opening")
    sim.wait("call-hangup", 40)
    time.sleep(2)
    capture("call-screen")
    sim.tap("call-hangup")
    time.sleep(1.5)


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
    """The Android half through the lane runner (this PC's emulator lane, whose Synapse (:8008) the simulator uses too: one seed for both halves), then its files fetched to `folder`."""
    folder.mkdir(parents=True, exist_ok=True)
    root = HERE.parent  # (this checkout: the lane runner builds the app and the test from it)
    subprocess.run([str(Path.home() / "morpheus-agent-scratch" / "local-run.sh"), "--repo", str(root), "--lane", "android", "--e2e", "android_parity"], check=True)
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
