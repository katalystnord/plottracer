"""Files dropped on the app's window under Wayland, for real: a GNOME Shell without a screen, on message buses, a
runtime folder and a home folder of its own, a GTK window to drag from, and the app.

    rust/capped cargo build -p plottracer-app
    CAPPED_MAX=6G rust/capped python3 rust/crates/plottracer-app/tests/wayland/drop.py rust/target/debug/plottracer FOLDER

PTW_X11=1 before it runs the app under X11 instead (Xwayland), where winit reports the drops, up to the first one.

FOLDER takes the pictures and the logs. Nothing here reaches the screen, the clipboard or the settings of whoever runs
it, and no graphics card is within its reach: everything is drawn in software. Needs GNOME Shell 50, GTK 4 for Python,
dbus-run-session, bubblewrap and Mesa's software drivers.
"""
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "../../../../.."))
SAMPLE = os.path.join(REPO, "samples/scatter-crosslink-modulus.png")
SIZE = (2000, 1100)
SHIFT, CTRL, A, C, V, X = 42, 29, 30, 46, 47, 45
EXTENSION = "windows@plottracer.test"


def outside(binary, out):
    """Start this again on buses and folders of its own."""
    os.makedirs(out, exist_ok=True)
    home = tempfile.mkdtemp(prefix="ptw-")
    try:
        run = os.path.join(home, "run")
        os.mkdir(run, 0o700)
        ext = os.path.join(home, ".local/share/gnome-shell/extensions", EXTENSION)
        os.makedirs(ext)
        json.dump({"uuid": EXTENSION, "name": "t", "description": "t", "shell-version": ["50"]}, open(ext + "/metadata.json", "w"))
        # lets the test ask the shell where the windows are, and move them
        open(ext + "/extension.js", "w").write("export default class { enable() { global.context.unsafe_mode = true; } disable() {} }\n")
        keys = os.path.join(home, ".config/glib-2.0/settings")
        os.makedirs(keys)
        open(keys + "/keyfile", "w").write(f"[org/gnome/shell]\nenabled-extensions=['{EXTENSION}']\nwelcome-dialog-last-shown-version='99'\n[org/gnome/desktop/interface]\nenable-hot-corners=false\n")
        env = {k: v for k, v in os.environ.items() if k in ("PTW_X11", "PATH", "LANG", "USER", "LOGNAME", "SHELL")}
        env |= {"HOME": home, "XDG_RUNTIME_DIR": run, "GSETTINGS_BACKEND": "keyfile", "XDG_CONFIG_HOME": home + "/.config", "XDG_SESSION_TYPE": "wayland",
                "XDG_CURRENT_DESKTOP": "GNOME", "GTK_A11Y": "none", "NO_AT_BRIDGE": "1", "PTW_INSIDE": "1", "XDG_DATA_HOME": home + "/.local/share",
                "GSK_RENDERER": "cairo", "LIBGL_ALWAYS_SOFTWARE": "1", "PLOTTRACER_ORT": "cpu",
                "VK_DRIVER_FILES": "/usr/share/vulkan/icd.d/lvp_icd.json"}
        # a bus of its own stands in for the system's too: the shell inside must not speak to logind
        me = ["dbus-run-session", "--", sys.executable, os.path.abspath(__file__), os.path.abspath(binary), os.path.abspath(out)]
        # a /dev without graphics cards, and processes of its own: what GNOME's file manager starts would outlive the test
        apart = ["bwrap", "--dev-bind", "/", "/", "--dev", "/dev", "--unshare-pid", "--proc", "/proc", "--die-with-parent"]
        return subprocess.run([*apart, "dbus-run-session", "--", "sh", "-c", 'DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS" exec "$@"', "sh", *me], env=env).returncode
    finally:
        shutil.rmtree(home, ignore_errors=True)


