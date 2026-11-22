#!/bin/bash
# The computer that tests and captures give the shell, in place of the build machine's
# hardware: it has a Wi-Fi device that is connected, a battery and a sound server, and
# NetworkManager knows a neighbourhood of networks. Meant to be sourced.
#
#   stand_in_computer FOLDER     makes FOLDER/devices (the kernel's lists), FOLDER/bin
#                                (the stand-in programs), FOLDER/nmcli.json (the networks),
#                                FOLDER/volume and FOLDER/sound.json (the sound server)
#   on_stand_in_computer FOLDER COMMAND... &
#                                runs COMMAND where the kernel's lists are FOLDER's, with
#                                the stand-in programs first on its PATH. It takes the
#                                place of the shell it runs in, so that `$!` is COMMAND's:
#                                start it in the background (`&`), never in the foreground
#
# The names of the networks are this file's own; none is taken from a design screenshot.
# A test that wants another neighbourhood writes its own FOLDER/nmcli.json afterwards.

stand_ins=/mnt/f/AmityOS/tooling/stand-ins

stand_in_computer() {
    local folder=$1
    mkdir -p "$folder/devices/net/wlan0/wireless" "$folder/devices/net/lo" \
        "$folder/devices/power/BAT0" "$folder/devices/backlight/intel_backlight" "$folder/bin"
    echo up >"$folder/devices/net/wlan0/operstate"
    echo 1 >"$folder/devices/net/wlan0/carrier"
    echo Battery >"$folder/devices/power/BAT0/type"
    echo 84 >"$folder/devices/power/BAT0/capacity"
    echo Discharging >"$folder/devices/power/BAT0/status"
    # 5 h 10 min left: 43 Wh at 8.32 W.
    echo 43000000 >"$folder/devices/power/BAT0/energy_now"
    echo 50000000 >"$folder/devices/power/BAT0/energy_full"
    echo 8322580 >"$folder/devices/power/BAT0/power_now"
    echo 1200 >"$folder/devices/backlight/intel_backlight/max_brightness"
    echo 860 >"$folder/devices/backlight/intel_backlight/brightness"
    echo raw >"$folder/devices/backlight/intel_backlight/type"
    echo blocked >"$folder/rfkill"
    echo 0.62 >"$folder/volume"
    install -m 755 "$stand_ins/nmcli" "$stand_ins/wpctl" "$stand_ins/rfkill" "$stand_ins/busctl" \
        "$stand_ins/pw-dump" "$stand_ins/pw-record" "$stand_ins/pw-play" "$stand_ins/coredumpctl" \
        "$stand_ins/flatpak" "$stand_ins/updatectl" "$stand_ins/pkcon" "$stand_ins/systemd-firstboot" \
        "$stand_ins/useradd" "$stand_ins/chpasswd" "$folder/bin/"
    # The languages glibc offers (the image has them all; the build root none).
    mkdir -p "$folder/i18n/locales"
    printf 'de_DE.UTF-8 UTF-8\nen_GB.UTF-8 UTF-8\nen_US.UTF-8 UTF-8\nfr_FR.UTF-8 UTF-8\nja_JP.UTF-8 UTF-8\n' >"$folder/i18n/SUPPORTED"
    for pair in "de_DE:German locale for Germany" "en_GB:English locale for Britain" "en_US:English locale for the USA" \
        "fr_FR:French locale for France" "ja_JP:Japanese language locale for Japan"; do
        printf 'LC_IDENTIFICATION\ntitle      "%s"\nEND LC_IDENTIFICATION\n' "${pair#*:}" >"$folder/i18n/locales/${pair%%:*}"
    done
    # Updates: the running version, a newer one published with its notes (in the
    # computer's own words), and the update definitions that name where it is.
    mkdir -p "$folder/sysupdate.d" "$folder/updates"
    printf 'NAME="AmityOS"\nID=amityos\nIMAGE_VERSION=0.1.0\n' >"$folder/os-release"
    printf '[Transfer]\nVerify=yes\n\n[Source]\nType=url-file\nPath=file://%s/updates/\n\n[Target]\nPath=auto\n' \
        "$folder" >"$folder/sysupdate.d/12-usr.transfer"
    echo '{"current": "0.1.0", "available": "0.2.0", "installed": null}' >"$folder/updates.json"
    cat >"$folder/updates/amityos_0.2.0.notes.json" <<'EOF'
{"notes": ["Wi-Fi joins hidden networks", "Faster start after an update", "Settings remembers the last page"],
 "size": 380000000, "url": "https://example.invalid/notes/0.2.0"}
EOF
    # Flatpak: three sandboxed applications, what they may reach, and the answers the
    # user gave the desktop portals.
    cat >"$folder/flatpak.json" <<'EOF'
{"apps": [
  {"id": "org.standin.Paint", "name": "Paint", "permissions": {"sockets": ["wayland"], "filesystems": ["xdg-pictures", "~/projects"]}},
  {"id": "org.standin.Call", "name": "Video Call", "permissions": {"sockets": ["wayland", "pulseaudio"], "filesystems": ["xdg-config/call:ro"]}},
  {"id": "org.standin.Maps", "name": "Maps", "permissions": {"sockets": ["wayland"]}}],
 "overrides": {"user": {}, "system": {}},
 "remote": {"name": "flathub", "title": "Flathub", "url": "https://dl.flathub.org/repo/",
  "apps": [{"id": "org.standin.Mosaic", "name": "Mosaic", "summary": "Tile and pattern designer",
    "version": "3.2.0", "download": "96.4 MB", "installed": "240.1 MB",
    "permissions": {"shared": ["network"], "sockets": ["wayland", "pulseaudio"], "filesystems": ["xdg-documents", "~/projects"]},
    "metadata": "[Application]\nname=org.standin.Mosaic\nruntime=org.freedesktop.Platform/x86_64/24.08\n\n[Context]\nshared=network;ipc;\nsockets=wayland;pulseaudio;\nfilesystems=xdg-documents;~/projects;xdg-config/mosaic;\n"},
   {"id": "org.standin.Sprites", "name": "Sprites", "summary": "Pixel sprite and animation editor", "version": "1.4.2", "download": "18.2 MB", "installed": "52.0 MB",
    "permissions": {"sockets": ["wayland"], "filesystems": ["xdg-pictures"]},
    "metadata": "[Application]\nname=org.standin.Sprites\n\n[Context]\nsockets=wayland;\nfilesystems=xdg-pictures;\n"},
   {"id": "org.standin.Tracker", "name": "Tracker", "summary": "Chiptune music tracker", "version": "0.9.1", "download": "9.8 MB", "installed": "24.5 MB",
    "permissions": {"sockets": ["wayland", "pulseaudio"]},
    "metadata": "[Application]\nname=org.standin.Tracker\n\n[Context]\nsockets=wayland;pulseaudio;\n"},
   {"id": "org.standin.Blocks", "name": "Blocks", "summary": "Tile map and level editor for games", "version": "2.0.0", "download": "31.0 MB", "installed": "88.3 MB",
    "permissions": {"sockets": ["wayland"], "filesystems": ["~/projects"]},
    "metadata": "[Application]\nname=org.standin.Blocks\n\n[Context]\nsockets=wayland;\nfilesystems=~/projects;\n"}]},
 "store": [
  {"table": "devices", "object": "camera", "app": "org.standin.Call", "permissions": "yes"},
  {"table": "devices", "object": "camera", "app": "org.standin.Paint", "permissions": "no"},
  {"table": "location", "object": "location", "app": "org.standin.Maps", "permissions": "EXACT,1763700000"}]}
EOF
    # PackageKit: the toolchains' packages, which are installed, and one update.
    cat >"$folder/pkcon.json" <<'EOF'
{"installed": {"rustc": "1.83.0-1", "cargo": "1.83.0-1", "python3": "3.12.3-1", "python3-pip": "24.0-4", "python3-venv": "3.12.3-1", "git": "1:2.45.2-1", "git-lfs": "3.5.1-1"},
 "available": {"rust-analyzer": "1.83.0-1", "nodejs": "20.18.1-1", "npm": "9.2.0-1"},
 "updates": {"python3": "3.12.8-1"}}
EOF
    # The sound server: two outputs (the second the default, whose volume is the file
    # above), a microphone, two applications playing sound, and how loud each device is.
    cat >"$folder/sound.json" <<'EOF'
{"default_sink": 41, "default_source": 50,
 "sinks": [{"id": 40, "name": "alsa_output.hdmi-stereo", "description": "HDMI Audio", "volume": 1.0},
           {"id": 41, "name": "alsa_output.analog-stereo", "description": "Built-in Speakers"}],
 "sources": [{"id": 50, "name": "alsa_input.analog-stereo", "description": "Built-in Microphone", "volume": 0.78}],
 "streams": [{"id": 70, "app": "Radio", "binary": "radio", "volume": 0.8},
             {"id": 71, "app": "Video Call", "icon": "camera-web", "binary": "call", "volume": 0.65},
             {"id": 72, "app": "Build Watcher", "binary": "watcher", "volume": 0.2}],
 "levels": {"alsa_output.analog-stereo": 0.1, "alsa_input.analog-stereo": 0.003}}
EOF
    cat >"$folder/nmcli.json" <<'EOF'
{"device": "wlan0", "enabled": true, "connected": "Harbour 5G", "address": "192.168.0.18",
 "kept": ["Harbour 5G", "Lighthouse", "Station Cafe"], "autoconnect": {"Station Cafe": false},
 "secrets": {"Harbour 5G": "harbour lights 9", "Lighthouse": "keeper of the light"},
 "networks": [
  {"ssid": "Harbour 5G", "signal": 86, "security": "WPA2", "frequency": 5180, "rate": 866, "password": "harbour lights 9"},
  {"ssid": "Harbour Guest", "signal": 74, "security": "WPA2", "frequency": 2437, "rate": 130, "password": "welcome aboard"},
  {"ssid": "Print Room", "signal": 61, "security": "WPA2 WPA3", "frequency": 5220, "rate": 540, "password": "toner and paper"},
  {"ssid": "Corner Cafe", "signal": 48, "security": "", "frequency": 2412, "rate": 54},
  {"ssid": "Lab 6", "signal": 33, "security": "WPA3", "frequency": 5745, "rate": 270, "password": "six by nine is 42"},
  {"ssid": "Back Room", "signal": 40, "security": "WPA2", "frequency": 2462, "rate": 130, "password": "quiet please", "hidden": true}
 ]}
EOF
}

