#!/bin/bash
# Functional checks of workspaces (Spaces, decision 0011; Settings > Desktops &
# workspaces, design screenshot 29) on the headless compositor: making a workspace in
# Settings, switching to it from the taskbar, its application starting in it (its home,
# its project, the wrapper that confines it), the windows of the other workspaces hidden
# while they run, switching back, and removing it. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/spaces_test.sh
#
# The build root has no service manager: applications start without systemd, so a
# process's Space cannot come from a slice systemd made. For the window of a Space the
# test makes the control group that systemd would (user@0.service/app.slice/
# app-AmitySpace2.slice) and starts the window in it; where the kernel does not let it,
# that check says NOT RUN. Whether Landlock confines the application is not checked here.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-settings" ] && [ -x "$bin/amity-space-run" ] && [ -x "$bin/amity-space-quota" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell, amity-settings, amity-space-run and amity-space-quota first"; return 3; }
    command -v foot >/dev/null || { echo "NOT RUN: the build root has no foot"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-spacestest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home marks=$runtime/marks tools=$runtime/tools status=0
    mkdir -p "$home/projects/site" "$home/.local/share/applications" "$runtime/config" "$runtime/share" "$marks" "$tools"
    echo '<h1>site</h1>' >"$home/projects/site/index.html"
    # The application of the test: it writes down where it runs, then opens a window.
    printf '#!/bin/sh\necho "$HOME|$(pwd)" >>"%s/notes"\nexec foot --app-id=org.test.Notes sleep 600\n' "$marks" >"$tools/notes"
    chmod +x "$tools/notes"
    cat >"$home/.local/share/applications/org.test.Notes.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Notes
Exec=$tools/notes
Categories=Utility;
EOF

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=tester PATH="$bin:$tools:$PATH" XDG_DATA_DIRS="$runtime/share" \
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
    # shows EXPRESSION: waits until the Python expression is true of what Settings shows
    # (`page`), of the shell (`shell`), of the compositor (`comp`, `window(app_id)`), of
    # the catalogue of Spaces (`catalog`) and of what the test's application wrote down
    # (`ran`): 10 seconds, or WAIT seconds.
    shows() {
        python3 - "$runtime/settings.json" "$runtime/debug.sock" "$1" "${WAIT:-10}" "$runtime" "$home" "$marks" <<'PY'
import json, os, socket, sys, time
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 5)
runtime, home, marks = sys.argv[5:8]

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

def load(name, default):
    try:
        return json.load(open(name))
    except (OSError, ValueError):
        return default

last = None
for _ in range(tries):
    try:
        comp = compositor()
        def window(app):
            return next((w for w in comp.get('windows', []) if w.get('app_id') == app), None)
        names = dict(os=os, page=load(path, {}).get('desktops') or {}, shell=load(os.path.join(runtime, 'shell.json'), {}),
                     comp=comp, window=window, home=home,
                     catalog=load(os.path.join(home, '.local/share/amityos/spaces/spaces.json'), {}),
                     ran=(open(os.path.join(marks, 'notes')).read().splitlines() if os.path.exists(os.path.join(marks, 'notes')) else []))
        last = {'ran': names['ran'], 'page': names['page'], 'workspace': names['shell'].get('workspace'), 'menu': names['shell'].get('menu'),
                'visible': comp.get('visible_space'), 'windows': [(w.get('app_id'), w.get('space'), w.get('geometry')) for w in comp.get('windows', [])]}
        if eval(expression, {}, names):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:1500])
