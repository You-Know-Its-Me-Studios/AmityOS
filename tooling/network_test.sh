#!/bin/bash
# Functional checks of Settings > Network & Wi-Fi (design screenshot 31) on the headless
# compositor, on the stand-in computer of tooling/stand-ins/computer.sh: the page is
# pressed and typed at through the compositor's test input, and what it shows (the file
# AMITY_SETTINGS_STATE_FILE names), what the stand-in `nmcli` was asked and what is kept
# in the session's files are read back. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/network_test.sh
#
# The window stands where the reference has it (120,40 on a screen of 1440 x 900), so
# places are the reference's. Whether the real `nmcli`, `pkexec` and ufw answer as the
# stand-ins do is not tested here.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-settings" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-settings first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-networktest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home computer=$runtime/computer status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share"
    stand_in_computer "$computer"
    local log=$computer/nmcli.log

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    on_stand_in_computer "$computer" env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME \
        -u XDG_SESSION_ID HOME="$home" USER=tester XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_SHELL_STATE_FILE="$runtime/shell.json" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=120,40 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of what the page shows
    # (`page`), of the compositor's state (`comp`), of what the stand-in `nmcli` was asked
    # (`asked`), of its networks (`neighbourhood`) and of the proxy's file (`proxy_file`,
    # its text or None): 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/settings.json" "$runtime/debug.sock" "$1" "${WAIT:-10}" "$log" "$computer/nmcli.json" \
            "$home/.config/environment.d/61-amityos-proxy.conf" <<'PY'
import json, socket, sys, time
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 5)
log, neighbourhood, proxy = sys.argv[5:8]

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

def text(name):
    try:
        return open(name, encoding='utf-8').read()
    except OSError:
        return None

