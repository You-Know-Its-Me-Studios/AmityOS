#!/bin/bash
# Functional checks of Settings > Displays (design screenshot 30) on the headless
# compositor with a second display beside the drawn one (AMITY_COMP_HEADLESS_DISPLAYS: the
# computer's own screen, which offers three modes and is not drawn): what the page shows
# (the file AMITY_SETTINGS_STATE_FILE names), what the compositor reports and does (its
# debug state and its report in the session's runtime folder) and what is kept in the
# settings are read back. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/displays_test.sh
#
# The window stands where the reference has it (120,40 on a screen of 1440 x 900), so
# places are the reference's. A real display's modes and colour tables are not tested here.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-settings" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-settings first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-displaystest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share"

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=tester XDG_DATA_DIRS="$runtime/share" TZ=UTC \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=120,40 \
        AMITY_COMP_HEADLESS_DISPLAYS="eDP-1:2560x1600@60,1920x1200@60,2560x1600@120:built-in" \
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
    # (`page`), of the compositor's state (`comp`, and `output(name)`: one of its displays),
    # of its report (`report`, and `reported(id)`), of the settings (`stored`) and of the
    # shell (`shell`): 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/settings.json" "$runtime/debug.sock" "$1" "${WAIT:-10}" \
            "$runtime/amityos/displays.json" "$runtime/config/displays.json" "$runtime/shell.json" <<'PY'
import json, socket, sys, time
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 5)
report_file, settings_file, shell_file = sys.argv[5:8]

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
        state = load(path, {})
        page = state.get('displays') or {}
        comp = compositor()
        report = load(report_file, {})
        def output(name):
            return next((o for o in comp.get('outputs', []) if o['name'] == name), {})
        def reported(id):
            return next((d for d in report.get('displays', []) if d['id'] == id), {})
        names = dict(page=page, comp=comp, output=output, report=report, reported=reported,
                     stored=load(settings_file, None), shell=load(shell_file, {}))
        last = {'page': page, 'report': report}
        if eval(expression, {}, names):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:1500])
sys.exit(1)
PY
    }
    click() { request "/click?$1,$2" >/dev/null; }
    drag() {  # drag X0 Y0 X1 Y1: presses, moves in steps, lets go
        request "/pointer?$1,$2" >/dev/null
        request "/press?left" >/dev/null || true
        for step in 1 2 3 4 5 6 7 8; do
            request "/pointer?$(( $1 + ($3 - $1) * step / 8 )),$(( $2 + ($4 - $2) * step / 8 ))" >/dev/null
            sleep 0.05
        done
        request "/release?left" >/dev/null || true
    }

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    check "the compositor reports both displays, the drawn one primary and first, the other at its right" \
        shows '[d["id"] for d in report["displays"]] == ["headless", "eDP-1"] and reported("headless")["primary"] and reported("eDP-1")["position"] == [1440, 0] and reported("eDP-1")["built_in"]'
    local socket; socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
    env -u DISPLAY HOME="$home" USER=tester XDG_RUNTIME_DIR="$runtime" TZ=UTC \
        WAYLAND_DISPLAY="$socket" AMITY_CONFIG_DIR="$runtime/config" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_SETTINGS_STATE_FILE="$runtime/settings.json" \
        "$bin/amity-settings" --page displays >"$runtime/settings.log" 2>&1 &
    WAIT=60 check "Settings opens on Displays, with the displays numbered as the compositor has them" \
        shows 'comp["windows"] and comp["windows"][0]["has_content"] and [d["caption"] for d in page.get("displays", [])] == ["External · 1440×900 · Primary", "Built-in · 2560×1600"]'
    check "the primary display is chosen first, with its resolution, scale and refresh rate" \
        shows 'page["heading"] == "Display 1 · External" and page["resolution"] == "1440 × 900" and page["scale"] == 100 and page["refresh"] == "60 Hz"'
    sleep 1

    # --- the other display: its modes
    click 930 300
    check "a press on the other display chooses it" \
        shows 'page["heading"] == "Display 2 · Built-in" and page["sizes"] == ["2560 × 1600 (recommended)", "1920 × 1200"]'
    click 1200 486; sleep 0.8; click 1200 561
    check "choosing another resolution has the compositor use it" \
        shows 'reported("eDP-1")["current"]["width"] == 1920 and output("eDP-1")["geometry"][2] == 1920 and page["resolution"] == "1920 × 1200" and stored["displays"][0]["mode"]["width"] == 1920'
    click 1200 486; sleep 0.8; click 1200 526
    sleep 1.5
    click 1215 606; sleep 0.8; click 1215 646
    check "and another refresh rate" \
        shows 'reported("eDP-1")["current"] == {"width": 2560, "height": 1600, "refresh": 120000} and page["refresh"] == "120 Hz"'
    click 1226 546
    check "a scale of 200% halves its size in the layout" \
        shows 'reported("eDP-1")["scale"] == 2.0 and output("eDP-1")["geometry"][2:] == [1280, 800] and page["scale"] == 200'

    # --- the primary display
    click 1200 665
    check "\"Make primary\" moves the taskbar to it" \
        shows 'reported("eDP-1")["primary"] and "amity-taskbar" in output("eDP-1").get("layers", []) and "amity-taskbar" not in output("headless").get("layers", [])'
    check "and each display keeps its own background" \
        shows '"amity-desktop" in output("headless").get("layers", []) and "amity-desktop" in output("eDP-1").get("layers", [])'
    check "it is numbered first now" shows 'page["displays"][0]["caption"] == "Built-in · 2560×1600 · Primary"'

    # --- arranging
    # The built-in display (now 1280 x 800) is dragged from the right of the other to its left.
    drag 1000 300 520 330
    check "a display dragged to the other side of the other stands there, touching it" \
        shows 'reported("eDP-1")["position"][0] == 0 and reported("headless")["position"][0] == 1280'
    check "and the window on the drawn display moves with it" shows 'comp["windows"][0]["geometry"][0] == 1280 + 120'
    # The drawn display, with the Settings window on it, now stands right of the other:
    # presses there are that much further right in the layout.
    local dx=1280
    sleep 1

    # --- identifying
    click $(( 1214 + dx )) 136
    check "\"Identify displays\" shows each display's number on it" \
        shows 'sorted(shell.get("identified", [])) == [1, 2] and "amity-identify" in output("eDP-1").get("layers", []) and "amity-identify" in output("headless").get("layers", [])'
    WAIT=8 check "for a few seconds" shows 'shell.get("identified") == [] and "amity-identify" not in str(comp.get("outputs"))'

    # --- night light
    click $(( 1236 + dx )) 717
    check "the night light switch is kept in the settings" shows 'stored["night_light"]["on"] is True and page["night_light"] is True'
    check "with the time zone's place unknown (UTC), its line says the fixed times" \
        shows 'page["night_line"] == "Sunset to sunrise · 21:00 to 07:00"'
    # There is no room under the box: its list opens above it.
    click $(( 1140 + dx )) 716; sleep 0.8; click $(( 1140 + dx )) 672
    check "\"Always on\" has the compositor warm the displays' colours now" \
        shows 'stored["night_light"]["schedule"] == "always" and page["night_line"] == "Always on" and report["night_light_active"] is True and report["night_light_possible"] is True'
    click $(( 1236 + dx )) 717
    check "and turning night light off makes them neutral again" shows 'report["night_light_active"] is False'

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}
main "$@"
