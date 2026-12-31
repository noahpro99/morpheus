#!/usr/bin/env python3
"""Local UI checks of the iOS app in the Simbox simulator (docs/IOS.md, "iOS simulator on this PC").
A small driver over `simbox native` (accessibility snapshot as JSON, tap, type, swipe): it signs in against the dev homeserver and opens
the screen a check names, then prints the frames (in points, a 402x874 iPhone) of what it found and exits 1 when an expectation fails.
Usage: ios-sim-check.py [-d DEVICE] NAME      NAME: frames | lists | settings | signin | chat | dms | theme-light
  frames    every element of the screen as it is: id, role, frame
  lists     sign in, the servers page: the server rail and the first channel row
  settings  sign in, DMs, your picture: the first and the last Settings row
  signin    the sign-in screen's fields
Run through scripts/ios-sim.sh (`just ios-sim-check NAME`), which puts simbox and python on the PATH."""
import json, os, subprocess, sys, time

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


def type_into(ident, text, submit=False):
    wait(ident)
    sb("type", DEV, text, "--into", f"id:{ident}", "--clear", *(["--submit"] if submit else []))


def dismiss_save_password():
    """The system's "Save Password?" sheet comes a moment after a sign-in and covers the app."""
    for _ in range(4):
        if "Not Now" in sb("snapshot", DEV, "--text", check=False):
            sb("tap", DEV, "button:Not Now", check=False)
            return
        time.sleep(1)


def sign_in():
    end = time.time() + 30  # (an app just launched shows neither yet)
    while time.time() < end and not (find("sign-in-homeserver") or find("list-search")):
        time.sleep(1)
    if find("sign-in-homeserver"):
        type_into("sign-in-homeserver", "http://localhost:8008")
        time.sleep(3)  # the form hides while the server is asked what it offers (the core's signInLayout), then the fields come back
        type_into("sign-in-username", "alice")
        # (Return after the password: the soft keyboard that envy's simulator shows covers the Sign in button, a tap on it hit a key, #1072)
        type_into("sign-in-password", "alice-password", submit=True)
        time.sleep(1)
        if find("sign-in-submit"):
            tap("sign-in-submit")
    wait("list-search", 90)
    dismiss_save_password()
    time.sleep(2)
    if find("composer"):  # (a restart comes back in the chat that was open, #1010: the checks start from the lists)
        swipe_pt(10, 450, 390, 450, 300)
        time.sleep(2)
    # the lists page settles (a screenshot or a frame taken while it slides in is not the resting layout)


def show_servers():
    if find("me-button"):  # (on the DMs: swipe to the servers page)
        swipe_pt(360, 450, 40, 450)
        time.sleep(1)
    wait("server-button", 60)


def show_dms():
    if find("me-button"):
        return
    wait("server-button", 60)
    swipe_pt(40, 450, 360, 450)  # the servers page, swiped right: the direct messages
    wait("me-button", 20)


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
    show_servers()
    time.sleep(1)
    els = tree()
    for e in els:
        print(fmt(e))
    rail = [e for e in els if e["id"].startswith("server-") and e["id"] != "server-button"]
    rows = [e for e in els if e["id"].startswith("room-")]
    expect(bool(rail), "the server rail has tiles")
    expect(all(e["frame"][0] + e["frame"][2] <= W for e in rail), "every server tile is inside the screen")
    rooms = next((e for e in rail if e["id"] == "server-Rooms"), None)
    expect(rooms is None or all(rooms["frame"][1] >= e["frame"][1] for e in rail), "Rooms is the lowest tile of the rail, as on Android (the core's order, first lowest)")
    chosen = [e for e in rows if e.get("selected")]
    if rail and chosen:
        edge = min(e["frame"][0] for e in rail)
        expect(all(abs(e["frame"][0] - 12) <= 0.5 and abs(e["frame"][0] + e["frame"][2] - (edge - 12)) <= 0.5 for e in chosen), f"the highlighted row spans the screen's 12 pt edge to 12 pt before the rail ({edge}): {[e['frame'] for e in chosen]}")
    expect(bool(rows) and min(e["frame"][0] for e in rows) <= 20, "channel rows start at the 16 pt gutter (Android)")


def check_settings():
    sign_in()
    show_dms()
    tap("me-button")
    wait("profile-row", 20)
    time.sleep(1)
    rows = sorted((e for e in tree() if e["id"] == "profile-row" or e["id"].startswith("settings-")), key=lambda e: e["frame"][1])
    for e in rows:
        print(fmt(e))
    expect(len(rows) >= 2, "Settings has rows")
    if rows:
        print("topmost row:   ", fmt(rows[0]))
        print("bottommost row:", fmt(rows[-1]))


# (an element only that step shows: its presence says which step is up)
STEP_MARK = {"theme": "theme-dark", "layout": "left-rail", "profile": "own-name-row", "notifications": "notify-device"}


