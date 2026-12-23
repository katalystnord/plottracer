"""A window to drag files from, and to copy from and paste to: `source.py FILE...`. Run by drop.py."""
import sys
import gi
gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, Gio, GLib, GObject, Gtk

URIS = [a if "://" in a else Gio.File.new_for_path(a).get_uri() for a in sys.argv[1:]]


def content():
    if URIS[0].startswith("text://"):
        return Gdk.ContentProvider.new_for_value(URIS[0])
    if URIS[0].startswith("https://"):
        return Gdk.ContentProvider.new_for_bytes("text/uri-list", GLib.Bytes.new("\r\n".join(URIS * (60000 if URIS[0].endswith("/long") else 1)).encode()))
    files = Gdk.FileList.new_from_list([Gio.File.new_for_uri(u) for u in URIS])
    return Gdk.ContentProvider.new_for_value(files)


def start(app):
    w = Gtk.ApplicationWindow(application=app, title="drag source", default_width=300, default_height=300)
    box = Gtk.Label(label="drag me")
    drag = Gtk.DragSource(actions=Gdk.DragAction.COPY | Gdk.DragAction.MOVE)
    drag.connect("prepare", lambda *_: content())
    drag.connect("drag-begin", lambda *_: print("drag begins", flush=True))
    drag.connect("drag-end", lambda _s, d, _m: print("drag ends", {0: "nothing", 1: "copy", 2: "move"}.get(int(d.get_selected_action())), flush=True))
    drag.connect("drag-cancel", lambda _s, _d, why: print("drag cancelled", why.value_nick, flush=True))
    box.add_controller(drag)
    w.set_child(box)
    w.present()

    def command(channel, _):
        words = channel.readline().strip()
        if words.startswith("copy "):
            w.get_clipboard().set(GObject.Value(str, words[5:]))
            print("copied", flush=True)
        elif words == "paste":
            w.get_clipboard().read_text_async(None, lambda c, r: print("pasted", repr(c.read_text_finish(r)), flush=True))
        return True

    GLib.io_add_watch(GLib.IOChannel.unix_new(0), GLib.IO_IN, command)


app = Gtk.Application(flags=Gio.ApplicationFlags.NON_UNIQUE)
app.connect("activate", start)
app.run([])
