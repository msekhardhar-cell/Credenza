#!/usr/bin/env python3
"""Runs a command as root in the machine of image.sh: shell.py <socket> <seconds> <command>

What it prints comes back when it is over, and so does its exit code. Several cannot run at the same time."""

import base64
import socket
import sys
import time
import uuid

path, seconds, command = sys.argv[1], float(sys.argv[2]), sys.argv[3]
until = time.time() + seconds
mark = uuid.uuid4().hex
link = socket.socket(socket.AF_UNIX)
link.connect(path)
text = base64.b64encode(command.encode()).decode()
# Lines of a terminal have an end, so the command comes in pieces.
lines = [f"c{mark}="] + [f"c{mark}+={text[at:at + 900]}" for at in range(0, len(text), 900)]
lines += [f'echo "$c{mark}" | base64 -d >/run/trial; bash /run/trial </dev/null 2>&1; echo; echo "{mark[:16]}""{mark[16:]} $?"']
link.sendall(("\n".join(lines) + "\n").encode())
heard = b""
while mark.encode() + b" " not in heard or not heard.endswith(b"\n"):
    link.settimeout(max(0.1, until - time.time()))
    try:
        part = link.recv(65536)
    except TimeoutError:
        sys.exit(f"no answer within {seconds:.0f} s: {heard[-300:].decode(errors='replace')}")
    if not part:
        sys.exit("the machine is gone")
    heard += part
said, _, code = heard.decode(errors="replace").rpartition(mark)
sys.stdout.write(said.removesuffix("\n"))
sys.exit(int(code))
