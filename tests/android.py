#!/usr/bin/env python3
"""The Android app with the real agent, in an emulator that is already running.

    cargo build -p remoteanything-daemon -p remoteanything-cli
    (cd apps/android && ./gradlew assembleDebug)
    dbus-run-session -- python3 tests/android.py --pictures pictures

Pairs the app and then uses everything that works without its page: the widget,
the tile, the notification, and waking the computer. A media player that only
writes down what it was told shows whether a press arrived. It installs the app
and sets a PIN, so it touches nothing but an emulator.
"""
import argparse, http.server, json, os, platform, pty, re, select, signal, struct, subprocess, sys, tempfile, threading, time, zlib
import xml.etree.ElementTree as ElementTree
from pathlib import Path

TOP = Path(__file__).resolve().parent.parent
BIN = Path(os.environ.get("CARGO_TARGET_DIR", TOP / "target")) / "debug"
APK = TOP / "apps/android/app/build/outputs/apk/debug/app-debug.apk"
APP = "io.github.jusbenny0.remoteanything"
PORT = 29797
PIN = "1470"
TITLES = "Over the Hills and Back|Slow Train North"
LAMP = "The big lamp above the table in the living room"
# Name, dark, and how large the text is.
LOOKS = [("dark", "yes", 1.0), ("light", "no", 1.0), ("large-text", "yes", 2.0)]


def player(log):
    """A media player on the session bus."""
    import dbus, dbus.mainloop.glib, dbus.service
    from gi.repository import GLib

    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    root, own = "org.mpris.MediaPlayer2", "org.mpris.MediaPlayer2.Player"
    titles = ["Slow Train North", "Over the Hills and Back"]

    cover = Path(log).with_name("cover.png")
    size = 200
    rows = b"".join(b"\0" + bytes(part for x in range(size) for part in (40 + x // 2, 60 + y // 3, 130)) for y in range(size))
    parts = (b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)), (b"IDAT", zlib.compress(rows)), (b"IEND", b"")
    cover.write_bytes(b"\x89PNG\r\n\x1a\n" + b"".join(
        struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data)) for name, data in parts))

    class Player(dbus.service.Object):
        status, title = "Playing", 0

        def told(self, what, **changes):
            with open(log, "a") as file:
                file.write(what + "\n")
            for name, value in changes.items():
                setattr(self, name, value)
            now = self.all()
            self.PropertiesChanged(own, {key: now[key] for key in ("PlaybackStatus", "Metadata")}, [])

        def all(self):
            meta = {
                "mpris:trackid": dbus.ObjectPath(f"/track/{self.title}"),
                "mpris:length": dbus.Int64(214_000_000),
                "xesam:title": titles[self.title],
                "mpris:artUrl": cover.as_uri(),
                "xesam:artist": dbus.Array(["The Quiet Post"], signature="s"),
            }
            can = {f"Can{what}": True for what in ("Control", "Play", "Pause", "GoNext", "GoPrevious")}
            return {"PlaybackStatus": self.status, "Metadata": dbus.Dictionary(meta, signature="sv"),
                    "Position": dbus.Int64(81_000_000), "Rate": 1.0, "CanSeek": False, **can}

        @dbus.service.method(own)
        def PlayPause(self):
            self.told("PlayPause", status="Paused" if self.status == "Playing" else "Playing")

        @dbus.service.method(own)
        def Play(self):
            self.told("Play", status="Playing")

        @dbus.service.method(own)
        def Pause(self):
            self.told("Pause", status="Paused")

        @dbus.service.method(own)
        def Next(self):
            self.told("Next", title=(self.title + 1) % 2)

        @dbus.service.method(own)
        def Previous(self):
            self.told("Previous", title=(self.title - 1) % 2)

        @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
        def Get(self, interface, name):
            return self.GetAll(interface)[name]

        @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
        def GetAll(self, interface):
            return self.all() if interface == own else {"Identity": "Player", "DesktopEntry": "player"}

        @dbus.service.signal(dbus.PROPERTIES_IFACE, signature="sa{sv}as")
        def PropertiesChanged(self, interface, changed, gone):
            pass

    name = dbus.service.BusName(f"{root}.test", dbus.SessionBus())
    kept = Player(name, "/org/mpris/MediaPlayer2")
    GLib.MainLoop().run()
    return kept


