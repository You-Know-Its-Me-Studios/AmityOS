#!/bin/bash
# Functional checks of the Editor (design screenshot 19) on the headless compositor, with
# the shell and a session bus: it opens the stand-in computer's documents and brings back
# changes kept in a recovery copy, tells the shell of unsaved work so that the power
# dialog lists it, and saves when "Save all and shut down" asks it to; a task ticked in
# the preview changes the source, and is undone; typing is kept in a recovery copy and
# saved with Ctrl+S; Amity's toolbar stands over a selection and answers through its
# stand-in, or says it cannot be reached; the modes and tabs; closing asks about unsaved
# changes; changes come back after the Editor was killed. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/editor_test.sh
#
# `systemctl` is a stand-in made for the test, which records what it was asked. Each check
# prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries or the
# tools are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-editor" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-editor first"; return 3; }
    command -v dbus-daemon >/dev/null || { echo "NOT RUN: the build root has no dbus-daemon"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-editortest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home tools=$runtime/tools marks=$runtime/marks status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share" "$tools" "$marks"
    printf '#!/bin/sh\necho "$*" >"%s/systemctl"\n' "$marks" >"$tools/systemctl"; chmod +x "$tools/systemctl"
    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >"$runtime/bus.log" 2>&1 &
    local bus=$!
    export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"
    for _ in $(seq 1 50); do [ -S "$runtime/bus" ] && break; sleep 0.1; done

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    local -a session=(HOME="$home" USER=tester XDG_RUNTIME_DIR="$runtime" XDG_DATA_DIRS="$runtime/share"
        AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state"
        AMITY_CLOUD_STAND_IN="file:$runtime/link")
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME -u XDG_SESSION_ID \
        "${session[@]}" PATH="$tools:$bin:$PATH" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE="60,28;60,28" \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    key() { request "/key?$1" >/dev/null; sleep 0.25; }
    type_text() { request "/type?$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$1")" >/dev/null; sleep 0.3; }
    click() { request "/pointer?$1,$2" >/dev/null; sleep 0.2; request "/click?$1,$2" >/dev/null; sleep 0.4; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of the Editor (`editor`),
    # the power dialog (`power`), the compositor (`comp`) and the plan on disk (`plan`):
    # 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/debug.sock" "$1" "${WAIT:-10}" "$runtime" "$home/garden/balcony" <<'PY'
import json, os, socket, sys, time
sock, expression = sys.argv[1:3]
tries = int(float(sys.argv[3]) * 5)
runtime, folder = sys.argv[4:6]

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

def read(path):
    try:
        return json.load(open(path))
    except (OSError, ValueError):
        return {}

def text(name):
    try:
        return open(os.path.join(folder, name), encoding='utf-8').read()
    except OSError:
        return ''

last = None
for _ in range(tries):
    try:
        comp = compositor()
        editor = read(os.path.join(runtime, 'editor.json'))
        power = read(os.path.join(runtime, 'shell.json')).get('power')
        recovery = os.listdir(os.path.join(runtime, 'state/editor/recovery')) if os.path.isdir(os.path.join(runtime, 'state/editor/recovery')) else []
        chooser = read(os.path.join(runtime, 'shell.json')).get('chooser')
        names = dict(comp=comp, editor=editor, power=power, chooser=chooser, os=os, folder=folder, plan=text('plan.md'), shopping=text('shopping.txt'), recovery=recovery)
        shown = {key: value for key, value in editor.items() if key != 'text'}
        last = {'editor': shown, 'power': power, 'focus': comp.get('keyboard_focus'),
                'windows': [(w.get('app_id'), w.get('geometry')) for w in comp.get('windows', [])]}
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
    start_editor() {  # start_editor COMMAND...: the Editor in the session
        env -u DISPLAY "${session[@]}" WAYLAND_DISPLAY="$socket" AMITY_EDITOR_STATE_FILE="$runtime/editor.json" \
            "$@" >>"$runtime/editor.log" 2>&1 &
        editor_pid=$!
    }
    local editor_pid
    start_editor /mnt/f/AmityOS/tooling/stand-ins/editor-documents "$bin/amity-editor"
    WAIT=60 check "it opens the three documents, on the bus, in Split" \
        shows 'len(editor.get("tabs", [])) == 3 and editor["mode"] == "Split" and editor["connected"] and comp["keyboard_focus"] is not None and "Editor" in str(comp)'
    check "the plan comes back with the changes kept in its recovery copy, unsaved, and the shell is told" \
        shows 'editor["tabs"][0]["modified"] and editor["tabs"][0]["autosaved"] and editor["tabs"][0]["told"] and "Bed 2" in editor["text"] and "Bed 2" not in plan and editor["status"].startswith("Autosaved")'
    check "the preview has its headings and tasks" \
        shows 'editor["headings"] == 3 and editor["tasks"] == [["Order seed compost (two bags)", False], ["Fix the drip line at pot 4", False], ["Clean last year'"'"'s planters", True]]'

    # --- the power dialog lists it and saves it
    key ctrl+alt+Delete
    check "the power dialog lists the plan with Save and offers to save all and shut down" \
        shows 'power is not None and power["unsaved_apps"] == [["Editor", "plan.md", True]] and power["confirm"] == "Save all and shut down"'
    key Return
    check "Enter has the Editor save the plan, and then shuts down" \
        shows '"Bed 2" in plan and not editor["tabs"][0]["modified"] and not editor["tabs"][0]["told"] and open("'"$marks"'/systemctl").read().strip() == "poweroff"'
    check "no recovery copy is left" shows 'recovery == []'
    shows 'power is None' >/dev/null || key Escape

    # --- a task ticked in the preview
    click 757 314
    check "a press on a task's box ticks it off in the source" \
        shows 'editor["tasks"][0] == ["Order seed compost (two bags)", True] and "- [x] Order seed compost" in editor["text"] and editor["tabs"][0]["modified"] and editor["tabs"][0]["told"]'
    key ctrl+z
    check "Ctrl+Z undoes it, and the shell hears there is nothing unsaved" \
        shows 'editor["tasks"][0][1] is False and not editor["tabs"][0]["modified"] and not editor["tabs"][0]["told"]'

    # --- typing, the recovery copy and Ctrl+S
    key ctrl+End
    key Return
    type_text "Water at dusk."
    check "typing changes the plan, not the file" shows 'editor["text"].endswith("Water at dusk.") and editor["tabs"][0]["modified"] and "Water at dusk." not in plan'
    WAIT=8 check "two seconds after the typing it is kept in a recovery copy" \
        shows 'editor["tabs"][0]["autosaved"] and len(recovery) == 1 and editor["status"].startswith("Autosaved")'
    key ctrl+s
    check "Ctrl+S saves it, and the recovery copy goes" \
        shows 'plan.endswith("Water at dusk.") and not editor["tabs"][0]["modified"] and editor["status"].startswith("Saved") and recovery == []'

    # --- Amity's toolbar
    key ctrl+Home
    for _ in 1 2 3 4 5 6; do key Down; done
    key End
    key shift+Up
    key shift+Up
    key shift+Home
    check "selecting the paragraph shows Amity's toolbar just above it" \
        shows 'editor["selected"] is not None and editor["selected"].startswith("Basil and thyme") and editor["selected"].endswith("into the rest.") and editor["toolbar"] == [40.0, 84.0]'
    click 172 216
    check "Rewrite asks Amity: its stand-in answers, and its answer cannot replace the text" \
        shows 'isinstance(editor["amity"], dict) and "stand-in" in editor["amity"].get("answer", "") and editor["amity"]["replaces"] is False'
    key Escape
    check "Escape puts the toolbar back" shows 'editor["amity"] == "tools" and editor["toolbar"] is not None'
    echo offline >"$runtime/link"
    click 248 216
    check "with Amity Cloud out of reach, Shorten says so" \
        shows 'isinstance(editor["amity"], dict) and editor["amity"].get("failed") == "Amity Cloud cannot be reached."'
    echo connected >"$runtime/link"
    key Escape

    # --- modes and tabs
    click 1227 91
    check "Source shows the source alone" shows 'editor["mode"] == "Source"'
    click 1335 91
    check "Preview shows the preview alone" shows 'editor["mode"] == "Preview"'
    click 1280 91
    check "Split shows both" shows 'editor["mode"] == "Split"'
    key ctrl+Tab
    check "Ctrl+Tab goes to the next document, a list shown as source" shows 'editor["active"] == 1 and editor["mode"] == "Source"'
    click 104 92
    check "a press on a tab goes to its document" shows 'editor["active"] == 0 and editor["mode"] == "Split"'

    # --- closing with unsaved changes
    type_text "x"
    key ctrl+w
    check "closing a document with changes asks first" shows 'editor["closing"] == "tab 0" and len(editor["tabs"]) == 3'
    key Escape
    check "Escape keeps it open" shows 'editor["closing"] is None and len(editor["tabs"]) == 3'
    key ctrl+z
    key ctrl+w
    check "without changes it closes at once" shows 'editor["closing"] is None and len(editor["tabs"]) == 2 and editor["tabs"][0]["name"] == "shopping.txt"'

    # --- opening and saving through the file chooser (the shell's, screenshot 21)
    key ctrl+o
    check "Ctrl+O asks the file chooser, which starts in the document's folder"         shows 'chooser is not None and chooser["mode"].startswith("Open") and chooser["folder"] == folder'
    type_text "plan.md"
    key Return
    check "the file chosen opens in a tab"         shows 'chooser is None and len(editor["tabs"]) == 3 and editor["tabs"][editor["active"]]["name"] == "plan.md"'
    key ctrl+n
    type_text "# Seed list"
    key ctrl+s
    check "saving an untitled document asks where, named after its heading"         shows 'chooser is not None and chooser["mode"] == "Save" and chooser["name"] == "seed-list.md"'
    key Return
    check "it is saved there, and its tab takes the file's name"         shows 'chooser is None and editor["tabs"][editor["active"]]["name"] == "seed-list.md" and not editor["tabs"][editor["active"]]["modified"] and os.path.isfile(folder + "/seed-list.md")'

    # --- changes come back after the Editor was killed
    click 104 92
    key ctrl+End
    type_text " rope"
    WAIT=8 check "the list's change is kept" shows 'editor["tabs"][0]["autosaved"]'
    kill -9 "$editor_pid" 2>/dev/null; wait "$editor_pid" 2>/dev/null
    rm -f "$runtime/editor.json"
    (cd "$home/garden/balcony" && start_editor "$bin/amity-editor" shopping.txt)
    WAIT=30 check "opened again after it was killed, the list has its change back, unsaved" \
        shows 'len(editor.get("tabs", [])) == 1 and editor["tabs"][0]["modified"] and editor["tabs"][0]["autosaved"] and editor["text"].endswith(" rope") and not shopping.endswith(" rope\n")'

    # --- closing the window (once it is drawn and has stopped growing in)
    shows 'any(w.get("app_id") == "org.amityos.Editor" and w.get("has_content") for w in comp.get("windows", []))' >/dev/null
    sleep 1
    click 1355 50
    check "closing the window with changes asks first" shows 'editor["closing"] == "window"'
    key Escape
    key ctrl+s
    shows 'not editor["tabs"][0]["modified"]' >/dev/null
    click 1355 50
    local gone=1
    for _ in $(seq 1 25); do kill -0 "$editor_pid" 2>/dev/null || { gone=0; break; }; sleep 0.2; done
    check "with nothing unsaved the window closes" [ "$gone" = 0 ]

    kill "$editor_pid" "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    kill "$bus" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
