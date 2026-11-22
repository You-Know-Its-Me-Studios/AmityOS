#!/bin/bash
# Functional checks of Settings > Updates (design screenshot 37) and of the updates the
# shell installs, on the headless compositor, on the stand-in computer of
# tooling/stand-ins/computer.sh, whose update service is a stand-in `updatectl` with a
# running version, a newer published one and its notes: what the page shows (the file
# AMITY_SETTINGS_STATE_FILE names), what the stand-in was asked and what is kept in the
# settings are read back. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/updates_test.sh
#
# The window stands where the reference has it (120,40 on a screen of 1440 x 900).
# Whether systemd-sysupdate installs and boots a version as the stand-in says is not
# tested here (decision 0009: not built yet).
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-settings" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-settings first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-updatestest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share"
    stand_in_computer "$computer"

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
    # (`page`), of the compositor's state (`comp`), of what the stand-in was asked
    # (`asked`), of the update settings (`stored`) and of the shell (`shell`): 10
    # seconds, or WAIT seconds.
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
        page = load(path, {}).get('updates') or {}
        log = os.path.join(computer, 'updatectl.log')
        asked = open(log).read().splitlines() if os.path.exists(log) else []
        names = dict(page=page, comp=compositor(), asked=asked,
                     stored=load(os.path.join(runtime, 'config', 'updates.json'), {}),
                     shell=load(os.path.join(runtime, 'shell.json'), {}))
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

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    local socket; socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
    on_stand_in_computer "$computer" env -u DISPLAY HOME="$home" USER=tester XDG_RUNTIME_DIR="$runtime" \
        WAYLAND_DISPLAY="$socket" AMITY_CONFIG_DIR="$runtime/config" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_SETTINGS_STATE_FILE="$runtime/settings.json" \
        "$bin/amity-settings" --page updates >"$runtime/settings.log" 2>&1 &
    WAIT=60 check "Settings opens on Updates with the running version" \
        shows 'comp["windows"] and comp["windows"][0]["has_content"] and page.get("version") == "0.1.0"'
    check "it looks for updates when it opens and finds the newer version" \
        shows 'page["available"] == "0.2.0" and page["checked"] == "just now" and "check" in asked and stored.get("available") == "0.2.0"'
    check "with its notes and download size, published beside it" \
        shows 'page["notes"] == ["Wi-Fi joins hidden networks", "Faster start after an update", "Settings remembers the last page"] and page["size"] == "380 MB"'
    sleep 1

    # --- settings (before the card changes height)
    click 1236 435
    check "\"Install updates automatically\" is kept" shows 'page["auto"] is False and stored.get("auto_install") is False'
    click 1215 499; sleep 0.8; click 1215 575
    check "another channel needs an administrator, which cannot be asked for yet: it stays" \
        shows 'page["channel"] == "stable" and "administrator" in (page["notice"] or "")'

    # --- the update: buttons 318..358 with three notes
    click 768 338
    check "\"Schedule for tonight\" keeps 03:00 for the shell" \
        shows 'page["scheduled"] == "03:00" and stored.get("scheduled")'
    click 768 338
    check "and a second press takes it back" shows 'page["scheduled"] is None and stored.get("scheduled") is None'
    click 592 338
    WAIT=20 check "\"Download & install\" installs it through the update service, to start with the next restart" \
        shows '"update" in asked and page["pending_restart"] == "0.2.0" and page["history"] == ["0.2.0 installed"] and page["available"] is None'

    # --- the shell installs what is scheduled
    python3 - "$runtime/config/updates.json" "$computer/updates.json" <<'PY'
import json, sys, time
settings = json.load(open(sys.argv[1]))
settings.update(available="0.3.0", pending_restart=None, scheduled=int(time.time()) - 5)
json.dump(settings, open(sys.argv[1], 'w'))
server = json.load(open(sys.argv[2]))
server.update(available="0.3.0", installed=None)
json.dump(server, open(sys.argv[2], 'w'))
PY
    WAIT=80 check "the shell installs an update scheduled for now, and says so" \
        shows 'stored.get("pending_restart") == "0.3.0" and stored.get("scheduled") is None and stored["history"][0]["version"] == "0.3.0" and "AmityOS 0.3.0 installed" in shell.get("toasts", [])'

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}
main "$@"
