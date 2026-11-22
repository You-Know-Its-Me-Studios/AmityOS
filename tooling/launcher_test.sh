#!/bin/bash
# Functional checks of the launcher and the power dialog on the headless compositor:
# keys are pressed and the pointer is moved through the compositor's test input, and what
# the shell then shows is read from its state file. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/launcher_test.sh
#
# Nothing here reaches the real system: the home directory, the applications, `xdg-open`,
# `systemctl` and `loginctl` are stand-ins made for the test, which record what they
# were asked to do.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] || { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-launchertest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home marks=$runtime/marks tools=$runtime/bin status=0
    mkdir -p "$home/projects/web/src" "$home/projects/tool/src" "$home/Documents" \
        "$home/.local/share/applications" "$marks" "$tools" "$runtime/config" "$runtime/share"
    # What stands on the desktop: a file and a folder in the Desktop folder.
    mkdir -p "$home/Desktop/Pictures"
    echo 'remember' >"$home/Desktop/notes.txt"

    # Two projects: one used two hours ago, one just now.
    echo '{ "name": "web-shop" }' >"$home/projects/web/package.json"
    echo '{}' >"$home/projects/web/package-lock.json"
    echo 'console.log(1)' >"$home/projects/web/src/index.js"
    find "$home/projects/web" -exec touch -a -m -d '2 hours ago' {} +
    printf '[package]\nname = "tool"\n' >"$home/projects/tool/Cargo.toml"
    echo 'fn main() {}' >"$home/projects/tool/src/main.rs"
    echo 'figures' >"$home/Documents/quarterly-report.txt"

    # Stand-ins that record what they were asked to do.
    record() {  # record NAME BODY
        printf '#!/bin/sh\n%s\n' "$2" >"$tools/$1"; chmod +x "$tools/$1"
    }
    record fake-terminal "pwd >'$marks/terminal'"
    record fake-reporter "echo started >'$marks/reporter'"
    # It opens everything but what is named as something nothing opens (the real one
    # ends with 4 when no application opens a file).
    record xdg-open "case \"\$1\" in *cannot-open*) exit 4 ;; esac; echo \"\$1\" >'$marks/opened'"
    record systemctl "echo \"\$*\" >'$marks/systemctl'"
    record loginctl "echo \"\$*\" >'$marks/loginctl'"
    record amity-settings "echo \"\$*\" >'$marks/settings'"
    cat >"$home/.local/share/applications/test-terminal.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Test Terminal
Exec=$tools/fake-terminal
Categories=System;TerminalEmulator;
EOF
    cat >"$home/.local/share/applications/test-reporter.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Reporter
Comment=Writes reports
Exec=$tools/fake-reporter
Categories=Office;
EOF

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    # The stand-in for Amity Cloud acts as the file says: the test takes it offline and
    # brings it back. What waits for Amity meanwhile is kept in the test's own place.
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=tester PATH="$tools:$PATH" XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" \
        AMITY_CLOUD_STAND_IN="file:$runtime/link" AMITY_STATE_DIR="$runtime/state" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of what the shell shows
    # (`launcher`, `power`, `taskbar`, `toasts`) and of the compositor's state (`comp`):
    # 15 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/shell.json" "$runtime/debug.sock" "$1" "${WAIT:-15}" <<'PY'
import json, socket, sys, time
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 4)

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
        state = json.load(open(path))
        names = dict(state, comp=compositor())
        last = state
        if eval(expression, {}, names):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    time.sleep(0.25)