on_stand_in_computer() {
    local folder=$1; shift
    PATH="$folder/bin:$PATH" AMITY_STANDIN_NMCLI="$folder/nmcli.json" AMITY_STANDIN_VOLUME="$folder/volume" \
        AMITY_STANDIN_RFKILL="$folder/rfkill" AMITY_STANDIN_COREDUMP="$folder/coredump" \
        AMITY_SYSUPDATE_DIR="$folder/sysupdate.d" AMITY_OS_RELEASE="$folder/os-release" \
        AMITY_STANDIN_BACKLIGHT="$folder/devices/backlight/intel_backlight/brightness" \
        AMITY_SETUP_I18N="$folder/i18n" \
        exec python3 "$stand_ins/devices.py" "$folder/devices" -- "$@"
}

# stand_in_appstream HOME: the AppStream data of the stand-in's remote, where Flatpak keeps
# it for the user: the offered application's publisher, that the remote verified it, and
# its icon (a plain picture made here).
stand_in_appstream() {
    local active=$1/.local/share/flatpak/appstream/flathub/x86_64/active
    mkdir -p "$active/icons/128x128"
    cat <<'EOF' | gzip -c >"$active/appstream.xml.gz"
<?xml version="1.0" encoding="UTF-8"?>
<components version="0.8" origin="flathub">
  <component type="desktop-application">
    <id>org.standin.Mosaic</id>
    <name>Mosaic</name>
    <summary>Tile and pattern designer</summary>
    <developer_name>Stand-in Works</developer_name>
    <custom><value key="flathub::verification::verified">true</value></custom>
    <categories><category>Graphics</category><category>2DGraphics</category></categories>
  </component>
  <component type="desktop-application">
    <id>org.standin.Sprites</id>
    <name>Sprites</name>
    <summary>Pixel sprite and animation editor</summary>
    <developer_name>Stand-in Works</developer_name>
    <categories><category>Development</category><category>Graphics</category></categories>
    <keywords><keyword>game</keyword><keyword>pixel art</keyword></keywords>
  </component>
  <component type="desktop-application">
    <id>org.standin.Tracker</id>
    <name>Tracker</name>
    <summary>Chiptune music tracker</summary>
    <developer_name>Stand-in Works</developer_name>
    <categories><category>AudioVideo</category><category>Development</category><category>Game</category></categories>
  </component>
  <component type="desktop-application">
    <id>org.standin.Blocks</id>
    <name>Blocks</name>
    <summary>Tile map and level editor for games</summary>
    <developer_name>Stand-in Works</developer_name>
    <categories><category>Development</category></categories>
    <keywords><keyword>game</keyword><keyword>level</keyword></keywords>
  </component>
</components>
EOF
    python3 - "$active/icons/128x128" <<'PY'
import os, struct, sys, zlib
size = 128
def picture(name, colour):
    rows = []
    for y in range(size):
        row = bytearray([0])
        for x in range(size):
            inside = colour(x, y)
            row += bytes(inside + (255,) if inside else (0, 0, 0, 0))
        rows.append(bytes(row))
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data) & 0xffffffff)
    png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', size, size, 8, 6, 0, 0, 0))
    png += chunk(b'IDAT', zlib.compress(b''.join(rows))) + chunk(b'IEND', b'')
    open(os.path.join(sys.argv[1], name + '.png'), 'wb').write(png)
# Mosaic: a chequer; Sprites: a pixel heart; Tracker: bars; Blocks: stacked tiles.
picture('org.standin.Mosaic', lambda x, y: (0x4A, 0x1D, 0x5E) if (x // 32 + y // 32) % 2 else (0xF0, 0xAB, 0xFC))
heart = ['..XX.XX..', '.XXXXXXX.', '.XXXXXXX.', '..XXXXX..', '...XXX...', '....X....']
picture('org.standin.Sprites', lambda x, y: (0xF4, 0x72, 0xB6) if 16 <= y < 112 and 8 <= x < 120 and heart[(y - 16) // 16][(x - 8) * 9 // 112] == 'X' else None)
picture('org.standin.Tracker', lambda x, y: (0x5E, 0xEA, 0xD4) if (x // 16) % 2 == 0 and y >= 128 - (20 + (x // 16) * 13 % 90) else None)
picture('org.standin.Blocks', lambda x, y: (0x93, 0xC5, 0xFD) if (x % 40 < 34 and y % 40 < 34 and (y // 40) >= (2 - x // 43)) else None)
PY
}
