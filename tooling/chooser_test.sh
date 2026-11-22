#!/bin/bash
# Functional checks of the file chooser (design screenshot 21) on the headless compositor:
# the desktop portal's FileChooser back end, which the shell serves, is asked to save and
# to open through gdbus, and the dialog is used with keys and presses: the name proposed,
# the suggestion that follows the name and the folder it leads to, saving, replacing a file
# only when asked twice, the formats, a new folder, opening a file and choosing a folder,
# the portal taking a request back, and a second request waiting for the first. Runs
# inside the build root:
#
#   tooling/dev.sh run bash tooling/chooser_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries
# or the tools are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] ||
        { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    command -v dbus-daemon >/dev/null && command -v gdbus >/dev/null ||
        { echo "NOT RUN: the build root has no dbus-daemon or gdbus"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-choosertest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home status=0
    mkdir -p "$home/Desktop" "$home/Documents" "$home/Downloads" "$runtime/config" "$runtime/share"
    HOME="$home" /mnt/f/AmityOS/tooling/stand-ins/save-as-documents true
    local docs=$home/projects/garden-app/docs
    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >"$runtime/bus.log" 2>&1 &
    local bus=$!
    export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"
    for _ in $(seq 1 50); do [ -S "$runtime/bus" ] && break; sleep 0.1; done

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_SESSION_ID \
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
    type_text() { request "/type?$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$1")" >/dev/null; sleep 0.3; }
    click() { request "/pointer?$1,$2" >/dev/null; sleep 0.2; request "/click?$1,$2" >/dev/null; sleep 0.4; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # ask NUMBER METHOD TITLE OPTIONS: a request to the shell's file chooser, which waits
    # for the answer; it is written to $runtime/answer.NUMBER.
    ask() {
        local number=$1 method=$2 title=$3 options=$4
        rm -f "$runtime/answer.$number"
        gdbus call --session --timeout 600 --dest org.freedesktop.impl.portal.desktop.amity \
            --object-path /org/freedesktop/portal/desktop \
            --method "org.freedesktop.impl.portal.FileChooser.$method" \
            "/org/freedesktop/portal/desktop/request/1_9/r$number" org.standin.Writer "" "$title" "$options" \
            >"$runtime/answer.$number.part" 2>&1 &&
            mv "$runtime/answer.$number.part" "$runtime/answer.$number" &
    }
    # shows EXPRESSION: waits until the Python expression is true of the chooser
    # (`chooser`), the compositor (`comp`) and the answers (`answer(N)`, its text, or ''):
    # 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/debug.sock" "$1" "${WAIT:-10}" "$runtime" "$home" <<'PY'
import json, os, socket, sys, time
sock, expression = sys.argv[1:3]
tries = int(float(sys.argv[3]) * 5)
runtime, home = sys.argv[4:6]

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

def answer(number):
    try:
        return open(os.path.join(runtime, f'answer.{number}')).read()
    except OSError:
        return ''

def uri(number):
    text = answer(number)
    start = text.find("file://")
    return text[start + 7:text.find("'", start)] if start >= 0 else ''

last = None
for _ in range(tries):
    try:
        comp = compositor()
        try:
            shell = json.load(open(os.path.join(runtime, 'shell.json')))
        except (OSError, ValueError):
            shell = {}
        chooser = shell.get('chooser')
        names = dict(comp=comp, chooser=chooser, answer=answer, uri=uri, home=home, os=os)
        last = {'chooser': chooser, 'focus': comp.get('keyboard_focus'),
                'answers': {n: answer(n) for n in range(1, 12) if answer(n)}}
        if eval(expression, names):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:1800])
sys.exit(1)
PY
    }

    local filters="'filters': <[('Markdown (.md)', [(uint32 0, '*.md')]), ('Text (.txt)', [(uint32 0, '*.txt')])]>"
    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'

    # --- saving
    ask 1 SaveFile "Save as" "{'current_name': <'planting-notes.md'>, $filters}"
    check "Save as shows the name, the formats, the places and the workspaces, in Documents, with the keyboard" \
        shows 'chooser is not None and chooser["mode"] == "Save" and chooser["name"] == "planting-notes.md" and chooser["formats"] == ["Markdown (.md)", "Text (.txt)"] and chooser["places"] == ["Home", "Desktop", "Documents", "Downloads"] and chooser["workspaces"] == ["garden-app"] and chooser["folder"] == home + "/Documents" and comp["keyboard_focus"] == "layer:amity-chooser"'
    check "it suggests the project's docs, where the other notes are" \
        shows 'chooser["suggestion"] == [home + "/projects/garden-app/docs", "Matches the other notes in this project"]'
    key ctrl+a
    type_text "budget.ods"
    check "the suggestion follows the name: nothing for a spreadsheet" shows 'chooser["name"] == "budget.ods" and chooser["suggestion"] is None'
    key ctrl+a
    type_text "planting-notes.md"
    shows 'chooser["suggestion"] is not None' >/dev/null
    click 470 268
    check "a press on the suggestion shows the folder: the way there, the workspace, folders first and the newest files first" \
        shows 'chooser["crumbs"] == ["projects", "garden-app", "docs"] and chooser["current_place"] == home + "/projects/garden-app" and [e[0] for e in chooser["entries"]] == ["designs", "watering-notes.md", "layout-notes.md", "roadmap.md"] and chooser["entries"][1][1] == "Markdown"'
    key Return
    check "Enter saves there: the portal is given the file and the format" \
        shows 'chooser is None and answer(1).startswith("(uint32 0,") and uri(1) == home + "/projects/garden-app/docs/planting-notes.md" and "Markdown (.md)" in answer(1)'

    ask 2 SaveFile "Save as" "{'current_name': <'roadmap.md'>, 'current_folder': <b'$docs'>, $filters}"
    shows 'chooser is not None and chooser["folder"] == home + "/projects/garden-app/docs"' >/dev/null
    key Return
    check "a file that is there already is not replaced at once" \
        shows 'chooser is not None and chooser["problem"] == "roadmap.md is already there. Save again to replace it." and chooser["accept"] == "Replace" and answer(2) == ""'
    key Return
    check "saving again replaces it" shows 'chooser is None and uri(2) == home + "/projects/garden-app/docs/roadmap.md"'

    ask 3 SaveFile "Save as" "{'current_name': <'seeds.md'>, $filters}"
    shows 'chooser is not None' >/dev/null
    click 1040 217
    check "the Format button lists the formats" shows 'chooser["formats_open"]'
    click 1000 297
    check "choosing Text gives the name its ending and lists text files" shows 'not chooser["formats_open"] and chooser["filter"] == 1 and chooser["name"] == "seeds.txt"'
    click 1090 325
    check "New folder asks for its name" shows 'chooser["new_folder"] == ""'
    type_text "drafts"
    key Return
    check "Enter makes the folder and shows it (the dialog started where the last file was saved)" \
        shows 'chooser["new_folder"] is None and chooser["folder"] == home + "/projects/garden-app/docs/drafts" and os.path.isdir(home + "/projects/garden-app/docs/drafts")'
    key Escape
    check "Escape cancels: the portal hears so" shows 'chooser is None and answer(3).startswith("(uint32 1,")'

    # --- opening
    ask 4 OpenFile "Open" "{}"
    check "Open starts where the last file was saved" shows 'chooser is not None and chooser["mode"].startswith("Open") and chooser["folder"] == home + "/projects/garden-app/docs" and chooser["accept"] == "Open"'
    key Down
    key Down
    key Down
    check "Down selects a row (folders come first); a file's name goes in the field" \
        shows 'chooser["selected"] == 2 and not chooser["entries"][2][2] and chooser["name"] == chooser["entries"][2][0]'
    key Return
    check "Enter opens it" shows 'chooser is None and answer(4).startswith("(uint32 0,") and os.path.isfile(uri(4))'

    ask 5 OpenFile "Open" "{}"
    shows 'chooser is not None' >/dev/null
    click 600 400
    click 600 400
    check "a second press on a folder goes into it" shows 'chooser["crumbs"][-1] == "designs"'
    key Escape
    shows 'chooser is None' >/dev/null

    ask 6 OpenFile "Choose a folder" "{'directory': <true>}"
    check "choosing a folder lists only folders" shows 'chooser is not None and chooser["accept"] == "Choose" and all(e[2] for e in chooser["entries"])'
    key Return
    check "Enter chooses the folder shown" shows 'chooser is None and uri(6) == home + "/projects/garden-app/docs"'

    # --- the portal takes a request back; requests wait their turn
    ask 7 SaveFile "First" "{'current_name': <'a.md'>}"
    shows 'chooser is not None and chooser["title"] == "First"' >/dev/null
    ask 8 SaveFile "Second" "{'current_name': <'b.md'>}"
    sleep 1
    check "a second request waits for the first" shows 'chooser["title"] == "First"'
    key Escape
    check "then it is shown" shows 'chooser is not None and chooser["title"] == "Second" and answer(7).startswith("(uint32 1,")'
    gdbus call --session --dest org.freedesktop.impl.portal.desktop.amity \
        --object-path /org/freedesktop/portal/desktop/request/1_9/r8 \
        --method org.freedesktop.impl.portal.Request.Close >/dev/null
    check "when the portal closes the request, the dialog goes" shows 'chooser is None and answer(8).startswith("(uint32 1,")'

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    kill "$bus" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
