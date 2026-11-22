#!/bin/bash
# Functional checks of the dialog that says an application quit unexpectedly (design
# screenshot 23) on the headless compositor, with a session bus of the test's own: the
# test says on the bus what an application's service says when it ends (its
# `ExecStopPost`, amity_apps::launch::SHELL_HOOK), and a stand-in `coredumpctl` has the
# crash report. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/crash_test.sh
#
# Places are the reference's: the screen is 1440 x 900. Whether systemd runs the hook and
# whether systemd-coredump keeps a report as the stand-in does is not tested here.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] || { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    command -v dbus-daemon >/dev/null && command -v dbus-send >/dev/null ||
        { echo "NOT RUN: the build root has no dbus-daemon or dbus-send"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-crashtest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home marks=$runtime/marks tools=$runtime/tools status=0
    mkdir -p "$home/.local/share/applications" "$runtime/config" "$runtime/share" "$marks" "$tools"
    install -m 755 /mnt/f/AmityOS/tooling/stand-ins/coredumpctl "$tools/"
    printf '#!/bin/sh\necho "$*" >>"%s/notes"\n' "$marks" >"$tools/notes"; chmod +x "$tools/notes"
    cat >"$home/.local/share/applications/org.test.Notes.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Notes
Exec=$tools/notes %f
Categories=Utility;
EOF
    local unit=app-AmityOS-org.test.Notes-2a.service
    # The crash report systemd-coredump would keep (the words are the test's own).
    cat >"$runtime/coredump" <<EOF
$unit
           PID: 4182 (notes)
        Signal: 11 (SEGV)
  Command Line: notes /home/tester/plan.txt
       Message: Process 4182 (notes) of user 1000 dumped core.

                Stack trace of thread 4182:
                #0  0x00005581c2a1 buffer::insert (notes + 0x1a2b3)
                #1  0x00005581c2b2 editor::type_text (notes + 0x2b3c4)
                #2  0x00005581c2c3 main (notes + 0x1000)
EOF

    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >"$runtime/bus.log" 2>&1 &
    local bus=$!
    export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"
    for _ in $(seq 1 50); do [ -S "$runtime/bus" ] && break; sleep 0.1; done

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=tester PATH="$tools:$PATH" XDG_DATA_DIRS="$runtime/share" \
        AMITY_STANDIN_COREDUMP="$runtime/coredump" \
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
    # (`crash`, `launcher`, `serving`), of the compositor's state (`comp`), of the crash
    # reports kept (`kept`: their texts) and of what the stand-ins wrote (`mark(name)`):
    # 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/shell.json" "$runtime/debug.sock" "$1" "${WAIT:-10}" "$home" "$marks" <<'PY'
import glob, json, os, socket, sys, time
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 5)
home, marks = sys.argv[5:7]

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

def mark(name):
    try:
        return open(os.path.join(marks, name), encoding='utf-8').read()
    except OSError:
        return ''

last = None
for _ in range(tries):
    try:
        try:
            state = json.load(open(path))
        except FileNotFoundError:
            state = {}
        kept = [open(f, encoding='utf-8').read() for f in sorted(glob.glob(home + '/.local/state/amityos/crash-reports/*.txt'))]
        names = dict(state, comp=compositor(), kept=kept, mark=mark)
        last = {key: state.get(key) for key in ('crash', 'launcher', 'serving')}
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
    # ended UNIT RESULT CODE STATUS: what the service's hook says when it ended.
    ended() {
        dbus-send --session --type=method_call --dest=org.amityos.Shell /org/amityos/Shell \
            org.amityos.Shell.AppEnded "string:$1" "string:$2" "string:$3" "string:$4"
    }
    opened() {
        shows 'crash is not None and comp["keyboard_focus"] == "layer:amity-crash"' >/dev/null
        sleep 0.4
    }

    WAIT=90 check "the shell starts, and takes what applications' services say on the bus" \
        shows '"amity-taskbar" in str(comp.get("outputs")) and serving'
    sleep 1

    # --- ends that are no crash
    ended "$unit" success exited 0
    ended "$unit" signal killed TERM
    ended "$unit" exit-code exited 1
    ended other.service core-dump dumped SEGV
    sleep 1.5
    check "an application that ends, is asked to end or fails to start says nothing" shows 'crash is None'

    # --- a crash
    ended "$unit" core-dump dumped SEGV
    check "an application that quit unexpectedly is named, with what happened" \
        shows 'crash and crash["name"] == "Notes" and crash["body"] == "Your other apps are fine." and ["signal", "segmentation fault (SEGV)", ""] in crash["lines"]'
    opened
    check "the dialog has the keyboard, and the desktop is veiled" \
        shows 'comp["keyboard_focus"] == "layer:amity-crash"'
    check "the crash report is read from systemd-coredump, for that service" \
        shows 'crash["lines"][0] == ["process", "notes (pid 4182)", ""] and "COREDUMP_USER_UNIT='"$unit"'" in open("'"$runtime"'/coredumpctl.log").read()'
    check "with the first frames of the stack" \
        shows 'crash["lines"][2:5] == [["at", "buffer::insert", "notes + 0x1a2b3"], ["at", "editor::type_text", "notes + 0x2b3c4"], ["at", "main", "notes + 0x1000"]]'
    check "Amity says it has not looked at it: its stand-in cannot read crash reports" \
        shows 'crash["amity"] == "Amity has not looked at the crash"'

    # Five lines of details: the panel is 531 high, at 420,100; its footer at 562..602.
    click 500 414
    check "\"Technical details\" closes" shows 'crash["details_open"] is False'
    click 500 414
    check "and opens again" shows 'crash["details_open"] is True'
    click 461 582
    check "the box takes the recovery details out of the report" shows 'crash["include"] is False'
    click 461 582
    check "and back in" shows 'crash["include"] is True'
    click 833 582
    check "\"Send report\" keeps the report for sending, with the command line" \
        shows 'len(kept) == 1 and "Notes quit unexpectedly" in kept[0] and "buffer::insert" in kept[0] and "command line: notes /home/tester/plan.txt" in kept[0] and crash["sent"] == "Report kept for sending"'
    click 945 582
    check "\"Reopen\" starts the application again and closes the dialog" \
        shows 'crash is None and mark("notes") != "" and "amity-crash" not in str(comp.get("outputs"))'

    # --- Escape and "Ask a follow-up"
    ended "$unit" signal killed ABRT
    opened
    key Escape
    check "Escape closes it" shows 'crash is None'
    sleep 0.5
    ended "$unit" oom-kill killed KILL
    check "running out of memory is said as such" shows 'crash and ["signal", "out of memory", ""] in crash["lines"]'
    opened
    click 619 341
    check "\"Ask a follow-up\" asks Amity about the crash" \
        shows 'crash is None and launcher and launcher["mode"] == "amity" and launcher["query"] == "Why did Notes quit unexpectedly?"'

    # --- crash reports allowed: kept without a press (Settings > Privacy & permissions)
    key Escape
    shows 'crash is None' >/dev/null
    echo '{"crash_reports": true}' >"$runtime/config/diagnostics.json"
    sleep 0.5
    ended "$unit" signal killed SEGV
    check "with crash reports allowed, a report is kept as the dialog opens"         shows 'crash and crash["sent"] == "Report kept for sending" and len(kept) == 2'

    kill "$compositor" "$bus" 2>/dev/null; wait "$compositor" "$bus" 2>/dev/null
    rm -rf "$runtime"
    return $status
}
main "$@"
