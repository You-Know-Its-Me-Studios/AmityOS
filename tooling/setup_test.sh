#!/bin/bash
# Functional checks of the first-run setup (design screenshot 06) on the headless
# compositor: the shell in its setup mode (no taskbar) starts the setup on the stand-in
# computer; the setup reads the languages, keyboards and time zones and the network, is
# walked through its seven steps with presses and keys (Continue holds back a bad user
# name or password), and is applied to a stand-in root: the language and time zone
# (systemd-firstboot), the keyboard, the account (useradd, chpasswd), Amity's settings and
# what is built in the new home, the toolchains (PackageKit) and the mark that the setup is
# done; then the setup's session ends. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/setup_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries
# are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-setup" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-setup first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-setuptest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer target=$runtime/target status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share" "$target/etc"
    printf 'root:x:0:0::/root:/bin/bash\namity:x:1000:1000::/home/amity:/bin/bash\n' >"$target/etc/passwd"
    printf 'root:x:0:\nsudo:x:27:\naudio:x:29:\nvideo:x:44:\n' >"$target/etc/group"
    stand_in_computer "$computer"
    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    on_stand_in_computer "$computer" env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=tester XDG_DATA_DIRS="$runtime/share" XDG_RUNTIME_DIR="$runtime" \
        AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" AMITY_SETUP=1 AMITY_SETUP_PROGRAM="$bin/amity-setup" \
        AMITY_SETUP_ROOT="$target" AMITY_SETUP_STATE_FILE="$runtime/setup.json" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=200,110 \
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
    # shows EXPRESSION: waits until the Python expression is true of the setup (`setup`),
    # the compositor (`comp`), the stand-in root (`target(path)`, a file's text) and what
    # the stand-ins were asked (`asked(name)`): 15 seconds, or WAIT.
    shows() {
        python3 - "$runtime/debug.sock" "$1" "${WAIT:-15}" "$runtime" "$computer" "$target" <<'PY'
import json, os, socket, sys, time
sock, expression = sys.argv[1:3]
tries = int(float(sys.argv[3]) * 5)
runtime, computer, root = sys.argv[4:7]
def compositor():
    try:
        client = socket.socket(socket.AF_UNIX); client.settimeout(3); client.connect(sock)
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
        return open(path).read()
    except OSError:
        return ''
def target(path):
    return read(os.path.join(root, path))
def asked(name):
    return read(os.path.join(computer, name + '.log'))
last = None
for _ in range(tries):
    comp = compositor()
    try:
        setup = json.loads(read(os.path.join(runtime, 'setup.json')) or '{}')
    except ValueError:
        setup = {}
    try:
        if eval(expression, dict(setup=setup, comp=comp, target=target, asked=asked, os=os, root=root)):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    last = {'setup': setup, 'layers': str(comp.get('outputs'))[:300]}
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:1800])
sys.exit(1)
PY
    }

    WAIT=90 check "the setup's session shows the setup and no taskbar" \
        shows 'setup.get("step") == 0 and "amity-taskbar" not in str(comp.get("outputs")) and any(w.get("app_id") == "org.amityos.Setup" for w in comp.get("windows", []))'
    check "it reads the languages, keyboards and time zones, and starts on English (US), US and UTC" \
        shows 'setup["languages"] == 5 and setup["layouts"] > 50 and setup["zones"] > 100 and setup["language"] == "en_US.UTF-8" and setup["layout"] == "us" and setup["zone"] == "UTC"'
    check "it reads the network: connected, and the others in reach" \
        shows 'setup["connected"] == "Harbour 5G" and "Harbour Guest" in setup["networks"]'
    for _ in $(seq 1 50); do request /state | grep -q '"has_content":true' && break; sleep 0.2; done
    sleep 1
    click 1130 736
    check "Continue goes to the network" shows 'setup["step"] == 1'
    click 1130 736
    check "and to the account" shows 'setup["step"] == 2'
    click 700 366
    type_text "Robin Ashby"
    check "the user name follows the name" shows 'setup["full_name"] == "Robin Ashby" and setup["user"] == "robin"'
    click 1130 736
    check "Continue holds back without a password" shows 'setup["step"] == 2 and setup["problem"] == "A password needs at least 8 characters."'
    click 600 534
    type_text "lantern path 7"
    click 900 534
    type_text "lantern path 8"
    click 1130 736
    check "and with two passwords that are not the same" shows 'setup["step"] == 2 and setup["problem"] == "The two passwords are not the same."'
    click 900 534
    key End
    key BackSpace
    type_text "7"
    click 1130 736
    check "with a good account it goes on to Amity's model" shows 'setup["step"] == 3 and setup["problem"] is None'
    click 1130 736
    check "and to what is built" shows 'setup["step"] == 4'
    click 700 386
    check "a press chooses Web apps" shows 'setup["kinds"] == ["Web"]'
    click 1130 736
    check "Permissions shows Amity's defaults" shows 'setup["step"] == 5 and setup["amity"]["files"] == "allowed" and setup["amity"]["commands"] == "ask"'
    click 300 271
    check "a done step can be gone back to from the sidebar" shows 'setup["step"] == 1'
    click 300 462
    check "and the furthest one again" shows 'setup["step"] == 5'
    click 1130 736
    check "Ready" shows 'setup["step"] == 6'
    click 1130 736
    WAIT=20 check "Start AmityOS applies it: language and time zone, keyboard, account and its password" \
        shows 'target("etc/locale.conf").strip() == "LANG=en_US.UTF-8" and os.readlink(os.path.join(root, "etc/localtime")).endswith("zoneinfo/UTC") and "XKBLAYOUT=\"us\"" in target("etc/default/keyboard") and "robin:x:" in target("etc/passwd") and "password set for robin" in asked("chpasswd") and "--groups sudo,video,audio" in asked("useradd") and "--comment Robin Ashby" in asked("useradd")'
    check "Amity's settings and what is built are in the new home; the toolchains are installed" \
        shows '"\"files\": \"allowed\"" in target("home/robin/.config/amityos/amity.json") and "Web" in target("home/robin/.config/amityos/setup.json") and "install git nodejs npm" in asked("pkcon") and "\"crash_reports\": false" in target("home/robin/.config/amityos/diagnostics.json")'
    check "the setup is marked done and its session ends" shows 'target("var/lib/amityos/setup-done").strip() == "robin"'
    local gone=1
    for _ in $(seq 1 50); do grep -q '"shell_running":true' <<<"$(request /state)" || { gone=0; break; }; sleep 0.2; done
    check "the shell has ended" [ "$gone" = 0 ]
    # The setup's session may run --apply as root without a password: once only.
    echo '{"user": "mallory", "full_name": "M", "kinds": [], "amity": {}}' >"$runtime/again.json"
    local refused
    refused=$(echo "password one" | on_stand_in_computer "$computer" env AMITY_SETUP_ROOT="$target" "$bin/amity-setup" --apply "$runtime/again.json" 2>&1; echo "status $?")
    check "--apply refuses once the setup is done" \
        [ "$(tail -n 1 <<<"$refused")" = "status 1" -a -n "$(grep -F "The setup is done already." <<<"$refused")" -a -z "$(grep mallory "$target/etc/passwd")" ]

    [ "$status" = 0 ] || grep -i "setup\|error\|panic" "$runtime/comp.log" | tail -n 12
    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