def check_onboarding():
    """The first-run setup reopened from Help (#990): all four steps, Back and Next, the dots, landing on Settings."""
    sign_in()
    show_dms()
    tap("me-button")
    wait("profile-row", 20)
    tap("settings-group-help")
    tap("help-onboarding")
    wait("onboarding-title", 20)
    for index, step in enumerate(["theme", "layout", "profile", "notifications"]):
        wait(STEP_MARK[step], 20)
        time.sleep(1)
        print(f"step {index + 1}: {step}")
        for ident in ["onboarding-title", "onboarding-skip", "onboarding-back", "onboarding-next"] + [f"onboarding-dot-{i}" for i in range(4)]:
            e = find(ident)
            if e:
                print(fmt(e))
        expect(find(f"onboarding-dot-{index}") is not None, f"the dot of step {index + 1}")
        expect((find("onboarding-back") is None) == (index == 0), "Back on every step but the first")
        if step == "layout":
            for ident in ["chat-bubbles", "zoom-value", "left-rail"]:
                expect(find(ident) is not None, f"the layout step has {ident}")
        if step != "notifications":
            tap("onboarding-next")
    expect(find("notify-device") is not None, "the notifications step has this device's switch")
    tap("onboarding-back")
    wait(STEP_MARK["profile"], 20)
    tap("onboarding-next")
    wait(STEP_MARK["notifications"], 20)
    tap("onboarding-next")  # Done
    wait("profile-row", 20)
    expect(find("onboarding-title") is None, "Done leaves the setup and lands on Settings")


def pick_theme(key):
    sign_in()
    show_dms()
    tap("me-button")
    tap("settings-group-appearance")
    tap("theme-" + key)
    time.sleep(2)
    print("picked", key)


def open_general():
    sign_in()
    show_servers()
    tap("server-Rooms")
    time.sleep(1.5)
    tap("room-general")
    wait("room-info-button", 30)
    time.sleep(2)


def check_chat():
    open_general()
    els = {e["id"]: e for e in tree()}
    for i in ("composer", "call-button", "search-button", "pinned-button", "room-info-button", "chat-actions"):
        if i in els:
            print(fmt(els[i]))
    chips = [els[i] for i in ("call-button", "search-button", "pinned-button", "room-info-button") if i in els]
    expect(len(chips) == 4, "the four chips are there")
    if len(chips) == 4:
        widths = [c["frame"][2] for c in chips]
        expect(max(widths) - min(widths) <= 1.0, f"the chips are equal in width ({widths})")
        gaps = [chips[i + 1]["frame"][0] - (chips[i]["frame"][0] + chips[i]["frame"][2]) for i in range(3)]
        expect(all(abs(g - 8) <= 0.5 for g in gaps), f"the gaps are 8 pt ({gaps})")
        # The pill has no accessibility element of its own (the glass is a background): its edges are its buttons' plus the 4 pt end-cap inset.
        field = next((e for e in tree() if e["id"] in ("composer", "timeline") and e.get("role") == "textfield"), None)
        row = [e for e in tree() if field and e.get("role") == "button" and abs(e["frame"][1] + e["frame"][3] / 2 - (field["frame"][1] + field["frame"][3] / 2)) < 12 and e["frame"][3] == 48]
        pill = {"frame": [min(e["frame"][0] for e in row) - 4, 0, max(e["frame"][0] + e["frame"][2] for e in row) + 4 - (min(e["frame"][0] for e in row) - 4), 0]} if row else None
        if pill:
            left, right = pill["frame"][0], pill["frame"][0] + pill["frame"][2]
            expect(abs(chips[0]["frame"][0] - left) <= 0.5, f"the first chip starts at the composer pill's left edge ({chips[0]['frame'][0]} and {left})")
            expect(abs(chips[3]["frame"][0] + chips[3]["frame"][2] - right) <= 0.5, "the last chip ends at the composer pill's right edge")



def check_latest():
    """The way back to the newest message (the timeline is flipped, #1017): it shows once the person has scrolled towards older ones, and a tap brings the newest back."""
    open_general()
    time.sleep(6)
    wait("message", 20)
    time.sleep(2)
    expect(find("scroll-to-latest") is None, "at the newest end there is no way back to it")
    newest = lambda: max((e["frame"][1] for e in tree() if e["id"] == "message"), default=None)
    at_rest = newest()
    composer = find("composer")
    expect(composer is not None and at_rest is not None and at_rest + 20 <= composer["frame"][1], f"the newest message rests above the composer ({at_rest} vs {composer and composer['frame'][1]})")
    for _ in range(4):
        swipe_pt(200, 250, 200, 700, 200)
        time.sleep(0.6)
    time.sleep(1)
    button = find("scroll-to-latest")
    if button is None:
        print("the room is too short to scroll away from its newest message (use a room with more than a screen of messages)")
        return
    expect(newest() is None or at_rest is None or newest() > at_rest + 20, "the newest message is below where it rested after scrolling to older ones" if False else "scrolled away from the newest message")
    tap("scroll-to-latest")
    time.sleep(2)
    expect(find("scroll-to-latest") is None, "the way back goes away once the newest message is back")
    after = newest()
    expect(after is not None and at_rest is not None and abs(after - at_rest) <= 2, f"the newest message is where it rested ({at_rest} -> {after})")


