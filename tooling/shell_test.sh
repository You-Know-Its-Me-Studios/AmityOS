#!/bin/bash
# Functional checks of the shell against the headless compositor: what Settings stores
# takes effect on the desktop. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/shell_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] || { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-shelltest.XXXXXX); chmod 700 "$runtime"
    local config=$runtime/config status=0
    mkdir -p "$config"
    # A home of its own, with one item that has been in the trash for years and one that
    # was thrown away just now.
    local home=$runtime/home trash=$runtime/home/.local/share/Trash
    mkdir -p "$trash/files" "$trash/info"
    echo old >"$trash/files/old.txt"
    printf '[Trash Info]\nPath=%s/old.txt\nDeletionDate=2020-01-01T00:00:00\n' "$home" >"$trash/info/old.txt.trashinfo"
    echo new >"$trash/files/new.txt"
    printf '[Trash Info]\nPath=%s/new.txt\nDeletionDate=%s\n' "$home" "$(date +%Y-%m-%dT%H:%M:%S)" >"$trash/info/new.txt.trashinfo"

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME HOME="$home" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$config" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!

    request() { curl -s --max-time 3 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    wait_state() {  # wait_state PATTERN
        for _ in $(seq 1 80); do
            request /state | grep -qE "$1" && return 0
            sleep 0.25
        done
        return 1
    }
    capture() {  # capture NAME
        rm -f "$runtime/$1.ppm"
        request "/capture?$runtime/$1.ppm" >/dev/null
        for _ in $(seq 1 80); do [ -s "$runtime/$1.ppm" ] && return 0; sleep 0.25; done
        return 1
    }
    # pixel NAME X Y -> "R G B"
    pixel() {
        python3 - "$runtime/$1.ppm" "$2" "$3" <<'PY'
import sys
data = open(sys.argv[1], 'rb').read()
parts, position = [], 0
while len(parts) < 4:
    end = position
    while data[end:end + 1] not in (b' ', b'\n'):
        end += 1
    parts.append(data[position:end]); position = end + 1
width = int(parts[1]); x, y = int(sys.argv[2]), int(sys.argv[3])
at = position + 3 * (y * width + x)
print(*data[at:at + 3])
PY
    }
    near() {  # near "R G B" R G B TOLERANCE
        local r g b; read -r r g b <<<"$1"
        [ $(( r > $2 ? r - $2 : $2 - r )) -le "$5" ] && [ $(( g > $3 ? g - $3 : $3 - g )) -le "$5" ] && [ $(( b > $4 ? b - $4 : $4 - b )) -le "$5" ]
    }

    check "the shell starts and reserves the taskbar's space at the bottom" \
        wait_state '"work_area":\[0,0,1440,824\].*"layers":\[[^]]*amity-taskbar'
    sleep 2
    capture first
    # The prompt is in the middle of the bar; its fill is lighter than the bar's.
    local bar prompt
    bar=$(pixel first 300 836); prompt=$(pixel first 720 836)
    check "the prompt is shown by default (bar $bar, prompt $prompt)" [ "$bar" != "$prompt" ]

    cat >"$config/appearance.json" <<'JSON'
{ "wallpaper": { "kind": "solid", "color": "#0B1E4A" }, "accent": "cyan", "taskbar_position": "top",
  "show_prompt": false, "glass_transparency": 26, "icon_size": "large" }
JSON
    check "a stored taskbar position moves the taskbar to the top" \
        wait_state '"work_area":\[0,76,1440,824\]'
    sleep 2
    capture second
    check "a stored plain wallpaper is shown ($(pixel second 720 500))" near "$(pixel second 720 500)" 11 30 74 2
    bar=$(pixel second 300 40); prompt=$(pixel second 720 40)
    check "the prompt is hidden when switched off (bar $bar, middle $prompt)" near "$prompt" $bar 3

    echo '{ "wallpaper": { "kind": "default" } }' >"$config/appearance.json"
    check "the defaults come back when the settings say so" wait_state '"work_area":\[0,0,1440,824\]'
    sleep 2
    capture third
    check "the AmityOS wallpaper is back ($(pixel third 915 460))" near "$(pixel third 915 460)" 255 255 255 40

    check "an item that was in the trash for 30 days is deleted" [ ! -e "$trash/files/old.txt" ]
    check "an item thrown away today stays in the trash" [ -e "$trash/files/new.txt" ]

    echo 'not json' >"$config/appearance.json"
    sleep 2.5
    check "a broken settings file leaves the shell running" wait_state '"shell_running":true'

    grep -E "panicked|ERROR" "$runtime/comp.log" | head -5
    kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null
    [ "$status" = 0 ] && rm -rf "$runtime" || echo "logs kept in $runtime"
    return "$status"
}
main "$@"
