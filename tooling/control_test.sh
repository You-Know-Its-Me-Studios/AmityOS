#!/bin/bash
# Functional checks of the control centre and the notification centre (design screenshot
# 09) and of applications' notifications (01) on the headless compositor, on the stand-in
# computer of tooling/stand-ins/computer.sh. The session gets a bus of its own
# (dbus-daemon), to which notifications are sent with notify-send as an application
# sends them. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/control_test.sh
#
# Places are the reference's: the screen is 1440 x 900 with the taskbar at the bottom.
# Whether the real nmcli, rfkill, wpctl and the login manager answer as the stand-ins do
# is not tested here.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] || { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    command -v dbus-daemon >/dev/null && command -v notify-send >/dev/null ||
        { echo "NOT RUN: the build root has no dbus-daemon or notify-send"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-controltest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer marks=$runtime/marks status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share" "$marks"
    stand_in_computer "$computer"
    printf '#!/bin/sh\necho "$*" >"%s/settings"\n' "$marks" >"$computer/bin/amity-settings"
    chmod +x "$computer/bin/amity-settings"

    # The session's bus.
    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >"$runtime/bus.log" 2>&1 &
    local bus=$!
    export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"
    for _ in $(seq 1 50); do [ -S "$runtime/bus" ] && break; sleep 0.1; done

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    on_stand_in_computer "$computer" env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME \
        -u XDG_SESSION_ID HOME="$home" USER=tester XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of what the shell shows
    # (`control`, `notifications`, `toasts`, `power`, ...), of the compositor's state
    # (`comp`) and of what the stand-ins were asked (`asked(name)`: the lines of their
    # logs) and keep (`volume`, `bluetooth`, `brightness`): 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/shell.json" "$runtime/debug.sock" "$1" "${WAIT:-10}" "$computer" <<'PY'
import json, os, socket, sys, time
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 5)
computer = sys.argv[5]

def compositor():
    try:
        client = socket.socket(socket.AF_UNIX)
        client.settimeout(3)
        client.connect(sock)
        client.sendall(b'GET /state HTTP/1.0\r\n\r\n')
        data = b''
        while True:
            part = client.recv(65536)
            if not part:
                break
            data += part
        return json.loads(data.split(b'\r\n\r\n', 1)[1])
    except Exception:
        return {}

def text(name):
    try:
        return open(os.path.join(computer, name), encoding='utf-8').read().strip()
    except OSError:
        return ''

def asked(name):
    return text(name + '.log').splitlines()

last = None
for _ in range(tries):
    try:
        try:
            state = json.load(open(path))
        except FileNotFoundError:
            state = {}
        names = dict(state, comp=compositor(), asked=asked, volume=text('volume'), bluetooth=text('rfkill'),
                     brightness=text('devices/backlight/intel_backlight/brightness'))
        last = {key: state.get(key) for key in ('control', 'notifications', 'toasts', 'serving')}
        if eval(expression, {}, names):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:1200])