def check_roomopen():
    """#1007: opening a room never shows a blank timeline: from the moment the room is up, every sample has message rows or skeleton rows
    ("skeleton"), and the way back to the newest ("scroll-to-latest") is not there while there is nothing below. The first rows are held back 60 s
    (MORPHEUS_OPEN_DELAY_MS, a debug build's slow network) so the empty window is long enough to sample."""
    subprocess.run([os.path.join(os.path.dirname(os.path.abspath(__file__)), "ios-sim.sh"), "launch"], env={**os.environ, "MORPHEUS_OPEN_DELAY_MS": "60000"}, capture_output=True)
    sign_in()
    show_servers()
    tap("server-Rooms")
    time.sleep(1.5)
    sb("tap", DEV, "id:room-" + os.environ.get("ROOM", "deep"))
    start, samples, blank, stray, states = time.time(), 0, [], [], []
    while time.time() < start + 12:
        els = tree()
        ids = {e["id"] for e in els}
        if "room-info-button" in ids or "composer" in ids:
            samples += 1
            rows = "message" in ids
            states.append((round(time.time() - start, 1), "rows" if rows else "skeleton" if "skeleton" in ids else "BLANK"))
            if not rows and "skeleton" not in ids:
                blank.append(round(time.time() - start, 1))
            if not rows and "scroll-to-latest" in ids:
                stray.append(round(time.time() - start, 1))
            if rows:
                break
    print(f"states: {states}")
    print(f"{samples} samples with the room up; blank at {blank}; stray arrow at {stray}")
    expect(samples > 0, "the room opened")
    expect(not blank, "never a blank timeline: message rows or skeleton rows in every sample")
    expect(not stray, "no scroll-to-latest arrow while there are no rows")


def relaunch():
    subprocess.run([os.path.join(os.path.dirname(os.path.abspath(__file__)), "ios-sim.sh"), "relaunch"], capture_output=True)


def selected_server():
    return next((e["id"] for e in tree() if e["id"].startswith("server-") and e["id"] != "server-button" and e.get("selected")), None)


def check_restore():
    """#1006: the server the person taps right after the lists show stays: nothing restored a moment later undoes it. Then the last server
    chosen is the one a restart shows (kept, applied before the first frame)."""
    sign_in()
    show_servers()
    tap("server-Projects")
    time.sleep(1.5)
    relaunch()
    wait("server-Rooms", 60)
    sb("tap", DEV, "id:server-Rooms")
    seen = []
    end = time.time() + 5
    while time.time() < end:
        seen.append(selected_server())
        time.sleep(0.5)
    print("selected after the tap:", seen)
    expect(all(s == "server-Rooms" for s in seen), "Rooms stays selected for 5 s after the tap")
    relaunch()
    wait("server-Rooms", 60)
    first = selected_server()
    expect(first == "server-Rooms", f"a restart shows the last server chosen (Rooms), from the first frame ({first})")


def check_restoreroom():
    """#1010: after the app is ended and started again the chat that was open is in front (the composer is there), as on Android; and a chat
    closed before the restart is not reopened."""
    open_general()
    relaunch()
    end, back = time.time() + 40, False
    while time.time() < end and not back:
        back = find("composer") is not None
        time.sleep(1)
    expect(back, "the open chat is back after a restart (composer on screen)")
    sb("swipe", DEV, "--coords", *[str(int(v * PX)) for v in (10, 450, 390, 450)], "--ms", "300")
    wait("list-search", 20)
    time.sleep(1.5)
    relaunch()
    time.sleep(12)
    expect(find("composer") is None and find("list-search") is not None, "a chat that was closed is not reopened")


def hs_call(method, path, token=None, body=None):
    import urllib.request
    req = urllib.request.Request("http://localhost:8008/_matrix/client/v3/" + path, method=method, data=json.dumps(body).encode() if body is not None else None)
    req.add_header("Content-Type", "application/json")
    if token:
        req.add_header("Authorization", "Bearer " + token)
    return json.load(urllib.request.urlopen(req, timeout=20))


def hs_login(user):
    return hs_call("POST", "login", body={"type": "m.login.password", "identifier": {"type": "m.id.user", "user": user}, "password": user + "-password"})["access_token"]


def check_inbox():
    """#999 (android_inbox): carol mentions alice; the Inbox lists one row per mention message, `inbox-mention-N`, whose words have the sender and the
    message; Mark read is at the bottom left; opening the row opens its chat, and read it leaves the list."""
    sign_in()
    stamp = str(int(time.time()))
    carol = hs_login("carol")
    room = hs_call("POST", "createRoom", carol, {"name": "mentions " + stamp, "preset": "public_chat"})["room_id"]
    alice = hs_login("alice")
    hs_call("POST", "join/" + room.replace("!", "%21"), alice, {})
    time.sleep(3)
    text = "hello alice, ping " + stamp
    hs_call("PUT", f"rooms/{room.replace('!', '%21')}/send/m.room.message/m{stamp}", carol, {"msgtype": "m.text", "body": text, "m.mentions": {"user_ids": ["@alice:localhost"]}})
    time.sleep(4)
    show_servers()
    tap("bell")
    wait("mark-read", 30)
    time.sleep(1.5)
    els = tree()
    for e in els:
        print(fmt(e), "|", e.get("label"))
    row = next((e for e in els if e["id"] == "inbox-mention-0" and text in (e.get("label") or "")), None)
    expect(row is not None, "the mention is listed as inbox-mention-0 with its message")
    if row:
        expect("carol" in row["label"], f"it says who: {row['label']}")
        mark = next(e for e in els if e["id"] == "mark-read")
        expect(mark["frame"][1] > H * 0.75 and mark["frame"][0] + mark["frame"][2] / 2 < W / 2, "Mark read is at the bottom, on the left")
        expect(row["frame"][1] + row["frame"][3] / 2 > H * 0.5, "the newest row is in the lower half, built up from the bottom")
        sb("tap", DEV, "id:inbox-mention-0")
        wait("composer", 30)
        swipe_pt(10, 450, 390, 450, 300)
        wait("bell", 20)
        time.sleep(1)
        tap("bell")
        wait("mark-read", 30)
        time.sleep(1)
        expect(not any(e["id"].startswith("inbox-mention-") and text in (e.get("label") or "") for e in tree()), "a read mention is gone")


