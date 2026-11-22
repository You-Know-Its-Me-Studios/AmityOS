#!/bin/bash
# Functional checks of Settings > Keyboard & shortcuts (design screenshot 33) on the
# headless compositor: the page is pressed and typed at through the compositor's test
# input, and what it stores (keyboard.json, shortcuts.json) and what the compositor and
# the shell then do is read back. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/settings_test.sh
#
# Nothing here reaches the real system: the home directory, the settings and the command
# of the shortcut that is added are made for the test.
#
# The screen is taller than a real one and the window fills it, so that the whole page is
# in view: the test input cannot scroll. Places are worked out from where the window is.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-settings" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-settings first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-settingstest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home config=$runtime/config marks=$runtime/marks tools=$runtime/bin status=0
    mkdir -p "$home" "$config" "$marks" "$tools" "$runtime/share"
    printf '#!/bin/sh\necho started >%s\n' "'$marks/noted'" >"$tools/fakenotes"; chmod +x "$tools/fakenotes"

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    local height=1900
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=tester PATH="$tools:$PATH" XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" \
        AMITY_COMP_HEADLESS_SIZE=1440x$height AMITY_COMP_HEADLESS_SCALE=1 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of what the shell shows
    # (`launcher`, ...), of the compositor's state (`comp`), of what Settings shows of its
    # page (`page`: which shortcut waits for keys, why keys were refused) and of what it
    # stored (`keyboard`, `shortcuts`: the files' contents, empty when there is no file):
    # 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/shell.json" "$runtime/debug.sock" "$config" "$1" "${WAIT:-10}" "$runtime/settings.json" <<'PY'
import json, socket, sys, time
path, sock, config, expression = sys.argv[1:5]
tries = int(float(sys.argv[5]) * 5)
shown = sys.argv[6]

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

def stored(name):
    try:
        return json.load(open(f'{config}/{name}.json'))
    except Exception:
        return {}

def page():
    try:
        return json.load(open(shown)).get('keyboard', {})
    except Exception:
        return {}

last = None
for _ in range(tries):
    try:
        names = dict(json.load(open(path)), comp=compositor(), keyboard=stored('keyboard'), shortcuts=stored('shortcuts'),
                     page=page())
        last = {'keyboard': names['keyboard'], 'shortcuts': names['shortcuts'], 'page': names['page'],
                'applied': names['comp'].get('keyboard'), 'focus': names['comp'].get('keyboard_focus')}
        if eval(expression, {}, names):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:700])
