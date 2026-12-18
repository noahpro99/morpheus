#!/usr/bin/env python3
"""Local UI checks of the iOS app in the Simbox simulator (docs/IOS.md, "iOS simulator on this PC").
A small driver over `simbox native` (accessibility snapshot as JSON, tap, type, swipe): it signs in against the dev homeserver and opens
the screen a check names, then prints the frames (in points, a 402x874 iPhone) of what it found and exits 1 when an expectation fails.
Usage: ios-sim-check.py [-d DEVICE] NAME      NAME: frames | lists | settings | signin | theme-light
  frames    every element of the screen as it is: id, role, frame
  lists     sign in, the servers page: the server rail and the first channel row
  settings  sign in, DMs, your picture: the first and the last Settings row
  signin    the sign-in screen's fields
Run through scripts/ios-sim.sh (`just ios-sim-check NAME`), which puts simbox and python on the PATH."""
import json, subprocess, sys, time

DEV = "iphone"
W, H = 402, 874
PX = 3  # pixels per point


def sb(*args, check=True):
    p = subprocess.run(["simbox", "native", *args], capture_output=True, text=True)
    if check and p.returncode != 0:
        sys.exit(f"simbox native {' '.join(args)} failed: {p.stderr.strip() or p.stdout.strip()}")
    return p.stdout


def tree():
    out = sb("snapshot", DEV, "--json")
    return [e for e in json.loads(out)["snapshot"]["elements"] if e.get("layer") == "app" and e.get("id")]


def find(ident):
    return next((e for e in tree() if e["id"] == ident), None)


def wait(ident, timeout=60):
    end = time.time() + timeout
    while time.time() < end:
        e = find(ident)
        if e:
            return e
        time.sleep(1)
    sys.exit(f"timed out waiting for {ident}")


def tap(ident):
    wait(ident)
    sb("tap", DEV, f"id:{ident}")


def swipe_pt(x1, y1, x2, y2, ms=300):
    sb("swipe", DEV, "--coords", *[str(int(v * PX)) for v in (x1, y1, x2, y2)], "--ms", str(ms))


def type_into(ident, text):
    wait(ident)
    sb("type", DEV, text, "--into", f"id:{ident}", "--clear")


def dismiss_save_password():
    """The system's "Save Password?" sheet comes a moment after a sign-in and covers the app."""
    for _ in range(4):
        if "Not Now" in sb("snapshot", DEV, "--text", check=False):
            sb("tap", DEV, "button:Not Now", check=False)
            return
        time.sleep(1)


def sign_in():
    if find("sign-in-homeserver"):
        type_into("sign-in-homeserver", "http://localhost:8008")
        time.sleep(3)  # the form hides while the server is asked what it offers (the core's signInLayout), then the fields come back
        type_into("sign-in-username", "alice")
        type_into("sign-in-password", "alice-password")
        tap("sign-in-submit")
    wait("search", 90)
    dismiss_save_password()
    time.sleep(2)  # the lists page settles (a screenshot or a frame taken while it slides in is not the resting layout)


def show_dms():
    wait("server-menu", 60)
    swipe_pt(40, 450, 360, 450)  # the servers page, swiped right: the direct messages
    wait("account-menu", 20)


def fmt(e):
    x, y, w, h = e["frame"]
    return f"{e['id']:<40} {e.get('role', ''):<10} x={x:g} y={y:g} w={w:g} h={h:g}  (right={x + w:g}, bottom={y + h:g})"


fails = []


def expect(ok, what):
    print(("ok   " if ok else "FAIL ") + what)
    if not ok:
        fails.append(what)


def check_lists():
    sign_in()
    els = tree()
    for e in els:
        print(fmt(e))
    rail = [e for e in els if e["id"].startswith("server-") and e["id"] != "server-menu"]
    rows = [e for e in els if e["id"].startswith("room-")]
    expect(bool(rail), "the server rail has tiles")
    expect(all(e["frame"][0] + e["frame"][2] <= W for e in rail), "every server tile is inside the screen")
    rooms = next((e for e in rail if e["id"] == "server-Rooms"), None)
    expect(rooms is None or all(rooms["frame"][1] >= e["frame"][1] for e in rail), "Rooms is the lowest tile of the rail, as on Android (the core's order, first lowest)")
    expect(bool(rows) and min(e["frame"][0] for e in rows) <= 20, "channel rows start at the 16 pt gutter (Android)")


def check_settings():
    sign_in()
    show_dms()
    tap("account-menu")
    wait("profile-row", 20)
    time.sleep(1)
    rows = sorted((e for e in tree() if e["id"] == "profile-row" or e["id"].startswith("settings-")), key=lambda e: e["frame"][1])
    for e in rows:
        print(fmt(e))
    expect(len(rows) >= 2, "Settings has rows")
    if rows:
        print("topmost row:   ", fmt(rows[0]))
        print("bottommost row:", fmt(rows[-1]))


def pick_theme(key):
    sign_in()
    show_dms()
    tap("account-menu")
    tap("settings-group-appearance")
    tap("theme-" + key)
    time.sleep(2)
    print("picked", key)


def main():
    global DEV
    a = sys.argv[1:]
    if a[:1] == ["-d"]:
        DEV, a = a[1], a[2:]
    name = a[0] if a else "frames"
    if name == "frames":
        for e in tree():
            print(fmt(e))
    elif name == "signin":
        for e in tree():
            print(fmt(e))
        expect(find("sign-in-submit") is not None, "the sign-in screen is up")
    elif name == "lists":
        check_lists()
    elif name == "settings":
        check_settings()
    elif name.startswith("page-"):
        sign_in()
        show_dms()
        tap("account-menu")
        wait("profile-row", 20)
        tap("settings-group-" + name[5:])  # page-appearance, page-voicevideo, ...: the Settings page, left open for `ios-sim.sh shot`
        time.sleep(1.5)
    elif name.startswith("theme-"):
        pick_theme(name[6:])  # theme-dark | theme-midnight | theme-light: the Appearance page, then `ios-sim.sh relaunch` and a shot show it kept
    else:
        sys.exit(f"unknown check {name}: frames | lists | settings | signin")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