def check_securitykey():
    """#1000 (android_security): Enter your recovery key opens a dialog; a wrong key keeps it open with an error (`settings-error`); Cancel closes it."""
    relaunch()
    sign_in()
    show_dms()
    tap("me-button")
    tap("settings-group-security")
    wait("recovery-key-row", 180)
    time.sleep(1)
    tap("recovery-key-row")
    wait("recovery-key", 20)
    expect(True, "the dialog has the key field")
    sb("type", DEV, "not a key", "--into", "id:recovery-key", "--clear")
    time.sleep(1)
    sb("tap", DEV, "id:recover", check=False)
    end, error = time.time() + 40, None
    while time.time() < end and not error:
        error = next((e for e in tree() if e["id"] == "settings-error" and (e.get("label") or "").strip()), None)
        time.sleep(1)
    print("error:", error and error.get("label"))
    expect(error is not None, "a wrong key says so (settings-error with words)")
    expect(find("recovery-key") is not None, "the dialog is still open after a wrong key")
    sb("tap", DEV, "id:dialog-cancel", check=False)
    time.sleep(2)
    expect(find("recovery-key") is None, "Cancel closes the dialog")


def check_appearance():
    """#1004 (android_902): the Theme group is the lowest on Appearance and rests at the foot of the page: Share theme is under 32 pt above the
    home indicator's 34 pt (what the shared e2e takes for the navigation bar); Language, Time format, Zoom and Layout are above the theme tiles."""
    sign_in()
    show_dms()
    tap("me-button")
    tap("settings-group-appearance")
    wait("theme-share", 20)
    time.sleep(2)
    els = {e["id"]: e for e in tree()}
    share = els["theme-share"]
    gap = (H - 34) - (share["frame"][1] + share["frame"][3])
    print(f"Share theme bottom {share['frame'][1] + share['frame'][3]:g}, {gap:g} pt above the home indicator")
    expect(gap < 32, f"the Theme group rests at the bottom of the page ({gap:g} pt above the navigation bar, limit 32)")
    tiles = els.get("theme-dark")
    for what in ("clock-24-hour", "zoom-value", "left-rail"):
        if what in els and tiles:
            expect(els[what]["frame"][1] < tiles["frame"][1], f"{what} is above the Theme tiles")


def check_shield():
    """#1011 (android_869): a message with a shield (the seeded `encrypted` room has plain state events in it, "Not encrypted.") carries `msg-shield`
    with the reason as its words; a tap opens the sheet that says why (title, who, reason), and Close closes it."""
    sign_in()
    show_servers()
    tap("server-Rooms")
    time.sleep(1.5)
    sb("tap", DEV, "id:room-encrypted")
    shield = wait("msg-shield", 60)
    print(fmt(shield), "|", shield.get("label"))
    expect(bool((shield.get("label") or "").strip()), "the shield says its reason")
    sb("tap", DEV, "id:msg-shield")
    reason = wait("shield-sheet-reason", 20)
    time.sleep(1)
    print("sheet reason:", reason.get("label"))
    expect(find("shield-sheet-title") is not None and find("shield-sheet-who") is not None, "the sheet has its title and the sender")
    sb("tap", DEV, "id:shield-sheet-close")
    time.sleep(2)
    expect(find("shield-sheet-reason") is None, "Close closes the sheet")


def check_bridges():
    """#1003 (android_bridges): Settings > Bridges is a real page (`bridges-screen`), with the add-a-bot row that opens a sheet with `bridge-bot-input`
    and `bridge-bot-add`; a bot that is not there is refused in words (`bridges-note`). Bridge bots themselves need the e2e's fake bots."""
    relaunch()
    sign_in()
    show_dms()
    tap("me-button")
    tap("settings-group-bridges")
    wait("bridge-bot-row", 40)
    time.sleep(1)
    expect(find("bridge-bot-input") is None, "no inline bot field on the page")
    expect(find("bridges-looking") is not None or find("bridges-none") is not None or any(e["id"].startswith("bridge-row-") for e in tree()), "the page says what it found")
    tap("bridge-bot-row")
    wait("bridge-bot-input", 20)
    sb("type", DEV, "nosuchbot", "--into", "id:bridge-bot-input", "--clear")
    time.sleep(1)
    sb("tap", DEV, "id:bridge-bot-add")
    note = wait("bridges-note", 60)
    print("note:", note.get("label"))
    expect(bool((note.get("label") or "").strip()), "a bot that is not there is refused in words")


