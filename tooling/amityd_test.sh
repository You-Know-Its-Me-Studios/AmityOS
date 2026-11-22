#!/bin/bash
# Functional checks of amityd, the Amity runtime of a session (decision 0006): its socket
# and its D-Bus API answer status, requests and "Explain this" with Amity Cloud's stand-in;
# offline is said; other versions are refused; programs go through it (and do without it);
# a second daemon does not take a running one's socket, and a stale socket is replaced.
# Runs inside the build root:
#
#   tooling/dev.sh run bash tooling/amityd_test.sh
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binaries
# or tools are missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amityd" ] && [ -x "$bin/amity-task" ] || { echo "NOT RUN: build amityd-service and amity-tasks first"; return 3; }
    command -v dbus-daemon >/dev/null && command -v gdbus >/dev/null || { echo "NOT RUN: no dbus-daemon or gdbus"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-amitydtest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home tools=$runtime/tools status=0
    mkdir -p "$home/projects/site" "$runtime/run" "$runtime/state" "$tools"
    chmod 700 "$runtime/run"
    install -m 755 /mnt/f/AmityOS/tooling/stand-ins/systemd-run /mnt/f/AmityOS/tooling/stand-ins/systemctl "$tools/"
    : >"$runtime/volume"
    echo connected >"$runtime/link"
    dbus-daemon --session --address="unix:path=$runtime/bus" --nofork --nopidfile >/dev/null 2>&1 &
    local bus=$!
    for _ in $(seq 1 50); do [ -S "$runtime/bus" ] && break; sleep 0.1; done
    local -a session=(HOME="$home" PATH="$tools:$bin:/usr/bin:/bin" XDG_RUNTIME_DIR="$runtime/run" AMITY_STATE_DIR="$runtime/state"
        AMITY_CLOUD_STAND_IN="file:$runtime/link" DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus" AMITY_STANDIN_VOLUME="$runtime/volume")
    env -i "${session[@]}" "$bin/amityd" >"$runtime/amityd.log" 2>&1 &
    local daemon=$!
    for _ in $(seq 1 50); do [ -S "$runtime/run/amityd.sock" ] && grep -q "session bus" "$runtime/amityd.log" && break; sleep 0.1; done

    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    ask() {  # ask JSON: one line to the socket, the answer printed
        python3 - "$runtime/run/amityd.sock" "$1" <<'PY'
import socket, sys
client = socket.socket(socket.AF_UNIX); client.settimeout(10); client.connect(sys.argv[1])
client.sendall(sys.argv[2].encode() + b'\n')
data = b''
while not data.endswith(b'\n'):
    part = client.recv(65536)
    if not part:
        break
    data += part
print(data.decode().strip())
PY
    }
    has() { grep -qF -- "$2" <<<"$1"; }
    bus() { env -i "${session[@]}" gdbus call --session --dest org.amityos.Amity1 --object-path /org/amityos/Amity1 --method "org.amityos.Amity1.$1" "${@:2}" 2>&1; }
    local said

    check "the socket is there, for the user only" [ -S "$runtime/run/amityd.sock" -a "$(stat -c %a "$runtime/run/amityd.sock")" = 600 ]
    said=$(ask '{"v":1,"op":"status"}')
    check "status: the stand-in, connected" has "$said" '"ok":true,"status":{"source":"stand_in","link":"connected"'
    said=$(ask '{"v":1,"op":"ask","request":{"text":"What is a slice?"}}')
    check "a request is answered by the stand-in, which says what it is" has "$said" 'This is its stand-in'
    check "and written to the activity log" grep -q "a request of 16 characters" "$runtime/state/amity-activity.log"
    echo offline >"$runtime/link"
    said=$(ask '{"v":1,"op":"ask","request":{"text":"Are you there?"}}')
    check "offline, it says so" has "$said" '"ok":false,"error":"offline","message":"Amity Cloud cannot be reached."'
    echo connected >"$runtime/link"
    said=$(ask '{"v":2,"op":"status"}')
    check "another version is refused" has "$said" 'version 2 is not spoken here'
    said=$(bus Ask '{"text":"through the bus"}')
    check "the D-Bus API answers a request" has "$said" 'You asked: “through the bus”'
    said=$(bus Status)
    check "and the status" has "$said" 'stand_in'
    said=$(bus Explain '{"text":"error[E0308]: mismatched types"}')
    check "Explain this with text" has "$said" 'Explain why this failed and how to fix it.'
    said=$(ask "{\"v\":1,\"op\":\"explain\",\"target\":{\"process\":$daemon}}")
    check "Explain this for a process reads its state" has "$said" "Process $daemon:"

    # --- programs go through it: a task that failed, explained
    (cd "$home/projects/site" && env -i "${session[@]}" amity-task define broken sh -c 'echo "cannot find module zod"; exit 2' >/dev/null)
    said=$(cd "$home/projects/site" && env -i "${session[@]}" amity-task run broken 2>&1)
    check "a failed task says how to ask Amity why" has "$said" "Ask Amity why: amity-task explain 1"
    local before; before=$(grep -c "socket: ask" "$runtime/amityd.log")
    said=$(cd "$home/projects/site" && env -i "${session[@]}" amity-task explain 1 2>&1)
    check "amity-task explain goes through the daemon with the job" \
        [ -n "$(has "$said" "Explain why this failed" && echo y)" -a -n "$(grep -c "socket: explain" "$runtime/amityd.log" | grep -v '^0$')" ]

    # --- one daemon a session; a stale socket is replaced
    env -i "${session[@]}" "$bin/amityd" >"$runtime/second.log" 2>&1
    check "a second daemon does not take the socket" grep -q "another amityd answers on it" "$runtime/second.log"
    kill $daemon; wait $daemon 2>/dev/null
    said=$(cd "$home/projects/site" && env -i "${session[@]}" amity-task explain 1 2>&1)
    check "without the daemon, programs ask the provider themselves" has "$said" "Explain why this failed"
    env -i "${session[@]}" "$bin/amityd" >"$runtime/third.log" 2>&1 &
    daemon=$!
    for _ in $(seq 1 50); do grep -q "serving $runtime/run/amityd.sock" "$runtime/third.log" && break; sleep 0.1; done
    said=$(ask '{"v":1,"op":"status"}')
    check "a socket left behind is replaced by the next daemon" has "$said" '"ok":true'

    kill $daemon $bus 2>/dev/null; wait 2>/dev/null
    rm -rf "$runtime"
    return $status
}

main "$@"
