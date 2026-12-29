"""Plugs displays into the machine of vm.sh, and pulls them out:

    plug.py <socket of a display> <width> <height>    a size of 0 pulls it out

The size is that of a window somewhere, as far as QEMU knows: who looks at a display by VNC says how large
it is there. QEMU makes a display of that, which prefers this size, and tells the machine.
"""

import socket
import struct
import sys


def read(connection, count):
    got = b""
    while len(got) < count:
        more = connection.recv(count - len(got))
        if not more:
            sys.exit("QEMU does not go on")
        got += more
    return got


def main():
    place, width, height = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    with socket.socket(socket.AF_UNIX) as connection:
        connection.connect(place)
        connection.sendall(read(connection, 12))
        kinds = read(connection, read(connection, 1)[0])
        if 1 not in kinds:
            sys.exit("QEMU asks for a password")
        connection.sendall(b"\x01")
        read(connection, 4)
        # Others may look at it, too.
        connection.sendall(b"\x01")
        about = read(connection, 24)
        read(connection, struct.unpack(">I", about[20:])[0])
        # The size, of one screen that has all of it.
        connection.sendall(struct.pack(">BxHHBx", 251, width, height, 1))
        connection.sendall(struct.pack(">IHHHHI", 0, 0, 0, width, height, 0))
        # It answers nothing that has to be waited for, but reads until this is closed.
        connection.shutdown(socket.SHUT_WR)
        while connection.recv(4096):
            pass


main()
