#!/bin/bash
# Capture one frame of the running interface with the headless compositor.
# Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/design_capture.sh OUT.ppm [-s WxH] [-x SCALE] [-w SECONDS]
#                                    [-l LAYERS] [-e NAME=VALUE]... [-- CLIENT [ARGS...]]
#
# LAYERS is the number of shell surfaces that must have drawn before the capture
# (default 2: the desktop background and the taskbar).
#
# The compositor starts the shell as usual. Variables given with -e reach the
# compositor and through it the shell (for example a screen to open on start).
# CLIENT, if given, is started as a Wayland client once the shell is running.
# The frame is written when the shell's surfaces and the client's window are on
# screen and nothing has been redrawn for a moment.
#
# AMITY_CAPTURE_KEEP=1 keeps the logs. Exit status: 0 captured, 1 failed, 3 not run
# (binaries missing).
set -u
main() {
    local out=$1; shift
    local size=2880x1800 scale=2 wait=2 profile=release layers=2
    local -a extra=()
    while [ $# -gt 0 ]; do
        case $1 in
            -s) size=$2; shift 2 ;;
            -x) scale=$2; shift 2 ;;
            -w) wait=$2; shift 2 ;;
            -p) profile=$2; shift 2 ;;
            -l) layers=$2; shift 2 ;;
            -e) extra+=("$2"); shift 2 ;;
            --) shift; break ;;
            *) echo "unknown option $1" >&2; return 1 ;;
        esac
    done
    local bin=/work/target/$profile
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] || { echo "NOT RUN: build amity-comp and amity-shell ($profile) first"; return 3; }

    local runtime; runtime=$(mktemp -d /tmp/amity-capture.XXXXXX)
    chmod 700 "$runtime"
    local log=$runtime/amity-comp.log status=0
    rm -f "$out"

    # Software rendering on purpose (Mesa llvmpipe and lavapipe): the same pixels on
    # every machine.
    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    # The image is not installed in the build root: the shell and the applications are
    # pointed at the wallpaper in the source tree.
    export AMITY_WALLPAPER="${AMITY_WALLPAPER:-/mnt/f/AmityOS/assets/wallpapers/amity-default.png}"
    env -u WAYLAND_DISPLAY -u DISPLAY XDG_RUNTIME_DIR="$runtime" \
        AMITY_COMP_HEADLESS_SIZE="$size" AMITY_COMP_HEADLESS_SCALE="$scale" \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "${extra[@]}" \
        "$bin/amity-comp" --headless >"$log" 2>&1 &
    local compositor=$!

    # The compositor answers between frames. A frame can take seconds here (software
    # rendering at full size, shaders compiled on first use), so every question is asked
    # until it is answered.
    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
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
            env -u DISPLAY XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY="$socket" \
                "${extra[@]}" "$@" >"$runtime/client.log" 2>&1 &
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
        sleep "$wait"
        for _ in $(seq 1 20); do
            request "/capture?$out" | grep -q queued && break
            sleep 0.25
        done
        for _ in $(seq 1 120); do
            [ -s "$out" ] && break
            sleep 0.25
        done
        if [ -s "$out" ]; then
            echo "CAPTURED: $out ($(head -c 20 "$out" | head -n 2 | tail -n 1))"
        else
            echo "FAIL: no capture was written"; tail -n 15 "$log"; status=1
        fi
        [ -n "$client" ] && { kill "$client" 2>/dev/null; grep -E "panicked|ERROR|Error" "$runtime/client.log" | head -5; }
    fi
    grep -E "panicked|ERROR" "$log" | head -5
    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    if [ "$status" = 0 ] && [ -z "${AMITY_CAPTURE_KEEP:-}" ]; then rm -rf "$runtime"; else echo "logs kept in $runtime"; fi
    return "$status"
}
main "$@"
