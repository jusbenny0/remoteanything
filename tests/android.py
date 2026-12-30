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
import argparse, os, platform, pty, re, select, signal, subprocess, sys, tempfile, threading, time
import xml.etree.ElementTree as ElementTree
from pathlib import Path

TOP = Path(__file__).resolve().parent.parent
BIN = Path(os.environ.get("CARGO_TARGET_DIR", TOP / "target")) / "debug"
APK = TOP / "apps/android/app/build/outputs/apk/debug/app-debug.apk"
APP = "io.github.jusbenny0.remoteanything"
PORT = 29797
PIN = "1470"


def player(log):
    """A media player on the session bus."""
    import dbus, dbus.mainloop.glib, dbus.service
    from gi.repository import GLib

    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    root, own = "org.mpris.MediaPlayer2", "org.mpris.MediaPlayer2.Player"
    titles = ["Slow Train North", "Over the Hills and Back"]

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

    def all(self, name):
        return [node.attrib for node in self.nodes() if node.get("content-desc") == name]

    def height(self, node):
        """In dp."""
        _, top, _, bottom = map(int, re.findall(r"\d+", node["bounds"]))
        return (bottom - top) * 160 / int(self.shell("wm density").split()[-1])

    def board(self, widgets, sizes, dark):
        """Shows widgets in these sizes, with a home screen of the debug build."""
        self.shell(f"cmd uimode night {dark}; appwidget grantbind --package {APP} --user 0")
        self.shell("am", "start", "-f", "0x10008000", "-n", f"{APP}/.Board", "--es", "widgets", widgets, "--es", "sizes", sizes)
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
    """The widget, with the app ended."""
    phone.app("-a", f"{APP}.CHANGE")
    phone.tap("Outside the app")
    phone.wait("Quick Settings tile")
    phone.picture("outside")
    phone.tap("Add the widget to the home screen")
    phone.tap("Add to home screen|Add automatically|Add")
    time.sleep(3)
    phone.quit()
    phone.wait("Play or pause")
    phone.picture("widget")
    computer.hears("PlayPause", lambda: phone.tap("Play or pause"))
    computer.hears("Next", lambda: phone.tap("Next"))
    phone.picture("widget-pressed")
    check("the app has not opened", phone.find("Connection") is None)
    phone.tap("Lock or sleep")
    phone.wait("Sleep")
    phone.picture("question")
    check("nothing is locked before the answer", "power/" not in (computer.ractl("log") or ""))
    phone.tap("Lock")
    until(lambda: "power/lock" in (computer.ractl("log") or ""), 30, "the lock in the log")
    check("the computer is locked after it", True)
    check("it is still the same device", len(computer.ractl("devices").splitlines()) == 1)


def sizes(computer, phone):
    """The widget in the sizes that home screens give it."""
    # Width and height, and how high its buttons have to be. The first is one row of a common phone.
    wanted = {"353x72": 52, "353x56": 36, "240x72": 52, "353x110": 52, "353x160": 52}
    for look in ("yes", "no"):
        phone.board("Widget", ",".join(wanted), look)
        phone.picture("sizes-" + ("dark" if look == "yes" else "light"))
        phone.has_buttons(wanted.values())
    phone.shell("settings put system font_scale 2.0")
    phone.board("Widget", ",".join(wanted), "yes")
    phone.picture("sizes-large-text")
    phone.has_buttons(wanted.values())
    phone.shell("settings put system font_scale 1.0")
    phone.board("Widget", "353x160", "no")
    check("the name of the computer is there", phone.find(re.escape(platform.node())) is not None)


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
    phone.wait("Over the Hills and Back|Slow Train North")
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
    phone.wait("Over the Hills and Back|Slow Train North")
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
    phone.shell("settings put system font_scale 2.0")
    phone.board("Widget", "353x72,240x72,353x104,353x160", "no")
    phone.picture("removed-large-text")
    phone.has_buttons([52, 52, 52, 52])
    phone.shell("settings put system font_scale 1.0")
    phone.board("Widget", "353x72", "yes")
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
            for part in (pairing, widget, sizes, tile, notification, locked, asleep, removed):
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