def check_qrsignin():
    """#969: the sign-in screen has Android's QR card under the password fields: on a server without OAuth (the dev Synapse) it says QR sign-in is not
    available; on the MAS one (`just hs-mas-up`, :8018) it shows the code (`qr-code`) and the caption."""
    sb("terminate", DEV, "dev.morpheus.ios", check=False)
    subprocess.run([os.path.join(os.path.dirname(os.path.abspath(__file__)), "ios-sim.sh"), "launch"], capture_output=True)
    wait("sign-in-homeserver", 60)
    time.sleep(4)
    end = time.time() + 40
    while time.time() < end and not find("qr-unavailable"):
        time.sleep(1)
    expect(find("qr-unavailable") is not None, "a server without OAuth says QR sign-in is not available")
    type_into("sign-in-homeserver", "http://localhost:8018")
    end = time.time() + 120
    while time.time() < end and not find("qr-code"):
        time.sleep(1)
    code = find("qr-code")
    print(fmt(code) if code else "no code")
    expect(code is not None, "the MAS server shows the code")
    expect(find("qr-caption") is not None, "the caption says who scans it")
    expect(code is not None and abs(code["frame"][2] - 196) <= 1 and abs(code["frame"][3] - 196) <= 1, "the code fills the 220 pt card inside its 12 pt padding (196 x 196)")

def check_order():
    """What a screen reader walks through is the accessibility tree in its own order: in a chat (a flipped list, #1017) it must run oldest to newest, top to bottom."""
    open_general()
    wait("message", 30)
    time.sleep(2)
    ys = [e["frame"][1] for e in tree() if e["id"] == "message"]
    print("messages in tree order, y:", [round(y) for y in ys])
    expect(len(ys) >= 3, "there are messages to walk")
    expect(ys == sorted(ys), "the tree walks the messages oldest to newest (top to bottom)")


def check_jump():
    """android_848: the way back to the newest message shares the send button's centre line and size (the send button is in the column the
    composer's side inset gives it)."""
    sign_in()
    show_servers()
    tap("server-Rooms")
    time.sleep(1.5)
    sb("tap", DEV, "id:room-" + os.environ.get("ROOM", "deep"))
    wait("composer", 40)
    time.sleep(4)
    sb("type", DEV, "draft", "--into", "id:composer")
    time.sleep(1)
    for _ in range(5):
        swipe_pt(200, 250, 200, 700, 200)
        time.sleep(0.5)
    time.sleep(1)
    jump = wait("scroll-to-latest", 20)
    send = wait("send", 20)
    print(fmt(jump))
    print(fmt(send))
    cj, cs = jump["frame"][0] + jump["frame"][2] / 2, send["frame"][0] + send["frame"][2] / 2
    expect(abs(cj - cs) <= 1, f"the jump button's centre ({cj:g}) is the send button's ({cs:g})")
    expect(abs(jump["frame"][2] - send["frame"][2]) <= 1 and abs(jump["frame"][3] - send["frame"][3]) <= 1, f"the same size ({jump['frame'][2:]} and {send['frame'][2:]})")


def check_dms():
    sign_in()
    show_dms()
    time.sleep(1)
    els = tree()
    for e in els:
        if e["id"].startswith("room-") or e["id"] in ("list-search", "bell", "me-button"):
            print(fmt(e))
    bar = [e for e in els if e["id"] in ("list-search", "bell", "me-button")]
    expect(bool(bar), "the list bar is there")
    selected = [e for e in els if e["id"].startswith("room-") and e.get("selected")]
    pill = (min(e["frame"][0] for e in bar), max(e["frame"][0] + e["frame"][2] for e in bar) + 4) if bar else None  # (the picture has 4 pt of the pill after it)
    expect(bool(selected), "a row is highlighted (the DM a swipe reopens)")
    for e in selected:
        expect(abs(e["frame"][0] - pill[0]) <= 0.5 and abs(e["frame"][0] + e["frame"][2] - pill[1]) <= 0.5, f"the highlight's edges ({e['frame'][0]}, {e['frame'][0] + e['frame'][2]}) are the list bar pill's {pill}")


def bridge(op, **fields):
    """A request to the app's debug bridge (TestBridge.swift: the simulator shares the host's loopback)."""
    import socket
    with socket.create_connection(("127.0.0.1", 47101), timeout=10) as s:
        s.sendall((json.dumps({"op": op, "id": 1, **fields}) + "\n").encode())
        print("bridge", op, fields, "->", s.makefile().readline().strip())


def screen():
    return sb("snapshot", DEV, "--text", check=False)


def menu_rows():
    return [e["id"] for e in tree() if e["id"].startswith("menu-") and e["id"] not in ("menu-sheet", "menu-loading", "menu-error", "menu-retry")]


