#!/usr/bin/env python3
"""Plugs in something that is not there, as long as it runs. As root:

  devices.py mouse                 a mouse, which draws a square with each line on its input
  devices.py gamepad [percent]     one of an Xbox 360, whose left stick is that far to the right by itself;
                                   a line on its input presses buttons, such as "down down a", some of them
                                   together, such as "select+start", or moves the stick, such as "stick 100"
"""
import select
import sys
import time

from evdev import AbsInfo, UInput, ecodes as e


def mouse():
    device = UInput({e.EV_KEY: [e.BTN_LEFT, e.BTN_RIGHT, e.BTN_MIDDLE], e.EV_REL: [e.REL_X, e.REL_Y, e.REL_WHEEL]},
                    name="Second mouse", vendor=0x046D, product=0xC077)
    print("plugged in", flush=True)
    for line in sys.stdin:
        steps = int(line) if line.strip().isdigit() else 10
        for x, y in [(1, 0), (0, 1), (-1, 0), (0, -1)][:1 if line.strip().isdigit() else 4]:
            for _ in range(steps):
                device.write(e.EV_REL, e.REL_X, 10 * x)
                device.write(e.EV_REL, e.REL_Y, 10 * y)
                device.syn()
                time.sleep(0.008)


BUTTONS = {"a": e.BTN_SOUTH, "b": e.BTN_EAST, "x": e.BTN_NORTH, "y": e.BTN_WEST, "lb": e.BTN_TL, "rb": e.BTN_TR,
           "select": e.BTN_SELECT, "start": e.BTN_START, "guide": e.BTN_MODE}
WAYS = {"left": (e.ABS_HAT0X, -1), "right": (e.ABS_HAT0X, 1), "up": (e.ABS_HAT0Y, -1), "down": (e.ABS_HAT0Y, 1)}


def gamepad(percent):
    stick = AbsInfo(0, -32768, 32767, 16, 128, 0)
    trigger = AbsInfo(0, 0, 255, 0, 0, 0)
    hat = AbsInfo(0, -1, 1, 0, 0, 0)
    axes = [(e.ABS_X, stick), (e.ABS_Y, stick), (e.ABS_RX, stick), (e.ABS_RY, stick), (e.ABS_Z, trigger),
            (e.ABS_RZ, trigger), (e.ABS_HAT0X, hat), (e.ABS_HAT0Y, hat)]
    keys = [*BUTTONS.values(), e.BTN_THUMBL, e.BTN_THUMBR]
    device = UInput({e.EV_KEY: keys, e.EV_ABS: axes, e.EV_FF: [e.FF_RUMBLE]}, name="Microsoft X-Box 360 pad",
                    vendor=0x045E, product=0x028E, version=0x110)

    def move(to):
        device.write(e.EV_ABS, e.ABS_X, 32767 * to // 100)
        device.syn()

    print("plugged in", flush=True)
    time.sleep(1)
    move(percent)
    while True:
        for ready in select.select([sys.stdin, device.device], [], [])[0]:
            if ready is sys.stdin:
                words = sys.stdin.readline().split()
                if not words:
                    return
                if words[0] == "stick":
                    move(int(words[1]))
                for word in words:
                    together = [part for part in word.split("+") if part in WAYS or part in BUTTONS]
                    for is_down in (True, False) if together else ():
                        for part in together:
                            kind, (code, on) = (e.EV_ABS, WAYS[part]) if part in WAYS else (e.EV_KEY, (BUTTONS[part], 1))
                            device.write(kind, code, on if is_down else 0)
                        device.syn()
                        time.sleep(0.08)
                continue
            try:
                events = list(device.read())
            except BlockingIOError:
                continue
            for event in events:
                if event.type == e.EV_UINPUT and event.code == e.UI_FF_UPLOAD:
                    upload = device.begin_upload(event.value)
                    rumble = upload.effect.u.ff_rumble_effect
                    print("shakes", rumble.strong_magnitude, rumble.weak_magnitude, flush=True)
                    upload.retval = 0
                    device.end_upload(upload)
                elif event.type == e.EV_UINPUT and event.code == e.UI_FF_ERASE:
                    erase = device.begin_erase(event.value)
                    erase.retval = 0
                    device.end_erase(erase)
                elif event.type == e.EV_FF:
                    print("played", event.code, event.value, flush=True)


if len(sys.argv) > 1 and sys.argv[1] == "mouse":
    mouse()
elif len(sys.argv) > 1 and sys.argv[1] == "gamepad":
    gamepad(int(sys.argv[2]) if len(sys.argv) > 2 else 0)
else:
    sys.exit(__doc__)
