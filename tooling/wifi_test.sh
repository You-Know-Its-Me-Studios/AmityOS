#!/bin/bash
# Functional checks of the Wi-Fi picker above the taskbar's Wi-Fi button (design
# screenshot 24) on the headless compositor. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/wifi_test.sh
#
# The build machine has no Wi-Fi, no battery, no sound server and no NetworkManager, so
# the session runs on the stand-in computer of tooling/stand-ins/computer.sh: the
# kernel's lists of devices are the test's own (in a mount namespace of its own), and
# `nmcli` and `wpctl` are stand-ins that answer from files and write down what they were
# asked. What the shell does with their answers is what it does with the real ones;
# whether the real `nmcli` answers as the stand-in does is not tested here.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] || { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-wifitest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer marks=$runtime/marks status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share" "$marks"
    stand_in_computer "$computer"
    # Settings is a stand-in too: it writes down the page it was asked for.
    printf '#!/bin/sh\necho "$*" >"%s/settings"\n' "$marks" >"$computer/bin/amity-settings"
    chmod +x "$computer/bin/amity-settings"
    local log=$computer/nmcli.log

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    on_stand_in_computer "$computer" env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME \
        -u XDG_SESSION_ID HOME="$home" USER=tester XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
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
    # (`wifi`, `taskbar`, `launcher`, `toasts`, ...), of the compositor's state (`comp`),
    # of what the stand-in `nmcli` was asked (`asked`, its lines) and of its networks
    # (`neighbourhood`): 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/shell.json" "$runtime/debug.sock" "$1" "${WAIT:-10}" "$log" "$computer/nmcli.json" <<'PY'
import json, socket, sys, time
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 5)
log, neighbourhood = sys.argv[5:7]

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

def lines(name):
    try:
        return open(name, encoding='utf-8').read().splitlines()
    except OSError:
        return []

