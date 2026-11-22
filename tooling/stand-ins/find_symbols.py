#!/usr/bin/env python3
"""Finds the taskbar's status symbols in a frame the compositor captured (a PPM file of
the whole screen) and prints the centre of the one asked for: wifi, volume or battery.

usage: find_symbols.py FRAME.ppm SYMBOL [SCALE]

The symbols stand left of the clock (and of the workspace, in the full taskbar), in this
order, with gaps of 21 to 24 between them; the clock's time is the last ink at the right of
the taskbar. Their place moves with the
width of the clock's text, so tests look for them instead of pressing a fixed point.
Prints "X Y" in logical pixels, or nothing (exit status 1) when they are not found.
"""
import sys


def read_ppm(path):
    data = open(path, 'rb').read()
    fields, at = [], 0
    while len(fields) < 4:
        while data[at:at + 1].isspace():
            at += 1
        if data[at:at + 1] == b'#':
            at = data.index(b'\n', at) + 1
            continue
        end = at
        while not data[end:end + 1].isspace():
            end += 1
        fields.append(data[at:end])
        at = end
    if fields[0] != b'P6':
        sys.exit('not a P6 picture')
    return int(fields[1]), int(fields[2]), data[at + 1:]


def main():
    path, symbol = sys.argv[1], sys.argv[2]
    scale = float(sys.argv[3]) if len(sys.argv) > 3 else 1.0
    width, height, pixels = read_ppm(path)
    # The band of the taskbar's symbols: 76 high at the bottom, the symbols in its middle.
    top, bottom = int(height - 76 * scale + 24 * scale), int(height - 24 * scale)
    lit = []
    for x in range(int(width * 0.55), width):
        bright = False
        for y in range(top, bottom):
            at = (y * width + x) * 3
            if pixels[at] + pixels[at + 1] + pixels[at + 2] > 420:
                bright = True
                break
        lit.append(bright)
    # Runs of lit columns, joined across gaps of a few pixels (the letters of a word).
    groups, start, last = [], None, 0
    for index, bright in enumerate(lit):
        x = int(width * 0.55) + index
        if bright:
            if start is None:
                start = x
            elif x - last > 8 * scale:
                groups.append((start, last))
                start = x
            last = x
    if start is not None:
        groups.append((start, last))
    if len(groups) < 4:
        sys.exit(1)
    # From the right: the clock's time, then (in the full taskbar) the workspace's words and
    # its symbol 10 to 16 before them, then the battery, the volume and the Wi-Fi.
    skip = 0
    if len(groups) >= 6:
        words, symbol_left = groups[-2], groups[-3]
        wide = (words[1] - words[0]) / scale > 30
        close = 6 * scale <= words[0] - symbol_left[1] <= 18 * scale
        if wide and close and (symbol_left[1] - symbol_left[0]) / scale < 24:
            skip = 2
    order = {'battery': -2 - skip, 'volume': -3 - skip, 'wifi': -4 - skip}
    left, right = groups[order[symbol]]
    rows = [y for y in range(top, bottom) for x in range(left, right + 1)
            if sum(pixels[(y * width + x) * 3:(y * width + x) * 3 + 3]) > 420]
    print(round((left + right + 1) / 2 / scale), round((min(rows) + max(rows) + 1) / 2 / scale))


main()
