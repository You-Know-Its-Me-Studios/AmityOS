#!/bin/bash
# Functional checks of the capture tool (design screenshot 26) on the headless compositor:
# Super+Shift+S opens it with a region; a region is drawn with the pointer and captured
# into ~/Pictures at its size, and the card of the capture is shown; the whole screen and a
# window are captured; the timer waits; another folder is chosen; Copy puts the picture on
# the clipboard; Amity is asked about it; a region is recorded into a video. Runs inside
# the build root:
#
#   tooling/dev.sh run bash tooling/capture_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] ||
        { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    command -v foot >/dev/null || { echo "NOT RUN: the build root has no foot"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-capturetest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share"

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=tester PATH="$bin:$PATH" XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=200,150 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    click() { request "/click?$1,$2" >/dev/null; sleep 0.3; }
    pointer() { request "/pointer?$1,$2" >/dev/null; sleep 0.15; }
    key() { request "/key?$1" >/dev/null; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of the shell (`shell`,
    # `tool`, `card`), of the compositor (`comp`, `window(app_id)`), of the files in a
    # folder of the home (`files(folder)`) and of a picture's size (`size(path)`): 10
    # seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/debug.sock" "$1" "${WAIT:-10}" "$runtime" "$home" <<'PY'
import json, os, socket, struct, sys, time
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

def files(folder):
    path = os.path.join(home, folder)
    return sorted(os.listdir(path)) if os.path.isdir(path) else []

def size(path):
    # The width and height of a PNG picture, from its header.
    with open(path if os.path.isabs(path) else os.path.join(home, path), 'rb') as f:
        head = f.read(24)
    return struct.unpack('>II', head[16:24]) if head[:8] == b'\x89PNG\r\n\x1a\n' else None

last = None
for _ in range(tries):
    try:
        comp = compositor()
        shell = load(os.path.join(runtime, 'shell.json'), {})
        capture = shell.get('capture') or {}
        def window(app):
            return next((w for w in comp.get('windows', []) if w.get('app_id') == app), None)
        names = dict(comp=comp, shell=shell, tool=capture.get('tool'), card=capture.get('card'),
                     pill=capture.get('pill'), recording=capture.get('recording'), window=window,
                     files=files, size=size, toasts=shell.get('toasts', []))
        last = {'capture': capture, 'toasts': shell.get('toasts'), 'focus': comp.get('keyboard_focus'),
                'pictures': files('Pictures'), 'desktop': files('Desktop')}
        names.update(json=json, os=os, home=home, runtime=runtime)
        last['layers'] = [o.get('layers') for o in comp.get('outputs', [])]
        if eval(expression, names):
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
    env -u DISPLAY HOME="$home" XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY="$socket" \
        foot --app-id=org.test.Shot sleep 600 >/dev/null 2>&1 &
    shows 'window("org.test.Shot") is not None and window("org.test.Shot")["has_content"]' >/dev/null
    sleep 1

    # The tool bar's items: the bar stands centred, 40 above the bottom (1073 by 60).
    local bar_x=183 bar_y=800
    item() { click $((bar_x + $1)) $((bar_y + 30)); }

    # --- a region
    key super+shift+s
    check "Super+Shift+S opens the capture tool over the screen, with the keyboard" \
        shows 'tool is not None and tool["mode"] == "Region" and comp["keyboard_focus"] == "layer:amity-capture"'
    check "it starts with a region that leaves room for the tool bar" shows 'tool["region"] == [130, 120, 1180, 640]'
    # A press outside the region draws a new one; inside, it would move the region.
    pointer 60 60
    request "/press?left" >/dev/null; sleep 0.2
    pointer 300 200
    pointer 460 260
    request "/release?left" >/dev/null
    check "a region is drawn with the pointer" shows 'tool["region"] == [60, 60, 400, 200]'
    key Return
    check "Enter captures it into ~/Pictures at its size" \
        shows 'tool is None and len(files("Pictures")) == 1 and files("Pictures")[0].startswith("shot-") and size("Pictures/" + files("Pictures")[0]) == (400, 200)'
    check "the card says where it was saved, at the top right on its own" \
        shows 'card is not None and card["title"] == "Screenshot saved" and card["shown"] == "~/Pictures/" + files("Pictures")[0] and card["alone"] and "amity-capture-card" in str(comp.get("outputs"))'

    # --- the whole screen, then the region is kept
    key super+shift+s
    shows 'tool is not None' >/dev/null; sleep 0.4
    check "the tool keeps the region it had, and shows the card" shows 'tool["region"] == [60, 60, 400, 200] and card is not None and not card["alone"]'
    item 253
    check "Full screen" shows 'tool["mode"] == "FullScreen"'
    item 987
    check "Capture takes the whole screen" shows 'len(files("Pictures")) == 2 and sorted(size("Pictures/" + name) for name in files("Pictures")) == [(400, 200), (1440, 900)]'

    # --- a window
    key super+shift+s
    shows 'tool is not None' >/dev/null; sleep 0.4
    item 155
    local place; place=$(request /state | python3 -c '
import json, sys
window = next(w for w in json.load(sys.stdin)["windows"] if w["app_id"] == "org.test.Shot")
print(*window["geometry"])')
    read -r wx wy ww wh <<<"$place"
    pointer $((wx + ww / 2)) $((wy + wh / 2))
    check "in the window mode the window under the pointer is chosen" \
        shows "tool['mode'] == 'Window' and tool['window'] is not None and tool['window'][1] == [$wx, $wy, $ww, $wh]"
    request "/press?left" >/dev/null; request "/release?left" >/dev/null
    check "a press captures the window, its title bar with it" \
        shows "len(files('Pictures')) == 3 and ($ww, $wh) in [size('Pictures/' + name) for name in files('Pictures')]"

    # --- the timer
    key super+shift+s
    shows 'tool is not None' >/dev/null; sleep 0.4
    item 574
    check "the timer goes to 3 seconds, and is kept" \
        shows 'tool["timer"] == 3 and json.load(open(os.path.join(runtime, "config", "screenshots.json")))["timer"] == 3'
    item 987
    check "Capture waits: the pill counts down" shows 'tool is None and pill is not None and pill.startswith("Capturing in")'
    check "nothing is taken before the time is up" shows 'len(files("Pictures")) == 3'
    WAIT=8 check "then the capture is taken" shows 'pill is None and len(files("Pictures")) == 4'
    key super+shift+s
    shows 'tool is not None' >/dev/null; sleep 0.4
    item 574; item 574; item 574
    check "and back to no timer" shows 'tool["timer"] == 0'

    # --- another folder
    item 698
    check "Save to lists the folders" shows 'tool["folders_open"]'
    click $((bar_x + 621 + 80)) $((bar_y - 8 - 146 + 5 + 32 + 2 + 16))
    check "choosing ~/Desktop keeps it" \
        shows 'tool["folder"] == "~/Desktop" and not tool["folders_open"] and json.load(open(os.path.join(runtime, "config", "screenshots.json")))["folder"] == "~/Desktop"'
    item 987
    check "the next capture goes there" shows 'len(files("Desktop")) == 1 and card["shown"].startswith("~/Desktop/shot-")'

    # --- Copy
    key super+shift+s
    shows 'tool is not None' >/dev/null; sleep 0.4
    item 912
    check "Copy puts the picture on the clipboard" shows '"The screenshot is on the clipboard" in toasts'
    local types; types=$(env -u DISPLAY HOME="$home" XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY="$socket" timeout 5 wl-paste --list-types 2>/dev/null)
    check "a program finds a PNG picture on it" grep -q "image/png" <<<"$types"

    # --- Amity
    key super+shift+s
    shows 'tool is not None' >/dev/null; sleep 0.4
    item 835
    check "Ask Amity sends it to Amity; its stand-in's answer is a notification" shows '"Amity" in toasts'

    # --- a recording
    key super+shift+s
    shows 'tool is not None' >/dev/null; sleep 0.4
    item 469
    check "Record region records: the pill shows how long" \
        shows 'tool is None and recording is not None and pill is not None and pill.startswith("Recording")'
    sleep 2.5
    key super+shift+s
    WAIT=20 check "Super+Shift+S stops it: the card says where the video is" \
        shows 'recording is None and card["title"] == "Recording saved" and card["shown"].startswith("~/Desktop/recording-")'
    local video; video=$(ls "$home"/Desktop/recording-*.mp4 2>/dev/null | head -1)
    local seconds; seconds=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$video" 2>/dev/null)
    check "the video plays for about as long as it was recorded" \
        python3 -c "import sys; d = float(sys.argv[1] or 0); sys.exit(0 if 1.5 <= d <= 6 else 1)" "${seconds:-0}"
    check "the video is of the region: 400 by 200" \
        bash -c "[ \"\$(ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=p=0 '$video')\" = '400,200' ]"

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