print('   last seen:', json.dumps(last)[:600])
sys.exit(1)
PY
    }
    key() { request "/key?$1" >/dev/null; }
    type_text() { request "/type?$1" >/dev/null; }
    click() { request "/click?$1" >/dev/null; }
    mark() { cat "$marks/$1" 2>/dev/null; }
    # escape_from NAMESPACE EXPRESSION: presses Escape once the shell's surface of that
    # name has the keyboard, and waits for what is then to be true. A key pressed before
    # a surface has the keyboard goes to what had it before.
    escape_from() {
        shows "comp[\"keyboard_focus\"] == \"layer:$1\"" >/dev/null
        sleep 0.3
        key Escape
        shows "$2"
    }
    # Opens the launcher and waits until it is on the screen with its projects: a press
    # before that would go to what is behind it.
    open_launcher() {
        key super+space
        shows 'launcher and len(launcher["projects"]) >= 2 and comp["keyboard_focus"] == "layer:amity-launcher"'
        sleep 0.5
    }

    # Starting takes the longest, and longer on a busy machine: software rendering.
    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    sleep 1
    # Glass, scrims and shadows need eight bits of opacity: a format with ten bits of
    # colour has two.
    check "the shell draws in a format with eight bits of opacity" \
        shows 'comp["outputs"][0]["layer_formats"] and all(f in ("Argb8888", "Abgr8888") for f in comp["outputs"][0]["layer_formats"])'

    check "the taskbar says what answers for Amity: its stand-in" \
        shows 'taskbar["amity"] == "stand-in" and not taskbar["offline"]'

    # --- the desktop: the home folder, and what is in the user's Desktop folder
    check "the desktop shows the home folder and what is in the Desktop folder, by name" \
        shows '[item["name"] for item in desktop] == ["Home", "notes.txt", "Pictures"]'
    echo 'later' >"$home/Desktop/todo.txt"
    check "a file that is put there appears within seconds" \
        shows '[item["name"] for item in desktop] == ["Home", "notes.txt", "Pictures", "todo.txt"]'
    # The items stand in a column from the top left, 104 apart: the second one's middle.
    click 72,176
    check "a press selects an item" shows '[item["selected"] for item in desktop] == [False, True, False, False]'
    sleep 1
    check "one press opens nothing" [ -z "$(mark opened)" ]
    click 700,400
    check "a press beside the items takes the selection away" shows 'not any(item["selected"] for item in desktop)'
    # A second press soon after the first opens it. On a busy machine two presses can be
    # further apart than that: the second is then a first one, and the next opens.
    for _ in 1 2 3 4 5; do
        click 72,176; click 72,176
        sleep 0.7
        [ -n "$(mark opened)" ] && break
    done
    check "a second press opens the item with what the system has for it ($(mark opened))" \
        [ "$(mark opened)" = "$home/Desktop/notes.txt" ]
    rm -f "$marks/opened"
    rm -f "$home/Desktop/todo.txt"
    check "a file that is taken away is gone from the desktop" \
        shows '[item["name"] for item in desktop] == ["Home", "notes.txt", "Pictures"]'
    # What nothing opens: the fourth item, 104 below the third.
    echo 'x' >"$home/Desktop/zcannot-open"
    shows '[item["name"] for item in desktop][-1] == "zcannot-open"' >/dev/null
    for _ in 1 2 3 4 5; do
        click 72,384; click 72,384
        WAIT=3 shows 'toasts != []' >/dev/null && break
    done
    check "what nothing opens is said in a notification" \
        shows 'toasts == ["zcannot-open could not be opened"]'
    check "and nothing was opened" [ -z "$(mark opened)" ]
    # The notification's one button, "Dismiss", stands under its text.
    click 1176,103
    check "its button takes the notification away" shows 'toasts == []'
    rm -f "$home/Desktop/zcannot-open"
    shows '[item["name"] for item in desktop] == ["Home", "notes.txt", "Pictures"]' >/dev/null
    click 700,400

    # --- the launcher asks Amity
    key super+space
    check "Super+Space opens the launcher, asking Amity, with the keyboard" \
        shows 'launcher and launcher["mode"] == "amity" and comp["keyboard_focus"] == "layer:amity-launcher"'
    check "the recent projects are found, the most recently used first" \
        shows 'launcher["projects"] == ["tool", "web-shop"] and launcher["project"] == 0'
    check "it says who answers, where projects go and which tools there are" \
        shows 'launcher["link"] == "stand_in" and launcher["folder"] == "~/projects" and launcher["tools"] == ["Terminal"]'
    type_text 'Scaffold%20a%20game'
    check "typing goes to the request" shows 'launcher["query"] == "Scaffold a game"'
    key Return
    check "Enter sends it, and the stand-in for Amity Cloud answers as what it is" \
        shows 'launcher["notice"] and "stand-in" in launcher["notice"]["text"] and "Scaffold a game" in launcher["notice"]["text"] and not launcher["notice"]["failed"] and not launcher["busy"]'

    # --- actions on the highlighted project
    key Down
    check "Down highlights the next project" shows 'launcher["project"] == 1'
    key Down
    check "the highlight stops at the last project" shows 'launcher["project"] == 1'
    key 'ctrl+%60'
    check "Ctrl+\` opens a terminal and closes the launcher" shows 'launcher is None'
    sleep 0.5
    check "the terminal starts in the highlighted project ($(mark terminal))" [ "$(mark terminal)" = "$home/projects/web" ]

    # --- searching applications and files
    open_launcher
    key Tab
    check "Tab turns the launcher to searching, with every application listed" \
        shows 'launcher["mode"] == "search" and launcher["rows"] == ["Reporter", "Test Terminal"]'
    type_text report
    check "typing finds applications and files by name" \
        shows 'launcher["rows"] == ["Reporter", "quarterly-report.txt"] and launcher["selected"] == 0'
    key Down
    check "Down moves to the file" shows 'launcher["selected"] == 1'
    key Return
    check "Enter opens the file and closes the launcher" shows 'launcher is None'
    sleep 0.5
    check "the file is handed to the application set for it ($(mark opened))" \
        [ "$(mark opened)" = "$home/Documents/quarterly-report.txt" ]
    open_launcher
    key Tab
    type_text repo
    check "a search for an application lists it first" shows 'launcher["rows"][:1] == ["Reporter"]'
    key Return
    check "Enter starts the application" shows 'launcher is None'
    sleep 0.5
    check "the application was started" [ "$(mark reporter)" = started ]
    open_launcher
    key Tab
    key Tab
    check "Tab again goes back to asking Amity, with an empty field" \
        shows 'launcher["mode"] == "amity" and launcher["query"] == ""'

    # --- cloning a repository
    click 850,591
    check "a press on \"Clone repository\" asks for an address" shows 'launcher["mode"] == "clone"'
    type_text 'not%20an%20address'
    key Return
    check "what is not an address is refused, and nothing is run" \
        shows 'launcher["notice"] and launcher["notice"]["failed"] and "not the address" in launcher["notice"]["text"]'
    key ctrl+a
    type_text 'https://127.0.0.1:9/nothing.git'
    key Return
    check "a repository that cannot be reached is reported" \
        shows 'launcher["notice"] and launcher["notice"]["failed"] and "not cloned" in launcher["notice"]["text"] and not launcher["busy"]'
    # A repository of one empty commit, served on this machine over plain HTTP.
    local served=$runtime/served/demo.git server=
    git init -q --bare "$served"
    git -C "$served" symbolic-ref HEAD refs/heads/main
    git -C "$served" -c user.name=tester -c user.email=tester@example.org \
        commit-tree -m first "$(git -C "$served" hash-object -t tree -w /dev/null)" \
        | xargs git -C "$served" update-ref refs/heads/main
    git -C "$served" update-server-info
    (cd "$runtime/served" && exec python3 -m http.server 18080 --bind 127.0.0.1) >/dev/null 2>&1 &
    server=$!
    sleep 1
    key ctrl+a
    type_text 'http://127.0.0.1:18080/demo.git'
    key Return
    check "a repository is cloned into the projects folder and joins the projects" \
        shows 'launcher["notice"] and not launcher["notice"]["failed"] and launcher["projects"][:1] == ["demo"] and launcher["mode"] == "amity"'
    check "the clone is on the disk" [ -d "$home/projects/demo/.git" ]
    kill "$server" 2>/dev/null
    # Once more: the folder is there now. (Tab twice clears what was said, so that the
    # action is where it was.)
    key Tab
    key Tab
    shows 'launcher["mode"] == "amity" and launcher["notice"] is None' >/dev/null
    click 850,591
    shows 'launcher["mode"] == "clone"' >/dev/null
    type_text 'http://127.0.0.1:18080/demo.git'
    key Return
    check "a folder that is already there is not cloned over" \
        shows 'launcher["notice"] and launcher["notice"]["failed"] and "already there" in launcher["notice"]["text"] and not launcher["busy"]'
    key Escape
    check "Escape closes the launcher and gives the keyboard back" \
        shows 'launcher is None and comp["keyboard_focus"] != "layer:amity-launcher"'

    # --- the pointer
    open_launcher
    click 625,343
    check "a press on a kind of workspace chooses it" shows 'launcher["workspace"] == "game"'
    click 625,343
    check "a second press takes the choice back" shows 'launcher["workspace"] is None'
    # The second row of the projects: "tool", after the cloned "demo".
    click 500,535
    check "a press on a project opens it and closes the launcher" shows 'launcher is None'
    sleep 0.5
    check "the project's folder is handed to the application set for it ($(mark opened))" \
        [ "$(mark opened)" = "$home/projects/tool" ]
    open_launcher
    click 100,100
    check "a press beside the launcher closes it" shows 'launcher is None'

    # --- Amity cannot be reached (design screenshot 15)
    echo offline >"$runtime/link"
    WAIT=20 check "within seconds the taskbar says that Amity is offline" \
        shows 'taskbar["offline"] and taskbar["amity"] == "offline"'
    # What is typed before the launcher's field has the keyboard is lost: wait for it.
    open_launcher
    check "the launcher says so too" shows 'launcher["link"] == "offline"'
    type_text 'Explain%20the%20build%20error'
    key Return
    check "a request made now waits, and the dialog that explains it takes the launcher's place" \
        shows 'launcher is None and offline and offline["waiting"] == ["Explain the build error"] and comp["keyboard_focus"] == "layer:amity-offline"'
    check "the waiting request is kept on the disk" [ -s "$runtime/state/amity-queue.json" ]
    # Why: the stand-in acting offline, or no way to the internet where the test runs.
    check "the dialog says why, and when Amity last answered ($(python3 -c 'import json,sys; print((json.load(open(sys.argv[1])).get("offline") or {}).get("detail"))' "$runtime/shell.json" 2>/dev/null))" \
        shows '("stand-in" in offline["detail"] or "No internet" in offline["detail"]) and "last connected" in offline["detail"]'
    sleep 0.5
    # With one request waiting the dialog is where its reference has it: 560 by 416 at
    # 440, 170. "View" is at the right of the card of waiting requests.
    click 930,465
    check "\"View\" lists what waits" shows 'offline["listed"]'
    key Return
    check "\"Try again\" while Amity is still away leaves the dialog and the request" \
        shows 'offline and not offline["trying"] and len(offline["waiting"]) == 1'
    key Escape
    check "Escape closes the dialog and gives the keyboard back" \
        shows 'offline is None and comp["keyboard_focus"] != "layer:amity-offline"'
    # The field that says Amity is offline stands in the prompt's place, in the middle of
    # the taskbar.
    click 720,856
    check "a press on the taskbar's offline field opens the dialog again" \
        shows 'offline is not None and not offline["listed"]'
    sleep 0.5
    click 786,535
    check "\"Network settings\" closes the dialog" shows 'offline is None'
    sleep 0.5
    check "Settings was started on its network page ($(mark settings))" [ "$(mark settings)" = "--page network" ]
    # Amity is back.
    echo connected >"$runtime/link"
    WAIT=20 check "when Amity is back the taskbar says so, and what waited is sent and answered" \
        shows 'not taskbar["offline"] and toasts == ["Amity answered"]'
    check "nothing waits any more" [ ! -e "$runtime/state/amity-queue.json" ]

    # --- the shortcut sheet (design screenshot 27) and the shortcuts' own keys
    key super+slash
    check "Super+/ opens the shortcut sheet, with the keyboard in its search field" \
        shows 'sheet and len(sheet["rows"]) == 30 and comp["keyboard_focus"] == "layer:amity-shortcuts"'
    check "it lists the keys as they are" \
        shows 'sheet["keys"][sheet["rows"].index("Ask Amity")] == "Super Space" and sheet["keys"][sheet["rows"].index("Snap left / right")] == "Super ← →"'
    sleep 0.5
    type_text screen
    check "typing searches the shortcuts" shows 'sheet["query"] == "screen" and sheet["rows"] == ["Lock screen", "Screenshot"]'
    key super+slash
    check "the same keys close the sheet again" \
        shows 'sheet is None and comp["keyboard_focus"] != "layer:amity-shortcuts"'
    key super+slash
    shows 'sheet is not None' >/dev/null
    key super+space
    check "opening the launcher takes the sheet's place" shows 'sheet is None and launcher is not None'
    key super+slash
    check "and the sheet takes the launcher's" shows 'launcher is None and sheet is not None'
    check "Escape closes the sheet" escape_from amity-shortcuts 'sheet is None'
    rm -f "$marks/settings" "$marks/terminal"
    key super+i
    sleep 1
    check "Super+I starts Settings ($(mark settings))" [ -e "$marks/settings" ]
    key ctrl+alt+t
    sleep 1
    check "Ctrl+Alt+T starts a terminal in the home directory ($(mark terminal))" [ "$(mark terminal)" = "$home" ]

    # --- shortcuts as the user changed them (Settings > Keyboard & shortcuts writes this file)
    cat >"$runtime/config/shortcuts.json" <<EOF
{
  "keys": { "ask_amity": "super+g", "shortcut_sheet": "ctrl+shift+slash" },
  "custom": [ { "name": "Reporter", "command": "$tools/fake-reporter", "keys": "super+shift+r" } ]
}
EOF
    sleep 1.5
    rm -f "$marks/reporter"
    key super+shift+r
    sleep 1
    check "a shortcut the user added runs its command" [ "$(mark reporter)" = started ]
    key super+g
    check "Ask Amity has the keys the user gave it" \
        shows 'launcher is not None and comp["keyboard_focus"] == "layer:amity-launcher"'
    key super+g
    shows 'launcher is None' >/dev/null
    key super+space
    sleep 1
    check "and no longer the keys it had" shows 'launcher is None'
    key ctrl+shift+slash
    check "the sheet opens on its new keys and shows the changed ones" \
        shows 'sheet and sheet["keys"][sheet["rows"].index("Ask Amity")] == "Super G" and sheet["keys"][sheet["rows"].index("Shortcut sheet")] == "Ctrl Shift /"'
    escape_from amity-shortcuts 'sheet is None' >/dev/null
    rm -f "$runtime/config/shortcuts.json"
    sleep 1.5
    key super+space
    check "without the file the shortcuts have their own keys again" shows 'launcher is not None'
    escape_from amity-launcher 'launcher is None' >/dev/null

    # --- while Settings waits for the new keys of a shortcut, the shortcuts are off
    echo "{ \"paused_until\": $(( $(date +%s) + 4 )) }" >"$runtime/config/shortcuts.json"
    sleep 0.5
    key super+space
    sleep 1
    check "shortcuts that are paused do nothing" shows 'launcher is None'
    sleep 4
    key super+space
    check "the pause ends by itself" shows 'launcher is not None'
    escape_from amity-launcher 'launcher is None' >/dev/null
    rm -f "$runtime/config/shortcuts.json"

    # --- the keyboard's layout (Settings > Keyboard & shortcuts writes this file)
    echo '{ "layout": "de" }' >"$runtime/config/keyboard.json"
    sleep 0.5
    key super+space
    shows 'launcher and comp["keyboard_focus"] == "layer:amity-launcher"' >/dev/null
    sleep 0.5
    # The key that types "y" on a US keyboard types "z" on a German one.
    type_text y
    check "the chosen layout is the keyboard's from the next key on" shows 'launcher["query"] == "z"'
    key super+shift+space
    type_text y
    check "Super+Shift+Space switches to the common layout" shows 'launcher["query"] == "zy"'
    # Another repeat rate for the same layouts: the keyboard stays on the layout the user
    # switched to (a new keymap would put it back on the first).
    echo '{ "layout": "de", "repeat_rate": 20 }' >"$runtime/config/keyboard.json"
    sleep 0.5
    type_text y
    check "a change of the repeat alone keeps the layout that was switched to" \
        shows 'launcher["query"] == "zyy" and comp["keyboard"]["repeat_rate"] == 20'
    key super+shift+space
    type_text y
    check "and Super+Shift+Space goes back" shows 'launcher["query"] == "zyyz"'
    key Escape
    shows 'launcher is None' >/dev/null
    rm -f "$runtime/config/keyboard.json"
    sleep 0.5
    key super+space
    # Typed before the launcher's field has the keyboard, the key would go nowhere.
    shows 'launcher and comp["keyboard_focus"] == "layer:amity-launcher"' >/dev/null
    sleep 0.5
    type_text y
    check "without the file the keyboard is the usual one" shows 'launcher["query"] == "y"'
    key Escape
    shows 'launcher is None' >/dev/null

    # --- the power dialog
    key ctrl+alt+Delete
    check "Ctrl+Alt+Delete opens the power dialog on \"Shut down\", with the keyboard" \
        shows 'power and power["choice"] == "shut_down" and comp["keyboard_focus"] == "layer:amity-power"'
    key Right
    check "Right moves to \"Restart\"" shows 'power["choice"] == "restart"'
    key Return
    check "Enter carries the choice out and closes the dialog" shows 'power is None'
    check "the system was asked to restart ($(mark systemctl))" [ "$(mark systemctl)" = reboot ]
    key ctrl+alt+Delete
    shows 'power is not None' >/dev/null
    key Right; key Right; key Right; key Right
    check "the choice stops at \"Sign out\"" shows 'power["choice"] == "sign_out"'
    key Return
    check "signing out without a known session is refused and said so" \
        shows 'power and power["error"] and "session" in power["error"]'
    check "no session was ended" [ ! -e "$marks/loginctl" ]
    # Without unsaved work the dialog is shorter and lower than in its reference: the
    # tiles are around y 380 and the buttons around y 480 (the error adds a line).
    click 794,380
    check "a press on a tile chooses it" shows 'power["choice"] == "sleep" and power["error"] is None'
    click 885,479
    check "\"Cancel\" closes the dialog and nothing is run" shows 'power is None'
    check "the system was not asked to sleep" [ "$(mark systemctl)" = reboot ]
    key ctrl+alt+Delete
    shows 'power is not None' >/dev/null
    key Escape
    check "Escape closes the dialog" shows 'power is None and comp["keyboard_focus"] != "layer:amity-power"'

    grep -E "panicked|ERROR" "$runtime/comp.log" | head -5
    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    [ "$status" = 0 ] && rm -rf "$runtime" || echo "logs kept in $runtime"
    return "$status"
}
main "$@"