last = None
for _ in range(tries):
    try:
        try:
            state = json.load(open(path))
        except FileNotFoundError:
            state = {}
        page = state.get('network') or {}
        names = dict(page=page, comp=compositor(), asked=(text(log) or '').splitlines(),
                     neighbourhood=json.load(open(neighbourhood)), proxy_file=text(proxy))
        last = page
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
    neighbourhood() {  # neighbourhood PYTHON: changes the stand-in's networks, in one step
        python3 - "$computer/nmcli.json" "$1" <<'PY'
import json, os, sys
state = json.load(open(sys.argv[1]))
exec(sys.argv[2])
json.dump(state, open(sys.argv[1] + '.test', 'w'))
os.replace(sys.argv[1] + '.test', sys.argv[1])
PY
    }

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    local socket; socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
    on_stand_in_computer "$computer" env -u DISPLAY HOME="$home" USER=tester XDG_RUNTIME_DIR="$runtime" \
        WAYLAND_DISPLAY="$socket" AMITY_CONFIG_DIR="$runtime/config" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_SETTINGS_STATE_FILE="$runtime/settings.json" \
        "$bin/amity-settings" --page network >"$runtime/settings.log" 2>&1 &
    local settings=$!
    WAIT=60 check "Settings opens on Network & Wi-Fi" \
        shows 'comp["windows"] and comp["windows"][0]["has_content"] and page.get("read")'
    sleep 1

    # --- what the page reads
    check "it shows the network the computer is connected to, with its address, security and band" \
        shows 'page["connected"] == "Harbour 5G" and page["line"] == "192.168.0.18 · WPA2 · 5 GHz" and page["enabled"]'
    check "the networks NetworkManager keeps, and whether it joins each by itself" \
        shows 'page["kept"] == ["Harbour 5G | Auto-join", "Lighthouse | Auto-join", "Station Cafe | Ask first"]'
    check "the cable, VPNs, the proxy and the firewall as the system has them" \
        shows 'page["cable"] == "Cable not connected" and page["vpns"] == [] and page["proxy"] == "Off" and page["firewall"] == "No firewall is installed"'
    check "and Amity Cloud as what answers for it" shows 'page["cloud"] == "Stand-in"'

    # --- auto-join
    click 800 497
    check "a press on \"Ask first\" has NetworkManager join the network by itself" \
        shows '"Station Cafe | Auto-join" in page["kept"] and any(line.startswith("connection modify uuid ") and line.endswith("connection.autoconnect yes") for line in asked)'
    click 800 497
    check "and a second press makes it ask first again" \
        shows '"Station Cafe | Ask first" in page["kept"] and neighbourhood["autoconnect"]["Station Cafe"] is False'

    # --- details and the test of Amity Cloud
    click 1222 217
    check "Details shows the connection's addresses" shows 'page["details"] == "192.168.0.18/24"'
    click 1222 217
    check "and a second press hides them" shows 'page["details"] is None'
    click 1231 313
    check "Test asks Amity Cloud's stand-in and says how long it took" \
        shows 'page["cloud"].startswith("Stand-in · answered in")'

    # --- the proxy
    click 1221 529
    sleep 1
    click 1221 606
    check "choosing \"Manual\" asks for the proxy server" shows 'page["proxy_typed"] == ""'
    sleep 0.5
    type_text "not a server"
    key Return
    check "what is not a server is refused, and nothing is kept" \
        shows 'page["notice"] and "port" in page["notice"] and proxy_file is None'
    for _ in $(seq 1 12); do key BackSpace; done
    type_text "proxy.example.org:3128"
    key Return
    check "a server is kept for the programs of the next session" \
        shows 'page["proxy"] == "proxy.example.org:3128" and proxy_file and "https_proxy=http://proxy.example.org:3128/" in proxy_file'
    click 1221 529
    sleep 1
    click 1221 571
    check "choosing \"None\" removes it" shows 'page["proxy"] == "Off" and proxy_file is None'

    # --- a VPN
    click 1221 474
    check "\"Add VPN\" asks for a name and a WireGuard configuration" shows 'page["adding_vpn"]'
    sleep 0.5
    type_text "office"
    key Return
    for line in "[Interface]" "PrivateKey = c2VjcmV0" "Address = 10.8.0.2/32" "[Peer]" "PublicKey = cHVibGlj" "Endpoint = vpn.example.org:51820"; do
        type_text "$line"; key Return
    done
    # "Add" is below the window's edge: Ctrl+Enter adds the VPN as it does.
    key ctrl+Return
    check "the VPN is handed to NetworkManager in a file only the user could read, and listed" \
        shows 'page["vpns"] == ["office | off"] and any("connection import type wireguard file FILE" in line and "file mode 600, a WireGuard configuration" in line for line in asked) and not page["adding_vpn"]'
    check "the configuration's key was not left behind" \
        shows 'not [name for name in __import__("os").listdir("'"$runtime"'") if name.startswith("amity-vpn")]'
    # Its row comes after VPN's: 55 lower.
    click 1238 529
    check "its switch connects it" shows 'page["vpns"] == ["office | on"] and any(line.startswith("--wait 30 connection up uuid ") for line in asked)'

    # --- Wi-Fi off and on
    click 1255 136
    check "the switch turns Wi-Fi off" shows 'page["enabled"] is False and page["connected"] is None and neighbourhood["enabled"] is False'
    click 1255 136
    check "and on again" shows 'page["enabled"] and neighbourhood["enabled"]'

    # --- the firewall is not installed here: its switch does nothing
    click 1238 639
    sleep 1
    check "without a firewall its switch does nothing" \
        shows 'page["firewall"] == "No firewall is installed" and page["busy"] is None'

    # --- without NetworkManager
    mv "$computer/bin/nmcli" "$computer/bin/nmcli.away"
    WAIT=12 check "without NetworkManager the page says it cannot be asked, and keeps what it read before" \
        shows 'page["unreachable"] and page["connected"] is None and page["cable"] == "No Ethernet port" and len(page["kept"]) == 3'
    mv "$computer/bin/nmcli.away" "$computer/bin/nmcli"

    kill "$settings" "$compositor" 2>/dev/null
    wait "$compositor" 2>/dev/null
    if [ "$status" != 0 ]; then
        echo "--- Settings log"; tail -n 8 "$runtime/settings.log"
        echo "--- asked of nmcli"; tail -n 12 "$log"
    fi
    rm -rf "$runtime"
    return "$status"
}
main "$@"; exit