last = None
for _ in range(tries):
    try:
        state = json.load(open(path))
        names = dict(state, comp=compositor(), asked=lines(log),
                     neighbourhood=json.load(open(neighbourhood)))
        last = {key: state.get(key) for key in ('wifi', 'taskbar', 'toasts')}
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
    type_text() { request "/type?$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$1")" >/dev/null; }
    # Waits until the picker is on the screen and has the keyboard: a key or a press sent
    # before its surface is there goes to what was there before.
    opened() {
        shows 'wifi is not None and comp["keyboard_focus"] == "layer:amity-wifi"' >/dev/null
        sleep 0.3
    }
    closed() {
        shows 'wifi is None and "amity-wifi" not in str(comp.get("outputs"))' >/dev/null
        sleep 0.3
    }
    # Where a part of the picker is, from the place of its panel on the screen (its left
    # and top): the picker grows and shrinks with what it lists.
    panel() { python3 -c 'import json, sys; print(*json.load(open(sys.argv[1]))["wifi"]["panel"])' "$runtime/shell.json"; }
    at() {  # at DX DY: presses the point DX, DY from the panel's top left corner
        local left top width height
        read -r left top width height < <(panel)
        click $((left + $1)) $((top + $2))
    }
    # The Wi-Fi symbol stands left of the volume and the battery, which stand left of the
    # clock: its place moves with the width of the clock's text, so it is looked for in
    # a frame of the screen. Its button is 40 by 40 around it.
    local button_x= button_y=
    find_button() {
        local frame=$runtime/frame.ppm found=
        for _ in 1 2 3 4 5; do
            rm -f "$frame"
            request "/capture?$frame" >/dev/null
            for _ in $(seq 1 40); do [ -s "$frame" ] && break; sleep 0.25; done
            sleep 0.3
            found=$(python3 /mnt/f/AmityOS/tooling/stand-ins/find_symbols.py "$frame" wifi 2>/dev/null) && break
        done
        read -r button_x button_y <<<"$found"
        [ -n "$button_x" ]
    }

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    check "the taskbar shows the computer's Wi-Fi as connected, with its battery and volume" \
        shows 'taskbar["status"]["wifi"] is True and abs(taskbar["status"]["volume"] - 0.62) < 1e-4 and abs(taskbar["status"]["battery"][0] - 0.84) < 1e-4 and taskbar["status"]["battery"][1] is False'
    sleep 1
    check "the Wi-Fi symbol is drawn left of the volume and the battery" find_button

    # --- the picker opens above its button and lists the networks
    click $button_x $button_y
    check "a press on the Wi-Fi symbol opens the picker, with the keyboard, its button drawn pressed" \
        shows 'wifi and taskbar["wifi_open"] and comp["keyboard_focus"] == "layer:amity-wifi"'
    check "it shows the network the computer is connected to, with its address" \
        shows 'wifi["read"] and wifi["enabled"] and wifi["connected"] == "Harbour 5G" and wifi["address"] == "192.168.0.18"'
    check "the others in reach, the strongest first, and none that does not say its name" \
        shows 'wifi["others"] == ["Harbour Guest", "Print Room", "Corner Cafe", "Lab 6"]'
    check "its panel stands above the taskbar, its right edge just before the button" \
        shows 'abs(wifi["button"] - ('"$button_x"' - 20)) <= 1.5 and wifi["panel"][1] + wifi["panel"][3] == 900 - 76 - 16 and wifi["panel"][0] + wifi["panel"][2] == round(wifi["button"]) - 3'
    check "NetworkManager was asked for the networks and nothing else" \
        shows 'asked and all(" list" in line or " status" in line or " radio" in line or " show " in line or line.endswith(" show") for line in asked)'

    # --- a secured network asks for its password
    at 30 246
    check "a press on a secured network opens it for its password" \
        shows 'wifi["chosen"] == "Harbour Guest" and wifi["password_length"] == 0'
    sleep 0.3
    type_text "welcome aboard"
    check "what is typed goes into the password's field, hidden" \
        shows 'wifi["password_length"] == 14 and not wifi["shown"]'
    check "and is not written down anywhere" \
        shows '"welcome aboard" not in open("'"$runtime"'/shell.json").read()'
    key Escape
    check "Escape takes back what was opened, and the picker stays" \
        shows 'wifi and wifi["chosen"] is None and wifi["password_length"] == 0'

    # --- the keyboard goes through the picker's controls: the switch, Disconnect, the
    # networks, then the two links
    for chord in Tab Tab Tab Tab shift+Tab Return; do key "$chord"; sleep 0.25; done
    check "Tab and Shift+Tab go through the picker's controls in their order; Enter presses the one with the keyboard" \
        shows 'wifi["chosen"] == "Harbour Guest"'
    sleep 0.3
    type_text "x"
    check "the password's field then has the keyboard" shows 'wifi["password_length"] == 1'
    key Escape
    shows 'wifi["chosen"] is None' >/dev/null
    at 30 246
    shows 'wifi["chosen"] == "Harbour Guest"' >/dev/null
    sleep 0.3
    type_text "welcome aboarx"
    key Return
    check "Enter connects; a wrong password is said to be wrong" \
        shows 'wifi["problem"] == "The password was not accepted." and wifi["busy"] is None'
    check "and the network is not kept with it" \
        shows '"Harbour Guest" not in neighbourhood.get("kept", []) and any(line.startswith("connection delete uuid ") for line in asked)'
    check "the password went to NetworkManager in a file only the user could read, never on its command line" \
        shows 'any("passwd-file FILE" in line and "mode 600" in line for line in asked) and not any("welcome" in line for line in asked)'
    check "the file is gone again" shows 'not [name for name in __import__("os").listdir("'"$runtime"'") if name.startswith("amity-net-")]'
    # The field still has what was typed: it is made right.
    shows 'wifi["chosen"] == "Harbour Guest" and wifi["password_length"] == 14' >/dev/null
    key BackSpace
    type_text "d"
    key Return
    check "with the right password it connects" \
        shows 'neighbourhood["connected"] == "Harbour Guest" and wifi["connected"] == "Harbour Guest" and wifi["problem"] is None'
    check "the network is kept, as a network of WPA2" \
        shows '"Harbour Guest" in neighbourhood["kept"] and neighbourhood["profiles"]["Harbour Guest"]["key-mgmt"] == "wpa-psk"'
    check "and the one it was connected to is listed with the others" \
        shows '"Harbour 5G" in wifi["others"] and wifi["chosen"] is None and wifi["password_length"] == 0'

    # --- a kept network needs nothing typed, nor does an open one
    local row
    row=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["wifi"]["others"].index("Harbour 5G"))' "$runtime/shell.json")
    at 30 $((246 + row * 45))
    check "a kept network is connected to at once" \
        shows 'neighbourhood["connected"] == "Harbour 5G" and wifi["connected"] == "Harbour 5G" and wifi["chosen"] is None'
    row=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["wifi"]["others"].index("Corner Cafe"))' "$runtime/shell.json")
    at 30 $((246 + row * 45))
    check "so is an open one, which is kept without a password" \
        shows 'neighbourhood["connected"] == "Corner Cafe" and neighbourhood["profiles"]["Corner Cafe"]["key-mgmt"] is None'

    # --- a kept network whose password NetworkManager does not have
    neighbourhood() {  # neighbourhood PYTHON: changes the stand-in's networks, in one step
        python3 - "$computer/nmcli.json" "$1" <<'PY'
import json, os, sys
state = json.load(open(sys.argv[1]))
exec(sys.argv[2])
json.dump(state, open(sys.argv[1] + '.test', 'w'))
os.replace(sys.argv[1] + '.test', sys.argv[1])
PY
    }
    neighbourhood 'state["kept"].append("Print Room")'
    sleep 3.5
    row=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["wifi"]["others"].index("Print Room"))' "$runtime/shell.json")
    at 30 $((246 + row * 45))
    check "a kept network NetworkManager has no password for is opened for its password, and stays kept" \
        shows 'wifi["chosen"] == "Print Room" and "does not have it" in (wifi["problem"] or "") and "Print Room" in neighbourhood["kept"]'
    key Escape
    shows 'wifi["chosen"] is None' >/dev/null

    # --- a request outlasts the picker
    neighbourhood 'state["slow"] = 6'
    row=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["wifi"]["others"].index("Lab 6"))' "$runtime/shell.json")
    at 30 $((246 + row * 45))
    shows 'wifi["chosen"] == "Lab 6"' >/dev/null
    sleep 0.3
    type_text "six by nine is 42"
    key Return
    check "while it connects the picker says so" shows 'wifi["busy"] == "Connecting to Lab 6…"'
    key Escape
    shows 'wifi["chosen"] is None' >/dev/null
    sleep 0.3
    key Escape
    closed
    click $button_x $button_y
    opened
    check "opened again before connecting ended, it says that it is still connecting" \
        shows 'wifi["busy"] == "Connecting to Lab 6…"'
    at 30 246
    WAIT=15 check "when connecting ends it shows the network, and nothing else was asked meanwhile" \
        shows 'wifi["busy"] is None and wifi["connected"] == "Lab 6" and sum(1 for line in asked if "connection up" in line) == 6'
    neighbourhood 'state["slow"] = 0'

    # --- leaving, switching off and on
    at 304 101
    check "Disconnect leaves the network" \
        shows 'neighbourhood["connected"] is None and wifi["connected"] is None and any(line.startswith("--wait 10 device disconnect wlan0") for line in asked)'
    at 334 35
    check "the switch turns Wi-Fi off, and the list says so" \
        shows 'neighbourhood["enabled"] is False and wifi["enabled"] is False and wifi["others"] == []'
    at 334 35
    check "and on again" shows 'neighbourhood["enabled"] is True and wifi["enabled"] and len(wifi["others"]) >= 4'

    # --- a network that does not say its name
    read -r _ _ _ height < <(panel)
    at 60 $((height - 35))
    check "\"Join other network…\" asks for a network's name" shows 'wifi["naming"] == ""'
    sleep 0.3
    type_text "Back Room"
    key Tab
    type_text "quiet please"
    check "Tab goes on to its password" shows 'wifi["naming"] == "Back Room" and wifi["password_length"] == 12'
    key Return
    check "and Enter connects to it as a network that does not say its name" \
        shows 'neighbourhood["connected"] == "Back Room" and neighbourhood["profiles"]["Back Room"]["hidden"] and wifi["naming"] is None'

    # --- NetworkManager's answers change while the picker is open
    python3 - "$computer/nmcli.json" <<'PY'