def open_server_menu():
    show_servers()
    server = next((e["id"] for e in tree() if e["id"].startswith("server-") and e["id"] not in ("server-button", "server-Rooms")), None)
    if server:  # (a server, not the Rooms scope, which is nobody's server and has no menu)
        tap(server)
        time.sleep(1.5)
    tap("server-button")
    wait("menu-sheet", 10)


def close_sheet():
    for _ in range(4):
        if not find("menu-sheet"):
            return
        swipe_pt(200, 120, 200, 860, 400)  # (the sheet's top edge dragged down, or the dimmed page above it)
        time.sleep(2)
    expect(find("menu-sheet") is None, "the sheet closes")


def dump(why):
    print("--- %s: ids on screen (t=%s)" % (why, time.strftime("%X")))
    for e in tree():
        print("   ", fmt(e))
    subprocess.run(["simbox", "screenshot", DEV, "-o", os.path.expanduser("~/morpheus-agent-scratch/simbox/shots/servermenu-%s.png" % why.replace(" ", "-"))], capture_output=True)


def check_servermenu():
    """#1027: the server menu sheet is never empty: placeholders while the core's rows are held back, the rows when they come, a readable error with
    Retry when the ask fails (and the rows after Retry)."""
    sign_in()
    # the rows held back 6 s
    bridge("servermenu_delay", ms=60000)
    print("opening at", time.strftime("%X"))
    open_server_menu()
    dump("held back")
    expect("Loading" in screen() and "Could not load" not in screen() and not menu_rows(), "while the rows are held back the sheet shows its placeholders, not an empty sheet")
    end = time.time() + 120
    while time.time() < end and not menu_rows():
        time.sleep(1)
    expect(len(menu_rows()) > 0 and "Loading" not in screen(), "the rows replace the placeholders when they arrive (%d rows)" % len(menu_rows()))
    close_sheet()
    # the ask fails once
    bridge("servermenu_delay", ms=0)
    bridge("servermenu_fail", count=1)
    open_server_menu()
    time.sleep(3)
    dump("failed once")
    end = time.time() + 40
    while time.time() < end and "Could not load this menu" not in screen():
        time.sleep(1)
    expect("Could not load this menu" in screen() and "Retry" in screen() and not menu_rows(), "a failed ask says so in words, with Retry")
    sb("tap", DEV, "button:Retry")
    end = time.time() + 20
    while time.time() < end and not menu_rows():
        time.sleep(1)
    expect(len(menu_rows()) > 0 and "Could not load" not in screen(), "Retry reads the rows again (%d rows)" % len(menu_rows()))
    bridge("servermenu_fail", count=0)


def check_sso(wait_s):
    """#1009: the whole single sign-on against the local MAS (`just hs-mas-up`, alice-password): the sheet, MAS's own login page, the redirect back by
    `morpheus://sso` and the lists. `wait_s` is how long the person looks at the MAS page before signing in (60 s: the slow path, where the old
    loopback redirect found its token expired)."""
    wait("sign-in-homeserver", 60)
    type_into("sign-in-homeserver", "http://localhost:8018")
    time.sleep(4)
    tap("sign-in-sso")
    time.sleep(3)
    sb("tap", DEV, "button:Continue", check=False)  # the system's "Wants to Use localhost to Sign In"
    end = time.time() + 60
    page = lambda: sb("snapshot", DEV, "--text", check=False)
    while time.time() < end and "form-1" not in page() and "complete-compat-sso" not in page():
        time.sleep(2)
    expect("form-1" in page() or "complete-compat-sso" in page(), "MAS's page is in the sheet")
    time.sleep(wait_s)  # (the person looks at the page)
    if "form-1" in page():  # (Safari keeps MAS's session between runs: then it goes straight to the consent page)
        sb("type", DEV, "alice", "--into", "id:form-1", "--clear")
        sb("tap", DEV, "id:form-3", check=False)
        time.sleep(1)
        sb("type", DEV, "alice-password")
        sb("tap", DEV, "button:Continue", check=False)
    end = time.time() + 90
    while time.time() < end and not find("list-search"):
        # (MAS may ask to allow the app on a second page of the sheet)
        text = sb("snapshot", DEV, "--text", check=False)
        if "SafariViewService" in text and "form-1" not in text:
            sb("tap", DEV, "button:Continue", check=False)
        time.sleep(3)
    expect(find("list-search") is not None, "signed in after the redirect: the lists are up (waited %ds on the page)" % wait_s)
    dismiss_save_password()


def pull_down(rows_prefix, times=6):
    """Drag a list's content down from the middle (a person pulling the top of a bottom-first list towards the thumb) and return the highest row."""
    for _ in range(times):
        swipe_pt(150, 200, 150, 700, 400)
        time.sleep(0.6)
    time.sleep(1)
    rows = [e for e in tree() if e["id"].startswith(rows_prefix)]
    return min(rows, key=lambda e: e["frame"][1]) if rows else None


