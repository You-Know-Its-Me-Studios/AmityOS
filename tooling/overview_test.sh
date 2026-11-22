#!/bin/bash
# Functional checks of the workspace overview and the snap layouts (design screenshot 10)
# on the headless compositor: Super+Tab opens the overview with the visible workspace's
# windows, which the compositor draws small where the shell says; the keyboard moves the
# choice and Enter brings the chosen window forward; a press on another workspace's card
# shows it; the snap layouts open for a window, and a press on a zone puts the window
# there; "Let Amity arrange this workspace" asks Amity, whose stand-in answers in a
# notification; Super+Z opens the layouts for the window with the keyboard. Runs inside
# the build root:
#
#   tooling/dev.sh run bash tooling/overview_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] ||
        { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    command -v foot >/dev/null || { echo "NOT RUN: the build root has no foot"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-overviewtest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share"

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=tester PATH="$bin:$PATH" XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    click() { request "/click?$1,$2${3:+,$3}" >/dev/null; }
    pointer() { request "/pointer?$1,$2" >/dev/null; }
    key() { request "/key?$1" >/dev/null; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of the shell (`shell`,
    # `overview`, `snap`), of the compositor (`comp`, `window(app_id)`) and of the catalogue
    # of workspaces (`catalog`): 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/debug.sock" "$1" "${WAIT:-10}" "$runtime" "$home" <<'PY'
import json, os, socket, sys, time
sock, expression = sys.argv[1:3]
tries = int(float(sys.argv[3]) * 5)
runtime, home = sys.argv[4:6]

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
        comp = compositor()
        shell = load(os.path.join(runtime, 'shell.json'), {})
        def window(app):
            return next((w for w in comp.get('windows', []) if w.get('app_id') == app), None)
        names = dict(comp=comp, shell=shell, window=window, overview=shell.get('overview'), snap=shell.get('snap'),
                     catalog=load(os.path.join(home, '.local/share/amityos/spaces/spaces.json'), {}))
        last = {'overview': shell.get('overview'), 'snap': shell.get('snap'), 'drawn': comp.get('overview'),
                'focus': comp.get('keyboard_focus'), 'active': comp.get('active_window'),
                'toasts': shell.get('toasts'),
                'windows': [(w.get('id'), w.get('app_id'), w.get('space'), w.get('tiling'), w.get('geometry')) for w in comp.get('windows', [])]}
        if eval(expression, {}, names):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:1800])
sys.exit(1)
PY
    }

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    local socket; socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
    run_window() {  # run_window APP_ID: a terminal window with that app id
        env -u DISPLAY HOME="$home" XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY="$socket" \
            foot --app-id="$1" sleep 600 >/dev/null 2>&1 &
    }
    run_window org.test.One
    shows 'window("org.test.One") is not None and window("org.test.One")["has_content"]' >/dev/null
    run_window org.test.Two
    check "two windows open" shows 'window("org.test.Two") is not None and window("org.test.Two")["has_content"] and comp["active_window"] == window("org.test.Two")["id"]'

    # --- the overview
    key super+Tab
    check "Super+Tab opens the overview over the screen, with the keyboard" \
        shows 'overview is not None and "amity-overview" in str(comp.get("outputs")) and comp["keyboard_focus"] == "layer:amity-overview"'
    check "it shows the visible workspace's two windows, the one with the keyboard chosen" \
        shows 'sorted(w["title"] != "" and w["id"] for w in overview["windows"]) == sorted([window("org.test.One")["id"], window("org.test.Two")["id"]]) and overview["selected"] == window("org.test.Two")["id"]'
    check "the compositor draws each window small where the shell says, and none where it is" \
        shows '[(t["id"], t["x"], t["y"], t["width"], t["height"]) for t in comp["overview"][:2]] == [(w["id"], *[round(v) for v in w["bounds"]]) for w in overview["windows"]] and len(comp["overview"]) == 4'
    check "the workspaces' cards: Personal, visible, and the card for a new one" \
        shows '[c["title"] for c in overview["cards"]] == ["Personal"] and overview["cards"][0]["visible"] and overview["cards"][0]["windows"] == 2 and overview["new"][2] == 112'
    key Right
    check "an arrow moves the choice" shows 'overview["selected"] == window("org.test.One")["id"]'
    key Return
    check "Enter brings the chosen window forward and closes the overview" \
        shows 'overview is None and comp["overview"] == [] and comp["active_window"] == window("org.test.One")["id"] and "amity-overview" not in str(comp.get("outputs"))'

    # --- the snap layouts, from the overview
    key super+Tab
    shows 'overview is not None and comp["keyboard_focus"] == "layer:amity-overview"' >/dev/null
    sleep 0.5
    local at; at=$(python3 - "$runtime/shell.json" <<'PY'
import json, sys
overview = json.load(open(sys.argv[1]))['overview']
two = next(w for w in overview['windows'] if w['id'] != overview['selected'])
x, y, w, h = two['bounds']
print(int(x + w / 2), int(y + 20), two['id'])
PY
)
    read -r sx sy other <<<"$at"
    click "$sx" "$sy" right
    check "a secondary press on a window in the overview opens the snap layouts at the pointer" \
        shows "snap is not None and snap['window'] == $other and snap['at'] == [$sx, $sy] and 'amity-snap' in str(comp.get('outputs'))"
    # The zone on the right of "two thirds and a third": the second tile of the first row.
    local zx=$((sx + 15 + 74 + 8 + 6 + 42 + 4 + 9)) zy=$((sy + 40 + 26))
    pointer "$zx" "$zy"
    check "the zone under the pointer is lit" shows 'snap is not None and snap["hovered"] == [1, 1]'
    click "$zx" "$zy"
    check "a press on it puts the window into that zone: the right third of the work area" \
        shows "snap is None and next(w for w in comp['windows'] if w['id'] == $other)['tiling'] == 'zone 1 1' and next(w for w in comp['windows'] if w['id'] == $other)['geometry'][0] == 960"
    check "the overview stays open and shows the window's new shape" \
        shows "overview is not None and abs(next(w for w in overview['windows'] if w['id'] == $other)['bounds'][2] / next(w for w in overview['windows'] if w['id'] == $other)['bounds'][3] - 480 / (900 - 76)) < 0.08"

    # --- Amity is asked to arrange the workspace
    click "$sx" "$sy" right
    shows 'snap is not None' >/dev/null
    sleep 0.5
    click $((sx + 134)) $((sy + 180))
    check "\"Let Amity arrange this workspace\" asks Amity; its stand-in's answer is a notification" \
        shows 'snap is None and "Amity" in shell.get("toasts", [])'
    # The overview has the keyboard again once the layouts' surface is gone.
    shows 'comp["keyboard_focus"] == "layer:amity-overview"' >/dev/null
    key Escape
    check "Escape closes the overview" shows 'overview is None and comp["overview"] == []'

    # --- Super+Z for the window with the keyboard
    key super+z
    check "Super+Z opens the snap layouts beside the window with the keyboard" \
        shows 'snap is not None and snap["window"] == comp["active_window"] and comp["keyboard_focus"] == "layer:amity-snap"'
    key Escape
    check "Escape closes them" shows 'snap is None'

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