class Lights:
    """Two lights behind a server that answers as Home Assistant does."""

    def __init__(self):
        def lamp(name, place, **more):
            can = {"supported_color_modes": ["color_temp", "hs"], "color_mode": "color_temp", "brightness": 179,
                   "color_temp_kelvin": 3000, "min_color_temp_kelvin": 2200, "max_color_temp_kelvin": 6500, "hs_color": [30, 60]}
            return {"entity_id": place, "state": "on", "attributes": {"friendly_name": name, **can, **more}}

        self.lamps, self.told = [lamp(LAMP, "light.table"), lamp("Hall", "light.hall")], []
        lights = self

        class Answer(http.server.BaseHTTPRequestHandler):
            def answer(self, what):
                text = json.dumps(what).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(text)))
                self.end_headers()
                self.wfile.write(text)

            def do_GET(self):
                one = self.path.removeprefix("/api/states").strip("/")
                self.answer(next((lamp for lamp in lights.lamps if lamp["entity_id"] == one), None) if one else lights.lamps)

            def do_POST(self):
                wanted = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                lamp = next((lamp for lamp in lights.lamps if lamp["entity_id"] == wanted["entity_id"]), None)
                if not lamp:
                    return self.answer([])
                lamp["state"] = "off" if self.path.endswith("turn_off") else "on"
                if "brightness_pct" in wanted:
                    wanted["brightness"] = round(wanted["brightness_pct"] * 2.55)
                lamp["attributes"].update({key: value for key, value in wanted.items() if key in lamp["attributes"]})
                lights.told.append(wanted)
                self.answer([lamp])

            def log_message(self, *_):
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Answer)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


class Computer:
    def __init__(self, work):
        self.root, self.heard = work / "root", work / "heard"
        self.heard.touch()
        (self.root / "config").mkdir(parents=True)
        (self.root / "config/config.toml").write_text('networks = "everywhere"\ndiscovery = "off"\n')
        self.log = open(work / "agent.log", "w")
        self.player = subprocess.Popen([sys.executable, __file__, "--player", self.heard])
        self.agent = None
        self.start()
        self.lights = Lights()
        (work / "token").write_text("test")
        self.ractl("lights", "home-assistant", f"http://127.0.0.1:{self.lights.server.server_port}", "--token-file", work / "token")

    def start(self):
        self.agent = subprocess.Popen(
            [BIN / "remoteanythingd", "--root", self.root, "--port", str(PORT), "--power-dry-run"], stderr=self.log,
        )
        until(lambda: self.ractl("devices") is not None, 20, "the agent to start")

    def stop(self):
        self.agent.terminate()
        self.agent.wait()

    def end(self):
        self.stop()
        self.player.terminate()

    def ractl(self, *args):
        done = subprocess.run([BIN / "ractl", "--root", self.root, *args], capture_output=True, text=True)
        return done.stdout if done.returncode == 0 else None

    def pair(self, use):
        """Runs `ractl pair` as a person would, who agrees. `use` gets the link."""
        pid, terminal = pty.fork()
        if pid == 0:
            os.execv(BIN / "ractl", ["ractl", "--root", str(self.root), "pair"])
        seen, answered = "", 0

        def read(pattern):
            nonlocal seen, answered
            while not (found := re.search(pattern, seen[answered:])):
                if not select.select([terminal], [], [], 90)[0]:
                    os.kill(pid, signal.SIGTERM)
                    raise AssertionError(f"waited for ractl to say {pattern}:\n{seen[-600:]}")
                try:
                    seen += os.read(terminal, 4096).decode(errors="replace")
                except OSError:
                    raise AssertionError(f"ractl ended before {pattern}:\n{seen}")
            answered += found.end()
            return found

        first = read(r"on your phones\? \[Y/n\]|(https://\S+#pair\S+)\s")
        if not first[1]:
            os.write(terminal, b"n\n")
            first = read(r"(https://\S+#pair\S+)\s")
        use(first[1])
        read(r"Allow\? \[y/N\]")
        os.write(terminal, b"y\n")
        read(r"directly.*\? \[y/N\]")
        os.write(terminal, b"n\n")
        read(r"paired")
        os.close(terminal)
        os.waitpid(pid, 0)

    def does(self, what):
        """Somebody presses this at the computer. Nothing on the phone can be found while the time moves on."""
        subprocess.run(["dbus-send", "--session", "--print-reply", "--dest=org.mpris.MediaPlayer2.test",
                        "/org/mpris/MediaPlayer2", f"org.mpris.MediaPlayer2.Player.{what}"], check=True, stdout=subprocess.DEVNULL)
        time.sleep(3)

    def hears(self, what, do):
        """Whether the player is told exactly this, once."""
        before = len(self.heard.read_text().split())
        do()
        until(lambda: len(self.heard.read_text().split()) > before, 30, f"the player to hear {what}")
        time.sleep(1)
        heard = self.heard.read_text().split()[before:]
        check(f"the player hears {what}", heard == [what], heard)


