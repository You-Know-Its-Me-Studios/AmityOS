#!/bin/bash
# Functional checks of the shell's menus (design screenshot 20) on the headless
# compositor: the desktop's menu (a secondary press beside the desktop's items) and a
# taskbar button's (a secondary press on it), what each row does, the keyboard, and
# pinning. Windows are real ones (foot, with an application id of the test's own).
# Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/menu_test.sh
#
# Places are the reference's: the screen is 1440 x 900 with the taskbar at the bottom.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] || { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    command -v foot >/dev/null || { echo "NOT RUN: the build root has no foot"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-menutest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer marks=$runtime/marks tools=$runtime/tools status=0
    mkdir -p "$home/Desktop" "$home/projects/game/.git" "$home/projects/game/src" \
        "$home/.local/share/applications" "$runtime/config" "$runtime/share" "$marks" "$tools"
    stand_in_computer "$computer"
    echo 'level one' >"$home/projects/game/src/level.txt"
    echo 'gone' >"$home/old.txt"

    # Stand-ins that write down what they were asked.
    record() {  # record NAME BODY
        printf '#!/bin/sh\n%s\n' "$2" >"$tools/$1"; chmod +x "$tools/$1"
    }
    record fake-terminal "pwd >'$marks/terminal'"
    record amity-settings "echo \"\$*\" >'$marks/settings'"
    # The application of the test: it writes down what it was given, then opens a window.
    record notes "echo \"\$*\" >>'$marks/notes'; exec foot --app-id=org.test.Notes sleep 600"
    cat >"$home/.local/share/applications/test-terminal.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Test Terminal
Exec=$tools/fake-terminal
Categories=System;TerminalEmulator;
EOF
    cat >"$home/.local/share/applications/org.test.Notes.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Notes
Exec=$tools/notes %f
Categories=Utility;
EOF
    # The files the application used last, as applications write them down: one that
    # is still there, in a project, and one that is gone.
    cat >"$home/.local/share/recently-used.xbel" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0" xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks">
  <bookmark href="file://$home/projects/game/src/level.txt" added="2026-11-21T10:00:00Z" modified="2026-11-21T10:00:00Z" visited="2026-11-21T10:00:00Z">
    <info><metadata owner="http://freedesktop.org"><bookmark:applications>
      <bookmark:application name="Notes" exec="notes %f" modified="2026-11-21T10:00:00Z" count="1"/>
    </bookmark:applications></metadata></info>
  </bookmark>
  <bookmark href="file://$home/gone.txt" added="2026-11-21T11:00:00Z" modified="2026-11-21T11:00:00Z" visited="2026-11-21T11:00:00Z">
    <info><metadata owner="http://freedesktop.org"><bookmark:applications>
      <bookmark:application name="Notes" exec="notes %f" modified="2026-11-21T11:00:00Z" count="1"/>
    </bookmark:applications></metadata></info>
  </bookmark>
</xbel>
EOF

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    on_stand_in_computer "$computer" env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME \
        -u XDG_SESSION_ID HOME="$home" USER=tester PATH="$tools:$PATH" XDG_DATA_DIRS="$runtime/share" \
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
    # (`menu`, `desktop`, `buttons`, `pinned`, `launcher`), of the compositor's state
    # (`comp`), of the files in the test's home (`home`) and of what the stand-ins wrote
    # down (`mark(name)`): 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/shell.json" "$runtime/debug.sock" "$1" "${WAIT:-10}" "$home" "$marks" "$runtime/config" <<'PY'
import json, os, socket, sys, time
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 5)
home, marks, config = sys.argv[5:8]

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
        return open(os.path.join(marks, name), encoding='utf-8').read().strip()
    except OSError:
        return ''

def lines(name):
    """The lines a stand-in wrote, empty ones too."""
    try:
        return open(os.path.join(marks, name), encoding='utf-8').read().split('\n')[:-1]
    except OSError:
        return []

def stored(name):
    try:
        return json.load(open(os.path.join(config, name + '.json'), encoding='utf-8'))
    except (OSError, ValueError):
        return None

