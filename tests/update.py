#!/usr/bin/env python3
"""Updates a real agent, in a directory of its own, from a stand-in for GitHub.

    cargo build -p remoteanything-daemon -p remoteanything-cli -p remoteanything-window && python3 tests/update.py

The newer version is the same program with another number in it. systemctl is a
stand-in, so the agent of whoever runs this notices nothing.
Names of functions below, for example "twice", run only those.
"""

import base64, functools, hashlib, http.server, json, os, re, shutil, socket, subprocess, sys, tarfile
import tempfile, threading, time, traceback

here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
built = os.path.join(os.environ.get("CARGO_TARGET_DIR", here + "/target"), "debug")
OLD = re.search(r'^version = "(.*)"', open(here + "/Cargo.toml").read(), re.M)[1]
NEW = str(int(OLD[0]) + 1) + OLD[1:]
NAME = "remoteanything-x86_64-linux"
failed = []

# The first key of the examples in RFC 8032.
SEED = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60"
PUBLIC = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"


KEY = re.search(r'^const KEYS.*?"(.*?)"', open(here + "/crates/daemon/src/update.rs").read(), re.M | re.S)[1]


def text(key):
    return base64.urlsafe_b64encode(bytes.fromhex(key)).decode().rstrip("=")


def phone(permissions):
    # As `device_id` in crates/protocol/src/handshake.rs.
    tag = b"remoteanything/1 device"
    parts = b"".join(len(part).to_bytes(4, "big") + part for part in [tag, bytes.fromhex(PUBLIC)])
    number = hashlib.sha256(parts).hexdigest()[:32]
    return [{"id": number, "name": "Phone", "key": text(PUBLIC), "permissions": permissions, "paired_at": 1}]


STUBS = {
    # The service: a process whose number is in a file. Like the real one, it
    # starts what the unit says, whatever version that is by now.
    "systemctl": """#!/bin/sh
echo "$*" >>"$WORK/calls"
units=$XDG_CONFIG_HOME/systemd/user
case "$*" in
    *MainPID*) cat "$WORK/claimed" 2>/dev/null || cat "$WORK/pid" ;;
    *ActiveState*) kill -0 "$(cat "$WORK/pid")" 2>/dev/null && echo active || echo failed ;;
    *"restart remoteanything.service"*)
        old=$(cat "$WORK/pid")
        [ -z "$old" ] || kill "$old" 2>/dev/null
        while [ -n "$old" ] && kill -0 "$old" 2>/dev/null; do sleep 0.1; done
        program=$(sed -n 's/^ExecStart=//p' "$units/remoteanything.service")
        setsid "$program" --root "$WORK/root" --port "$PORT" --power-dry-run >>"$WORK/log" 2>&1 </dev/null &
        echo $! >"$WORK/pid" ;;
    *"start --wait remoteanything-update.service"*)
        [ -e "$(sed -n 's/^ConditionPathExists=//p' "$units/remoteanything-update.service")" ] || exit 0
        eval "exec setsid -w $(sed -n 's/^ExecStart=//p' "$units/remoteanything-update.service")" >>"$WORK/log" 2>&1 ;;
esac
exit 0
""",
    "sudo": "#!/bin/sh\nexit 1\n",
}


class Release(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, asked, **others):
        self.asked = asked
        super().__init__(*args, **others)

    def send_response(self, *args):
        self.asked.append(self.path)
        super().send_response(*args)

    def log_message(self, *args):
        pass