class Phone:
    def __init__(self, pictures):
        self.pictures, self.count = pictures, 0

    def shell(self, *command):
        return subprocess.run(["adb", "shell", *command], capture_output=True, text=True, timeout=150).stdout.strip()

    def nodes(self):
        self.shell("rm -f /sdcard/ui.xml; uiautomator dump /sdcard/ui.xml")
        text = self.shell("cat /sdcard/ui.xml")
        try:
            return list(ElementTree.fromstring(text).iter("node"))
        except ElementTree.ParseError:
            return []

    def find(self, pattern):
        for node in self.nodes():
            for name in ("text", "content-desc"):
                if re.fullmatch(pattern, node.get(name) or "", re.IGNORECASE):
                    return node.attrib
        return None

    def all(self, name, where="content-desc"):
        return [node.attrib for node in self.nodes() if node.get(where) == name]

    def height(self, node):
        """In dp."""
        _, top, _, bottom = map(int, re.findall(r"\d+", node["bounds"]))
        return (bottom - top) * 160 / int(self.shell("wm density").split()[-1])

    def board(self, widgets, sizes, dark, text=1.0, lamp=None, ask=False):
        """Shows widgets in these sizes, with a home screen of the debug build."""
        self.shell(f"cmd uimode night {dark}; settings put system font_scale {text}; appwidget grantbind --package {APP} --user 0")
        self.shell("am", "start", "-f", "0x10008000", "-n", f"{APP}/.Board", "--es", "widgets", widgets, "--es", "sizes", ",".join(sizes),
                   *(["--es", "light", f"'{lamp}'"] if lamp else []), *(["--es", "ask", "1"] if ask else []))
        time.sleep(10)

    def has_buttons(self, wanted):
        """Whether every widget has its buttons, and at least this high."""
        seen = [round(self.height(node)) for node in self.all("Play or pause")]
        check("no button is cut off", len(seen) == len(wanted) and all(a >= b for a, b in zip(seen, wanted)), seen)

    def wait(self, pattern, seconds=40):
        return until(lambda: self.find(pattern) or self.patient(), seconds, f"“{pattern}” on the phone")

    def patient(self):
        """An emulator without a graphics card is slow, and says so in a window over the rest."""
        if late := self.find("Wait"):
            self.press(late)

    def press(self, node):
        left, top, right, bottom = map(int, re.findall(r"\d+", node["bounds"]))
        self.shell("input", "tap", str((left + right) // 2), str((top + bottom) // 2))

    def tap(self, pattern, seconds=40):
        self.press(self.wait(pattern, seconds))

    def picture(self, name):
        time.sleep(1.5)
        self.count += 1
        with open(self.pictures / f"{self.count:02d}-{name}.png", "wb") as file:
            subprocess.run(["adb", "exec-out", "screencap", "-p"], stdout=file, timeout=60)

    def home(self):
        self.shell("input", "keyevent", "HOME")

    def app(self, *how):
        self.shell("am", "start", "-n", f"{APP}/.MainActivity", *how)

    def tiles(self):
        """Shows the one of the app, as a person would find it."""
        for _ in range(4):
            self.shell("cmd statusbar expand-settings")
            time.sleep(3)
            self.shell("input swipe 540 400 540 1900 300")
            time.sleep(3)
            if self.find("Play or pause.*"):
                return
            # New ones are at the end, on the next page.
            self.shell("input swipe 950 1130 100 1130 200")
            time.sleep(3)
            if self.find("Play or pause.*"):
                return
            # A slow emulator misses some of it.
            self.shell("cmd statusbar collapse")
            time.sleep(2)
        raise AssertionError("the tile is not there")

    def is_offered(self):
        """Whether the media session of the app is active."""
        found = re.search(rf"package={re.escape(APP)}\n.*?active=(\w+)", self.shell("dumpsys media_session"), re.DOTALL)
        return found is not None and found[1] == "true"

    def unlock(self):
        self.shell("locksettings", "clear", "--old", PIN)
        self.shell("cmd statusbar collapse")
        for _ in range(5):
            if "isKeyguardShowing=true" not in self.shell("dumpsys window"):
                return
            # Asleep it also closes what is open above the locked screen.
            self.shell("input keyevent SLEEP; sleep 3; input keyevent WAKEUP; sleep 2; wm dismiss-keyguard; sleep 2")
        raise AssertionError("the phone stays locked")

    def quit(self):
        """Ends the app as Android does when it needs the memory, so nothing of the page is left."""
        self.home()
        time.sleep(6)
        self.shell("am", "kill", APP)
        until(lambda: not self.shell("pidof", APP), 20, "the app to end")


def until(what, seconds, name):
    end = time.monotonic() + seconds
    while True:
        if result := what():
            return result
        if time.monotonic() > end:
            raise AssertionError(f"waited for {name}")
        time.sleep(0.5)


failed = []


def check(name, is_right, seen=""):
    print(("ok    " if is_right else "FAIL  ") + name, "" if is_right else seen, flush=True)
    if not is_right:
        failed.append(name)


def pairing(computer, phone):
    """Pairing."""
    phone.shell("settings put global hide_error_dialogs 1; am wait-for-broadcast-idle")
    phone.patient()
    until(lambda: float(phone.shell("cat", "/proc/loadavg").split()[0]) < 4, 120, "the phone to settle")
    phone.shell("settings put global window_animation_scale 0; settings put global transition_animation_scale 0")
    phone.shell("settings put global animator_duration_scale 0; svc power stayon true; cmd uimode night no")

    # The emulator reaches this computer at another address than the code says.
    def scan(link):
        link = re.sub(r"https://[^/]+", f"https://10.0.2.2:{PORT}", link)
        phone.app("-a", "android.intent.action.SEND", "-t", "text/plain", "--es", "android.intent.extra.TEXT", f"'{link}'")
        phone.tap("Connect", 120)

    computer.pair(scan)
    check("one device is paired", len(computer.ractl("devices").splitlines()) == 1, computer.ractl("devices"))
    time.sleep(12)
    phone.picture("page")


def widget(computer, phone):
    """The widget for media, with the app ended."""
    phone.app("-a", f"{APP}.CHANGE")
    phone.tap("Outside the app")
    phone.wait("Quick Settings tile")
    phone.picture("outside")
    phone.tap("Add a widget to the home screen")
    phone.tap("Media")
    phone.tap("Add to home screen|Add automatically|Add")
    time.sleep(3)
    phone.quit()
    phone.wait("Play or pause")
    phone.picture("widget")
    computer.hears("PlayPause", lambda: phone.tap("Play or pause"))
    computer.hears("Next", lambda: phone.tap("Next"))
    phone.picture("widget-pressed")
    check("the app has not opened", phone.find("Connection") is None)


def sizes(computer, phone):
    """The widget for media in the sizes that home screens give it."""
    # Width and height, and how high its buttons have to be. The first is one row of a common phone.
    wanted = {"353x72": 52, "353x56": 36, "150x72": 52, "353x110": 52, "353x160": 52, "353x220": 52}
    computer.does("Pause")
    for name, look, text in LOOKS:
        phone.board("Widget", wanted, look, text)
        phone.picture("media-" + name)
        phone.has_buttons(wanted.values())
    check("what plays is there", phone.find(TITLES) is not None)


def light(computer, phone):
    """The widget for a light."""
    sizes = ["353x72", "150x72", "353x160", "353x250"]
    phone.board("LightWidget", sizes, "yes")
    phone.wait("This phone is not allowed to do that")
    check("without the permission it shows no light", phone.find(LAMP) is None)
    computer.ractl("allow", computer.ractl("devices").split()[0], "lights")
    phone.board("LightWidget", ["353x72"], "yes", ask=True)
    phone.wait("Hall")
    phone.press(phone.find(re.escape(LAMP)))
    phone.wait("70 %")
    check("the home screen asks for the light when a widget is added", phone.find(re.escape(LAMP)) is not None)
    phone.board("LightWidget", ["353x72"], "yes")
    phone.tap("Choose a light")
    phone.wait("Hall")
    phone.picture("light-choice")
    phone.tap(re.escape(LAMP))
    phone.wait("70 %")
    check("the widget is for the chosen light", phone.find(re.escape(LAMP)) is not None)
    for name, look, text in LOOKS:
        phone.board("LightWidget", sizes, look, text, LAMP)
        phone.wait("70 %")
        phone.picture("light-" + name)
    phone.board("LightWidget", ["353x250"], "yes", lamp=LAMP)
    computer.lights.told.clear()
    phone.tap("Darker")
    until(lambda: computer.lights.told, 20, "the light to hear it")
    check("it is darker", computer.lights.lamps[0]["attributes"]["brightness"] in range(125, 131), computer.lights.told)
    phone.tap("Shade 1")
    until(lambda: len(computer.lights.told) > 1, 20, "the light to hear the shade")
    phone.tap(re.escape(LAMP))
    until(lambda: computer.lights.lamps[0]["state"] == "off", 20, "the light to go out")
    phone.wait("Off")
    phone.board("LightWidget", sizes, "yes", lamp=LAMP)
    phone.picture("light-off")
    two(computer, phone)


def two(computer, phone):
    """Two widgets for two lights, one of which is removed."""
    table, hall = computer.lights.lamps
    phone.board("LightWidget,LightWidget", ["353x72"], "yes", lamp=f"{LAMP}|Hall")
    phone.wait("Hall")
    phone.tap("Hall")
    until(lambda: hall["state"] == "off", 20, "the other light to go out")
    phone.tap(re.escape(LAMP))
    until(lambda: table["state"] == "on", 20, "the first light to go on")
    time.sleep(3)
    check("each widget has its own light", hall["state"] == "off" and phone.find("Off") is not None)
    # Somebody else makes it darker, and the step goes on from there.
    table["attributes"]["brightness"] = 51
    phone.tap("Brighter")
    until(lambda: table["attributes"]["brightness"] != 51, 20, "the light to hear the step")
    check("a step goes from what the light is now", table["attributes"]["brightness"] in range(100, 105), table["attributes"]["brightness"])
    phone.wait("40 %")
    phone.picture("two-lights")
    # The next look tells that it is gone.
    computer.lights.lamps.remove(hall)
    phone.board("LightWidget,LightWidget", ["353x72"], "yes", lamp=f"{LAMP}|Hall")
    phone.wait("Choose a light")
    check("the other widget keeps its light", phone.find("40 %") is not None)
    phone.picture("two-lights-one-removed")
    computer.lights.lamps.append(hall)


def power(computer, phone):
    """The widget for the computer."""
    sizes = ["353x72", "150x72", "353x160"]
    for name, look, text in LOOKS:
        phone.board("ComputerWidget", sizes, look, text)
        phone.wait("On · .*")
        phone.picture("computer-" + name)
    phone.board("ComputerWidget", ["353x72"], "yes")
    phone.tap("Lock")
    phone.wait("Lock .*[?]")
    phone.picture("question")
    check("nothing is locked before the answer", "power/" not in (computer.ractl("log") or ""))
    phone.tap("Lock")
    until(lambda: "power/lock" in (computer.ractl("log") or ""), 30, "the lock in the log")
    check("the computer is locked after it", True)
    check("it is still the same device", len(computer.ractl("devices").splitlines()) == 1)


def czech(phone, name, wanted, lamp=None):
    """In Czech, which is longer, and in the smallest sizes."""
    phone.shell(f"cmd locale set-app-locales {APP} --user 0 --locales cs-CZ")
    phone.board("Widget,LightWidget,ComputerWidget", ["150x72", "130x56", "353x72"], "yes", lamp=lamp)
    phone.wait(wanted)
    phone.picture("czech-" + name)
    phone.shell(f"cmd locale set-app-locales {APP} --user 0 --locales en-US")


def away(computer, phone):
    """All widgets while the computer is asleep."""
    # The page learns how to wake it.
    phone.app()
    time.sleep(12)
    phone.home()
    czech(phone, "on", "Zapnutý", LAMP)
    czech(phone, "choice", "Vyberte světlo")
    computer.stop()
    try:
        for name, look, text in LOOKS:
            phone.board("Widget,LightWidget,ComputerWidget", ["353x72", "353x160"], look, text, LAMP)
            phone.wait("Does not answer · .*", 60)
            check("no light seems to be on", phone.find("50 %") is None)
            phone.picture("away-" + name)
        phone.tap("Wake up")
        phone.wait("The signal was sent", 15)
        check("it can be woken", True)
        czech(phone, "away", "Neodpovídá", LAMP)
    finally:
        computer.start()


def tile(computer, phone):
    """The tile."""
    phone.app("-a", f"{APP}.CHANGE")
    phone.tap("Outside the app")
    phone.tap("Quick Settings tile")
    phone.tap("Add tile")
    time.sleep(2)
    phone.tiles()
    phone.picture("tile")
    computer.hears("PlayPause", lambda: phone.tap("Play or pause.*"))
    phone.shell("cmd statusbar collapse")


def notification(computer, phone):
    """The notification."""
    phone.tap("Media in the notifications")
    time.sleep(6)
    phone.home()
    phone.shell("cmd statusbar expand-notifications")
    computer.does("Play")
    phone.picture("notification")
    check("buttons of headphones are for the computer while it plays", phone.is_offered())
    computer.does("Pause")
    check("and not after somebody paused it there", not phone.is_offered())
    before = computer.heard.read_text()
    phone.shell("input keyevent MEDIA_PLAY_PAUSE")
    time.sleep(3)
    check("a button does not reach it then", computer.heard.read_text() == before)
    phone.wait(TITLES)
    computer.hears("Next", lambda: phone.tap("Next|Next track"))
    phone.shell("cmd statusbar collapse")


def locked(computer, phone):
    """On the locked phone."""
    phone.shell("locksettings", "set-pin", PIN)
    phone.shell("input keyevent SLEEP")
    time.sleep(6)
    phone.shell("input keyevent WAKEUP")
    computer.does("Play")
    phone.picture("locked")
    computer.does("Pause")
    phone.wait(TITLES)
    check("the phone is locked", "mDreamingLockscreen=true" in phone.shell("dumpsys window") or "isKeyguardShowing=true" in phone.shell("dumpsys window"))
    computer.hears("Next", lambda: phone.tap("Next|Next track"))
    phone.tiles()
    phone.picture("locked-tile")
    computer.hears("PlayPause", lambda: phone.tap("Play or pause.*"))
    check("the phone is still locked", "isKeyguardShowing=true" in phone.shell("dumpsys window"))


def asleep(computer, phone):
    """The computer is asleep."""
    phone.home()
    computer.stop()
    try:
        # Anew, and not to the screen that was left.
        phone.app("-f", "0x10008000")
        phone.wait("Wake up", 90)
        phone.picture("asleep")
        phone.tap("Wake up")
        phone.wait("The signal was sent.*")
        phone.picture("woken")
    finally:
        computer.start()
    until(lambda: phone.find("Wake up") is None, 60, "the page to come back")
    check("the page comes back by itself", True)


def removed(computer, phone):
    """A removed phone."""
    computer.ractl("revoke", computer.ractl("devices").split()[0])
    phone.home()
    time.sleep(3)
    if not phone.find("Play or pause"):
        # The home screen shows its first page, and the widget may be on the next.
        phone.shell("input swipe 950 900 100 900 200")
    before = computer.heard.read_text()
    phone.tap("Play or pause")
    why = "Open the app and pair the computer again"
    phone.wait(why)
    phone.picture("removed")
    check("nothing reaches the player any more", computer.heard.read_text() == before)
    phone.shell("am", "kill", APP)
    time.sleep(10)
    check("it still says why after the app has ended", phone.find(why) is not None)
    check("and has its buttons", phone.find("Play or pause") is not None)
    phone.board("Widget", ["353x72", "150x72", "353x110", "353x160"], "no", 2.0)
    phone.picture("removed-large-text")
    phone.has_buttons([52, 52, 52, 52])
    phone.board("Widget", ["353x72"], "yes")
    phone.tap(why)
    phone.wait("Open the app")
    check("one row says it when it is asked", phone.find(why) is not None)
    phone.picture("removed-why")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--player", help=argparse.SUPPRESS)
    parser.add_argument("--only", nargs="*", help="parts after the pairing, such as: sizes")
    parser.add_argument("--pictures", type=Path, default=Path("pictures"))
    args = parser.parse_args()
    if args.player:
        return player(args.player)
    if subprocess.run(["adb", "shell", "getprop", "ro.boot.qemu"], capture_output=True, text=True).stdout.strip() != "1":
        raise SystemExit("this is not an emulator")
    args.pictures.mkdir(parents=True, exist_ok=True)
    subprocess.run(["adb", "install", "-r", APK], check=True)
    with tempfile.TemporaryDirectory() as work:
        computer, phone = Computer(Path(work)), Phone(args.pictures.resolve())
        try:
            for part in (pairing, widget, sizes, light, power, away, tile, notification, locked, asleep, removed):
                if args.only and part.__name__ not in ("pairing", *args.only):
                    continue
                print("\n" + part.__doc__, flush=True)
                try:
                    part(computer, phone)
                except (AssertionError, subprocess.TimeoutExpired) as error:
                    check(str(error), False)
                    phone.picture("failed")
                    seen = [node.get("text") or node.get("content-desc") for node in phone.nodes()]
                    print("on the phone:", [text for text in seen if text], flush=True)
                    if part is pairing:
                        break
                if part is locked:
                    phone.unlock()
        finally:
            with open(phone.pictures / "phone.log", "w") as file:
                subprocess.run(["adb", "logcat", "-d"], stdout=file)
            computer.end()
            print("\nagent:\n" + (Path(work) / "agent.log").read_text()[-3000:])
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