sys.exit(1)
PY
    }
    key() { request "/key?$1" >/dev/null; }
    click() { request "/click?$1,$2" >/dev/null; }
    opened() {
        shows 'control is not None and comp["keyboard_focus"] == "layer:amity-control"' >/dev/null
        sleep 0.4
    }
    closed() {
        shows 'control is None and "amity-control" not in str(comp.get("outputs"))' >/dev/null
        sleep 0.3
    }

    WAIT=90 check "the shell starts, and serves the session's notifications" \
        shows '"amity-taskbar" in str(comp.get("outputs")) and serving'
    sleep 1

    # --- an application's notification
    notify-send -a "Backup" "Backup finished" "website · 312 files" &
    check "an application's notification is shown, and kept for the notification centre" \
        shows 'toasts == ["Backup finished"] and notifications == ["Backup finished"]'

    # --- the control centre opens with Super+A and reads the computer
    key super+a
    check "Super+A opens the control centre, with the keyboard" \
        shows 'control and comp["keyboard_focus"] == "layer:amity-control"'
    opened
    check "it shows the Wi-Fi, Bluetooth, the brightness and the battery as the system has them" \
        shows 'control["wifi"] == {"enabled": True, "connected": "Harbour 5G"} and control["bluetooth"] is False and control["brightness"] == 860 and control["battery"] == "84% · 5h 10m left"'
    WAIT=8 check "and how busy the processor is and how much memory is used" \
        shows 'control["cpu"] is not None and 0 <= control["cpu"] <= 1 and 0 < control["memory"] <= 1'

    # --- the tiles
    click 1119 476
    check "the Bluetooth tile turns Bluetooth on" shows 'bluetooth == "unblocked" and control["bluetooth"] is True'
    click 1119 406
    check "the Wi-Fi tile turns Wi-Fi off" \
        shows 'control["wifi"]["enabled"] is False and any(line == "radio wifi off" for line in asked("nmcli"))'
    click 1119 406
    check "and on again" shows 'control["wifi"]["enabled"] is True'
    click 1313 476
    check "the Focus tile starts the focus timer and says when it ends" \
        shows 'control["focus_until"] is not None and len(control["focus_until"]) == 5'
    notify-send -a "Mail" "New message" "from the harbour office" &
    sleep 1.5
    check "an application's notification is kept back while the timer runs, and kept for the centre" \
        shows 'notifications[0] == "New message" and "New message" not in (toasts or []) and kept_back == 1'
    click 1313 476
    check "and stops it, when the kept notification is shown" \
        shows 'control["focus_until"] is None and "New message" in toasts'

    # --- the sliders
    click $((1071 + 320 * 3 / 10)) 613
    check "a press on the brightness slider sets the screen's brightness through the login manager" \
        shows 'any("SetBrightness ssu backlight intel_backlight" in line for line in asked("busctl")) and int(brightness) < 500'
    click $((1071 + 320 * 4 / 10)) 643
    check "a press on the volume slider sets the volume" \
        shows 'any(line.startswith("set-volume @DEFAULT_AUDIO_SINK@ 0.4") for line in asked("wpctl")) and volume.startswith("0.4")'
    click 1050 643
    check "the loudspeaker mutes it" shows 'volume.endswith("[MUTED]")'

    # --- the bottom row
    click 1298 770
    check "Settings starts Settings and closes the control centre" \
        shows 'control is None and open("'"$marks"'/settings").read().strip() == ""'
    closed
    key super+a
    opened
    click 1386 770
    check "the power symbol opens the power dialog in its place" shows 'control is None and power is not None'
    key Escape
    shows 'power is None' >/dev/null
    sleep 0.5

    # --- the notification centre
    key super+a
    opened
    check "the notification centre lists the kept notifications, the newest first" \
        shows 'notifications == ["New message", "Backup finished"]'
    # "Clear all" stands at the right of the column's heading, above its cards.
    local heading_y; heading_y=$((807 - 66 - 10 - 66 - 11 - 15))
    click 970 $heading_y
    check "\"Clear all\" takes them all away" shows 'notifications == [] and toasts == []'

    # --- an application's action goes back to it
    ( notify-send -a "Updates" -A "install=Install now" -A "later=Later" --wait "Updates ready" "2 packages" >"$runtime/invoked" 2>&1 ) &
    check "an application's notification shows its actions" shows '"Updates ready" in notifications'
    sleep 0.5
    # Its card is the column's only one, nearest the taskbar; its first button under its text.
    click 701 $((807 - 106 + 15 + 37 + 10 + 15))
    check "a press on an action tells the application which, and the notification goes" \
        shows 'notifications == [] and open("'"$runtime"'/invoked").read().strip() == "install"'

    # --- closing
    click 200 300
    check "a press beside the control centre closes it" shows 'control is None'
    closed
    key super+a
    opened
    key Escape
    check "so does Escape" shows 'control is None'
    closed
    key super+a
    opened
    key super+a
    check "and Super+A again" shows 'control is None'

    kill "$compositor" 2>/dev/null
    wait "$compositor" 2>/dev/null
    kill "$bus" 2>/dev/null
    if [ "$status" != 0 ]; then
        echo "--- compositor log"; grep -v "^$" "$runtime/comp.log" | grep -iv "egl\|gl ext" | tail -n 8
    fi
    rm -rf "$runtime"
    return "$status"
}
main "$@"; exit
