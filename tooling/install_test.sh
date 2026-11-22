#!/bin/bash
# Functional checks of installing an application and of permission prompts (design
# screenshot 22) on the headless compositor, with the stand-in computer's Flatpak (a remote
# that offers one application, its AppStream data in the home): the shell is asked over
# D-Bus to install it; the dialog shows what Flatpak and AppStream say of it and what it
# asks for; a permission turned off is taken back with an override after it is installed;
# an application no remote offers is refused with the reason. The desktop portal's back end
# shows a permission prompt and answers the portal with what the user chose. Runs inside the
# build root:
#
#   tooling/dev.sh run bash tooling/install_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries or the tools are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] ||
        { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    command -v dbus-daemon >/dev/null && command -v dbus-send >/dev/null && command -v gdbus >/dev/null ||
        { echo "NOT RUN: the build root has no dbus-daemon, dbus-send or gdbus"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-installtest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share" "$runtime/state"
    stand_in_computer "$computer"
    stand_in_appstream "$home"
    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >"$runtime/bus.log" 2>&1 &
    local bus=$!
    export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    on_stand_in_computer "$computer" env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME \
        -u XDG_SESSION_ID HOME="$home" USER=tester XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    click() { request "/click?$1,$2" >/dev/null; sleep 0.3; }
    key() { request "/key?$1" >/dev/null; }
    install() {
        dbus-send --session --type=method_call --dest=org.amityos.Shell /org/amityos/Shell \
            org.amityos.Shell.Install "string:$1"
    }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of the shell (`shell`,
    # `dialog`, `prompt`), of the compositor (`comp`), of what the stand-in `flatpak` was
    # asked (`asked`) and of what the portal was answered (`answers`): 10 seconds, or WAIT.
    shows() {
        python3 - "$runtime/debug.sock" "$1" "${WAIT:-10}" "$computer" "$runtime" <<'PY'
import json, os, socket, sys, time
sock, expression = sys.argv[1:3]
tries = int(float(sys.argv[3]) * 5)
computer, runtime = sys.argv[4:6]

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

def lines(path):
    return open(path, encoding='utf-8').read().splitlines() if os.path.exists(path) else []

last = None
for _ in range(tries):
    try:
        comp = compositor()
        try:
            shell = json.load(open(os.path.join(runtime, 'shell.json')))
        except (OSError, ValueError):
            shell = {}
        install = shell.get('install') or {}
        names = dict(comp=comp, shell=shell, dialog=install.get('dialog'), prompt=install.get('prompt'),
                     waiting=install.get('waiting'), toasts=shell.get('toasts', []),
                     asked=lines(os.path.join(computer, 'flatpak.log')),
                     answers=[open(os.path.join(runtime, name)).read().strip()
                              for name in sorted(os.listdir(runtime)) if name.startswith('answer-')],
                     flatpak=json.load(open(os.path.join(computer, 'flatpak.json'))), json=json)
        last = {'install': install, 'toasts': shell.get('toasts'), 'asked': names['asked'][-4:],
                'answers': names['answers'], 'focus': comp.get('keyboard_focus')}
        if eval(expression, names):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:1800])
sys.exit(1)
PY
    }

    WAIT=90 check "the shell starts and serves its D-Bus interfaces" \
        shows '"amity-taskbar" in str(comp.get("outputs"))'
    sleep 1

    # --- installing
    install flathub/org.standin.Mosaic
    check "Install over D-Bus opens the dialog over the screen, with the keyboard" \
        shows 'dialog is not None and "amity-install" in str(comp.get("outputs")) and comp["keyboard_focus"] == "layer:amity-install"'
    check "it shows what Flatpak says: name, summary, source, version and download size" \
        shows 'dialog["name"] == "Mosaic" and dialog["summary"] == "Tile and pattern designer" and dialog["source"] == "Flathub" and dialog["version"] == "3.2.0" and dialog["size"] == "96.4 MB"'
    check "and what the remote's AppStream data says: the publisher, verified, and the icon" \
        shows 'dialog["publisher"] == "Stand-in Works" and dialog["verified"] and dialog["icon"] and dialog["icon"].endswith("org.standin.Mosaic.png")'
    check "what it asks for, from its metadata, all on (not its own settings folder)" \
        shows 'dialog["asks"] == [["Files and folders", "Documents, ~/projects", True], ["Network", "The internet and the local network", True], ["Sound and microphone", "Plays sound and can record from the microphone", True]]'
    # The third permission's switch: the dialog is centred (520 wide, at 110), its rows 58
    # high under the facts and the heading.
    local left=460 top=110
    local rows=$((top + 29 + 64 + 20 + 54 + 20 + 16 + 7 + 1))
    click $((left + 29 + 401 + 22)) $((rows + 2 * 59 + 29))
    check "a press on its switch turns the microphone off" \
        shows 'dialog["asks"][2][2] is False and dialog["asks"][0][2] is True'
    key Return
    check "Enter installs it from the system's remote, then takes back the sound with the user's override" \
        shows 'any(line == "install --system --noninteractive -y flathub org.standin.Mosaic" for line in asked) and asked[-1] == "override --user --nosocket=pulseaudio org.standin.Mosaic"'
    check "the dialog closes and says it is installed" \
        shows 'dialog is None and "Mosaic is installed" in toasts and any(a["id"] == "org.standin.Mosaic" for a in flatpak["apps"])'

    # --- what cannot be installed
    install flathub/org.standin.Missing
    check "an application the remote does not offer is refused, with Flatpak's reason" \
        shows 'dialog is None and any("org.standin.Missing" in t for t in toasts)'
    install flathub/org.standin.Mosaic
    shows 'dialog is not None' >/dev/null
    key Return
    check "installing what is installed already says why in the dialog" \
        shows 'dialog is not None and not dialog["installing"] and "already installed" in (dialog["error"] or "")'
    key Escape
    check "Escape cancels" shows 'dialog is None'

    # --- a permission prompt
    PATH="/mnt/f/AmityOS/tooling/stand-ins:$PATH" ask-camera >"$runtime/answer-1" 2>&1 &
    check "the portal's Access dialog shows a prompt at the top right, under the application's name" \
        shows 'prompt is not None and prompt["app"] == "org.standin.Call" and prompt["title"] == "Video Call wants to use the camera" and prompt["subtitle"] == "Requested through the camera portal" and "amity-permission" in str(comp.get("outputs"))'
    # The prompt's card: 400 wide, 180 from the right and 137 from the top; its buttons 75
    # below its top.
    local card_x=$((1440 - 180 - 400)) card_y=137
    click $((card_x + 21 + 56)) $((card_y + 75 + 19))
    check "\"Allow once\" answers the portal: allowed" shows 'prompt is None and answers and answers[0].startswith("(uint32 0,")'
    PATH="/mnt/f/AmityOS/tooling/stand-ins:$PATH" ask-camera >"$runtime/answer-2" 2>&1 &
    shows 'prompt is not None' >/dev/null
    PATH="/mnt/f/AmityOS/tooling/stand-ins:$PATH" ask-camera >"$runtime/answer-3" 2>&1 &
    check "a second request waits behind the first" shows 'waiting == 2'
    click $((card_x + 266 + 56)) $((card_y + 75 + 19))
    check "\"Deny\" answers it: not allowed; the next one is shown" \
        shows 'len(answers) >= 2 and answers[1].startswith("(uint32 1,") and prompt is not None and waiting == 1'
    click $((card_x + 142 + 58)) $((card_y + 75 + 19))
    check "\"Always allow\" answers it: allowed; no prompt is left" \
        shows 'len(answers) == 3 and answers[2].startswith("(uint32 0,") and prompt is None and "amity-permission" not in str(comp.get("outputs"))'

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    kill "$bus" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