def check_pull():
    """#1014 (android_771): the top row of the Rooms list can be pulled down to at least mid-screen, not stuck under the status bar."""
    sign_in()
    show_servers()
    time.sleep(1)
    tap("server-Rooms")
    time.sleep(1.5)
    top = pull_down("room-")
    expect(top is not None, "the Rooms list has rows")
    if top:
        print(fmt(top))
        expect(top["frame"][1] >= H / 2 - 100, f"the top row ({top['id']}) is pulled down to around mid-screen (y={top['frame'][1]:g}, wanted >= {H / 2 - 100:g})")
    show_dms()
    top = pull_down("room-")
    if top:
        print(fmt(top))
        expect(top["frame"][1] >= H / 2 - 100, f"the top DM ({top['id']}) is pulled down to around mid-screen (y={top['frame'][1]:g})")


def check_call():
    """Joins the first voice channel of Test Server as alice and reads what the call's microphone does (#531): the debug label
    `call-mic-frames` says how many frames the pump handed over and how many the model cleaned and sent."""
    sign_in()
    show_servers()
    wait("server-button", 60)
    names = [e["id"] for e in tree() if e["id"].startswith("server-")]
    print("servers:", names)
    tap("server-Rooms")  # (the dev seed: its voice channel is #hangout)
    def hangout_on_screen():
        return next((e for e in tree() if e["id"] == "room-hangout" and e["frame"][3] > 50 and 0 < e["frame"][1] < H - 80), None)

    voice = None
    end = time.time() + 20
    while time.time() < end and voice is None:
        voice = hangout_on_screen()
        time.sleep(1)
    # (the dev server keeps the rooms the e2e batches leave behind, so the list can be many screens long: scroll it, as a
    # person would, to its top and then back down, until #hangout is on screen)
    for direction in (1, -1):
        for _ in range(40):
            if voice is not None:
                break
            swipe_pt(150, 450 - 250 * direction, 150, 450 + 250 * direction, 300)
            time.sleep(0.8)
            voice = hangout_on_screen()
    expect(voice is not None, "a voice channel is listed")
    if voice is None:
        return
    time.sleep(2)  # (let the scroll settle, then take the row's frame as it rests)
    voice = hangout_on_screen() or voice
    # A voice channel's row joins its call (042e6af9; its chat is the "Open chat" button at the row's end, which carries the row's id too, so
    # the row is tapped by its own point: near its left, over the name).
    x, y, _, h = voice["frame"]
    sb("tap", DEV, "--x", str(int((x + 80) * PX)), "--y", str(int((y + h / 2) * PX)))
    end = time.time() + 60
    while time.time() < end and not find("call-hangup"):
        time.sleep(1)
    if not find("call-hangup"):
        print("no call screen; the app shows:", [e["id"] for e in tree()][:40])
        sb("screenshot", DEV, "-o", "/tmp/claude-1000/call-fail.png", check=False)
        sys.exit(1)
    time.sleep(3)
    print("call screen:", [(e["id"], e.get("label")) for e in tree()][:30])
    sb("screenshot", DEV, "-o", "/tmp/claude-1000/call-screen.png", check=False)
    seen = []
    for _ in range(45):
        time.sleep(1)
        e = find("call-status")
        if e and "mic-frames" in (e.get("label") or ""):
            seen.append((e.get("label") or "").split("mic-frames", 1)[1].strip() and "mic-frames " + (e.get("label") or "").split("mic-frames", 1)[1].strip())
            if "mic-frames" in seen[-1] and int(seen[-1].split()[1]) > 500:
                break
    print("mic frames over up to 45 s:", seen[:1], "...", seen[-1:])
    last = seen[-1] if seen else ""
    cleaned = int(last.split()[1]) if last.startswith("mic-frames") else 0
    expect(cleaned > 500, f"the model cleaned and sent frames from the pump ({last!r})")
    if "--bob" in sys.argv:  # a second party records what arrives (morpheus-e2e ios_call_audio.rs): speak, mute, unmute
        events = os.path.join(os.environ["IOS_CALL_DIR"], "events.txt")

        def note(name):
            with open(events, "a") as f:
                f.write(f"{name} {int(time.time() * 1000)}\n")

        note("speaking")
        time.sleep(9)
        tap("call-mute")
        note("muted")  # (after the tap: the mute is on by now, so the test's silent window starts after it)
        time.sleep(6)
        note("unmuted")  # (before the tap, which takes about a second: the voice is back only after it, so the silent window ends before)
        tap("call-mute")
        time.sleep(7)
        note("end")
    if "--hold" in sys.argv:
        time.sleep(float(sys.argv[sys.argv.index("--hold") + 1]))
    tap("call-hangup")


def system_text():
    """The text of the system's own windows (a banner, an alert) and the home screen, as the snapshot prints it."""
    return sb("snapshot", DEV, "--text", check=False)


