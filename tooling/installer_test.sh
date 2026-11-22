#!/bin/bash
# Functional checks of the installer (decision 0010) on the headless compositor: its steps
# with presses and keys, the disks offered and refused, what holds Continue back, and the
# layout it asks systemd-repart for (stand-ins for lsblk and systemd-repart; the release
# image's own partition definitions). Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/installer_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries
# are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-install" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-install first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-installertest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer tools=$runtime/tools status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share" "$tools"
    stand_in_computer "$computer"
    install -m 755 /mnt/f/AmityOS/tooling/stand-ins/lsblk /mnt/f/AmityOS/tooling/stand-ins/systemd-repart "$tools/"
    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    on_stand_in_computer "$computer" env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=tester XDG_DATA_DIRS="$runtime/share" XDG_RUNTIME_DIR="$runtime" PATH="$tools:$PATH" \
        AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_SETUP=1 AMITY_SETUP_PROGRAM="$bin/amity-install" AMITY_INSTALL_TEST=1 \
        AMITY_INSTALL_DEFINITIONS=/mnt/f/AmityOS/image/release/mkosi.extra/usr/lib/amityos/install.repart.d \
        AMITY_INSTALL_STATE_FILE="$runtime/install.json" AMITY_STANDIN_PASSPHRASE="lantern path 7" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=200,110 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    key() { request "/key?$1" >/dev/null; sleep 0.3; }
    type_text() { request "/type?$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$1")" >/dev/null; sleep 0.6; }
    click() { request "/pointer?$1,$2" >/dev/null; sleep 0.2; request "/click?$1,$2" >/dev/null; sleep 0.5; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: true of the installer (`install`), the stand-ins' record (`asked`,
    # `definition(name)`): 15 seconds, or WAIT.
    shows() {
        python3 - "$1" "${WAIT:-15}" "$runtime" "$computer" <<'PY'
import json, os, sys, time
expression = sys.argv[1]
tries = int(float(sys.argv[2]) * 5)
runtime, computer = sys.argv[3:5]
def read(path):
    try:
        return open(path).read()
    except OSError:
        return ''
def definition(name):
    return read(os.path.join(computer, 'repart-definitions', name))
last = None
for _ in range(tries):
    try:
        install = json.loads(read(os.path.join(runtime, 'install.json')) or '{}')
    except ValueError:
        install = {}
    try:
        if eval(expression, dict(install=install, asked=read(os.path.join(computer, 'systemd-repart.log')), definition=definition)):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    last = install
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:1500])
sys.exit(1)
PY
    }

    WAIT=90 check "the setup's session starts the installer on its welcome" shows 'install.get("step") == 0 and install["language"] == "en_US.UTF-8" and install["layout"] == "us"'
    for _ in $(seq 1 50); do request /state | grep -q '"has_content":true' && break; sleep 0.2; done
    sleep 1
    click 1130 736
    check "the disks: the one AmityOS runs from and the small stick are not offered" \
        shows 'install["step"] == 1 and [(d["path"], d["refused"] is None) for d in install["disks"]] == [("/dev/vda", False), ("/dev/vdb", True), ("/dev/sdc", False)]'
    click 1130 736
    check "Continue needs a disk" shows 'install["step"] == 1 and install["problem"] == "Choose the disk to install AmityOS on."'
    click 800 360
    check "a disk that is not offered cannot be chosen" shows 'install["disk"] is None'
    click 800 455
    check "the data disk is chosen" shows 'install["disk"] == "/dev/vdb"'
    click 1130 736
    check "encryption is on at first" shows 'install["step"] == 2 and install["encrypt"] == "key-file"'
    click 1130 736
    check "it needs a passphrase" shows 'install["problem"] == "A passphrase needs at least 8 characters."'
    click 700 428
    type_text "lantern path 7"
    click 1000 428
    type_text "lantern path 7"
    click 1130 736
    check "the summary asks to confirm the erasure" shows 'install["step"] == 3 and install["erase"] is False'
    click 1130 736
    check "Erase and install needs the confirmation" shows 'install["step"] == 3 and install["problem"] == "Confirm that the disk may be erased."'
    click 800 487
    check "it is confirmed" shows 'install["erase"] is True'
    click 1130 736
    WAIT=20 check "the disk is laid out: systemd-repart on the data disk, wiping it, with the passphrase as its key" \
        shows 'install["step"] == 5 and "--empty=force --dry-run=no --definitions=" in asked and "--key-file=" in asked and asked.split("\n")[0].endswith(" /dev/vdb") and "key: yes" in asked'
    check "with the image's definitions filled in: the root encrypted, the choices of language and keyboard copied" \
        shows 'definition("40-root.conf").count("Encrypt=key-file") == 1 and ":/var/lib/amityos/etc/upper" in definition("40-root.conf") and "@" not in definition("40-root.conf") and "CopyBlocks=auto" in definition("00-esp.conf")'
    check "the key file is gone afterwards" bash -c "! ls /tmp/amity-install-* >/dev/null 2>&1"
    click 1130 736
    local gone=1
    for _ in $(seq 1 50); do grep -q '"shell_running":true' <<<"$(request /state)" || { gone=0; break; }; sleep 0.2; done
    check "Restart ends the installer's session" [ "$gone" = 0 ]

    [ "$status" = 0 ] || grep -i "error\|panic" "$runtime/comp.log" | tail -n 8
    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
