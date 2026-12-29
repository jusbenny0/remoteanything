"""Silent media player on the session bus, so that tests leave real ones alone."""

from gi.repository import Gio, GLib

XML = """<node>
<interface name="org.mpris.MediaPlayer2"><property name="Identity" type="s" access="read"/></interface>
<interface name="org.mpris.MediaPlayer2.Player">
  <method name="Play"/><method name="Pause"/><method name="PlayPause"/>
  <property name="PlaybackStatus" type="s" access="read"/>
  <property name="Metadata" type="a{sv}" access="read"/>
</interface></node>"""
status = "Playing"


def call(_bus, _sender, _path, _interface, method, _args, invocation):
    global status
    status = {"Play": "Playing", "Pause": "Paused"}.get(method, "Paused" if status == "Playing" else "Playing")
    invocation.return_value(None)


def read(_bus, _sender, _path, _interface, name):
    if name == "Metadata":
        return GLib.Variant("a{sv}", {"xesam:title": GLib.Variant("s", "Test track")})
    return GLib.Variant("s", {"Identity": "Test player", "PlaybackStatus": status}[name])


def export(bus, _name):
    for interface in Gio.DBusNodeInfo.new_for_xml(XML).interfaces:
        bus.register_object("/org/mpris/MediaPlayer2", interface, call, read, None)


Gio.bus_own_name(Gio.BusType.SESSION, "org.mpris.MediaPlayer2.remoteanything_test", 0, export, None, None)
loop = GLib.MainLoop()
GLib.timeout_add_seconds(60, loop.quit)
loop.run()
