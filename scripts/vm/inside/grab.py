#!/usr/bin/env python3
"""A game that keeps the mouse, and says by how much it moved: grab.py <seconds>"""
import ctypes
import sys
import time

sdl = ctypes.CDLL("libSDL2-2.0.so.0")
sdl.SDL_CreateWindow.restype = ctypes.c_void_p
sdl.SDL_GetWindowSurface.argtypes = sdl.SDL_UpdateWindowSurface.argtypes = [ctypes.c_void_p]
sdl.SDL_GetCurrentVideoDriver.restype = ctypes.c_char_p
if sdl.SDL_Init(0x20):
    sys.exit("no SDL")
window = sdl.SDL_CreateWindow(b"grab", 0, 0, 640, 480, 0x1001)
print("shown by", sdl.SDL_GetCurrentVideoDriver().decode(), flush=True)
event = (ctypes.c_int32 * 32)()
until = time.time() + float(sys.argv[1])
moved = [0, 0]
keeps = False
while time.time() < until:
    sdl.SDL_GetWindowSurface(window)
    sdl.SDL_UpdateWindowSurface(window)
    while sdl.SDL_PollEvent(ctypes.byref(event)):
        if event[0] == 0x400:
            moved[0] += event[7]
            moved[1] += event[8]
    if not keeps and time.time() > until - float(sys.argv[1]) + 1:
        keeps = sdl.SDL_SetRelativeMouseMode(1) == 0
        moved = [0, 0]
    time.sleep(0.02)
print("keeps the mouse:", keeps, "moved by", moved)
