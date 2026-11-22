#!/bin/bash
# Functional checks of Settings > Privacy & permissions (design screenshot 34) on the
# headless compositor, on the stand-in computer of tooling/stand-ins/computer.sh, whose
# Flatpak is a stand-in with sandboxed applications of its own: what the page shows (the
# file AMITY_SETTINGS_STATE_FILE names), what the stand-in `flatpak` was asked and what is
# kept in the settings and the state folder are read back. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/privacy_test.sh
#
# The window stands where the reference has it (120,40 on a screen of 1440 x 900). Where
# a row stands depends on how many applications are listed above it: the places are
# worked out from what the page shows (`at`). Whether a real Flatpak answers as the
# stand-in does is not tested here.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-settings" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-settings first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-privacytest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share" "$runtime/state"
    stand_in_computer "$computer"
    # What Amity keeps on this computer: a waiting request and the activity log.
    echo '{"requests": [{"text": "sort the sketches"}]}' >"$runtime/state/amity-queue.json"
    echo '2026-11-22 06:40 UTC  to the stand-in for Amity Cloud: a request of 17 characters; answered' \
        >"$runtime/state/amity-activity.log"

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
    # (`page`), of the compositor's state (`comp`), of what the stand-in `flatpak` was
    # asked (`asked`), of Amity's settings (`amity`) and of the state folder (`kept(name)`:
    # whether a file is there): 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/settings.json" "$runtime/debug.sock" "$1" "${WAIT:-10}" "$computer" "$runtime" <<'PY'
import json, os, socket, sys, time
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 5)
computer, runtime = sys.argv[5:7]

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

def load(name, default):
    try:
        return json.load(open(name))
    except (OSError, ValueError):
        return default

last = None
for _ in range(tries):
    try:
        page = load(path, {}).get('privacy') or {}
        asked = open(os.path.join(computer, 'flatpak.log')).read().splitlines() if os.path.exists(os.path.join(computer, 'flatpak.log')) else []
        names = dict(page=page, comp=compositor(), asked=asked, amity=load(os.path.join(runtime, 'config', 'amity.json'), {}),
                     kept=lambda name: os.path.exists(os.path.join(runtime, 'state', name)))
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
    click() { request "/click?$1,$2" >/dev/null; }
    # at KIND [N]: the middle of a permission's row, or of its Nth application's row, as
    # the page has them now (rows 48 high, Files & folders 62 with its applications, the
    # list of a row's applications 6 + 42 each + 10, a line of 1 between).
    at() {
        python3 - "$runtime/settings.json" "$1" "${2:-}" <<'PY'
import json, sys
page = json.load(open(sys.argv[1]))['privacy']
kind, nth = sys.argv[2], sys.argv[3]
y = 203
for name in ('files', 'camera', 'microphone', 'screen', 'location'):
    permission = page[name]
    height = 62 if name == 'files' and permission['holders'] else 48
    if name == kind and nth == '':
        print(int(y + height / 2)); sys.exit(0)
    y += height + 1
    if permission['open'] and permission['holders']:
        if name == kind:
            print(int(y + 6 + 42 * int(nth) + 21)); sys.exit(0)
        y += 6 + 42 * len(permission['holders']) + 10 + 1
sys.exit(1)
PY
    }

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    local socket; socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
    on_stand_in_computer "$computer" env -u DISPLAY HOME="$home" USER=tester XDG_RUNTIME_DIR="$runtime" \
        WAYLAND_DISPLAY="$socket" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_CLOUD_STAND_IN="file:$runtime/link" AMITY_SETTINGS_STATE_FILE="$runtime/settings.json" \
        "$bin/amity-settings" --page privacy >"$runtime/settings.log" 2>&1 &
    WAIT=60 check "Settings opens on Privacy & permissions and reads the sandboxed applications" \
        shows 'comp["windows"] and comp["windows"][0]["has_content"] and page.get("read")'
    sleep 1

    # --- what it reads
    check "files and folders: Amity's workspace and what each application's sandbox reaches" \
        shows 'page["files"]["value"] == "2 apps" and page["files"]["holders"] == ["Amity · active workspace only", "Paint · ~/Pictures", "Paint · ~/projects"] and page["files"]["open"]'
    check "the camera and the location are what the user let the portals give, the microphone the sound socket" \
        shows 'page["camera"]["value"] == "Video Call" and page["microphone"]["value"] == "Video Call" and page["location"]["value"] == "Maps" and page["screen"]["value"] == "No apps"'
    check "Amity's data settings are as stored" shows 'page["history"] == "30 days" and page["improve"] is False'

    # --- taking permissions back
    click 801 "$(at files 2)"
    check "a switch takes a folder back from an application's sandbox" \
        shows '"override --user --nofilesystem=~/projects org.standin.Paint" in asked and page["files"]["holders"] == ["Amity · active workspace only", "Paint · ~/Pictures"]'
    click 801 "$(at files 0)"
    check "and Amity's switch takes the workspace back from Amity" \
        shows 'amity.get("files") == "never" and page["files"]["holders"] == ["Paint · ~/Pictures"]'
    click 600 "$(at camera)"
    check "a press on a permission lists its applications" shows 'page["camera"]["open"] and page["camera"]["holders"] == ["Video Call"]'
    click 801 "$(at camera 0)"
    check "and a switch there removes the portal's answer" \
        shows '"permission-remove devices camera org.standin.Call" in asked and page["camera"]["value"] == "No apps"'
    click 600 "$(at microphone)"; sleep 0.5
    click 801 "$(at microphone 0)"
    check "the microphone is taken back by taking the sound socket" \
        shows '"override --user --nosocket=pulseaudio org.standin.Call" in asked and page["microphone"]["value"] == "No apps"'
    click 600 "$(at location)"; sleep 0.5
    click 801 "$(at location 0)"
    check "and the location by removing its answer: it is off" \
        shows '"permission-remove location location org.standin.Maps" in asked and page["location"]["value"] == "Off"'

    # --- Amity's data
    click 1211 419; sleep 0.8; click 1211 529
    check "the conversation history's length is kept" shows 'amity.get("history_days") == 90 and page["history"] == "90 days"'
    click 1236 491
    check "the switch for improving Amity is kept" shows 'amity.get("improve_amity") is True and page["improve"] is True'
    click 1204 563
    check "\"Delete history\" asks a second time" shows 'page["deleting"] is True and kept("amity-activity.log")'
    click 1204 563
    check "and then deletes what Amity keeps on this computer: the waiting requests and the activity log" \
        shows 'not kept("amity-activity.log") and not kept("amity-queue.json") and "deleted" in (page["notice"] or "")'
    click 948 344
    check "the activity log says when nothing has been sent" shows 'page["notice"] == "Nothing has been sent to Amity yet."'

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}
main "$@"
