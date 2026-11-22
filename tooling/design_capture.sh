#!/bin/bash
# Capture one frame of the running interface with the headless compositor: the same
# programs a session runs, showing this computer's state. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/design_capture.sh OUT.ppm [-s WxH] [-x SCALE] [-w SECONDS]
#                                    [-l LAYERS] [-e NAME=VALUE]... [-t STEPS] [-- CLIENT [ARGS...]]
#
# LAYERS is the number of shell surfaces that must have drawn before the capture
# (default 2: the desktop background and the taskbar).
#
# The compositor starts the shell as usual. Variables given with -e reach the compositor
# and through it the shell. CLIENT, if given, is started as a Wayland client once the
# shell is running.
#
# STEPS is a file that says how the screen is reached, a step a line, done with the
# compositor's test input once the shell (and the client) is on the screen:
#
#   key CHORD        press keys (super+space, Escape)
#   type TEXT        type the rest of the line
#   click X,Y        press the left button there (logical pixels)
#   symbol NAME      press a status symbol of the taskbar (wifi, volume, battery), looked
#                    for in a frame: its place moves with the width of the clock's text
#   layer NAME       wait until the shell has a surface of that name (amity-launcher)
#   wait SECONDS
#   amity STATE      what Amity's stand-in is to act as from here on (offline, connected)
#   notify ARGS      send a notification as an application does (notify-send ARGS, read
#                    as a shell reads them); the session has a bus of its own
#   crash            the capture's application ("Sketchbook") quits unexpectedly: its
#                    service says so on the bus as its hook does, and the stand-in
#                    coredumpctl has a crash report of it (the capture's own words)
#
# The session runs in a home directory that is made for the capture and removed after
# it, so that a capture neither depends on nor changes anybody's files. It holds two
# small projects, three calendars with events of today and tomorrow, and a Desktop folder
# with three folders and a file: lists that would be empty in an empty home have rows to
# look at. The build machine has no Wi-Fi, battery, sound server or NetworkManager, so the
# session runs on the stand-in computer of tooling/stand-ins/computer.sh, which has them:
# the programs read it as they read a real one. Everything else on the screen is what the
# programs read from this system.
#
# The frame is written when everything asked for is on the screen and nothing has been
# redrawn for a moment.
#
# AMITY_CAPTURE_KEEP=1 keeps the logs. Exit status: 0 captured, 1 failed, 3 not run
# (binaries missing).
set -u
. /mnt/f/AmityOS/tooling/stand-ins/computer.sh

# Fills the capture's home directory.
capture_home() {
    local home=$1 today tomorrow
    today=$(date +%Y%m%d); tomorrow=$(date -d tomorrow +%Y%m%d)
    mkdir -p "$home/projects/website/src" "$home/projects/engine/src" "$home/Documents" "$home/Downloads" \
        "$home/.local/share/amityos/calendars"
    # What stands on the desktop: three folders and a file in the Desktop folder (none
    # when the capture asks for an empty desktop).
    if [ -z "${CAPTURE_EMPTY_DESKTOP:-}" ]; then
        mkdir -p "$home/Desktop/Projects" "$home/Desktop/Sketches" "$home/Desktop/Website drafts 2026"
        echo 'Read me first.' >"$home/Desktop/README.txt"
    fi
    # An application of the capture's own, which a step can have quit unexpectedly.
    mkdir -p "$home/.local/share/applications"
    printf '[Desktop Entry]
Type=Application
Name=Sketchbook
Exec=true
Categories=Graphics;
'         >"$home/.local/share/applications/org.capture.Sketchbook.desktop"
    echo '{ "name": "website" }' >"$home/projects/website/package.json"
    echo '{}' >"$home/projects/website/package-lock.json"
    echo 'console.log(1)' >"$home/projects/website/src/index.js"
    find "$home/projects/website" -exec touch -a -m -d '3 hours ago' {} +
    printf '[package]\nname = "engine"\n' >"$home/projects/engine/Cargo.toml"
    echo 'fn main() {}' >"$home/projects/engine/src/main.rs"
    event() {  # event FILE TITLE START [END [PLACE]]
        {
            printf 'BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:%s\nDTSTART:%s\n' "$2" "$3"
            [ -n "${4:-}" ] && printf 'DTEND:%s\n' "$4"
            [ -n "${5:-}" ] && printf 'LOCATION:%s\n' "$5"
            printf 'END:VEVENT\nEND:VCALENDAR\n'
        } >"$home/.local/share/amityos/calendars/$1.ics"
    }
    event 1-work "Standup" "${today}T093000" "${today}T094500" "office"
    event 2-team "Code review" "${today}T140000" "${today}T150000" "engine"
    event 3-home "Dentist" "${tomorrow}T083000"
}