sys.exit(1)
PY
    }
    click() { request "/click?$1,$2" >/dev/null; }
    type_text() { request "/type?$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$1")" >/dev/null; }
    # menu_row N: the middle of the Nth row that can be chosen in the shell's menu (rows 35
    # apart under a heading of 24, inside a padding of 7).
    menu_row() {
        python3 - "$runtime/shell.json" "$1" <<'PY'
import json, sys
menu = json.load(open(sys.argv[1]))['menu']
x, y = menu['place']
print(int(x + 100), int(y + 7 + 24 + 1 + 35 * int(sys.argv[2]) + 17))
PY
    }

    WAIT=90 check "the shell starts in the Personal workspace, which the taskbar names" \
        shows '"amity-taskbar" in str(comp.get("outputs")) and shell.get("workspace") and shell["workspace"][0] == "Personal" and comp.get("visible_space") == 1'
    local socket; socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
    env -u DISPLAY HOME="$home" USER=tester XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY="$socket" \
        AMITY_CONFIG_DIR="$runtime/config" AMITY_CLOUD_STAND_IN="file:$runtime/link" \
        AMITY_SETTINGS_STATE_FILE="$runtime/settings.json" PATH="$tools:$PATH" XDG_DATA_DIRS="$runtime/share" \
        "$bin/amity-settings" --page desktops >"$runtime/settings.log" 2>&1 &
    WAIT=60 check "Settings opens on Desktops & workspaces with Personal, active" \
        shows 'comp["windows"] and comp["windows"][0]["has_content"] and page.get("workspaces") == [{"id": 1, "title": "Personal", "active": True, "folder": None, "apps": []}]'
    # A window of Personal, started as the session starts programs (after Settings, which
    # takes the reference's place).
    env -u DISPLAY HOME="$home" XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY="$socket" \
        foot --app-id=org.test.Personal sleep 600 >/dev/null 2>&1 &
    shows 'window("org.test.Personal") is not None' >/dev/null
    sleep 1
    # Settings has the keyboard and the pointer again.
    click 700 100

    # --- making a workspace
    click 1200 137
    check "\"New workspace\" opens the editor" shows 'page["editing"] and page["editing"]["id"] is None and page["editing"]["kind"] == "web"'
    click 590 394; type_text "site"
    click 1060 394; type_text "~/projects/site"
    click 850 458; type_text "Notes"
    click 1150 458; request "/key?ctrl+a" >/dev/null; type_text "50"
    check "the name, the project folder, the applications and a storage limit are typed into it" \
        shows 'page["editing"]["name"] == "site" and page["editing"]["folder"] == "~/projects/site" and page["editing"]["apps"] == "Notes" and page["editing"]["quota"] == "50"'
    click 1190 506
    check "it is made: a workspace for the web with its folder and application, its folder shared into it" \
        shows 'page["editing"] is None and page["workspaces"][1] == {"id": 2, "title": "Web · site", "active": False, "folder": "~/projects/site", "apps": ["Notes"]} and catalog["shares"] == [{"target": 2, "from": 1, "source": home + "/projects/site", "alias": "site", "writable": True}]'
    check "its storage limit is kept, its folders made, and the page says it is not enforced here (no btrfs)" \
        shows 'catalog["spaces"][1]["quota"] == 50 * 1048576 and os.path.isdir(home + "/.local/share/amityos/spaces/2/home") and "is not on a btrfs volume" in (page["notice"] or "")'

    # --- a window of the new Space, in the control group systemd would give it
    local group=/sys/fs/cgroup/user.slice/user-0.slice/user@0.service/app.slice/app-AmitySpace2.slice/test.scope
    local spaced=no
    if mkdir -p "$group" 2>/dev/null; then
        ( echo $BASHPID >"$group/cgroup.procs" 2>/dev/null && exec env -u DISPLAY HOME="$home" XDG_RUNTIME_DIR="$runtime" \
            WAYLAND_DISPLAY="$socket" foot --app-id=org.test.Spaced sleep 600 ) >/dev/null 2>&1 &
        spaced=yes
    fi
    if [ $spaced = yes ]; then
        check "a window of a workspace that is not shown stays hidden" \
            shows 'window("org.test.Spaced") is not None and window("org.test.Spaced")["space"] == 2 and window("org.test.Spaced")["geometry"] is None'
    else
        echo "NOT RUN: a window of a workspace that is not shown stays hidden (no control groups here)"
    fi

    # --- switching from the taskbar
    # open_workspaces: presses the taskbar's workspace until its menu is open. Its place
    # moves with the width of the clock's text and of the workspace's name, so it is
    # looked for from the clock leftwards.
    open_workspaces() {
        local x
        for x in 1300 1280 1260 1240 1220 1200 1180 1160 1140; do
            click "$x" 856
            # The shell has the menu before the compositor shows its surface.
            if WAIT=1.5 shows 'shell.get("menu") and shell["menu"]["rows"][0] == "WORKSPACES" and comp["keyboard_focus"] == "layer:amity-menu"' >/dev/null; then sleep 0.3; return 0; fi
            request "/key?Escape" >/dev/null; sleep 0.4
        done
        return 1
    }
    sleep 1
    open_workspaces || true
    check "a press on the taskbar's workspace lists the workspaces" \
        shows 'shell["menu"]["rows"] == ["WORKSPACES", "Personal", "Web · site", "-", "Workspace settings"]'
    click $(menu_row 1 | tr ' ' ' ')
    check "choosing one shows it: the taskbar names it and the compositor shows its windows" \
        shows 'shell["workspace"][0] == "Web · site" and catalog["visible"] == 2 and comp["visible_space"] == 2'
    check "the windows of Personal are hidden, still running" \
        shows 'window("org.test.Personal") is not None and window("org.test.Personal")["geometry"] is None'
    if [ $spaced = yes ]; then
        check "and the workspace's own window is shown" shows 'window("org.test.Spaced")["geometry"] is not None'
    fi
    check "its application starts in it, the first time: in its project, with its own home" \
        shows 'len(ran) == 1 and ran[0].split("|")[0] == home + "/.local/share/amityos/spaces/2/home" and ran[0].split("|")[1] in (home + "/.local/share/amityos/spaces/2/home/Shared/site", home + "/projects/site")'

    # --- back to Personal, from the same button
    sleep 1
    # Where Personal's window is while it comes back, sampled for a second and a half.
    python3 - "$runtime/debug.sock" "$runtime/slide.txt" <<'PY' &
