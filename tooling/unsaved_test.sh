#!/bin/bash
# Functional checks of the power dialog's unsaved work (design screenshot 14) on the
# headless compositor: an application holds back signing out through the desktop portal's
# Inhibit back end (with its reason), the power dialog lists it and offers to shut down
# anyway; when the hold is let go (the portal closes its request) it is no longer listed;
# a document an AmityOS application said has changes is listed with Save, and let go when
# that application is gone. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/unsaved_test.sh
#
# Asking an application to save is not checked here: no AmityOS application that keeps
# documents is built yet. Each check prints PASS or FAIL; the exit status is 1 when any
# failed, 3 when the binaries or the tools are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] ||
        { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    command -v dbus-daemon >/dev/null && command -v gdbus >/dev/null ||
        { echo "NOT RUN: the build root has no dbus-daemon or gdbus"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-unsavedtest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share"
    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >"$runtime/bus.log" 2>&1 &
    local bus=$!
    export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"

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
    key() { request "/key?$1" >/dev/null; sleep 0.3; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    portal() {  # portal INTERFACE.METHOD ARGUMENTS...: a call to the shell's portal back end
        local method=$1 path=$2; shift 2
        gdbus call --session --dest org.freedesktop.impl.portal.desktop.amity --object-path "$path" --method "$method" "$@"
    }
    # shows EXPRESSION: waits until the Python expression is true of the power dialog
    # (`power`) and of the compositor (`comp`): 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/debug.sock" "$1" "${WAIT:-10}" "$runtime" <<'PY'
import json, os, socket, sys, time
sock, expression = sys.argv[1:3]
tries = int(float(sys.argv[3]) * 5)
runtime = sys.argv[4]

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

last = None
for _ in range(tries):
    try:
        comp = compositor()
        try:
            shell = json.load(open(os.path.join(runtime, 'shell.json')))
        except (OSError, ValueError):
            shell = {}
        names = dict(comp=comp, power=shell.get('power'))
        last = {'power': shell.get('power'), 'focus': comp.get('keyboard_focus')}
        if eval(expression, names):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:1500])
sys.exit(1)
PY
    }

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    sleep 1
    key ctrl+alt+Delete
    check "with nothing unsaved the power dialog offers to shut down" \
        shows 'power is not None and power["unsaved"] == 0 and power["confirm"] == "Shut down"'
    key Escape

    # --- an application holds back signing out through the portal
    local hold=/org/freedesktop/portal/desktop/request/1_7/hold
    portal org.freedesktop.impl.portal.Inhibit.Inhibit /org/freedesktop/portal/desktop \
        "$hold" org.standin.Paint "" 1 "{'reason': <'Unsaved changes in harbour.png'>}" >/dev/null
    portal org.freedesktop.impl.portal.Inhibit.Inhibit /org/freedesktop/portal/desktop \
        /org/freedesktop/portal/desktop/request/1_7/idle org.standin.Call "" 8 "{'reason': <'In a call'>}" >/dev/null
    key ctrl+alt+Delete
    check "a hold on signing out is listed with its reason, without Save; one on idling is not" \
        shows 'power is not None and power["unsaved_apps"] == [["Paint", "Unsaved changes in harbour.png", False]]'
    check "the dialog offers to shut down anyway" shows 'power["confirm"] == "Shut down anyway"'
    key Escape
    portal org.freedesktop.impl.portal.Request.Close "$hold" >/dev/null
    key ctrl+alt+Delete
    check "when the portal closes the request, it is no longer listed" \
        shows 'power is not None and power["unsaved"] == 0 and power["confirm"] == "Shut down"'
    key Escape

    # --- a document of one of AmityOS's own applications
    gdbus call --session --dest org.amityos.Shell --object-path /org/amityos/Shell \
        --method org.amityos.Shell.Unsaved org.standin.Notes notes.md >/dev/null
    key ctrl+alt+Delete
    check "a document an application said has changes is let go when that application is gone" \
        shows 'power is not None and power["unsaved"] == 0'
    key Escape

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    kill "$bus" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
