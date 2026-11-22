#!/bin/bash
# Functional checks of Amity's window (design screenshot 16) on the headless compositor,
# with the shell and a session bus: it lists the stand-in computer's conversations, newest
# first; a reply is sent with Enter (Shift+Enter starts a new line) and Amity's stand-in
# answers it, and the conversation is kept on disk; the workspace filter; a new
# conversation; the tools Amity may use go with the request (the activity log says so);
# offline, the answer says Amity Cloud cannot be reached; the attach button asks the file
# chooser. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/chat_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries
# or the tools are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] && [ -x "$bin/amity-chat" ] ||
        { echo "NOT RUN: build amity-comp, amity-shell and amity-chat first"; return 3; }
    command -v dbus-daemon >/dev/null || { echo "NOT RUN: the build root has no dbus-daemon"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-chattest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home status=0
    mkdir -p "$home" "$runtime/config" "$runtime/share"
    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >"$runtime/bus.log" 2>&1 &
    local bus=$!
    export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"
    for _ in $(seq 1 50); do [ -S "$runtime/bus" ] && break; sleep 0.1; done
    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    local -a session=(HOME="$home" USER=tester XDG_RUNTIME_DIR="$runtime" XDG_DATA_DIRS="$runtime/share"
        AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" AMITY_CLOUD_STAND_IN="file:$runtime/link")
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME -u XDG_SESSION_ID \
        "${session[@]}" PATH="$bin:$PATH" AMITY_SHELL_STATE_FILE="$runtime/shell.json" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 AMITY_COMP_HEADLESS_PLACE=60,28 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!
    echo connected >"$runtime/link"

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    key() { request "/key?$1" >/dev/null; sleep 0.25; }
    type_text() { request "/type?$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$1")" >/dev/null; sleep 0.3; }
    click() { request "/pointer?$1,$2" >/dev/null; sleep 0.2; request "/click?$1,$2" >/dev/null; sleep 0.5; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of Amity's window
    # (`chat`), the shell's file chooser (`chooser`), the kept files (`kept(id)`) and the
    # activity log (`log`): 15 seconds, or WAIT.
    shows() {
        python3 - "$1" "${WAIT:-15}" "$runtime" <<'PY'
import json, os, sys, time
expression = sys.argv[1]
tries = int(float(sys.argv[2]) * 5)
runtime = sys.argv[3]
def read(path):
    try:
        return json.load(open(path))
    except (OSError, ValueError):
        return {}
def kept(id):
    return read(os.path.join(runtime, 'state/chats', f'{id}.json'))
last = None
for _ in range(tries):
    chat = read(os.path.join(runtime, 'chat.json'))
    chooser = read(os.path.join(runtime, 'shell.json')).get('chooser')
    try:
        log = open(os.path.join(runtime, 'state/amity-activity.log')).read()
    except OSError:
        log = ''
    try:
        if eval(expression, dict(chat=chat, chooser=chooser, kept=kept, log=log)):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    shown = dict(chat)
    shown['messages'] = [(m['from'], m['text'][:60], m['failed']) for m in (chat.get('messages') or [])]
    last = {'chat': shown, 'chooser': chooser is not None, 'log': log[-300:]}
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
    env -u DISPLAY "${session[@]}" WAYLAND_DISPLAY="$socket" AMITY_CHAT_STATE_FILE="$runtime/chat.json" \
        /mnt/f/AmityOS/tooling/stand-ins/chat-history "$bin/amity-chat" >"$runtime/chat.log" 2>&1 &
    local chat=$!
    WAIT=60 check "it lists the kept conversations, newest first, and shows the newest" \
        shows 'len(chat.get("conversations", [])) == 6 and chat["conversations"][0]["title"] == "Zone list screen for garden-api" and chat["current"] == chat["conversations"][0]["id"] and len(chat["messages"]) == 2 and chat["workspace"] == "garden-api"'
    check "its workspaces are Personal and the user's projects" shows 'chat["workspaces"][0] == "Personal" and {"garden-api", "seed-shop"} <= set(chat["workspaces"])'
    shows 'chat.get("current") is not None' >/dev/null
    # The window is drawn and has the keyboard before anything is typed.
    for _ in $(seq 1 100); do request /state | grep -q '"app_id":"org.amityos.Amity"' && break; sleep 0.2; done
    sleep 1.5
    type_text "first line"
    key shift+Return
    type_text "second line"
    check "Shift+Enter starts a new line" shows 'chat["draft"] == "first line\nsecond line"'
    key Return
    check "Enter sends: Amity's stand-in answers, and the conversation is kept" \
        shows 'len(chat["messages"]) == 4 and chat["messages"][2]["text"] == "first line\nsecond line" and chat["messages"][3]["source"] == "stand-in" and "You asked" in chat["messages"][3]["text"] and len(kept(chat["current"]).get("messages", [])) == 4 and chat["draft"] == ""'

    click 200 117
    click 150 262
    # The options: All workspaces, then the workspaces in their order (the third of them).
    check "the workspace filter narrows the list" shows 'chat["filter"] == chat["workspaces"][2]'
    click 200 117
    click 150 160
    check "and All workspaces widens it again" shows 'chat["filter"] is None'

    key ctrl+n
    check "Ctrl+N begins a new conversation" shows 'chat["current"] is None and chat["messages"] is None'
    click 796 754
    check "a tool chip lets Amity use that tool" shows 'chat["tools"] == ["Terminal"]'
    type_text "Plan the week"
    key Return
    check "the first message begins the conversation, named after it" \
        shows 'len(chat["conversations"]) == 7 and chat["conversations"][0]["title"] == "Plan the week" and chat["conversations"][0]["tools"] == ["Terminal"] and len(chat["messages"]) == 2'
    check "the request said which tools Amity may use" shows '"may use Terminal" in log'

    echo offline >"$runtime/link"
    type_text "Are you there?"
    key Return
    check "offline, the answer says Amity Cloud cannot be reached" \
        shows 'chat["messages"][-1]["failed"] and chat["messages"][-1]["text"] == "Amity Cloud cannot be reached."'
    echo connected >"$runtime/link"

    click 513 754
    check "the attach button asks the file chooser" shows 'chooser is not None and chooser["mode"].startswith("Open")'
    key Escape
    check "cancelled, nothing is attached" shows 'chooser is None and chat["attachment"] is None'

    kill "$chat" "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    kill "$bus" 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
