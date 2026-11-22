#!/bin/bash
# Functional checks of the lock screen (design screenshot 05) on the headless compositor:
# Super+L locks the session in the compositor and the shell shows the lock screen with the
# keyboard; windows get no input and shortcuts other than the power dialog do nothing;
# what comes while locked is listed; a wrong password is refused and the right one unlocks,
# both checked by PAM through amity-auth (a PAM service of the test's own: pam_exec checks
# the password); the security key is refused by its service; a shell that starts again
# while the session is locked shows the lock screen again. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/lock_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries or the tools are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-auth" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-auth first"; return 3; }
    command -v foot >/dev/null && command -v dbus-daemon >/dev/null && command -v notify-send >/dev/null ||
        { echo "NOT RUN: the build root has no foot, dbus-daemon or notify-send"; return 3; }
    [ -e /lib/x86_64-linux-gnu/security/pam_exec.so ] || { echo "NOT RUN: PAM's pam_exec is missing"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-locktest.XXXXXX); chmod 755 "$runtime"
    local home=$runtime/home pam=$runtime/pam status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share" "$pam"
    # The test's PAM services: the password is "harbour lights"; no security key is set up.
    printf '#!/bin/sh\nread -r secret\n[ "$secret" = "harbour lights" ]\n' >"$pam/check"
    chmod 755 "$pam/check"
    printf 'auth required pam_exec.so expose_authtok quiet %s\naccount required pam_permit.so\n' "$pam/check" >"$pam/amity-lock"
    printf 'auth required pam_deny.so\naccount required pam_permit.so\n' >"$pam/amity-lock-key"
    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >"$runtime/bus.log" 2>&1 &
    local bus=$!
    export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=root PATH="$bin:$PATH" XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_AUTH_PAM_DIR="$pam" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=200,150 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    click() { request "/click?$1,$2" >/dev/null; sleep 0.3; }
    key() { request "/key?$1" >/dev/null; sleep 0.2; }
    type_text() { request "/type?$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$1")" >/dev/null; sleep 0.3; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of the shell (`shell`,
    # `lock`) and of the compositor (`comp`, `window(app_id)`): 10 seconds, or WAIT seconds.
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
        def window(app):
            return next((w for w in comp.get('windows', []) if w.get('app_id') == app), None)
        names = dict(comp=comp, shell=shell, lock=shell.get('lock'), window=window,
                     launcher=shell.get('launcher'), power=shell.get('power'))
        last = {'lock': shell.get('lock'), 'locked': comp.get('locked'), 'focus': comp.get('keyboard_focus'),
                'active': comp.get('active_window'), 'switcher': comp.get('switcher')}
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
    local socket; socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
    env -u DISPLAY HOME="$home" XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY="$socket" \
        foot --app-id=org.test.Work sleep 600 >/dev/null 2>&1 &
    check "a window has the keyboard" \
        shows 'window("org.test.Work") is not None and comp["active_window"] == window("org.test.Work")["id"] and comp["keyboard_focus"].startswith("window:")'

    # --- locking
    key super+l
    check "Super+L locks the session in the compositor" shows 'comp["locked"] is True'
    check "the shell shows the lock screen with the keyboard: the time, the date and the user" \
        shows 'lock is not None and "amity-lock" in str(comp.get("outputs")) and comp["keyboard_focus"] == "layer:amity-lock" and len(lock["time"]) == 5 and lock["user"]'
    local place; place=$(request /state | python3 -c '
import json, sys
window = next(w for w in json.load(sys.stdin)["windows"] if w["app_id"] == "org.test.Work")
x, y, w, h = window["geometry"]
print(x + w // 2, y + h // 2)')
    read -r wx wy <<<"$place"
    click "$wx" "$wy"
    check "a press where the window is does not give it the keyboard" shows 'comp["keyboard_focus"] == "layer:amity-lock"'
    key super+space
    key alt+Tab
    check "shortcuts do nothing while locked: no launcher, no switcher" \
        shows 'launcher is None and comp.get("switcher") is None and comp["keyboard_focus"] == "layer:amity-lock"'
    notify-send -a Builds "Build finished" "All 12 targets are up to date"
    check "what comes while locked is listed on the lock screen" \
        shows 'lock["away"] == [["Build finished", "All 12 targets are up to date"]]'

    # --- the password
    type_text "harbour light"
    key Return
    WAIT=15 check "a wrong password is refused by PAM; the field is emptied" \
        shows 'comp["locked"] is True and lock is not None and not lock["checking"] and lock["typed"] == 0 and lock["said"][1] is True and "not right" in lock["said"][0]'
    # The link stands under the error line now.
    click 720 778
    WAIT=15 check "the security key is refused by its service, with PAM's reason" \
        shows 'comp["locked"] is True and lock["said"] is not None and lock["said"][0].startswith("The security key was not accepted")'

    # --- a shell that starts again while locked
    local before; before=$(for entry in /proc/[0-9]*; do [ "$(cat "$entry/comm" 2>/dev/null)" = amity-shell ] && echo "${entry#/proc/}"; done | head -1)
    kill "$before"
    WAIT=20 check "a shell that starts again while locked shows the lock screen again; the session stays locked" \
        shows 'comp["locked"] is True and lock is not None and comp["keyboard_focus"] == "layer:amity-lock"'

    # --- the power dialog is there while locked
    click 1394 854
    check "the power button opens the power dialog over the lock screen" \
        shows 'comp["keyboard_focus"] == "layer:amity-power" and comp["locked"] is True'
    key Escape
    check "Escape closes it; the lock screen has the keyboard again" shows 'comp["keyboard_focus"] == "layer:amity-lock"'

    # --- unlocking
    type_text "harbour lights"
    key Return
    WAIT=15 check "the right password unlocks: the window has the keyboard again" \
        shows 'comp["locked"] is False and lock is None and comp["keyboard_focus"] == "window:" + str(window("org.test.Work")["id"])'
    check "and the lock screen is gone" shows '"amity-lock" not in str(comp.get("outputs"))'

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    kill "$bus" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