class Rig:
    def __init__(self, binary, out):
        from gi.repository import Gio, GLib
        self.Gio, self.GLib = Gio, GLib
        self.binary, self.out, self.started = binary, out, []
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION)
        self.start("shell", ["gnome-shell", "--headless", *([] if os.environ.get("PTW_X11") else ["--no-x11"]), "--wayland-display", "ptw-0", "--virtual-monitor", "%dx%d" % SIZE])
        self.until("the shell", lambda: self.js("1") == 1, 40)
        os.environ["WAYLAND_DISPLAY"] = "ptw-0"
        rd = "org.gnome.Mutter.RemoteDesktop"
        self.session = self.call(rd, "/org/gnome/Mutter/RemoteDesktop", rd, "CreateSession")[0]
        self.input = lambda m, sig, *a: self.call(rd, self.session, rd + ".Session", m, sig, *a)
        self.input("Start", None)
        # the first key and the first movement give the seat its keyboard and its pointer
        self.key(SHIFT)
        self.input("NotifyPointerMotionRelative", "(dd)", 1.0, 1.0)
        self.until("the shell to finish starting", lambda: self.js("Main.layoutManager._startingUp") is False, 30)
        time.sleep(1)
        self.input("NotifyPointerMotionRelative", "(dd)", 700.0, 500.0)
        self.until("the desktop", lambda: self.js("Main.overview.hide(), Main.overview.visible") is False, 20)

    def start(self, name, cmd, **more):
        log = open(os.path.join(self.out, name + ".log"), "w")
        p = subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT, text=True, **more)
        self.started.append(p)
        return p

    def log(self, name):
        return open(os.path.join(self.out, name + ".log")).read()

    def call(self, name, path, iface, method, sig=None, *args):
        v = self.GLib.Variant(sig, args) if sig else None
        return self.bus.call_sync(name, path, iface, method, v, None, self.Gio.DBusCallFlags.NONE, 10000, None).unpack()

    def js(self, code):
        try:
            ok, value = self.call("org.gnome.Shell", "/org/gnome/Shell", "org.gnome.Shell", "Eval", "(s)", code)
        except self.GLib.Error:
            return None
        return json.loads(value) if ok and value else None

    def until(self, what, true, seconds=10):
        end = time.time() + seconds
        while time.time() < end:
            if true():
                return
            time.sleep(0.1)
        self.picture("failed")
        raise SystemExit(f"FAILED: waited {seconds} s for {what}")

    def window(self, title):
        return self.js("(() => { const w = global.get_window_actors().map(a => a.meta_window).find(w => (w.title ?? '').startsWith(%s)); if (!w) return null;"
                       " const r = w.get_frame_rect(); return [r.x, r.y, r.width, r.height]; })()" % json.dumps(title))

    def place(self, title, x, y):
        self.until(title, lambda: self.window(title), 60)
        time.sleep(1)  # the shell places a new window itself first
        move = "(() => { const w = global.get_window_actors().map(a => a.meta_window).find(w => (w.title ?? '').startsWith(%s)); w.unmaximize(); w.move_frame(true, %d, %d); })()"
        self.until(f"{title} to be moved", lambda: (self.js(move % (json.dumps(title), x, y)), time.sleep(0.3), self.window(title)[:2] == [x, y])[2])

    def pixel(self, x, y):
        """The color on the screen there."""
        from gi.repository import GdkPixbuf
        self.picture("now")
        p = GdkPixbuf.Pixbuf.new_from_file(os.path.join(self.out, "now.png"))
        at = y * p.get_rowstride() + x * p.get_n_channels()
        return tuple(p.get_pixels()[at:at + 3])

    def to(self, x, y, steps=12):
        """The pointer to a place, from where it is, as a hand would."""
        px, py = self.js("global.get_pointer().slice(0, 2)")
        for i in range(1, steps + 1):
            tx, ty = px + (x - px) * i / steps, py + (y - py) * i / steps
            cx, cy = self.js("global.get_pointer().slice(0, 2)")
            self.input("NotifyPointerMotionRelative", "(dd)", tx - cx, ty - cy)
            time.sleep(0.02)

    def fidget(self):
        """Two seconds of a hand that is not quite still. Without a screen, mutter 50.1 now and then holds a window's
        next frame back until something moves: after a paste as after a drop, so it is not the drop's doing."""
        for i in range(20):
            self.input("NotifyPointerMotionRelative", "(dd)", 1.0 if i % 2 else -1.0, 0.0)
            time.sleep(0.1)

    def button(self, down):
        self.input("NotifyPointerButton", "(ib)", 0x110, down)
        time.sleep(0.05)

    def click(self, x, y):
        self.to(x, y)
        self.button(True)
        self.button(False)

    def key(self, *codes):
        for down in (True, False):
            for c in codes if down else reversed(codes):
                self.input("NotifyKeyboardKeycode", "(ub)", c, down)
                time.sleep(0.05)

    def picture(self, name):
        try:
            self.call("org.gnome.Shell.Screenshot", "/org/gnome/Shell/Screenshot", "org.gnome.Shell.Screenshot", "Screenshot", "(bbs)", True, False, os.path.join(self.out, name + ".png"))
        except self.GLib.Error as e:
            print("no picture:", e.message)

    def stop(self):
        for p in reversed(self.started):
            p.terminate()
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                p.kill()