main() {
    local out=$1; shift
    local size=2880x1800 scale=2 wait=2 profile=release layers=2 steps=
    local -a extra=()
    while [ $# -gt 0 ]; do
        case $1 in
            -s) size=$2; shift 2 ;;
            -x) scale=$2; shift 2 ;;
            -w) wait=$2; shift 2 ;;
            -p) profile=$2; shift 2 ;;
            -l) layers=$2; shift 2 ;;
            -e) extra+=("$2"); [ "$2" = AMITY_CAPTURE_EMPTY_DESKTOP=1 ] && CAPTURE_EMPTY_DESKTOP=1; shift 2 ;;
            -t) steps=$2; shift 2 ;;
            --) shift; break ;;
            *) echo "unknown option $1" >&2; return 1 ;;
        esac
    done
    local bin=/work/target/$profile
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] || { echo "NOT RUN: build amity-comp and amity-shell ($profile) first"; return 3; }
    [ -z "$steps" ] || [ -r "$steps" ] || { echo "FAIL: no steps file $steps"; return 1; }

    local runtime; runtime=$(mktemp -d /tmp/amity-capture.XXXXXX)
    chmod 700 "$runtime"
    local log=$runtime/amity-comp.log status=0 home=$runtime/home
    rm -f "$out"
    capture_home "$home"
    stand_in_computer "$runtime/computer"
    stand_in_appstream "$home"
    echo connected >"$runtime/link"
    # The session's bus, for the notifications that steps send (`notify`).
    local bus=
    if command -v dbus-daemon >/dev/null; then
        dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >/dev/null 2>&1 &
        bus=$!
        export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus"
        for _ in $(seq 1 50); do [ -S "$runtime/bus" ] && break; sleep 0.1; done
    fi

    # Software rendering on purpose (Mesa llvmpipe and lavapipe): the same pixels on
    # every machine.
    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    # The image is not installed in the build root: the shell and the applications are
    # pointed at the wallpaper in the source tree.
    export AMITY_WALLPAPER="${AMITY_WALLPAPER:-/mnt/f/AmityOS/assets/wallpapers/amity-default.png}"
    # The session's own places. Amity is its stand-in, which acts as the file says.
    local -a session=(HOME="$home" USER="${USER:-root}" XDG_RUNTIME_DIR="$runtime"
        AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state"
        AMITY_CLOUD_STAND_IN="file:$runtime/link")
    on_stand_in_computer "$runtime/computer" \
        env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_SESSION_ID \
        "${session[@]}" \
        AMITY_COMP_HEADLESS_SIZE="$size" AMITY_COMP_HEADLESS_SCALE="$scale" \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "${extra[@]}" \
        "$bin/amity-comp" --headless >"$log" 2>&1 &
    local compositor=$!
    # A capture that is interrupted leaves neither the compositor nor its home behind.
    trap 'kill "$compositor" $bus 2>/dev/null; rm -rf "$runtime"; exit 130' INT TERM

    # The compositor answers between frames. A frame can take seconds here (software
    # rendering at full size, shaders compiled on first use), so every question is asked
    # until it is answered.
    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    # Waits until the compositor's state has TEXT in it (60 s).
    until_state() {
        for _ in $(seq 1 240); do
            request /state | grep -q -- "$1" && return 0
            sleep 0.25
        done
        return 1
    }
    local ready=0
    for _ in $(seq 1 240); do
        if request /state | grep -q '"shell_running":true'; then ready=1; break; fi
        kill -0 "$compositor" 2>/dev/null || break
        sleep 0.25
    done
    if [ "$ready" != 1 ]; then
        echo "FAIL: the compositor or the shell did not start"; tail -n 15 "$log"; status=1
    else
        local client=
        if [ $# -gt 0 ]; then
            local socket=
            for _ in $(seq 1 60); do
                socket=$(request /state | grep -oE '"wayland_display":"[^"]+"' | cut -d'"' -f4)
                [ -n "$socket" ] && break
                sleep 0.25
            done
            [ -n "$socket" ] || echo "WARNING: the compositor did not name its Wayland socket"
            on_stand_in_computer "$runtime/computer" \
                env -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME "${session[@]}" \
                WAYLAND_DISPLAY="$socket" "${extra[@]}" "$@" >"$runtime/client.log" 2>&1 &
            client=$!
        fi
        # Wait for what the frame has to contain: the shell's surfaces (at least
        # $layers of them have drawn) and, with a client, its window with content.
        # The first start after a build is slow: the software Vulkan driver compiles
        # its shaders then. After that, give everything the settling time.
        local mapped=0 now count
        for _ in $(seq 1 240); do
            now=$(request /state)
            count=$(echo "$now" | grep -oE '"layers":.[^]]*' | tr ',' '\n' | grep -c '"' || true)
            if [ "${count:-0}" -ge "$layers" ] && { [ -z "$client" ] || { echo "$now" | grep -q '"has_content":true' && ! echo "$now" | grep -q '"has_content":false'; }; }; then
                mapped=1; break
            fi
            sleep 0.25
        done
        [ "$mapped" = 1 ] || echo "WARNING: not everything had drawn after 60 s"
        # How the screen is reached.
        if [ -n "$steps" ]; then
            sleep 1
            local verb rest
            # A last line without a line end is a step too. After a step that failed
            # nothing more is done: what follows would go to whatever is there.
            while read -r verb rest || [ -n "$verb" ]; do
                case $verb in
                    ''|'#'*) ;;
                    key) request "/key?$rest" >/dev/null; sleep 0.4 ;;
                    type) request "/type?$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$rest")" >/dev/null; sleep 0.4 ;;
                    click) request "/click?$rest" >/dev/null; sleep 0.4 ;;
                    pointer) request "/pointer?$rest" >/dev/null; sleep 0.4 ;;
                    # A drag: the button held where the pointer is, and let go.
                    press) request "/press?left" >/dev/null; sleep 0.3 ;;
                    release) request "/release?left" >/dev/null; sleep 0.4 ;;
                    symbol)
                        local frame=$runtime/frame.ppm found=
                        for _ in 1 2 3 4 5; do
                            rm -f "$frame"
                            request "/capture?$frame" >/dev/null
                            for _ in $(seq 1 40); do [ -s "$frame" ] && break; sleep 0.25; done
                            sleep 0.3
                            found=$(python3 /mnt/f/AmityOS/tooling/stand-ins/find_symbols.py "$frame" "$rest" "$scale" 2>/dev/null) && break
                        done
                        rm -f "$frame"
                        [ -n "$found" ] || { echo "FAIL: no $rest symbol in the taskbar"; status=1; break; }
                        request "/click?${found/ /,}" >/dev/null; sleep 0.4 ;;
                    layer) until_state "\"$rest\"" || { echo "FAIL: no surface $rest"; status=1; break; }; sleep 0.5 ;;
                    wait) sleep "$rest" ;;
                    # Another program of the computer, started in the session as the client is.
                    start)
                        on_stand_in_computer "$runtime/computer"                             env -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_STATE_HOME "${session[@]}"                             WAYLAND_DISPLAY="${socket:-}" "${extra[@]}" $rest >>"$runtime/client.log" 2>&1 &
                        sleep 2 ;;
                    amity) echo "$rest" >"$runtime/link" ;;
                    notify) eval "notify-send $rest" >/dev/null 2>&1 & sleep 0.6 ;;
                    crash)
                        local unit=app-AmityOS-org.capture.Sketchbook-1.service
                        printf '%s
