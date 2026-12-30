#!/usr/bin/env python3
"""Asks the QEMU of vm.sh for something: qmp.py <socket> shot <file> <head | second> | key <keys>... | type <text> | <json>"""

import json
import socket
import sys
import time

SIGNS = {" ": "spc", "-": "minus", "=": "equal", ".": "dot", ",": "comma", "/": "slash", "\n": "ret", ";": "semicolon"}


class Machine:
    def __init__(self, path):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.connect(path)
        self.lines = self.socket.makefile("r")
        self.lines.readline()
        self.ask("qmp_capabilities")

    def ask(self, command, **arguments):
        self.socket.sendall(json.dumps({"execute": command, "arguments": arguments}).encode())
        while True:
            answer = json.loads(self.lines.readline())
            if "error" in answer:
                sys.exit(answer["error"]["desc"])
            if "return" in answer:
                return answer["return"]

    def press(self, keys):
        codes = [{"type": "qcode", "data": key} for key in keys.split("-")]
        self.ask("send-key", keys=codes)
        time.sleep(0.15)


def main():
    machine = Machine(sys.argv[1])
    what, rest = sys.argv[2], sys.argv[3:]
    if what == "shot":
        is_second = rest[1] == "second"
        device, head = ("second", 0) if is_second else ("gpu", int(rest[1]))
        machine.ask("screendump", filename=rest[0], format="png", device=device, head=head)
    elif what == "key":
        for keys in rest:
            machine.press(keys)
    elif what == "type":
        for letter in " ".join(rest):
            machine.press(SIGNS.get(letter, letter))
    else:
        asked = json.loads(what)
        print(json.dumps(machine.ask(asked["execute"], **asked.get("arguments", {}))))


main()