def inside(binary, out):
    rig = Rig(binary, out)
    try:
        walk(rig)
    finally:
        rig.stop()


class Source:
    """The window to drag from, right of the app's."""

    def __init__(self, rig, *files):
        Source.count = getattr(Source, "count", 0) + 1
        self.rig, self.name = rig, "source%d" % Source.count
        self.p = rig.start(self.name, [sys.executable, os.path.join(HERE, "source.py"), *files], stdin=subprocess.PIPE)
        rig.place("drag source", 1600, 100)

    def says(self, words):
        self.rig.until(f"{self.name} to say {words!r}", lambda: words in self.rig.log(self.name))

    def ask(self, words):
        self.rig.click(1750, 380)
        self.p.stdin.write(words + "\n")
        self.p.stdin.flush()

    def close(self):
        self.p.terminate()
        self.p.wait(10)
        self.rig.until("the source to close", lambda: not self.rig.window("drag source"))


def drag(rig, over=(500, 500), start=(1750, 300), let_go=True, held=None):
    rig.to(*start)
    rig.button(True)
    rig.to(start[0] - 40, start[1] + 30)
    rig.to(*over)
    time.sleep(0.5)
    if held:
        rig.picture(held)
    if let_go:
        rig.button(False)
        rig.fidget()


def walk(rig):
    own = os.environ | {"WAYLAND_DEBUG": "client", "RUST_LOG": "warn"}
    if os.environ.get("PTW_X11"):
        own.pop("WAYLAND_DISPLAY")
        for name in ("DISPLAY", "XAUTHORITY"):  # the X server the shell inside started, never another
            own[name] = rig.js(f"imports.gi.GLib.getenv('{name}')")
    app = rig.start("app", [rig.binary], env=own)
    rig.place("PlotTracer", 0, 40)
    print("the app's window:", rig.window("PlotTracer"))
    time.sleep(4)
    rig.picture("01-start")
    threads = {open(f"/proc/{app.pid}/task/{t}/comm").read().strip() for t in os.listdir(f"/proc/{app.pid}/task")}
    print("the clipboard's thread runs:", any(t.startswith("smithay-clip") for t in threads))

    folder = os.path.join(os.environ["HOME"], "m\u00e5tt v\u00e4rde")
    os.mkdir(folder)
    odd = os.path.join(folder, "50% #1.png")
    shutil.copy(SAMPLE, odd)

    def step(name, true=True):
        if not true or app.poll() is not None:
            raise SystemExit(f"FAILED: {name}")
        print("ok:", name, flush=True)

    edge = (3, 600)  # on the dashed line's place at the canvas's left side while files are held
    plain = rig.pixel(*edge)
    s = Source(rig, odd)
    drag(rig, held="02-held", let_go=False)
    step("the hint is shown while a file is held", rig.pixel(*edge) != plain)
    rig.to(1750, 700)
    time.sleep(0.5)
    rig.picture("03-left-again")
    step("the hint goes when it is taken away", rig.pixel(*edge) == plain)
    rig.button(False)
    s.says("drag cancelled")
    figure = (200, 300)
    empty = rig.pixel(*figure)
    drag(rig)
    s.says("drag ends copy")
    rig.picture("04-dropped")
    step("a dropped figure is opened, and the source told it was copied", rig.pixel(*figure) != empty and rig.pixel(*edge) == plain)
    if os.environ.get("PTW_X11"):
        return

    # the clipboard both ways, then a drop again: each crossing changes the focus, which is what upsets mutter's list
    for turn in range(3):
        name = f"file {turn}"
        s.ask(f"copy {name}")
        s.says("copied")
        rig.click(1200, 199)  # the series name
        rig.key(CTRL, A)
        rig.key(CTRL, V)
        rig.fidget()
        rig.key(X)  # so that what comes back can only be the app's copy
        rig.picture(f"05-pasted-{turn}")
        rig.key(CTRL, A)
        rig.key(CTRL, C)
        time.sleep(0.5)
        s.ask("paste")
        s.says(f"pasted {name + 'x'!r}")
        step(f"text pasted into the app and copied out of it, turn {turn}")
        before = rig.log(s.name).count("drag ends copy")
        drag(rig)
        rig.until("the drop to end", lambda: rig.log(s.name).count("drag ends copy") == before + 1)
        rig.picture(f"05-dropped-{turn}")
        shaded = rig.pixel(*figure)
        rig.click(861, 588)  # "Discard work": the new name was unsaved work, which a dropped figure asks about
        rig.fidget()
        time.sleep(0.5)
        step("the question about unsaved work is answered", rig.pixel(*figure) != shaded)
        step(f"a drop after the clipboard was used, turn {turn}")
    s.close()

    s = Source(rig, "text://only words")
    drag(rig, held="06-words-held")
    s.says("drag cancelled")
    step("dragged words are not taken")
    s.close()
    s = Source(rig, "https://a.example/figure.png")
    drag(rig)
    s.says("drag ends")
    time.sleep(1)
    rig.picture("07-an-address")
    step("an address on the web is answered")
    s.close()
    s = Source(rig, "https://a.example/long")
    drag(rig)
    s.says("drag cancelled")
    step("a list without end is not taken")
    s.close()
    s = Source(rig, SAMPLE)
    drag(rig, let_go=False)
    os.kill(s.p.pid, signal.SIGSTOP)
    rig.button(False)
    rig.fidget()
    waits = rig.log("app").count("finish()"), rig.log("app").count("-> wl_data_offer#")
    time.sleep(4)
    rig.fidget()
    rig.picture("07-no-answer")
    now = rig.log("app").count("finish()"), rig.log("app").count("-> wl_data_offer#")
    step("a source that does not answer is given up after five seconds", now == (waits[0], waits[1] + 1))
    os.kill(s.p.pid, signal.SIGCONT)
    s.close()
    s = Source(rig, "https://a.example/figure.png")
    drag(rig)
    s.says("drag ends copy")
    step("and the next drop is taken again")
    s.close()

    # the real thing: GNOME's file manager
    rig.start("nautilus", ["nautilus", "--new-window", folder])
    rig.place("m\u00e5tt", 1480, 60)
    time.sleep(2)
    rig.picture("08-nautilus")
    x, y, _, _ = rig.window("m\u00e5tt")
    swatch = (1043, 199)  # the series color, which the refusal above it has pushed down
    pushed = rig.pixel(*swatch)
    drag(rig, start=(x + 280, y + 120), let_go=False)
    step("the hint is shown for a file from GNOME's file manager", rig.pixel(*edge) != plain)
    rig.picture("09-nautilus-held")
    rig.button(False)
    rig.fidget()
    rig.picture("10-nautilus-dropped")
    step("a file from GNOME's file manager is opened, and the refusal is gone", rig.pixel(*swatch) != pushed and rig.pixel(*edge) == plain)

    rig.js("global.get_window_actors().map(a => a.meta_window).find(w => w.title.startsWith('PlotTracer')).delete(global.get_current_time())")
    time.sleep(3)
    rig.picture("11-closing")
    print("ok: the app closed by itself, and well" if app.poll() == 0 else f"FAILED: closing the window: {app.poll()}")


if __name__ == "__main__":
    if os.environ.get("PTW_INSIDE"):
        if os.path.exists("/dev/dri") or any(n.startswith("nvidia") for n in os.listdir("/dev")):
            raise SystemExit("FAILED: a graphics card is within reach")
        inside(*sys.argv[1:3])
    else:
        sys.exit(outside(*sys.argv[1:3]))
