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
        "$stand_ins/flatpak" "$stand_ins/updatectl" "$folder/bin/"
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
 "store": [
  {"table": "devices", "object": "camera", "app": "org.standin.Call", "permissions": "yes"},
  {"table": "devices", "object": "camera", "app": "org.standin.Paint", "permissions": "no"},
  {"table": "location", "object": "location", "app": "org.standin.Maps", "permissions": "EXACT,1763700000"}]}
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
        exec python3 "$stand_ins/devices.py" "$folder/devices" -- "$@"
}
