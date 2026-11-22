#!/usr/bin/env python3
"""Runs a command on a computer that has other devices than this one: the kernel's lists
of network devices and of power supplies are put out of sight behind folders of the
test's own, in a mount namespace that only the command and what it starts are in.

usage: devices.py FOLDER -- COMMAND [ARGUMENT...]

FOLDER/net stands in for /sys/class/net, FOLDER/power for /sys/class/power_supply and
FOLDER/backlight for /sys/class/backlight (each may be missing: that list is then the
kernel's own). For everything outside the
command the lists are as they were. It needs the right to mount, which root has in the
build root.

The build machine has neither Wi-Fi nor a battery, so the shell there shows no symbol for
them and has no Wi-Fi button to press. Tests and captures give it a computer that has
both; the programs are the same and read the lists the same way.
"""
import ctypes
import os
import sys

CLONE_NEWNS = 0x00020000
MS_BIND, MS_REC, MS_PRIVATE = 0x1000, 0x4000, 1 << 18
PLACES = (('net', '/sys/class/net'), ('power', '/sys/class/power_supply'), ('backlight', '/sys/class/backlight'))


def main():
    if len(sys.argv) < 4 or sys.argv[2] != '--':
        sys.exit(__doc__)
    folder = os.path.abspath(sys.argv[1])
    libc = ctypes.CDLL(None, use_errno=True)
    libc.mount.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_ulong, ctypes.c_void_p]

    def done(what, result):
        if result != 0:
            sys.exit(f'devices.py: {what}: {os.strerror(ctypes.get_errno())}')

    done('a mount namespace of its own', libc.unshare(CLONE_NEWNS))
    # What is mounted under /sys from here on stays in this namespace, whatever the
    # namespace it was made from passes on.
    done('keeping /sys to this namespace', libc.mount(None, b'/sys', None, MS_REC | MS_PRIVATE, None))
    for name, place in PLACES:
        source = os.path.join(folder, name)
        # A list the kernel does not have cannot be put out of sight (nothing to mount on).
        if os.path.isdir(source) and os.path.isdir(place):
            done(f'{source} in place of {place}',
                 libc.mount(source.encode(), place.encode(), None, MS_BIND, None))
    os.execvp(sys.argv[3], sys.argv[3:])


main()
