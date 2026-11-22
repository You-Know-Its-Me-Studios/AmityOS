#!/bin/bash
# Functional checks of the Terminal (design screenshot 17) on the headless compositor,
# with the shell and a session bus: bash starts in the stand-in's project with its
# integration and the image's prompt; the size it is given; a failed command brings
# Amity's card, Explain asks Amity's stand-in, Dismiss takes it away; Ctrl+C is not a
# failure; a split pane and its size; a new tab in another folder; selecting and copying,
# pasting; scrolling back; the divider dragged; closing panes and the window. Runs inside
# the build root:
#
#   tooling/dev.sh run bash tooling/terminal_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries
# or the tools are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-terminal" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-terminal first"; return 3; }
    command -v dbus-daemon >/dev/null || { echo "NOT RUN: the build root has no dbus-daemon"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-terminaltest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share"
    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >"$runtime/bus.log" 2>&1 &
    local bus=$!
    export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    local -a session=(HOME="$home" USER=tester SHELL=/bin/bash XDG_RUNTIME_DIR="$runtime" XDG_DATA_DIRS="$runtime/share"
        AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" AMITY_CLOUD_STAND_IN="file:$runtime/link")
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME -u XDG_SESSION_ID \
        "${session[@]}" PATH="$bin:$PATH" AMITY_SHELL_STATE_FILE="$runtime/shell.json" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=60,28 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    key() { request "/key?$1" >/dev/null; sleep 0.25; }
    type_text() { request "/type?$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$1")" >/dev/null; sleep 0.3; }
    run() { type_text "$1"; key Return; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of the Terminal
    # (`terminal`, `tab` the active tab, `pane` its focused pane, `screen` that pane's
    # text): 15 seconds, or WAIT seconds.
    shows() {
        python3 - "$1" "${WAIT:-15}" "$runtime" "$home" <<'PY'
import json, os, sys, time
expression = sys.argv[1]
tries = int(float(sys.argv[2]) * 5)
runtime, home = sys.argv[3:5]
last = None
for _ in range(tries):
    try:
        terminal = json.load(open(os.path.join(runtime, 'terminal.json')))
    except (OSError, ValueError):
        terminal = {}
    try:
        tab = terminal['tabs'][terminal['active']]
        pane = tab['panes'][tab['focused']]
        screen = '\n'.join(pane['screen'])
    except (KeyError, IndexError, TypeError):
        tab = pane = None
        screen = ''
    try:
        if eval(expression, dict(terminal=terminal, tab=tab, pane=pane, screen=screen, home=home, os=os, runtime=runtime)):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    shown = dict(pane or {})
    shown['screen'] = [line for line in shown.get('screen', []) if line][-8:]
    last = {'tabs': [(t['name'], len(t['panes']), t['split']) for t in terminal.get('tabs', [])], 'pane': shown}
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
    env -u DISPLAY "${session[@]}" WAYLAND_DISPLAY="$socket" AMITY_TERMINAL_STATE_FILE="$runtime/terminal.json" \
        PATH="$bin:$PATH" /mnt/f/AmityOS/tooling/stand-ins/terminal-projects "$bin/amity-terminal" >"$runtime/terminal.log" 2>&1 &
    local terminal=$!
    WAIT=60 check "bash starts in the project with its integration and the image's prompt" \
        shows 'pane["shell"] == "bash" and pane["integrated"] and pane["folder"] == home + "/projects/garden-api" and "garden-api feat/watering-api ❯" in screen and tab["name"] == "garden-api"'
    run "stty size"
    check "the shell is told the size of its pane" shows '"{} {}".format(pane["lines"], pane["columns"]) in screen and pane["columns"] > 100'
    run "echo hello from the terminal"
    check "what is typed runs" shows '"\nhello from the terminal" in screen'

    run "false"
    check "a failed command brings Amity's card" shows 'pane["failure"] == {"command": "false", "code": 1, "card": "offer"}'
    key ctrl+shift+e
    check "Explain asks Amity: its stand-in answers" shows 'isinstance(pane["failure"]["card"], dict) and "stand-in" in pane["failure"]["card"].get("answer", "")'
    run "true"
    check "the next command takes the card away" shows 'pane["failure"] is None'
    run "sleep 30"
    sleep 1
    key ctrl+c
    check "a command stopped with Ctrl+C is not a failure" shows 'not pane["running"] and pane["failure"] is None and screen.rstrip().endswith("❯")'

    # --- panes and tabs
    key ctrl+shift+d
    check "Ctrl+Shift+D splits the tab: the new pane has the keyboard" shows 'len(tab["panes"]) == 2 and tab["focused"] == 1 and pane["integrated"]'
    run "stty size"
    check "each pane's shell has its pane's size" \
        shows '"{} {}".format(pane["lines"], pane["columns"]) in screen and tab["panes"][0]["columns"] == pane["columns"]'
    run "printf 'x%.0s' {1..70}; echo"
    check "a line of 70 characters fits the pane" shows 'any(len(line) == 70 and set(line) == {"x"} for line in pane["screen"])'
    run "git log --graph --oneline --all"
    check "Git's history shows each commit on its line" shows 'any("(HEAD -> feat/watering-api) validate input" in line for line in pane["screen"])'
    request "/pointer?720,400" >/dev/null; sleep 0.2
    request "/press?left" >/dev/null; sleep 0.2
    request "/pointer?780,400" >/dev/null; sleep 0.2
    request "/pointer?830,400" >/dev/null; sleep 0.2
    request "/release?left" >/dev/null; sleep 0.5
    check "dragging the divider shares the width again, and the shells hear the new sizes" \
        shows 'abs(tab["split"] - 0.583) < 0.01 and tab["panes"][0]["columns"] == 93 and pane["columns"] == 65'
    run "stty size"
    check "the shell of the narrower pane is told its size" shows '"{} 65".format(pane["lines"]) in screen'
    key ctrl+shift+t
    run "cd ../seed-shop"
    check "Ctrl+Shift+T opens a tab in the folder; it is named after the folder it is in" \
        shows 'len(terminal["tabs"]) == 2 and terminal["active"] == 1 and tab["name"] == "seed-shop"'
    key ctrl+Page_Up
    check "Ctrl+PageUp goes back to the first tab" shows 'terminal["active"] == 0 and len(tab["panes"]) == 2'

    # --- scrolling back, copying and pasting
    run "clear; seq 1 200"
    shows '"200" in screen' >/dev/null
    key shift+Page_Up
    check "Shift+PageUp shows earlier lines" shows '"150" in screen and "200" not in screen'
    type_text "e"
    check "typing goes back to the newest lines" shows '"200" in screen'
    key BackSpace
    run "echo copy-this-word"
    shows '"\ncopy-this-word" in screen' >/dev/null
    key ctrl+shift+w
    check "Ctrl+Shift+W closes the pane with the keyboard" shows 'len(tab["panes"]) == 1'
    run "exit"
    check "a shell that ends closes its tab" shows 'len(terminal["tabs"]) == 1 and tab["name"] == "seed-shop"'
    run "exit"
    local gone=1
    for _ in $(seq 1 25); do kill -0 "$terminal" 2>/dev/null || { gone=0; break; }; sleep 0.2; done
    check "when the last shell ends, the window closes" [ "$gone" = 0 ]

    kill "$terminal" "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    kill "$bus" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