class Computer:
    def __init__(self, name, port):
        self.name, self.work = name, tempfile.mkdtemp(prefix="update-")
        os.makedirs(self.work + "/release")
        os.makedirs(self.work + "/bin")
        os.makedirs(self.work + "/root/config")
        self.write("root/config/config.toml", 'discovery = "off"\ninterfaces = ["lo"]\n')
        os.makedirs(self.work + "/root/state")
        self.write("root/state/devices.json", json.dumps(phone(["update"])))
        self.write("pid", "")
        for stub, text in STUBS.items():
            self.write("bin/" + stub, text)
            os.chmod(self.work + "/bin/" + stub, 0o755)
        self.asked = []
        serve = functools.partial(Release, asked=self.asked, directory=self.work + "/release")
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), serve)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.env = {
            "HOME": self.work + "/home", "WORK": self.work, "PORT": str(port),
            "PATH": self.work + "/bin:" + os.environ["PATH"], "TMPDIR": self.work,
            "XDG_CONFIG_HOME": self.work + "/home/.config", "XDG_RUNTIME_DIR": self.work,
            "REMOTEANYTHING_RELEASE": "http://127.0.0.1:%d" % self.server.server_port,
        }
        self.units = self.env["XDG_CONFIG_HOME"] + "/systemd/user"
        os.makedirs(self.env["XDG_CONFIG_HOME"])

    def write(self, path, text):
        with open(self.work + "/" + path, "w") as file:
            file.write(text)

    def check(self, what, good):
        print("%s  %s: %s" % ("ok  " if good else "FAIL", self.name, what), flush=True)
        if not good:
            failed.append(what)

    def package(self, version, change=lambda program: program, level=1):
        """A release as scripts/release.sh makes it."""
        top = self.work + "/package/remoteanything"
        shutil.rmtree(top, ignore_errors=True)
        os.makedirs(top + "/bin")
        for program in ["remoteanythingd", "ractl", "remoteanything-mcp", "remoteanything"]:
            source = built + "/" + program
            data = open(source, "rb").read() if os.path.exists(source) else b"#!/bin/sh\n"
            data = data.replace(OLD.encode(), version.encode())
            # So that these agents trust the key of the tests, which is no secret.
            data = data.replace(KEY.encode(), base64.b64encode(bytes.fromhex(PUBLIC)))
            data = data.replace(b"\nlevel=1\n", b"\nlevel=%d\n" % level)
            if program == "remoteanythingd":
                data = change(data)
            with open(top + "/bin/" + program, "wb") as file:
                file.write(data)
            os.chmod(top + "/bin/" + program, 0o755)
        for name in ["install.sh", "uninstall.sh"]:
            shutil.copy(here + "/" + name, top)
        shutil.copytree(here + "/packaging", top + "/packaging")
        shutil.copytree(here + "/examples", top + "/examples")
        self.pack(version, level)
        return top

    def pack(self, version, level=1):
        top = self.work + "/package/remoteanything"
        archive = "%s/release/%s.tar.gz" % (self.work, NAME)
        with tarfile.open(archive, "w:gz", compresslevel=1) as tar:
            tar.add(top, "remoteanything")
        total = hashlib.sha256(open(archive, "rb").read()).hexdigest()
        self.describe(version, total, level)

    def describe(self, version, total, level=1, seed=SEED):
        """The description and its signature."""
        path = "%s/release/%s.json" % (self.work, NAME)
        with open(path, "w") as file:
            file.write('{"version": "%s", "sha256": "%s", "setup": %d}\n' % (version, total, level))
        # A private key as openssl wants it: sixteen fixed bytes and the key.
        with open(self.work + "/key", "wb") as file:
            file.write(bytes.fromhex("302e020100300506032b657004220420" + seed))
        subprocess.run(["openssl", "pkeyutl", "-sign", "-rawin", "-keyform", "DER", "-inkey", self.work + "/key",
                        "-in", path, "-out", path + ".sig"], check=True, timeout=30)

    def install(self, top):
        subprocess.run(["sh", top + "/install.sh", "--no-start"], env=self.env, check=True, stdout=subprocess.DEVNULL)
        subprocess.run(["systemctl", "--user", "restart", "remoteanything.service"], env=self.env, check=True, timeout=30)

    def ractl(self, *args):
        command = [built + "/ractl", *args, "--root", self.work + "/root"]
        out = subprocess.run(command, env=self.env, capture_output=True, text=True, timeout=30)
        return out.stdout + out.stderr

    def pair(self):
        """As if a person had paired a phone: writes what both sides would."""
        with socket.socket(socket.AF_UNIX) as agent:
            agent.connect(self.work + "/root/run/host.sock")
            agent.sendall(b'{"op": "status"}\n')
            status = json.loads(agent.makefile().readline())["status"]
        computer = {"id": status["server_id"], "name": "x", "fingerprint": status["fingerprint"],
                    "addresses": ["127.0.0.1:" + self.env["PORT"]]}
        home = self.env["HOME"] + "/.config/remoteanything-client"
        os.makedirs(home)
        with open(home + "/client.json", "w") as file:
            json.dump({"key": text(SEED), "computers": [computer]}, file)
        first = self.update()
        assert "version" in first, first

    def restart(self):
        subprocess.run(["systemctl", "--user", "restart", "remoteanything.service"], env=self.env, check=True, timeout=30)

    def cut(self):
        """As when the computer is turned off: nothing gets a chance to clean up."""
        for number, command in processes():
            if self.work in command and "remoteanythingd" in command or "SLOW=" + self.work in command:
                try:
                    os.kill(number, 9)
                except ProcessLookupError:
                    pass
        time.sleep(0.3)

    def login(self):
        """Starts what systemd would start, and waits for the helper."""
        self.restart()
        if os.path.lexists(self.units + "/graphical-session.target.wants/remoteanything-update.service"):
            assert os.path.exists(self.units + "/graphical-session.target.wants/remoteanything-update.service")
            subprocess.run(["systemctl", "--user", "start", "--wait", "remoteanything-update.service"], env=self.env, timeout=60)

    def left(self):
        """What an update must not leave behind."""
        found = [self.units + "/remoteanything-update.service", self.work + "/root/state/update-pending.json",
                 self.units + "/graphical-session.target.wants/remoteanything-update.service",
                 self.work + "/home/.local/lib/remoteanything/.download"]
        return [path for path in found if os.path.lexists(path)]

    def phase(self, phase, seconds=30):
        """Waits until the update has come that far."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            try:
                if json.load(open(self.work + "/root/state/update-pending.json"))["phase"] == phase:
                    return True
            except (OSError, ValueError):
                pass
            time.sleep(0.05)
        return False

    def update(self, *args):
        out = self.ractl("client", "update", *args)
        try:
            return json.loads(out)["update"]
        except ValueError:
            return {"error": out}

    def until(self, good, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            now = self.update()
            if "version" in now and good(now):
                return now
            time.sleep(1)
        return self.update()

    def current(self):
        return os.readlink(self.work + "/home/.local/lib/remoteanything/current")

    def start(self):
        self.install(self.package(OLD))
        end = time.monotonic() + 20
        while not os.path.exists(self.work + "/root/run/host.sock") and time.monotonic() < end:
            time.sleep(0.2)
        self.pair()

    def stop(self):
        self.server.shutdown()
        try:
            os.kill(int(open(self.work + "/pid").read()), 15)
        except (ValueError, ProcessLookupError):
            pass
        time.sleep(0.5)
        if failed:
            print(open(self.work + "/log").read()[-3000:])
        shutil.rmtree(self.work)


def works(port):
    c = Computer("a good version", port)
    try:
        c.start()
        # As a version from before there was a window leaves it.
        window = c.env["HOME"] + "/.local/bin/remoteanything"
        os.remove(os.path.realpath(window))
        os.remove(window)
        os.remove(c.env["XDG_CONFIG_HOME"] + "/systemd/user/remoteanything-tray.service")
        now = c.update()
        c.check("the agent tells its version", now.get("version") == OLD and now.get("possible") is True)
        c.check("nothing is asked right after the start", "checked" not in now)
        before = c.current()
        now = c.update("--install")
        c.check("the answer comes before it is done", now.get("installing") is True)
        c.package(NEW, level=2)
        now = c.until(lambda now: not now.get("installing"), 20)
        c.check("without a newer version nothing happens, and nothing has failed",
                "failed" not in now and "available" not in now and c.current() == before)

        archive, description = ["%s/release/%s.%s" % (c.work, NAME, end) for end in ["tar.gz", "json"]]
        good = open(archive, "rb").read()
        total = hashlib.sha256(good).hexdigest()

        def refused(what, reason):
            c.update("--install")
            now = c.until(lambda now: not now.get("installing"), 20)
            told = now.get("failed", {}).get("message", "")
            c.check(what, (reason in told if reason else not told) and "available" not in now
                    and c.current() == before and not any(path.endswith(".tar.gz") for path in c.asked))

        c.asked.clear()
        os.rename(description + ".sig", c.work + "/gone")
        refused("without a signature nothing is downloaded", "not signed")
        c.describe(NEW, total, 2, "00" * 32)
        refused("nor with the signature of somebody else", "not right")
        c.describe(NEW, total, 2)
        signature = open(description + ".sig", "rb").read()
        with open(description + ".sig", "wb") as file:
            file.write(signature[:-1])
        refused("nor with a damaged one", "damaged")
        c.describe(NEW, total, 2)
        described = open(description).read()
        c.write("release/%s.json" % NAME, described.replace(NEW, "9" + NEW[1:]))
        refused("nor when the version was changed", "not right")
        c.describe("0.0.1", total, 2)
        refused("nor an older version that was signed", None)
        c.check("the signature was asked for", any(path.endswith(".json.sig") for path in c.asked))
        c.describe(NEW, total, 2)

        open(archive, "ab").write(b"x")
        c.update("--install")
        now = c.until(lambda now: not now.get("installing"), 20)
        c.check("a damaged download changes nothing", "checksum" in now["failed"]["message"] and c.current() == before)
        c.check("it is offered, with the setup it needs", now.get("available") == {"version": NEW, "setup": True})
        open(archive, "wb").write(good)

        # From an update that was cut off before the helper was there.
        c.write("root/state/update-pending.json", "{}")
        c.update("--install")
        c.check("only one at a time", "in progress" in c.update("--install").get("error", ""))
        now = c.until(lambda now: now["version"] == NEW, 40)
        c.check("the new version runs", now.get("version") == NEW)
        c.check("and brings the window", os.access(window, os.X_OK) and c.current() in os.path.realpath(window))
        c.check("and says that it needs the setup", now.get("setup") is True and "available" not in now)
        end = time.monotonic() + 20
        while helper(c) and time.monotonic() < end:
            time.sleep(0.5)
        now = c.update()
        c.check("it stays", now.get("version") == NEW and "failed" not in now and not now.get("installing"))
        lib = c.work + "/home/.local/lib/remoteanything"
        c.check("the version before stays on the disk", os.path.exists("%s/%s/bin/ractl" % (lib, before)))
        c.check("nothing else does", c.left() == [])
        c.update("--install")
        now = c.until(lambda now: not now.get("installing"), 20)
        c.check("pressing again is no failure", now.get("version") == NEW and "failed" not in now)
        c.write("root/state/setup", "2\n")
        c.check("after the setup it is satisfied", "setup" not in c.update())
    finally:
        c.stop()


def processes():
    out = subprocess.run(["ps", "-eo", "pid,args"], capture_output=True, text=True).stdout
    return [(int(line.split(None, 1)[0]), line.split(None, 1)[1]) for line in out.splitlines()[1:]]


def helper(c):
    return any(c.work in command and "--finish-update" in command for _, command in processes())


BROKEN = '#!/bin/sh\n[ "$1" != --version ] || { echo remoteanythingd %s; exit; }\necho broken; exit 1\n' % NEW


def cut_off(port):
    """The computer is turned off in the middle of an update."""
    c = Computer("cut off", port)
    try:
        c.start()
        before = c.current()
        unit = c.units + "/remoteanything.service"
        text = open(unit).read()

        # While the new version is watched, and it does not work.
        c.package(NEW, lambda _: BROKEN.replace("echo broken", "echo broken; sleep 30").encode())
        c.update("--install")
        c.check("the update has begun", c.phase("watching") and c.current() != before)
        c.cut()
        c.check("the helper starts at the next login", len(c.left()) >= 3)
        c.package(NEW, lambda _: BROKEN.encode())
        shutil.copy(c.work + "/package/remoteanything/bin/remoteanythingd",
                    c.work + "/home/.local/lib/remoteanything/" + c.current() + "/bin/remoteanythingd")
        c.login()
        now = c.until(lambda now: "failed" in now, 10)
        c.check("a broken version is taken back at the next login", now.get("version") == OLD
                and c.current() == before and open(unit).read() == text and c.left() == [])
        c.check("and the phone is told", now.get("failed", {}).get("version") == NEW)

        # In the middle of install.sh, after the switch.
        top = c.package(NEW)
        script = open(top + "/install.sh").read()
        slow = 'link "$new" "$lib/current"\n'
        assert slow in script
        with open(top + "/install.sh", "w") as file:
            file.write(script.replace(slow, slow + "sh -c 'sleep 60; : SLOW=%s'\n" % c.work))
        c.pack(NEW)
        c.update("--install")
        end = time.monotonic() + 20
        while c.current() == before and time.monotonic() < end:
            time.sleep(0.05)
        c.check("installing has begun", c.phase("installing") and c.current() != before)
        c.cut()
        c.login()
        now = c.until(lambda now: "failed" in now, 10)
        c.check("half an installation is taken back", now.get("version") == OLD and c.current() == before
                and "turned off" in now.get("failed", {}).get("message", "") and c.left() == [])

        # While the new version is watched, and it works.
        c.package(NEW)
        c.update("--install")
        c.phase("watching")
        c.until(lambda now: now["version"] == NEW, 20)
        c.check("a good version is still watched", c.phase("watching", 1))
        c.cut()
        c.login()
        now = c.until(lambda now: True, 10)
        c.check("a good version is confirmed at the next login", now.get("version") == NEW
                and "failed" not in now and c.current() != before and c.left() == [])
        # A note that nobody can read.
        c.write("root/state/update-pending.json", "{")
        os.makedirs(c.units + "/graphical-session.target.wants", exist_ok=True)
        old = c.work + "/home/.local/lib/remoteanything/" + before + "/bin/remoteanythingd"
        with open(c.units + "/remoteanything-update.service", "w") as file:
            file.write("ConditionPathExists=%s/root/state/update-pending.json\nExecStart=\"%s\" --finish-update --root \"%s/root\"\n"
                       % (c.work, old, c.work))
        os.symlink("../remoteanything-update.service", c.units + "/graphical-session.target.wants/remoteanything-update.service")
        c.login()
        c.check("a damaged note does not stay", c.left() == [])
        c.login()
        c.check("later logins change nothing", c.until(lambda now: True, 10).get("version") == NEW)
    finally:
        c.stop()


def goes_back(port):
    """Says its version, but never answers as an agent."""
    c = Computer("a broken version", port)
    try:
        c.start()
        unit = c.work + "/home/.config/systemd/user/remoteanything.service"
        before, text = c.current(), open(unit).read()
        top = c.package(NEW, lambda _: BROKEN.encode())
        with open(top + "/packaging/remoteanything.service", "a") as file:
            file.write("# newer\n")
        c.pack(NEW)
        c.update("--install")
        now = c.until(lambda now: "failed" in now and not helper(c), 80)
        c.check("the version before runs again", now.get("version") == OLD and c.current() == before)
        said = now.get("failed", {})
        c.check("and tells why", said.get("version") == NEW and "does not start" in said.get("message", ""))
        c.check("with its own service file", open(unit).read() == text)
        c.check("nothing is left of it", c.left() == [])
        c.check("it was really tried", "broken" in open(c.work + "/log").read())
        c.check("another try is possible", now.get("installing") is None and now["available"]["version"] == NEW)
    finally:
        c.stop()


def twice(port):
    """The icon next to the clock follows two updates, and still opens the window."""
    c = Computer("two updates", port)
    bus = tray = None
    try:
        c.write("bin/google-chrome-stable", '#!/bin/sh\necho "$*" >>"$WORK/opened"\n')
        c.write("bin/xdg-settings", "#!/bin/sh\necho google-chrome-stable.desktop\n")
        for stub in ["google-chrome-stable", "xdg-settings"]:
            os.chmod(c.work + "/bin/" + stub, 0o755)
        c.start()
        bus = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address"], stdout=subprocess.PIPE, text=True)
        c.env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
        program = c.env["HOME"] + "/.local/bin/remoteanything"
        root = ["--root", c.work + "/root"]
        with open(c.work + "/log", "a") as log:
            tray = subprocess.Popen([program, *root, "--tray"], env=c.env, stderr=log)
        runs = lambda: os.readlink("/proc/%d/exe" % tray.pid)
        first = c.current()
        for version in [NEW, str(int(OLD[0]) + 2) + OLD[1:]]:
            c.package(version)
            c.update("--install")
            now = c.until(lambda now: now["version"] == version and not helper(c), 60)
            c.check("version %s runs" % version, now.get("version") == version and "failed" not in now)
            wanted = "%s/home/.local/lib/remoteanything/%s/bin/remoteanything" % (c.work, c.current())
            end = time.monotonic() + 15
            while runs() != wanted and time.monotonic() < end:
                time.sleep(0.5)
            c.check("and the icon is of the same version", runs() == wanted and tray.poll() is None)
        c.check("the version from the beginning is gone", not os.path.exists(c.work + "/home/.local/lib/remoteanything/" + first))
        click = ["busctl", "--address=" + c.env["DBUS_SESSION_BUS_ADDRESS"], "call",
                 "org.kde.StatusNotifierItem-%d-1" % tray.pid, "/StatusNotifierItem", "org.kde.StatusNotifierItem", "Activate", "ii", "0", "0"]
        said, end = "", time.monotonic() + 15
        while not os.path.exists(c.work + "/opened") and time.monotonic() < end:
            # The new version needs a moment to reach the bus.
            said = subprocess.run(click, env=c.env, capture_output=True, text=True, timeout=30).stderr
            time.sleep(1)
        opened = open(c.work + "/opened").read() if os.path.exists(c.work + "/opened") else print(said) or ""
        c.check("a click opens the window", "--app=http://127.0.0.1:" in opened)
        subprocess.run([program, *root, "--quit"], env=c.env, check=True, timeout=30)
        c.check("both end when asked", tray.wait(10) == 0)
    finally:
        for process in [tray, bus]:
            if process and process.poll() is None:
                process.kill()
        c.stop()


def not_installed(port):
    """Off in the settings, and no service."""
    c = Computer("other copies", port)
    try:
        c.start()
        c.write("claimed", "1")
        c.restart()
        time.sleep(1.5)
        now = c.update()
        c.check("one that is not the service cannot", now.get("possible") is False)
        c.check("and says so", "run install.sh" in c.update("--install").get("error", ""))
        os.remove(c.work + "/claimed")
        c.write("root/state/devices.json", json.dumps(phone(["input"])))
        c.restart()
        time.sleep(1.5)
        c.check("a phone without the permission sees it", c.update().get("possible") is True)
        c.check("but cannot install", "update" in c.update("--install").get("error", ""))
        c.write("root/config/config.toml", 'discovery = "off"\ninterfaces = ["lo"]\nupdates = false\n')
        c.restart()
        time.sleep(1.5)
        c.check("one with updates off neither", "are off" in c.update().get("error", ""))
    finally:
        c.stop()


def guarded(run, port):
    try:
        run(port)
    except Exception:
        traceback.print_exc()
        failed.append(run.__name__)


runs = [threading.Thread(target=guarded, args=(run, 29801 + i)) for i, run in enumerate([works, goes_back, cut_off, not_installed, twice])
        if run.__name__ in (sys.argv[1:] or run.__name__)]
for run in runs:
    run.start()
for run in runs:
    run.join()
sys.exit(bool(failed))