import json, socket, sys, time
end = time.monotonic() + 3
with open(sys.argv[2], 'w') as out:
    while time.monotonic() < end:
        try:
            client = socket.socket(socket.AF_UNIX); client.settimeout(1); client.connect(sys.argv[1])
            client.sendall(b'GET /state HTTP/1.0\r\n\r\n')
            data = b''
            while True:
                part = client.recv(65536)
                if not part:
                    break
                data += part
            state = json.loads(data.split(b'\r\n\r\n', 1)[1])
            window = next((w for w in state.get('windows', []) if w.get('app_id') == 'org.test.Personal'), None)
            if window and window.get('geometry'):
                out.write(f"{window['geometry'][0]}\n"); out.flush()
        except Exception:
            pass
        time.sleep(0.02)
PY
    local sampler=$!
    open_workspaces && click $(menu_row 0)
    wait $sampler
    check "with Slide, Personal's windows come in from the left and stop where they were"         python3 -c "
xs = [int(x) for x in open('$runtime/slide.txt').read().split()]
import sys
ok = xs and xs[-1] == 168 and min(xs) < 168
print('   positions seen:', sorted(set(xs))[:12], 'last', xs[-1] if xs else None) if not ok else None
sys.exit(0 if ok else 1)"
    check "switching back shows Personal's windows again" \
        shows 'comp["visible_space"] == 1 and window("org.test.Personal")["geometry"] is not None and shell["workspace"][0] == "Personal"'
    check "and does not start the workspace's application again" shows 'len(ran) == 1'

    # --- its storage limit: not below what it takes
    head -c 3145728 /dev/zero >"$home/.local/share/amityos/spaces/2/home/big"
    sleep 2.5
    click 1176 327
    check "Edit shows its storage limit and what it takes" \
        shows 'page["editing"] and page["editing"]["id"] == 2 and page["editing"]["quota"] == "50" and page["editing"]["used"] >= 3145728'
    # The editor of a workspace stands under the table's two rows, one row lower.
    click 1150 522; request "/key?ctrl+a" >/dev/null; type_text "1"; request "/key?Return" >/dev/null
    check "a limit below what it takes is refused" \
        shows 'page["editing"] is not None and "takes 3." in (page["notice"] or "") and catalog["spaces"][1]["quota"] == 50 * 1048576'
    click 1150 522; request "/key?ctrl+a" >/dev/null; type_text "60"; request "/key?Return" >/dev/null
    check "a larger one is kept" shows 'page["editing"] is None and catalog["spaces"][1]["quota"] == 60 * 1048576'
    # The helper that sets the limit as root refuses what is not the asking user's workspace.
    local said code
    said=$("$bin/amity-space-quota" "$home/.local/share/amityos/spaces/2" 1048576 2>&1); code=$?
    check "amity-space-quota runs through pkexec only" [ $code = 2 -a -n "$(grep -F 'through pkexec only' <<<"$said")" ]
    said=$(PKEXEC_UID=0 "$bin/amity-space-quota" "$home/.local/share/amityos/spaces/2" 1048576 2>&1); code=$?
    check "and refuses a folder that is not one of the asking user's workspaces" [ $code = 2 -a -n "$(grep -F "is not one of this user's workspaces" <<<"$said")" ]
    echo "NOT RUN: a storage limit enforced by btrfs (the build root has no btrfs volume)"

    # --- removing it
    sleep 2.5
    click 1238 327
    check "\"Remove\" takes the workspace from the list; its files are kept" \
        shows 'len(page["workspaces"]) == 1 and [s["listed"] for s in catalog["spaces"]] == [True, False]'

    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    [ -d "$group" ] && rmdir "$group" 2>/dev/null
    rm -rf "$runtime"
    return $status
}
main "$@"
