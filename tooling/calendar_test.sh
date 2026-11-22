#!/bin/bash
# Functional checks of the calendar above the clock (design screenshot 25) on the headless
# compositor: the clock is pressed and keys are sent through the compositor's test input,
# and what the shell then shows is read from its state file. Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/calendar_test.sh
#
# Nothing here reaches the real system: the home directory and the calendars are made for
# the test, for today's date. The user's own clock is Berlin's (TZ), whatever the build
# root's is. The day is taken once at the start: a run across midnight in Berlin fails.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the
# binaries are missing.
set -u
main() {
    local bin=/work/target/release
    [ -x "$bin/amity-comp" ] && [ -x "$bin/amity-shell" ] || { echo "NOT RUN: build amity-comp and amity-shell first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-calendartest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home calendars=$runtime/calendars status=0
    mkdir -p "$home" "$calendars/team" "$runtime/config" "$runtime/share"
    export TZ=Europe/Berlin

    # Two calendars: a file, and a folder of files (one event a file).
    local today tomorrow
    today=$(date +%Y%m%d); tomorrow=$(date -d tomorrow +%Y%m%d)
    cat >"$calendars/work.ics" <<EOF
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:one
SUMMARY:Sprint review
LOCATION:amity-web
DTSTART:${today}T100000
DTEND:${today}T104500
END:VEVENT
BEGIN:VEVENT
UID:two
SUMMARY:Design handoff: tidy-mobile
DTSTART:${tomorrow}T110000
DURATION:PT30M
END:VEVENT
END:VCALENDAR
EOF
    # 15:30 in Berlin, written as New York has it (its clocks are 6 hours behind Berlin's,
    # or 5 in the weeks when only one of the two has changed them).
    local in_new_york; in_new_york=$(TZ=America/New_York date -d "TZ=\"Europe/Berlin\" $(date +%F) 15:30" +%H%M%S)
    printf 'BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Playtest skyline\r\nLOCATION:build 0.4\r\nDTSTART;TZID=America/New_York:%sT%s\r\nDURATION:PT1H\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n' \
        "$today" "$in_new_york" >"$calendars/team/playtest.ics"

    export LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export AMITY_WALLPAPER=/mnt/f/AmityOS/assets/wallpapers/amity-default.png
    env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_SESSION_ID \
        HOME="$home" USER=tester XDG_DATA_DIRS="$runtime/share" \
        XDG_RUNTIME_DIR="$runtime" AMITY_CONFIG_DIR="$runtime/config" AMITY_STATE_DIR="$runtime/state" \
        AMITY_CALENDARS_DIR="$calendars" AMITY_SHELL_STATE_FILE="$runtime/shell.json" \
        AMITY_COMP_HEADLESS_SIZE=1440x900 AMITY_COMP_HEADLESS_SCALE=1 \
        AMITY_COMP_DEBUG_SOCKET="$runtime/debug.sock" \
        "$bin/amity-comp" --headless >"$runtime/comp.log" 2>&1 &
    local compositor=$!

    request() { curl -s --max-time 5 --unix-socket "$runtime/debug.sock" "http://localhost$1"; }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    # shows EXPRESSION: waits until the Python expression is true of what the shell shows
    # (`calendar`, `taskbar`, `toasts`, `kept_back`, ...) and of the compositor's state
    # (`comp`): 10 seconds, or WAIT seconds. `now` is the time on the user's clock, and
    # `zone(name)` the time at a place, both as the test works them out itself.
    shows() {
        python3 - "$runtime/shell.json" "$runtime/debug.sock" "$1" "${WAIT:-10}" <<'PY'
import calendar as months
import datetime, json, socket, sys, time, zoneinfo
path, sock, expression = sys.argv[1:4]
tries = int(float(sys.argv[4]) * 5)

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

def zone(name):
    """The time at a place now and a minute ago: the shell's clock ticks by the minute."""
    there = datetime.datetime.now(zoneinfo.ZoneInfo(name))
    return {there.strftime('%H:%M'), (there - datetime.timedelta(minutes=1)).strftime('%H:%M')}

def month(by=0):
    """The month `by` months from this one: its name as the calendar says it, and its days."""
    today = datetime.date.today()
    index = today.year * 12 + today.month - 1 + by
    year, number = divmod(index, 12)
    name = months.month_name[number + 1]
    return (name if year == today.year else f'{name} {year}', months.monthrange(year, number + 1)[1])

last = None
for _ in range(tries):
    try:
        state = json.load(open(path))
        names = dict(state, comp=compositor(), now=datetime.datetime.now(), zone=zone, month=month,
                     today=datetime.date.today(), tomorrow=datetime.date.today() + datetime.timedelta(days=1))
        last = {key: state.get(key) for key in ('calendar', 'toasts', 'kept_back')}
        if eval(expression, {}, names):
            sys.exit(0)
    except Exception as error:
        last = repr(error)
    time.sleep(0.2)
print('   last seen:', json.dumps(last)[:900])
sys.exit(1)
PY
    }
    key() { request "/key?$1" >/dev/null; }
    click() { request "/click?$1,$2" >/dev/null; }
    # Waits until the calendar is on the screen and has the keyboard. The shell says it
    # is open as soon as it has asked for its surface: a key or a press sent before the
    # surface is there would go to what was there before.
    opened() {
        shows 'calendar is not None and comp["keyboard_focus"] == "layer:amity-calendar"' >/dev/null
        sleep 0.3
    }
    key_in_calendar() {
        opened
        key "$1"
    }
    # Waits until the calendar's surface is gone: the shell says it is closed as soon as
    # it has asked for that, and a press sent before then would still go to it.
    closed() {
        shows 'calendar is None and "amity-calendar" not in str(comp.get("outputs"))' >/dev/null
        sleep 0.3
    }

    WAIT=90 check "the shell starts" shows '"amity-taskbar" in str(comp.get("outputs"))'
    sleep 1

    # --- the calendar opens above the clock
    click 1385 856
    check "a press on the clock opens the calendar, with the keyboard" \
        shows 'calendar and taskbar["calendar_open"] and comp["keyboard_focus"] == "layer:amity-calendar"'
    check "it says today's day and date" \
        shows 'calendar["weekday"] == today.strftime("%A") and calendar["date"] == f"{today.day} {today:%B %Y}"'
    check "it shows this month, in weeks that begin on Monday, with today marked as today" \
        shows 'calendar["month"] == month()[0] and calendar["days"] == month()[1] and calendar["today"] == today.day and calendar["first_week"].count(None) == today.replace(day=1).weekday()'

    # --- the events of the user's calendars
    check "today's events are listed with their times and places, then the next one" \
        shows 'calendar["events"] == ["Sprint review | 10:00 – 10:45 · amity-web", "Playtest skyline | 15:30 – 16:30 · build 0.4", "Design handoff: tidy-mobile | Tomorrow 11:00"]'
    check "the days that have events are marked" \
        shows 'calendar["marked"] == sorted({today.day} | ({tomorrow.day} if tomorrow.month == today.month else set()))'

    # --- the clocks of other places
    check "the clocks of three places show the time there" \
        shows 'len(calendar["clocks"]) == 3 and calendar["clocks"][0].rsplit(" ", 1)[1] in zone("America/Los_Angeles") and calendar["clocks"][1].rsplit(" ", 1)[1] in zone("America/New_York") and calendar["clocks"][2].rsplit(" ", 1)[1] in zone("Asia/Tokyo")'
    check "under the names their file gives them" \
        shows '[clock.rsplit(" ", 1)[0] for clock in calendar["clocks"]] == ["San Francisco", "New York", "Tokyo"]'

    # --- the months
    click 1029 481
    check "the arrow goes to the next month, where no day is today" \
        shows 'calendar["month"] == month(1)[0] and calendar["days"] == month(1)[1] and calendar["today"] is None'
    click 993 481
    click 993 481
    check "and the other one back, past this month" shows 'calendar["month"] == month(-1)[0] and calendar["days"] == month(-1)[1]'
    key_in_calendar Right
    check "the arrow keys do the same" shows 'calendar["month"] == month()[0] and calendar["today"] == today.day'

    # --- the focus timer
    click 1358 750
    check "Start starts the focus timer at 25 minutes" \
        shows 'calendar["focusing"] and calendar["focus"] in ("25:00", "24:59", "24:58")'
    sleep 2.5
    check "it counts down" shows 'calendar["focus"] < "24:58"'
    # Nothing in this session is a terminal: asking for one cannot work. That answers the
    # user's own keys, so it is said at once, also while the timer runs. (What is kept
    # back are notifications nobody asked for, such as Amity's answers: the shell's unit
    # tests check that.)
    key ctrl+alt+t
    check "what answers the user's own keys is said at once, also while it runs" \
        shows 'kept_back == 0 and toasts == ["A terminal could not be started"]'
    click 1358 750
    check "Stop ends it" \
        shows 'not calendar["focusing"] and calendar["focus"] == "25:00" and kept_back == 0'

    # --- closing, and the calendars as they are at the next opening. The notification
    # is a surface that appeared while the calendar was open: the key is still the
    # calendar's.
    key_in_calendar Escape
    check "Escape closes the calendar, also with a notification on the screen" \
        shows 'calendar is None and not taskbar["calendar_open"] and comp["keyboard_focus"] != "layer:amity-calendar" and toasts != []'
    printf 'BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Retro\nDTSTART;VALUE=DATE:%s\nEND:VEVENT\nEND:VCALENDAR\n' "$today" >"$calendars/home.ics"
    closed
    click 1385 856
    check "a calendar that was added is read when the calendar opens again" \
        shows 'calendar and calendar["events"][0] == "Retro | All day" and len(calendar["events"]) == 3'
    opened
    click 300 300
    check "a press beside the calendar closes it" shows 'calendar is None'
    closed
    click 1385 856
    opened
    click 1385 856
    check "so does a second press on the clock" shows 'calendar is None'
    closed
    # The notification's button takes it away: no notification is on the screen now.
    click 1176 103
    check "the notification's button takes it away" shows 'toasts == []'
    click 1385 856
    opened
    key super+space
    check "the launcher takes the calendar's place" shows 'calendar is None and launcher is not None'

    # --- keys go to the dialog that has the keyboard, whatever appears beside it
    # A notification that appears while the launcher is open is a new surface of the
    # shell. The toolkit used to hand everything typed to the surface that was made
    # last: the launcher's field got no more of it.
    shows 'comp["keyboard_focus"] == "layer:amity-launcher"' >/dev/null
    sleep 0.6
    request "/type?ab" >/dev/null
    check "typing goes to the launcher's field" shows 'launcher["query"] == "ab"'
    key ctrl+alt+t
    check "a notification appears while the launcher is open" \
        shows 'toasts == ["A terminal could not be started"] and launcher is not None'
    sleep 0.5
    request "/type?cd" >/dev/null
    check "and what is typed after it still goes to the launcher's field" shows 'launcher["query"] == "abcd"'
    key Escape
    check "Escape still closes the launcher" shows 'launcher is None'

    kill "$compositor" 2>/dev/null
    wait "$compositor" 2>/dev/null
    if [ "$status" != 0 ]; then
        echo "--- compositor log"; grep -v "^$" "$runtime/comp.log" | tail -n 8
    fi
    rm -rf "$runtime"
    return "$status"
}
main "$@"; exit