sys.exit(1)
PY
    }
    key() { request "/key?$1" >/dev/null; }
    type_text() { request "/type?$1" >/dev/null; }
    click() { request "/click?$1,$2" >/dev/null; }
    capture() { request "/capture?$1" >/dev/null; sleep 1.5; }

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    local socket; socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
    env -u DISPLAY HOME="$home" USER=tester PATH="$tools:$PATH" XDG_RUNTIME_DIR="$runtime" \
        WAYLAND_DISPLAY="$socket" AMITY_CONFIG_DIR="$config" \
        AMITY_SETTINGS_STATE_FILE="$runtime/settings.json" \
        "$bin/amity-settings" --page keyboard >"$runtime/settings.log" 2>&1 &
    local settings=$!
    WAIT=60 check "Settings opens on Keyboard & shortcuts" \
        shows 'comp["windows"] and comp["windows"][0]["has_content"] and comp["keyboard_focus"].startswith("window")'
    sleep 1
    key super+Up
    check "the window fills the screen" shows 'comp["windows"][0]["tiling"] == "maximized"'
    sleep 1.5
    check "opening the page stores nothing" [ -z "$(ls "$config")" ]

    # Where things are: the page's content ends 41 from the window's right edge, and the
    # reference has the window's top at 40, so its heights are taken 40 less.
    local geometry; geometry=$(request /state | python3 -c 'import json,sys; print(*json.load(sys.stdin)["windows"][0]["geometry"])')
    local wx wy ww wh; read -r wx wy ww wh <<<"$geometry"
    local right=$((wx + ww - 41)) left=$((wx + 301)) top=$((wy - 40))
    echo "   the window is at $wx,$wy and $ww x $wh"
    slot() { click $((right - 50)) $((top + 428 + 58 * $1)); }    # the keys of the shortcut in row N
    local custom_row=$((top + 428 + 58 * 20))                     # the row after the 20 of the system

    # --- the keyboard's repeat: a press on a slider's track
    click $((right - 584 + 529 / 4)) $((top + 264))
    check "a press on the repeat rate's track stores the rate there (a quarter: 12 a second)" \
        shows 'keyboard.get("repeat_rate") == 12'
    click $((right - 580 + 521 / 2)) $((top + 310))
    check "and on the delay's track the delay (the middle: 450 ms)" shows 'keyboard.get("repeat_delay") == 450'
    key shift
    check "the compositor repeats keys as Settings stored it, from the next key on" \
        shows 'comp["keyboard"]["repeat_rate"] == 12 and comp["keyboard"]["repeat_delay"] == 450'

    # --- new keys for a shortcut
    slot 1
    check "a press on a shortcut's keys makes it wait for keys and turns the system's shortcuts off" \
        shows 'page["waiting_for_keys"] == "Workspace overview" and shortcuts.get("paused_until", 0) > __import__("time").time()'
    sleep 0.3
    key super+space
    check "keys that are taken reach Settings, which says whose they are" \
        shows 'page["refused"] == "Super + Space is used by “Open Amity”" and page["waiting_for_keys"]'
    sleep 1
    check "and nothing opens and nothing changes" \
        shows 'launcher is None and not shortcuts.get("keys") and "paused_until" in shortcuts'
    key super+KP_Enter
    check "a key of the number pad is refused as one" \
        shows 'page["refused"] == "Keys of the number pad cannot be part of a shortcut." and not shortcuts.get("keys")'
    key super+y
    check "free keys are taken and stored, and the shortcuts are on again" \
        shows 'shortcuts.get("keys") == {"overview": "super+y"} and "paused_until" not in shortcuts and page["waiting_for_keys"] is None'
    slot 0
    shows '"paused_until" in shortcuts' >/dev/null
    sleep 0.3
    key super+g
    check "Open Amity gets other keys" shows 'shortcuts["keys"].get("ask_amity") == "super+g" and "paused_until" not in shortcuts'
    sleep 0.5
    key super+g
    check "and the compositor acts on them at once: the launcher opens on Super+G" \
        shows 'launcher is not None and comp["keyboard_focus"] == "layer:amity-launcher"'
    key Escape
    shows 'launcher is None' >/dev/null
    key super+space
    sleep 1
    check "and no longer on Super+Space" shows 'launcher is None'

    # --- keys the compositor keeps for itself
    slot 2
    shows 'page["waiting_for_keys"] == "Snap layouts"' >/dev/null
    sleep 0.3
    key alt+shift+Tab
    sleep 1
    check "the window switcher keeps its keys: they are not given to Settings" \
        shows 'len(shortcuts["keys"]) == 2 and "Tab" not in str(page.get("refused"))'
    # The switcher has the keyboard for a moment, which can end the wait; Escape does
    # otherwise.
    key Escape
    shows '"paused_until" not in shortcuts and page["waiting_for_keys"] is None' >/dev/null
    click $((left + 200)) $((top + 130))
    shows 'comp["keyboard_focus"].startswith("window")' >/dev/null

    # --- giving up
    slot 2
    shows 'page["waiting_for_keys"] == "Snap layouts"' >/dev/null
    sleep 0.3
    key Escape
    check "Escape ends the wait and changes nothing" \
        shows '"paused_until" not in shortcuts and len(shortcuts["keys"]) == 2 and page["waiting_for_keys"] is None'
    slot 2
    shows '"paused_until" in shortcuts' >/dev/null
    sleep 0.3
    click 720 $((height - 44))
    check "so does the keyboard going elsewhere (a press on the taskbar's field opens the launcher)" \
        shows 'launcher is not None and "paused_until" not in shortcuts and len(shortcuts["keys"]) == 2'
    # A key pressed before the launcher has the keyboard would go to what had it before.
    shows 'comp["keyboard_focus"] == "layer:amity-launcher"' >/dev/null
    sleep 0.3
    key Escape
    shows 'launcher is None' >/dev/null
    click $((left + 200)) $((top + 130))
    shows 'comp["keyboard_focus"].startswith("window")' >/dev/null

    # --- a shortcut of the user's own
    click $((right - 87)) $((top + 372))
    check "Add custom shortcut adds a shortcut without name, command or keys" \
        shows 'shortcuts.get("custom") == [{"name": "", "command": "", "keys": None}]'
    sleep 0.5
    capture "$runtime/page.ppm"
    click $((left + 60)) $custom_row
    sleep 0.3
    type_text notes
    check "its name is typed into its row" shows 'shortcuts["custom"][0]["name"] == "notes"'
    click $((left + 260)) $custom_row
    sleep 0.3
    type_text fakenotes
    check "and its command" shows 'shortcuts["custom"][0]["command"] == "fakenotes"'
    click $((right - 85)) $custom_row
    shows '"paused_until" in shortcuts' >/dev/null
    sleep 0.3
    key super+g
    check "keys another shortcut has are refused for it too" \
        shows 'page["refused"] == "Super + G is used by “Open Amity”" and shortcuts["custom"][0]["keys"] is None and "paused_until" in shortcuts and launcher is None'
    key super+shift+n
    check "it takes free keys" shows 'shortcuts["custom"][0]["keys"] == "super+shift+n" and "paused_until" not in shortcuts'
    sleep 0.5
    key super+shift+n
    sleep 1
    check "and its keys run its command ($(cat "$marks/noted" 2>/dev/null))" [ "$(cat "$marks/noted" 2>/dev/null)" = started ]
    click $((right - 30)) $custom_row
    check "its × removes it" shows 'shortcuts.get("custom") == []'

    # --- the layout, last: what is typed after it depends on it
    # The first of the system's layouts by title; `custom` is not one the system has.
    local first; first=$(python3 - <<'PY'
import re
lines = open('/usr/share/X11/xkb/rules/evdev.lst', encoding='utf-8').read().split('! layout')[1].split('!')[0].splitlines()
layouts = sorted((m.group(2).strip(), m.group(1)) for m in (re.match(r'\s*(\S+)\s+(.+)', line) for line in lines)
                 if m and m.group(1) != 'custom')
print(layouts[0][1], layouts[0][0])
PY
)
    local name=${first%% *} title=${first#* }
    click $((right - 80)) $((top + 209))
    sleep 1
    # The pointer rests on the menu: its scroll bar is in the picture.
    request "/pointer?$((right - 100)),$((top + 226 + 4 + 6 + 35 * 4))" >/dev/null
    sleep 0.5
    capture "$runtime/menu.ppm"
    click $((right - 100)) $((top + 226 + 4 + 6 + 17))
    check "the first layout of the list is chosen from the menu ($title: $name)" \
        shows "keyboard.get('layout') == '$name'"
    key shift
    check "and the compositor has it, with English (US) to switch to" \
        shows "comp['keyboard']['layouts'] == '$name,us'"
    if [ "$name" = al ]; then
        key super+g
        shows 'launcher and comp["keyboard_focus"] == "layer:amity-launcher"' >/dev/null
        sleep 0.5
        # The key that types "y" on a US keyboard types "z" on an Albanian one.
        type_text y
        check "what is typed is typed on that layout" shows 'launcher["query"] == "z"'
        key Escape
        shows 'launcher is None' >/dev/null
        click $((left + 200)) $((top + 130))
        shows 'comp["keyboard_focus"].startswith("window")' >/dev/null

        # A key that gives a letter outside ASCII on this layout ("ë", where English has
        # ";"): Settings and the compositor must write it the same way, as the key
        # English has there.
        slot 0
        shows 'page["waiting_for_keys"] == "Open Amity"' >/dev/null
        sleep 0.3
        key super+semicolon
        check "a key of the chosen layout that English does not have is stored as the key English has there" \
            shows 'shortcuts["keys"].get("ask_amity") == "super+semicolon" and page["waiting_for_keys"] is None'
        sleep 0.5
        key super+semicolon
        check "and the compositor acts on that key of the chosen layout" \
            shows 'launcher is not None and comp["keyboard_focus"] == "layer:amity-launcher"'
        key Escape
        shows 'launcher is None' >/dev/null
        click $((left + 200)) $((top + 130))
        shows 'comp["keyboard_focus"].startswith("window")' >/dev/null
    fi

    # --- the window is closed while a shortcut waits for keys
    slot 3
    shows '"paused_until" in shortcuts' >/dev/null
    sleep 0.3
    click $((wx + ww - 26)) $((wy + 23))
    check "closing the window ends the wait: the shortcuts are not left off" \
        shows '"paused_until" not in shortcuts and not comp["windows"]'

    if [ "${AMITY_TEST_KEEP:-0}" = 1 ]; then
        mkdir -p /mnt/f/AmityOS/.cache/tmp/settings-test
        cp -f "$runtime"/*.ppm "$runtime"/*.log "$config"/*.json /mnt/f/AmityOS/.cache/tmp/settings-test/ 2>/dev/null
    fi
    kill "$settings" 2>/dev/null
    kill "$compositor" 2>/dev/null
    wait "$compositor" 2>/dev/null
    if [ "$status" != 0 ]; then
        echo "--- settings log"; tail -n 8 "$runtime/settings.log"
        echo "--- compositor log"; grep -v "^$" "$runtime/comp.log" | tail -n 8
    fi
    rm -rf "$runtime"
    return "$status"
}
main "$@"; exit