def check_notify():
    """#1033: Settings asks for the permission, a message from bob while the app is away is a notification, a tap opens the chat."""
    import uuid
    sign_in()
    show_dms()
    tap("me-button")
    wait("profile-row", 20)
    tap("settings-group-notifications")
    wait("notify-limited", 20)
    expect(find("notify-donate") is not None, "the donate row is on the page")
    expect("Background delivery is limited" in tree_text(), "the honest line about background delivery")
    if find("notify-allow"):
        tap("notify-allow")
        for _ in range(20):
            if "Would Like to Send You Notifications" in system_text():
                break
            time.sleep(1)
        expect("Would Like to Send You Notifications" in system_text(), "the system asks for the permission")
        sb("tap", DEV, "button:Allow")
        time.sleep(2)
    expect(find("notify-allow") is None, "the Allow row goes once the question is answered")
    # back to the direct messages, then away from the app
    swipe_pt(100, 450, 390, 450, 300)
    wait("room-bob", 20)
    time.sleep(3)  # the listening has begun
    sb("button", DEV, "home")
    time.sleep(2)
    bob = hs_login("bob")
    alice = hs_login("alice")
    rooms = hs_call("GET", "user/@alice:localhost/account_data/m.direct", alice)
    room = rooms["@bob:localhost"][0]
    words = "notify me " + uuid.uuid4().hex[:6]
    hs_call("PUT", f"rooms/{room}/send/m.room.message/n{uuid.uuid4().hex}", bob, {"msgtype": "m.text", "body": words})
    seen = ""
    for _ in range(60):
        seen = system_text()
        if words in seen:
            break
        time.sleep(1)
    shot = os.path.expanduser("~/morpheus-agent-scratch/simbox/shots/notify-banner.png")
    time.sleep(1.2)  # (the banner grows in)
    sb("screenshot", DEV, "--out", shot, check=False)
    print(seen[:1500])
    expect(words in seen, "a notification with the message while the app is away")
    expect("bob" in seen, "and who sent it")
    # The simulator on this PC cannot route a tap on a notification (SpringBoard keeps the Lock Screen up), so the tap is handed to the app as the
    # system hands it (the debug bridge's notice_tap, the same Notifier.open(room:) the delegate calls).
    time.sleep(6)  # (the banner goes; the cover sheet keeps the notification)
    swipe_pt(200, 7, 200, 500, 400)
    time.sleep(2)
    sb("screenshot", DEV, "--out", os.path.expanduser("~/morpheus-agent-scratch/simbox/shots/notify-cover-sheet.png"), check=False)
    sb("button", DEV, "home", check=False)
    time.sleep(1)
    sb("launch", DEV, "dev.morpheus.ios", check=False)
    time.sleep(2)
    bridge("notice_tap", room=room)
    wait("composer", 30)
    time.sleep(2)
    sb("screenshot", DEV, "--out", os.path.expanduser("~/morpheus-agent-scratch/simbox/shots/notify-opened-room.png"), check=False)
    expect(find("composer") is not None, "the tap opened the chat")



def check_settingsdrag():
    """RestingPositionTests.testSettingsOpensAtRestAndStaysPutWhileDraggedAway: the first Settings row stays where it is, and exists, while the page is dragged away."""
    sign_in()
    show_dms()
    tap("me-button")
    first = wait("profile-row", 20)
    time.sleep(1.5)
    y = first["frame"][1]
    p = subprocess.Popen(["simbox", "native", "swipe", DEV, "--coords", *[str(int(v * PX)) for v in (80, 393, 220, 393)], "--ms", "3000"])
    seen = []
    t0 = time.time()
    while time.time() - t0 < 3.5:
        e = find("profile-row")
        seen.append(None if e is None else (round(e["frame"][0]), round(e["frame"][1])))
        time.sleep(0.3)
    p.wait()
    print("profile-row during the drag:", seen)
    expect(all(s is not None for s in seen), "the row is there for the whole drag")
    expect(all(s is None or abs(s[1] - y) < 1 for s in seen), f"the row never moves vertically (was {y})")

def tree_text():
    return sb("snapshot", DEV, "--text", check=False)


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
    elif name == "settingsdrag":
        check_settingsdrag()
    elif name == "notify":
        check_notify()
    elif name == "call":
        check_call()
    elif name == "pull":
        check_pull()
    elif name == "dms":
        check_dms()
    elif name == "order":
        check_order()
    elif name == "latest":
        check_latest()
    elif name == "jump":
        check_jump()
    elif name == "qrsignin":
        check_qrsignin()
    elif name == "bridges":
        check_bridges()
    elif name == "shield":
        check_shield()
    elif name == "appearance":
        check_appearance()
    elif name == "securitykey":
        check_securitykey()
    elif name == "inbox":
        check_inbox()
    elif name == "restoreroom":
        check_restoreroom()
    elif name == "restore":
        check_restore()
    elif name == "roomopen":
        check_roomopen()
    elif name == "chat":
        check_chat()
    elif name == "settings":
        check_settings()
    elif name == "servermenu":
        check_servermenu()
    elif name in ("sso", "sso-slow"):
        check_sso(60 if name == "sso-slow" else 0)
    elif name == "sso-probe":
        wait("sign-in-homeserver", 60)
        type_into("sign-in-homeserver", "http://localhost:8018")
        time.sleep(4)
        tap("sign-in-sso")
        time.sleep(3)
        sb("tap", DEV, "button:Continue", check=False)
        for n in range(2):
            time.sleep(6)
            print("--- t+%ds" % (6 * (n + 1)))
            print(sb("snapshot", DEV, "--text", check=False)[:3500])
    elif name == "onboarding":
        check_onboarding()
    elif name.startswith("page-"):
        sign_in()
        show_dms()
        tap("me-button")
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
