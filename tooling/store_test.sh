#!/bin/bash
# Functional checks of the Store (design screenshot 11) on the headless compositor, with
# the shell and a session bus, on the stand-in computer (its Flatpak and PackageKit are
# stand-ins): it reads the remote's applications, the installed ones, its kit and the
# toolchains' states; a toolchain is installed and another updated through PackageKit; an
# application and a kit are installed through the shell's install dialog, one after another;
# an application is removed; the shelves, search and Amity's answer to a description.
# Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/store_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries
# or the tools are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-store" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-store first"; return 3; }
    command -v dbus-daemon >/dev/null || { echo "NOT RUN: the build root has no dbus-daemon"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-storetest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share" "$runtime/state"
    stand_in_computer "$computer"
    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >"$runtime/bus.log" 2>&1 &
    local bus=$!
    export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"
    for _ in $(seq 1 50); do [ -S "$runtime/bus" ] && break; sleep 0.1; done
    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    local -a session=(HOME="$home" USER=tester XDG_DATA_DIRS="$runtime/share" XDG_RUNTIME_DIR="$runtime"
        AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" AMITY_CLOUD_STAND_IN="file:$runtime/link")
    on_stand_in_computer "$computer" env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_SESSION_ID \
        "${session[@]}" AMITY_SHELL_STATE_FILE="$runtime/shell.json" \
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
    # shows EXPRESSION: waits until the Python expression is true of the Store (`store`),
    # the shell's install dialog (`install`), the stand-in's Flatpak (`flatpak`) and what
    # PackageKit was asked (`pkcon`): 15 seconds, or WAIT.
    shows() {
        python3 - "$1" "${WAIT:-15}" "$runtime" "$computer" <<'PY'
import json, os, sys, time
expression = sys.argv[1]
tries = int(float(sys.argv[2]) * 5)
runtime, computer = sys.argv[3:5]
def read(path):
    try:
        return json.load(open(path))
    except (OSError, ValueError):
        return {}
last = None
for _ in range(tries):
    store = read(os.path.join(runtime, 'store.json'))
    install = read(os.path.join(runtime, 'shell.json')).get('install') or {}
    flatpak = read(os.path.join(computer, 'flatpak.json'))
    try:
        pkcon = open(os.path.join(computer, 'pkcon.log')).read()
    except OSError:
        pkcon = ''
    try:
        if eval(expression, dict(store=store, install=install, flatpak=flatpak, pkcon=pkcon)):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    last = {'store': store, 'install': {k: install.get(k) for k in ('queued', 'dialog')}, 'pkcon': pkcon[-300:]}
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
    on_stand_in_computer "$computer" env -u DISPLAY "${session[@]}" WAYLAND_DISPLAY="$socket" AMITY_STORE_STATE_FILE="$runtime/store.json" \
        /mnt/f/AmityOS/tooling/stand-ins/store-catalog "$bin/amity-store" >"$runtime/store.log" 2>&1 &
    local store=$!
    WAIT=60 check "it reads the remote's applications, the installed ones, the kit and the toolchains" \
        shows 'store.get("loaded") and sorted(store["apps"]) == ["org.standin.Blocks", "org.standin.Mosaic", "org.standin.Sprites", "org.standin.Tracker"] and len(store["installed"]) == 3 and store["kits"] == ["Pixel game kit"] and store["connected"]'
    check "PackageKit says Rust and Git are installed, Node.js is not, Python has an update" \
        shows 'store["toolchains"] == [["Rust", "Installed"], ["Node.js", "Missing"], ["Python", "Outdated"], ["Git", "Installed"]]'
    for _ in $(seq 1 100); do request /state | grep -q '"app_id":"org.amityos.Store"' && break; sleep 0.2; done
    sleep 1

    # --- toolchains
    click 710 545
    check "Install has PackageKit install Node.js" shows '"install nodejs npm" in pkcon and ["Node.js", "Installed"] in store["toolchains"] and store["notice"] == "Node.js is installed and up to date."'
    click 959 545
    check "Update has PackageKit update Python" shows '"update python3 python3-pip python3-venv" in pkcon and ["Python", "Installed"] in store["toolchains"]'

    # --- an application, a kit, removing
    click 140 203
    check "Game dev lists the remote's game tools" shows 'store["page"] == "Game dev" and sorted(store["shelf"]) == ["org.standin.Blocks", "org.standin.Sprites", "org.standin.Tracker"]'
    click 140 127
    click 428 320
    check "Install kit asks the shell for each application: the first is shown, the others wait" \
        shows 'install.get("dialog") is not None and install["dialog"]["id"] == "org.standin.Sprites" and install["queued"] == ["org.standin.Blocks", "org.standin.Tracker", "org.standin.Mosaic"]'
    key Return
    check "installed, the next one is shown" \
        shows 'any(a["id"] == "org.standin.Sprites" for a in flatpak["apps"]) and install["dialog"] is not None and install["dialog"]["id"] == "org.standin.Blocks"'
    key Escape
    check "cancelled, the next one is shown" shows 'install["dialog"] is not None and install["dialog"]["id"] == "org.standin.Tracker"'
    key Escape
    shows 'install["dialog"] is not None and install["dialog"]["id"] == "org.standin.Mosaic"' >/dev/null
    key Escape
    check "the queue ends" shows 'install.get("dialog") is None and install["queued"] == []'
    check "the Store sees what was installed" shows '"org.standin.Sprites" in store["installed"] and len(store["installed"]) == 4'
    click 134 418
    check "Installed lists them" shows 'store["page"] == "Installed"'
    shows 'True' >/dev/null
    local before; before=$(python3 -c "import json; print(len(json.load(open('$computer/flatpak.json'))['apps']))")
    click 1268 206
    check "Remove removes the first of them" shows 'len(flatpak["apps"]) == '"$((before - 1))"' and len(store["installed"]) == '"$((before - 1))"

    # --- search
    click 800 86
    type_text "tracker"
    check "search finds an application by its name" shows 'store["results"] == [["org.standin.Tracker"], []]'
    key ctrl+a
    type_text "git"
    check "and a toolchain by what it holds" shows 'store["results"][1] == ["Git"]'
    key ctrl+a
    type_text "a game about trains"
    key Return
    check "a description with nothing of that name is asked of Amity" shows 'store["answer"] is not None and "a game about trains" in store["answer"]'

    kill "$store" "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    kill "$bus" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
