#!/bin/bash
# Functional checks of Settings > Sound (design screenshot 32) on the headless compositor,
# on the stand-in computer of tooling/stand-ins/computer.sh, whose sound server is the
# stand-ins `pw-dump`, `wpctl`, `pw-record` and `pw-play`: the page is pressed at through
# the compositor's test input, and what it shows (the file AMITY_SETTINGS_STATE_FILE
# names), what the stand-ins were asked and what is kept in the settings are read back.
# Also the shell's alert sound for something that failed. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/sound_test.sh
#
# The window stands where the reference has it (120,40 on a screen of 1440 x 900), so
# places are the reference's. Whether a real PipeWire answers as the stand-ins do is not
# tested here.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-settings" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-settings first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-soundtest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer status=0
    local sounds=$runtime/share/sounds/freedesktop/stereo
    mkdir -p "$home" "$runtime/config" "$sounds"
    stand_in_computer "$computer"
    # The sound theme: three alerts, and one sound that is not an alert.
    for name in bell complete message desktop-login; do echo sound >"$sounds/$name.oga"; done

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    on_stand_in_computer "$computer" env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME \
        -u XDG_SESSION_ID HOME="$home" USER=tester XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=120,40 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of what the page shows
    # (`page`), of the compositor's state (`comp`), of what the stand-ins were asked
    # (`asked(name)`), of the stand-in sound server (`server`, `volume`), of the settings
    # (`stored`), of the shell (`shell`) and of the running programs (`running(name)`):
    # 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/settings.json" "$runtime/debug.sock" "$1" "${WAIT:-10}" "$computer" \
            "$runtime/config/sound.json" "$runtime/shell.json" <<'PY'
import json, os, socket, sys, time
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 5)
computer, settings_file, shell_file = sys.argv[5:8]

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

def read(name, default=None):
    try:
        return open(name, encoding='utf-8').read()
    except OSError:
        return default

def asked(name):
    return (read(os.path.join(computer, name + '.log')) or '').splitlines()

def running(name):
    """How many programs run with `name` in their command line, this one left out."""
    found = 0
    for pid in os.listdir('/proc'):
        if pid.isdigit() and int(pid) != os.getpid():
            command = read(f'/proc/{pid}/cmdline', '') or ''
            found += name in command.replace('\0', ' ')
    return found

last = None
for _ in range(tries):
    try:
        try:
            state = json.load(open(path))
        except FileNotFoundError:
            state = {}
        page = state.get('sound') or {}
        stored = json.loads(read(settings_file) or 'null')
        shell = json.loads(read(shell_file) or '{}')
        names = dict(page=page, comp=compositor(), asked=asked, stored=stored, shell=shell, running=running,
                     server=json.load(open(os.path.join(computer, 'sound.json'))),
                     volume=(read(os.path.join(computer, 'volume')) or '').strip())
        last = page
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

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    local socket; socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
    on_stand_in_computer "$computer" env -u DISPLAY HOME="$home" USER=tester XDG_RUNTIME_DIR="$runtime" \
        WAYLAND_DISPLAY="$socket" AMITY_CONFIG_DIR="$runtime/config" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        XDG_DATA_DIRS="$runtime/share" AMITY_SETTINGS_STATE_FILE="$runtime/settings.json" \
        "$bin/amity-settings" --page sound >"$runtime/settings.log" 2>&1 &
    WAIT=60 check "Settings opens on Sound" \
        shows 'comp["windows"] and comp["windows"][0]["has_content"] and page.get("output")'
    sleep 1

    # --- what the page reads
    check "it shows the default output and input with their volumes, as the sound server has them" \
        shows 'page["output"] == {"name": "Built-in Speakers", "volume": 62, "muted": False} and page["input"] == {"name": "Built-in Microphone", "volume": 78, "muted": False}'
    check "and the applications playing sound, with theirs" \
        shows 'page["apps"] == [{"name": "Radio", "volume": 80}, {"name": "Video Call", "volume": 65}, {"name": "Build Watcher", "volume": 20}]'
    check "the meters show how loud the output and the input are now" shows 'page["levels"] == [7, 2]'
    check "while the page is shown, the two devices are measured" \
        shows 'running("amity-settings-meter") == 2 and any("alsa_output.analog-stereo" in line for line in asked("pw-record"))'
    check "the alert sounds are the sound theme's alerts" \
        shows 'page["alerts"] == ["Bell", "Complete", "Message"] and page["alert"] == "Bell" and page["voice"] is False'

    # --- volumes
    click 592 250
    check "a press on the output's slider sets its volume" \
        shows 'volume.startswith("0.4") and page["output"]["volume"] == 40'
    click 944 390
    check "a press on an application's bar sets its volume" \
        shows 'any(line.startswith("set-volume 70 0.5") for line in asked("wpctl")) and page["apps"][0]["volume"] == 50'
    sleep 3.5
    check "and the reading after it keeps it" shows 'page["apps"][0]["volume"] == 50 and page["output"]["volume"] == 40'

    # --- the default output
    click 740 210
    sleep 0.8
    click 740 250
    check "choosing another output makes it the default" \
        shows 'server["default_sink"] == 40 and page["output"]["name"] == "HDMI Audio" and page["output"]["volume"] == 100'
    check "and its meter measures it" \
        shows 'any("alsa_output.hdmi-stereo" in line for line in asked("pw-record")) and page["levels"][0] == 0'

    # --- alerts and Amity's voice
    # The play button stands left of the dropdown, which is as wide as "Bell".
    click 1156 575
    check "the play button plays the alert sound" shows 'any(line.endswith("/bell.oga") for line in asked("pw-play"))'
    click 1236 635
    check "the voice switch is kept in the settings" shows 'page["voice"] is True and stored["amity_voice"] is True'

    # --- leaving the page stops the meters
    click 230 230
    check "the meters stop when the page is left" shows 'running("amity-settings-meter") == 0'

    # --- the shell plays the alert sound when something fails
    request "/click?60,500,right" >/dev/null
    shows 'shell.get("menu") is not None' >/dev/null
    sleep 0.4
    click 150 549
    check "the shell plays the alert sound when something fails" \
        shows 'shell.get("toasts") and len([line for line in asked("pw-play") if line.endswith("/bell.oga")]) == 2'

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}
main "$@"