import json, sys
state = json.load(open(sys.argv[1]))
state['networks'].append({"ssid": "Bus Stop", "signal": 91, "security": "", "frequency": 2412, "rate": 54})
# In one step: the stand-in may be reading the file just now.
json.dump(state, open(sys.argv[1] + '.test', 'w'))
__import__('os').replace(sys.argv[1] + '.test', sys.argv[1])
PY
    WAIT=12 check "a network that comes in reach is listed while the picker is open" \
        shows 'wifi["others"][0] == "Bus Stop"'

    # --- closing, and the other dialogs
    read -r _ _ _ height < <(panel)
    at 330 $((height - 35))
    check "\"Network settings\" opens Settings at its network page and closes the picker" \
        shows 'wifi is None and open("'"$marks"'/settings").read().split() == ["--page", "network"]'
    closed
    click $button_x $button_y
    opened
    click 200 300
    check "a press beside the picker closes it" shows 'wifi is None and not taskbar["wifi_open"]'
    closed
    click $button_x $button_y
    opened
    click $button_x $button_y
    check "so does a second press on its button" shows 'wifi is None'
    closed
    click $button_x $button_y
    opened
    key Escape
    check "and Escape" shows 'wifi is None'
    closed
    click $button_x $button_y
    opened
    key super+space
    check "the launcher takes the picker's place" shows 'wifi is None and launcher is not None'
    shows 'comp["keyboard_focus"] == "layer:amity-launcher"' >/dev/null
    sleep 0.5
    key Escape
    shows 'launcher is None and "amity-launcher" not in str(comp.get("outputs"))' >/dev/null
    sleep 0.5

    # --- without NetworkManager
    mv "$computer/bin/nmcli" "$computer/bin/nmcli.away"
    click $button_x $button_y
    check "without NetworkManager the picker says the networks cannot be read" \
        shows 'wifi and wifi["read"] and wifi["says"] and wifi["others"] == [] and wifi["connected"] is None'
    key Escape
    mv "$computer/bin/nmcli.away" "$computer/bin/nmcli"

    kill "$compositor" 2>/dev/null
    wait "$compositor" 2>/dev/null
    if [ "$status" != 0 ]; then
        echo "--- compositor log"; grep -v "^$" "$runtime/comp.log" | tail -n 8
        echo "--- asked of nmcli"; tail -n 12 "$log"
    fi
    rm -rf "$runtime"
    return "$status"
}
main "$@"; exit