' "$unit"                             '           PID: 2716 (sketchbook)'                             '        Signal: 6 (ABRT)'                             '  Command Line: sketchbook drawings/harbour.sketch'                             ''                             '                Stack trace of thread 2716:'                             '                #0  0x00007f1a2b3c raise (libc.so.6 + 0x3c4e2)'                             '                #1  0x00007f1a2b4d canvas::flatten_layers (sketchbook + 0x8d1f0)'                             '                #2  0x00007f1a2b5e document::export (sketchbook + 0x4a2c8)'                             >"$runtime/computer/coredump"
                        dbus-send --session --type=method_call --dest=org.amityos.Shell /org/amityos/Shell                             org.amityos.Shell.AppEnded "string:$unit" string:core-dump string:dumped string:ABRT
                        sleep 0.6 ;;
                    *) echo "FAIL: unknown step: $verb $rest"; status=1; break ;;
                esac
            done <"$steps"
        fi
        sleep "$wait"
        for _ in $(seq 1 20); do
            request "/capture?$out" | grep -q queued && break
            sleep 0.25
        done
        for _ in $(seq 1 120); do
            [ -s "$out" ] && break
            sleep 0.25
        done
        if [ -s "$out" ] && [ "$status" = 0 ]; then
            echo "CAPTURED: $out ($(head -c 20 "$out" | head -n 2 | tail -n 1))"
        else
            echo "FAIL: no capture was written, or a step failed"; tail -n 15 "$log"; status=1
        fi
        [ -n "$client" ] && { kill "$client" 2>/dev/null; grep -E "panicked|ERROR|Error" "$runtime/client.log" | head -5; }
    fi
    grep -E "panicked|ERROR" "$log" | head -5
    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    [ -n "$bus" ] && kill "$bus" 2>/dev/null
    if [ "$status" = 0 ] && [ -z "${AMITY_CAPTURE_KEEP:-}" ]; then rm -rf "$runtime"; else echo "logs kept in $runtime"; fi
    return "$status"
}
main "$@"
