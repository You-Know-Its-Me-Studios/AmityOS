#!/bin/bash
# Functional checks of Amity Code (design screenshot 03) on the headless compositor, in the
# stand-in computer's TypeScript project: the explorer, tabs, Git's branch and changed
# lines, typing and saving; the terminal panel with its problems and ports; Amity's
# answers, and what is done with proposals (given to Amity Cloud's stand-in by a file, for
# checks only): files changed and made, commands asked about, allowed once or always, or
# denied; changes undone, looked at and kept; Ask mode. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/code_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries
# are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-code" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-code first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-codetest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share" "$runtime/state"
    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    local -a session=(HOME="$home" USER=tester XDG_RUNTIME_DIR="$runtime" XDG_DATA_DIRS="$runtime/share"
        AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" AMITY_CLOUD_STAND_IN="file:$runtime/link")
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME -u XDG_SESSION_ID \
        "${session[@]}" PATH="$bin:$PATH" AMITY_SHELL_STATE_FILE="$runtime/shell.json" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=12,12 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"
    # What the stand-in proposes with its answers (for checks only).
    python3 - "$runtime/proposals.json" <<'PY'
import json, sys
proposals = [
    {"kind": "read", "paths": ["src/api/zones.ts", "src/store/zones.ts"]},
    {"kind": "edit", "path": "src/api/zones.ts", "text": "// Checked by Amity.\nexport const MAX_LITRES = 20;\n"},
    {"kind": "edit", "path": "tests/litres.test.ts", "text": "import { MAX_LITRES } from \"../src/api/zones\";\n\nconsole.assert(MAX_LITRES === 20);\n"},
    {"kind": "command", "command": "git add -A"},
    {"kind": "command", "command": "ls src"},
]
json.dump(proposals, open(sys.argv[1], 'w'))
PY

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    key() { request "/key?$1" >/dev/null; sleep 0.35; }
    # type_text TEXT: typed 16 characters at a time, as a person types; a burst of a whole
    # line at once was sometimes cut short under load.
    type_text() {
        local piece
        while IFS= read -r piece; do
            request "/type?$piece" >/dev/null
            sleep 0.25
        done < <(python3 -c 'import sys, urllib.parse
text = sys.argv[1]
for start in range(0, len(text), 16):
    print(urllib.parse.quote(text[start:start + 16]))' "$1")
        sleep 0.3
    }
    click() { request "/pointer?$1,$2" >/dev/null; sleep 0.2; request "/click?$1,$2" >/dev/null; sleep 0.5; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of Amity Code (`code`,
    # with `project` its folder and `turn` its last turn): 15 seconds, or WAIT.
    shows() {
        python3 - "$1" "${WAIT:-15}" "$runtime" "$home/projects/garden-web" <<'PY'
import json, os, sys, time
expression = sys.argv[1]
tries = int(float(sys.argv[2]) * 5)
runtime, project = sys.argv[3:5]
def read(path):
    try:
        return open(os.path.join(project, path)).read()
    except OSError:
        return None
last = None
for _ in range(tries):
    try:
        code = json.load(open(os.path.join(runtime, 'code.json')))
    except (OSError, ValueError):
        code = {}
    turn = (code.get('turns') or [{}])[-1]
    try:
        if eval(expression, dict(code=code, project=project, turn=turn, read=read, os=os, runtime=runtime)):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    last = {k: code.get(k) for k in ('active', 'tabs', 'changed', 'cursor', 'panel', 'focus', 'ports', 'problems', 'notice', 'agent_mode', 'allowed_programs', 'shown_turns')}
    last['turn'] = turn
    last['terminal'] = [line for line in (code.get('terminal') or []) if line][-6:]
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:2000])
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
    env -u DISPLAY "${session[@]}" WAYLAND_DISPLAY="$socket" AMITY_CODE_STATE_FILE="$runtime/code.json" \
        AMITY_CLOUD_STAND_IN_PROPOSALS="$runtime/proposals.json" \
        /mnt/f/AmityOS/tooling/stand-ins/code-project "$bin/amity-code" >"$runtime/code.log" 2>&1 &
    WAIT=60 check "it opens the workspace on its branch with the file and its changed lines" \
        shows 'code.get("branch") == "check-litres" and code["active"] == "zones.ts" and code["changed"] == [12, 13, 14, 15, 16, 17] and code["language"] == "TypeScript" and code["files"] == 8'
    check "the explorer shows the folders first, the file's folders open, single folders joined" \
        shows '[r[0] for r in code["rows"]] == ["public", "src", "api", "schedule.ts", "zones.ts", "store", "tests", "package.json", "README.md", "tsconfig.json"]'
    for _ in $(seq 1 100); do request /state | grep -q '"app_id":"org.amityos.Code"' && break; sleep 0.2; done
    WAIT=30 check "the terminal panel has a shell with the AmityOS prompt" shows 'any("garden-web check-litres" in line for line in code["terminal"] or [])'
    sleep 1

    # --- the explorer, tabs, typing and saving
    click 100 189
    check "a press on a file opens it in a tab" shows 'code["active"] == "schedule.ts" and [t[0] for t in code["tabs"]] == ["zones.ts", "schedule.ts"]'
    click 100 245
    check "a press on a folder opens it" shows 'any(r[0] == "zones.ts" and r[1] == 2 for r in code["rows"]) and any(r[0] == "store" and r[3] for r in code["rows"])'
    click 900 115
    key End
    type_text " // soon"
    check "typing changes the file: its tab is marked" shows 'code["tabs"][1] == ["schedule.ts", True] and code["text"].startswith("export function nextWatering(hour: number): number { // soon")'
    check "the status bar's line and column follow the cursor" shows 'code["cursor"] == [0, 60]'
    key ctrl+s
    check "Ctrl+S saves it, and Git's changed lines follow" shows 'code["tabs"][1] == ["schedule.ts", False] and "// soon" in read("src/api/schedule.ts") and code["changed"] == [0]'

    # --- the terminal, its problems and ports
    key ctrl+j
    check "Ctrl+J gives the terminal the keyboard" shows 'code["focus"] == "Terminal"'
    type_text "printf 'src/api/zones.ts(3,1): error TS1: x\\n'"
    key Return
    check "a compiler's error in the terminal is a problem" shows 'code["problems"] == [["src/api/zones.ts", 3, True]]'
    click 343 603
    check "the Problems tab lists it" shows 'code["panel"] == "Problems"'
    click 500 650
    check "a press on the problem opens the file at its line" shows 'code["active"] == "zones.ts" and code["cursor"] == [2, 0]'
    click 282 603
    click 600 700
    type_text "python3 -m http.server 38123 &>/dev/null &"
    key Return
    check "a server started in the terminal shows in Ports" shows 'code["ports"] == [38123]'
    type_text "kill %1"
    key Return
    check "and goes when it stops" shows 'code["ports"] == []'

    # --- Amity: proposals done as the settings allow
    key ctrl+l
    type_text "Check the litres of a new zone."
    key Return
    check "Amity's stand-in answers in the panel" shows 'turn["request"] == "Check the litres of a new zone." and "This is its stand-in" in (turn["answer"] or "")'
    check "files are read, changed and made without asking (Settings > Amity allows files)" \
        shows 'turn["steps"][:3] == [{"Read": ["src/api/zones.ts", "src/store/zones.ts"]}, {"Edited": ["src/api/zones.ts", 2, 21]}, {"Created": ["tests/litres.test.ts", 3]}] and read("tests/litres.test.ts") is not None and read("src/api/zones.ts").startswith("// Checked by Amity.")'
    click 285 72
    check "the open file shows what Amity wrote" shows 'code["active"] == "zones.ts" and code["text"].startswith("// Checked by Amity.")'
    check "a command is asked about first" shows 'turn["asking"] == {"Command": "git add -A"}'
    key ctrl+shift+l
    check "Always for git runs it and keeps the answer" shows 'code["allowed_programs"] == ["git"] and {"Ran": ["git add -A", 0]} in turn["steps"]'
    check "the next command is asked about" shows 'turn["asking"] == {"Command": "ls src"}'
    key ctrl+shift+y
    check "Allow once runs it" shows '{"Ran": ["ls src", 0]} in turn["steps"] and turn["asking"] is None'
    key ctrl+shift+u
    check "Undo puts the files back as they were" \
        shows 'turn["outcome"] == "Undone" and read("tests/litres.test.ts") is None and "MAX_LITRES" in read("src/api/zones.ts") and read("src/api/zones.ts").startswith("import")'
    key ctrl+l
    type_text "Again, please."
    key Return
    check "with git always allowed, git runs without asking" shows '{"Ran": ["git add -A", 0]} in turn["steps"] and turn["asking"] == {"Command": "ls src"}'
    key ctrl+shift+n
    check "Deny leaves the command undone" shows 'turn["asking"] is None and {"NotDone": "You did not let Amity run ls src"} in turn["steps"]'
    key ctrl+shift+r
    check "Review diff shows Amity's changes" shows 'code["active"] == "Amity'"'"'s changes" and "+// Checked by Amity." in code["text"] and "+++ tests/litres.test.ts" in code["text"]'
    key ctrl+shift+k
    check "Keep changes keeps them" shows 'turn["outcome"] == "Kept" and read("tests/litres.test.ts") is not None'
    click 1380 787
    check "Agent mode switches to Ask mode" shows 'code["agent_mode"] is False'
    key ctrl+l
    type_text "Only explain, please."
    key Return
    check "in Ask mode nothing is proposed or done" shows 'turn["request"] == "Only explain, please." and turn["answer"] and turn["steps"] == []'
    check "Amity's activity in the workspace is in Output" shows 'code["output"] >= 3'

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
