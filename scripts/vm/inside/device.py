#!/usr/bin/python3
"""Plays a device for Bluetooth on the second radio (bluetooth.sh), as root, until it is stopped.

    device.py <name> <DisplayYesNo | KeyboardOnly | NoInputNoOutput> [gamepad | keyboard]

It agrees to everything. What it is asked and shows is printed. A code that has to be typed on it is read
from the file /tmp/code, for which it waits."""

import os
import subprocess
import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

AGENT = "org.bluez.Agent1"


class Agent(dbus.service.Object):
    def say(self, *what):
        print(*what, flush=True)

    @dbus.service.method(AGENT, in_signature="ou", out_signature="")
    def RequestConfirmation(self, _, code):
        self.say("shows", "%06d" % code)

    @dbus.service.method(AGENT, in_signature="o", out_signature="u", async_callbacks=("typed", "failed"))
    def RequestPasskey(self, _, typed, failed):
        self.say("wants a code")
        self.is_wanted = True

        def look():
            if not self.is_wanted:
                failed(dbus.DBusException("nobody typed", name="org.bluez.Error.Canceled"))
            elif os.path.exists("/tmp/code"):
                typed(dbus.UInt32(int(open("/tmp/code").read())))
            else:
                return True

        GLib.timeout_add(200, look)

    @dbus.service.method(AGENT, in_signature="o", out_signature="")
    def RequestAuthorization(self, _):
        self.say("is paired without a code")

    @dbus.service.method(AGENT, in_signature="os", out_signature="")
    def AuthorizeService(self, _, uuid):
        self.say("is used for", uuid)

    @dbus.service.method(AGENT, in_signature="", out_signature="")
    def Cancel(self):
        self.is_wanted = False
        self.say("is not wanted any more")

    @dbus.service.method(AGENT, in_signature="", out_signature="")
    def Release(self):
        pass


class Advertisement(dbus.service.Object):
    """How devices that save energy are found."""

    def __init__(self, name, looks):
        super().__init__(bus, "/device/advertisement")
        self.all = {"Type": "peripheral", "LocalName": name, "Discoverable": True}
        if looks:
            self.all["Appearance"] = dbus.UInt16(looks)

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, _):
        return self.all

    @dbus.service.method("org.bluez.LEAdvertisement1")
    def Release(self):
        pass


name, capability = sys.argv[1:3]
looks = {"gamepad": 0x03C4, "keyboard": 0x03C1}.get("".join(sys.argv[3:]))
if os.path.exists("/tmp/code"):
    os.remove("/tmp/code")
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SystemBus()
radio = dbus.Interface(bus.get_object("org.bluez", "/org/bluez/hci1"), "org.freedesktop.DBus.Properties")
of = "org.bluez.Adapter1"
for what, to in [("Powered", True), ("Alias", name), ("Pairable", True), ("DiscoverableTimeout", dbus.UInt32(0)), ("Discoverable", True)]:
    radio.Set(of, what, to)
agent = Agent(bus, "/device")
manager = dbus.Interface(bus.get_object("org.bluez", "/org/bluez"), "org.bluez.AgentManager1")
manager.RegisterAgent("/device", capability)
manager.RequestDefaultAgent("/device")
# That was for both radios, as one BlueZ has them. That of the machine can show a code, as with an agent of
# its own.
subprocess.run(["btmgmt", "--index", "0", "io-cap", "1"], timeout=5, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
advertising = dbus.Interface(bus.get_object("org.bluez", "/org/bluez/hci1"), "org.bluez.LEAdvertisingManager1")
advertisement = Advertisement(name, looks)
advertising.RegisterAdvertisement(
    advertisement, {}, reply_handler=lambda: agent.say("is there"), error_handler=lambda e: agent.say("not found", e)
)
GLib.MainLoop().run()
