#!/bin/bash
# Functional checks of Files (design screenshot 08) on the headless compositor: it opens
# the stand-in computer's project with its Git state and badges; keys select, open folders
# and go back and forward; a search under the folder, and a question that goes to Amity;
# the list view; the details say which application opens a file and show its changes;
# Amity summarizes the selection; renaming with F2, a new folder, copying and pasting;
# the trash and putting back. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/files_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries
# are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-files" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-files first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-filestest.XXXXXX); chmod 700 "$runtime"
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
    key() { request "/key?$1" >/dev/null; sleep 0.3; }
    type_text() { request "/type?$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$1")" >/dev/null; sleep 0.3; }
    click() { request "/pointer?$1,$2" >/dev/null; sleep 0.2; request "/click?$1,$2" >/dev/null; sleep 0.5; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of Files (`files`, with
    # `project` its folder on disk and `os`): 15 seconds, or WAIT.
    shows() {
        python3 - "$1" "${WAIT:-15}" "$runtime" "$home/projects/garden-api" <<'PY'
import json, os, sys, time
expression = sys.argv[1]
tries = int(float(sys.argv[2]) * 5)
runtime, project = sys.argv[3:5]
last = None
for _ in range(tries):
    try:
        files = json.load(open(os.path.join(runtime, 'files.json')))
    except (OSError, ValueError):
        files = {}
    try:
        if eval(expression, dict(files=files, project=project, os=os, home=os.path.dirname(os.path.dirname(project)))):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    last = files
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
    env -u DISPLAY "${session[@]}" WAYLAND_DISPLAY="$socket" AMITY_FILES_STATE_FILE="$runtime/files.json" \
        /mnt/f/AmityOS/tooling/stand-ins/files-project "$bin/amity-files" >"$runtime/files.log" 2>&1 &
    local files=$!
    WAIT=60 check "it opens the project: folders first, Git's branch and changes" \
        shows 'files.get("folder") == project and files["items"][:5] == ["assets", "docs", "scripts", "src", "tests"] and files["git"]["branch"] == "main" and files["git"]["changed"] == 3'
    check "the changed file, the added file and the folder with a change are marked" \
        shows 'files["git"]["marks"] == {"zones.rs": "M", "watering.rs": "A", "docs": "M"}'
    check "the places, the workspaces and the disk are beside them" \
        shows 'files["places"] == ["Home", "Desktop", "Downloads", "Trash"] and "garden-api" in files["workspaces"] and files["disk"][1] > 0'
    for _ in $(seq 1 100); do request /state | grep -q '"app_id":"org.amityos.Files"' && break; sleep 0.2; done
    sleep 1.5

    # --- keys and navigation
    key Right
    check "a key selects the first item" shows 'files["selected"] == "assets"'
    key Right
    key Return
    check "Enter opens a folder" shows 'files["folder"] == project + "/docs" and files["items"] == ["notes.md"] and files["back"] == 1'
    key alt+Left
    check "Alt+Left goes back" shows 'files["folder"] == project and files["forward"] == 1'
    key alt+Right
    key BackSpace
    check "Alt+Right goes forward, Backspace back" shows 'files["folder"] == project'

    # --- the details of a file
    click 930 318
    check "the details say which application opens it" shows 'files["selected"] == "zones.rs" and files["opener"] == "Editor"'
    key ctrl+d
    check "Ctrl+D shows Git's changes" shows 'files["changes"] is not None and "+pub const DEFAULT_LITRES" in files["changes"]'
    key ctrl+d
    shows 'files["changes"] is None' >/dev/null
    click 1110 420
    check "Amity summarizes it: its stand-in answers" shows 'isinstance(files["amity"], dict) and "zones.rs" in files["amity"].get("answer", "")'

    # --- search
    request "/click?1050,69" >/dev/null; sleep 0.4
    type_text "zones"
    check "typing narrows the folder" shows 'files["items"] == ["zones.rs"]'
    key Return
    check "Enter searches under it" shows 'files["found"] == 2 and files["items"] == ["zones.rs", "zones.rs"]'
    key ctrl+a
    type_text "where is watering set?"
    key Return
    check "a question goes to Amity" shows 'isinstance(files["amity"], dict) and "where is watering set?" in files["amity"].get("answer", "")'
    key Escape
    check "Escape ends the search" shows 'files["search"] == "" and files["found"] is None and len(files["items"]) == 10'

    # --- views, renaming, a new folder, copying
    click 1290 69
    check "the list view" shows 'files["grid"] is False'
    click 1258 69
    shows 'files["grid"]' >/dev/null
    click 660 318
    key F2
    check "F2 renames: the name can be typed" shows 'files["renaming"] == "README.md"'
    key ctrl+a
    type_text "READ-ME.md"
    key Return
    check "Enter renames it on disk" shows 'files["selected"] == "READ-ME.md" and os.path.isfile(project + "/READ-ME.md")'
    key ctrl+c
    key ctrl+v
    check "copying and pasting makes a second" shows 'os.path.isfile(project + "/READ-ME 2.md") and "READ-ME 2.md" in files["items"]'
    key ctrl+shift+n
    check "Ctrl+Shift+N makes a folder and asks its name" shows 'files["renaming"] == "New folder" and os.path.isdir(project + "/New folder")'
    key Escape

    # --- the trash
    shows '"READ-ME 2.md" in files["items"]' >/dev/null
    click 389 454
    shows 'files["selected"] is not None' >/dev/null
    local victim; victim=$(python3 -c "import json; print(json.load(open('$runtime/files.json'))['selected'])")
    key Delete
    check "Delete puts it in the trash" shows 'files["notice"] == "'"$victim"' was put in the trash." and not os.path.exists(project + "/'"$victim"'")'
    click 122 263
    check "the trash lists it" shows 'files["items"] == ["'"$victim"'"]'
    key Right
    key ctrl+z
    check "Ctrl+Z puts it back" shows 'os.path.exists(project + "/'"$victim"'") and files["items"] == []'

    click 122 155
    shows 'files["folder"] == home' >/dev/null
    click 160 337
    shows 'files["folder"] == project' >/dev/null
    click 389 454
    shows 'files["selected"] is not None' >/dev/null
    victim=$(python3 -c "import json; print(json.load(open('$runtime/files.json'))['selected'])")
    key Delete
    shows 'not os.path.exists(project + "/'"$victim"'")' >/dev/null
    key ctrl+z
    check "Ctrl+Z puts back what was just put in the trash" shows 'os.path.exists(project + "/'"$victim"'")'

    kill "$files" "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
