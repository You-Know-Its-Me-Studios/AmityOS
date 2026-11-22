#!/bin/bash
# Functional checks of the System Monitor (design screenshot 12) on the headless
# compositor: it samples the system every second (processors, memory, interfaces,
# processes), names the session's programs and itself, sees the stand-in computer's two
# Amity tasks and their workspaces, counts the network of a process that downloads, and
# the tabs, sorting, selecting, stopping all Amity tasks and closing work with presses.
# Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/monitor_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries
# are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-monitor" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-monitor first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-monitortest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share"
    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    local -a session=(HOME="$home" USER=tester XDG_RUNTIME_DIR="$runtime" XDG_DATA_DIRS="$runtime/share"
        AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" AMITY_CLOUD_STAND_IN="file:$runtime/link")
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME -u XDG_SESSION_ID \
        "${session[@]}" PATH="$bin:$PATH" AMITY_SHELL_STATE_FILE="$runtime/shell.json" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=80,40 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    click() { request "/pointer?$1,$2" >/dev/null; sleep 0.2; request "/click?$1,$2" >/dev/null; sleep 0.5; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of the System Monitor
    # (`monitor`; `row(NAME)` is the first process of that name): 20 seconds, or WAIT.
    shows() {
        python3 - "$1" "${WAIT:-20}" "$runtime" <<'PY'
import json, os, sys, time
expression = sys.argv[1]
tries = int(float(sys.argv[2]) * 5)
runtime = sys.argv[3]
last = None
for _ in range(tries):
    try:
        monitor = json.load(open(os.path.join(runtime, 'monitor.json')))
    except (OSError, ValueError):
        monitor = {}
    def row(name):
        return next((p for p in monitor.get('processes', []) if p['name'].startswith(name)), None)
    try:
        if eval(expression, dict(monitor=monitor, row=row)):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    shown = dict(monitor)
    shown['processes'] = [(p['name'][:30], round(p['cpu'], 1), p['network'], p['started_by']) for p in monitor.get('processes', [])[:12]]
    last = shown
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:1800])
sys.exit(1)
PY
    }

    local socket=
    for _ in $(seq 1 180); do
        request /state | grep -q '"shell_running":true' && socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
        [ -n "$socket" ] && break
        sleep 0.5
    done
    check "the compositor and the shell start" [ -n "$socket" ]
    env -u DISPLAY "${session[@]}" WAYLAND_DISPLAY="$socket" AMITY_MONITOR_STATE_FILE="$runtime/monitor.json" \
        /mnt/f/AmityOS/tooling/stand-ins/monitor-tasks "$bin/amity-monitor" >"$runtime/monitor.log" 2>&1 &
    local monitor=$!
    WAIT=60 check "it samples the system every second: processors, memory, interfaces" \
        shows 'monitor.get("samples", 0) >= 3 and monitor["cores"] >= 1 and monitor["memory_total"] > 0 and 0 < monitor["memory_used"] < monitor["memory_total"] and "lo" in monitor["interfaces"]'
    check "the session's programs are the system's, the monitor the user's" \
        shows 'row("Compositor")["started_by"] == "System" and row("Shell")["started_by"] == "System" and row("System Monitor")["started_by"] == "You"'
    check "the stand-in's two Amity tasks are seen with their workspaces" \
        shows 'monitor["tasks"] == 2 and any(p["started_by"] == "Amity · garden-api" for p in monitor["processes"]) and row("xz -9")["started_by"] == "Amity · seed-shop"'
    check "the packer's use of the processors is counted" shows 'max(p["cpu"] for p in monitor["processes"] if p["name"].startswith("xz")) > 0.5'
    check "the downloading process's network is counted" \
        shows 'max((p["network"] or 0) for p in monitor["processes"] if p["started_by"] == "Amity · garden-api") > 200000'

    click 388 67
    check "Processes shows every process" shows 'monitor["tab"] == "Processes"'
    click 155 134
    check "a press on a column's heading sorts by it" shows 'monitor["sort"] == "Name"'
    click 600 345
    check "a press on a row selects it" shows 'monitor["selected"] is not None'
    click 484 67
    check "Network" shows 'monitor["tab"] == "Network"'
    click 591 67
    check "Amity activity" shows 'monitor["tab"] == "Amity activity"'
    click 288 67
    shows 'monitor["tab"] == "Overview"' >/dev/null
    click 1216 744
    check "Stop all Amity tasks stops both" \
        shows 'monitor["notice"] == "2 Amity tasks were asked to stop." and monitor["tasks"] == 0 and not any(p["started_by"].startswith("Amity") for p in monitor["processes"])'
    click 1335 67
    local gone=1
    for _ in $(seq 1 25); do kill -0 "$monitor" 2>/dev/null || { gone=0; break; }; sleep 0.2; done
    check "the close button closes it, and the stand-in's work ends with it" [ "$gone" = 0 ]

    kill "$monitor" "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
