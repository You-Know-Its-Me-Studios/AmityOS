#!/bin/bash
# The computer that tests and captures give the shell, in place of the build machine's
# hardware: it has a Wi-Fi device that is connected, a battery and a sound server, and
# NetworkManager knows a neighbourhood of networks. Meant to be sourced.
#
#   stand_in_computer FOLDER     makes FOLDER/devices (the kernel's lists), FOLDER/bin
#                                (`nmcli` and `wpctl`), FOLDER/nmcli.json (the networks)
#                                and FOLDER/volume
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
        "$folder/devices/power/BAT0" "$folder/bin"
    echo up >"$folder/devices/net/wlan0/operstate"
    echo 1 >"$folder/devices/net/wlan0/carrier"
    echo Battery >"$folder/devices/power/BAT0/type"
    echo 84 >"$folder/devices/power/BAT0/capacity"
    echo Discharging >"$folder/devices/power/BAT0/status"
    echo 0.62 >"$folder/volume"
    install -m 755 "$stand_ins/nmcli" "$stand_ins/wpctl" "$folder/bin/"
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
        exec python3 "$stand_ins/devices.py" "$folder/devices" -- "$@"
}