last = None
for _ in range(tries):
    try:
        try:
            state = json.load(open(path))
        except FileNotFoundError:
            state = {}
        names = dict(state, comp=compositor(), home=home, mark=mark, lines=lines, stored=stored, os=os)
        last = {key: state.get(key) for key in ('menu', 'buttons', 'pinned', 'desktop')}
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
    menu_at() {  # menu_at X Y: a secondary press, and the menu is open with the keyboard
        request "/click?$1,$2,right" >/dev/null
        shows 'menu is not None and comp["keyboard_focus"] == "layer:amity-menu"' >/dev/null
        sleep 0.4
    }
    no_menu() {
        shows 'menu is None and "amity-menu" not in str(comp.get("outputs"))' >/dev/null
        sleep 0.3
    }
    local desktop_rows='["DESKTOP", "New folder", "New file", "Open terminal here", "-", "Ask Amity to tidy desktop", "-", "Change wallpaper", "Display settings"]'

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs")) and desktop'
    sleep 1

    # --- the desktop's menu
    menu_at 320 120
    check "a secondary press on the desktop opens its menu there, with the keyboard" \
        shows "menu['rows'] == $desktop_rows and menu['place'] == [320, 120] and comp['keyboard_focus'] == 'layer:amity-menu'"
    key down; key down
    check "Down goes through the rows that can be chosen" shows 'menu["highlighted"] == 2'
    key up
    check "and Up back" shows 'menu["highlighted"] == 1'
    key escape
    check "Escape closes it" shows 'menu is None and "amity-menu" not in str(comp.get("outputs"))'
    no_menu
    menu_at 1400 800
    check "near the screen's corner it stands inside the screen" shows 'menu["place"] == [1172, 528]'
    click 900 300
    check "a press beside it closes it" shows 'menu is None'
    no_menu

    menu_at 320 120
    click 450 169
    check "\"New folder\" makes a folder in the Desktop folder, which the desktop shows" \
        shows 'os.path.isdir(home + "/Desktop/New folder") and "New folder" in [item["name"] for item in desktop] and menu is None'
    no_menu
    menu_at 320 120
    key ctrl+shift+n
    check "its keys do the same while the menu is open, without taking a name that is there" \
        shows 'os.path.isdir(home + "/Desktop/New folder 2")'
    no_menu
    menu_at 320 120
    key ctrl+n
    check "\"New file\" (Ctrl N) makes an empty file" \
        shows 'os.path.isfile(home + "/Desktop/New file") and os.path.getsize(home + "/Desktop/New file") == 0'
    no_menu
    menu_at 320 120
    click 450 239
    check "\"Open terminal here\" starts the terminal in the Desktop folder" \
        shows 'mark("terminal") == home + "/Desktop"'
    no_menu
    menu_at 320 120
    click 450 333
    check "\"Change wallpaper\" opens Settings on Appearance" shows 'mark("settings") == "--page appearance"'
    no_menu
    menu_at 320 120
    click 450 368
    check "\"Display settings\" opens Settings on Displays" shows 'mark("settings") == "--page displays"'
    no_menu
    menu_at 320 120
    click 450 286
    check "\"Ask Amity to tidy desktop\" writes the request in Amity's field" \
        shows 'launcher and launcher["mode"] == "amity" and launcher["query"] == "Tidy up my desktop" and menu is None'
    sleep 0.5
    key escape
    check "and Escape closes the launcher again" shows 'not launcher and comp["keyboard_focus"] != "layer:amity-launcher"'
    sleep 0.5

    # --- a taskbar button's menu
    local socket=
    for _ in $(seq 1 40); do
        socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
        [ -n "$socket" ] && break
        sleep 0.25
    done
    on_stand_in_computer "$computer" env -u DISPLAY HOME="$home" XDG_RUNTIME_DIR="$runtime" \
        WAYLAND_DISPLAY="$socket" "$tools/notes" >"$runtime/notes.log" 2>&1 &
    WAIT=30 check "an application's window has a taskbar button" shows 'buttons == ["Notes"]'
    sleep 1
    # Its button is the first after the Amity button and the line: 100 to 148, as in the
    # reference.
    menu_at 124 856
    check "a secondary press on it opens its menu above it: its recent file that is still there, with its project" \
        shows 'menu["rows"] == ["RECENT", "level.txt · game", "-", "New window", "Pin to taskbar", "Close all windows"] and menu["place"] == [96, 622]'
    click 200 753
    check "\"Pin to taskbar\" pins it, and keeps it pinned" \
        shows 'pinned == ["org.test.Notes"] and stored("pinned") == {"apps": ["org.test.Notes"]}'
    no_menu
    menu_at 124 856
    check "its menu then offers to unpin it" shows '"Unpin from taskbar" in menu["rows"]'
    key ctrl+shift+n
    WAIT=30 check "\"New window\" (Ctrl Shift N) starts it again, without a file" \
        shows 'buttons == ["Notes", "Notes"] and lines("notes") == ["", ""]'
    no_menu
    menu_at 124 856
    click 200 671
    WAIT=30 check "a recent file opens with it" \
        shows 'len(buttons) == 3 and lines("notes") == ["", "", home + "/projects/game/src/level.txt"]'
    no_menu
    menu_at 124 856
    click 200 788
    WAIT=20 check "\"Close all windows\" closes its windows; the pinned button stays" shows 'buttons == ["Notes"]'
    no_menu
    menu_at 124 856
    check "the menu of a pinned application that is not running has no \"Close all windows\"" \
        shows 'menu["rows"] == ["RECENT", "level.txt · game", "-", "New window", "Unpin from taskbar"] and menu["place"] == [96, 657]'
    click 200 788
    check "\"Unpin from taskbar\" takes its button away" shows 'buttons == [] and pinned == [] and stored("pinned") == {"apps": []}'
    no_menu

    # The test's windows end with the compositor.
    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}
main "$@"
