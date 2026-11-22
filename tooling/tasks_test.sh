#!/bin/bash
# Functional checks of project tasks (docs/specs/tasks.md) with `amity-task`: definitions
# kept, checked, listed and removed; damaged ones left alone; jobs run as transient user
# units in the Space's slice with its folders and variables, their output followed and
# kept (cut at 32 KiB), their exit status, the time limit, stopping a job, the limits on
# jobs at once, and a Space's tasks and jobs kept apart from another's. Runs inside the
# build root:
#
#   tooling/dev.sh run bash tooling/tasks_test.sh
#
# The build root has no service manager: `systemd-run` and `systemctl` are stand-ins
# (tooling/stand-ins) that run the job themselves and keep its unit while it runs; what
# they were asked is checked. A Space's job is run from the control group systemd would
# give the Space's terminal; where the kernel does not allow it, those checks say NOT RUN.
#
# Each check prints PASS or FAIL; the exit status is 1 when any failed, 3 when the binary
# is missing.
set -u

main() {
    local bin=/work/target/release
    [ -x "$bin/amity-task" ] || { echo "NOT RUN: build amity-tasks first"; return 3; }
    local runtime; runtime=$(mktemp -d /tmp/amity-taskstest.XXXXXX); chmod 700 "$runtime"
    local home=$runtime/home tools=$runtime/tools status=0
    mkdir -p "$home/projects/site" "$tools" "$runtime/run"
    echo 'site' >"$home/projects/site/index.html"
    install -m 755 /mnt/f/AmityOS/tooling/stand-ins/systemd-run /mnt/f/AmityOS/tooling/stand-ins/systemctl "$tools/"
    : >"$runtime/volume"
    # Personal and a workspace for the web, as Settings makes them.
    local root=$home/.local/share/amityos/spaces
    mkdir -p "$root"
    cat >"$root/spaces.json" <<EOF
{"version": 1, "next_id": 3, "visible": 1, "next_window": 1,
 "spaces": [{"id": 1, "name": "Personal", "quota": 0},
            {"id": 2, "name": "Web", "quota": 0, "kind": "web", "folder": "$home/projects/site"}],
 "shares": []}
EOF
    task() {  # task ARGUMENT…: amity-task in the session, in the folder of the site
        (cd "$home/projects/site" && env -i HOME="$home" PATH="$tools:$bin:/usr/bin:/bin" XDG_RUNTIME_DIR="$runtime/run" \
            AMITY_STANDIN_VOLUME="$runtime/volume" "$bin/amity-task" "$@")
    }
    check() {  # check DESCRIPTION COMMAND...
        local what=$1; shift
        if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; status=1; fi
    }
    has() { grep -qF -- "$2" <<<"$1"; }
    local said code

    # --- definitions
    said=$(task define build sh -c 'echo built in $(pwd); echo "task $AMITY_PROJECT_TASK in space $AMITY_SPACE, Amity: ${AMITY_TASK:-no}"' 2>&1)
    check "a task is defined; nothing runs" has "$said" "Task build kept; nothing was run."
    check "it is kept in the Space's records with its checksum" \
        test -f "$root/1/records/tasks/definitions/build.task" -a ! -e "$runtime/systemd-run.log"
    said=$(task define 'a b' sh 2>&1); code=$?
    check "a name with a space is refused" [ $code = 2 -a -n "$(has "$said" 'is not a task name' && echo y)" ]
    said=$(task define slow sh -c 'sleep 5' --seconds 0 2>&1); code=$?
    check "a time limit of 0 is refused" [ $code = 2 ]
    printf '{"definition": {"name": "evil"}}' >"$root/1/records/tasks/definitions/evil.task"
    said=$(task 2>&1)
    check "the list has the task and the damaged file, which is left alone" \
        [ -n "$(has "$said" 'build  sh -c' && echo y)" -a -n "$(has "$said" 'evil.task: damaged, not run' && echo y)" -a -f "$root/1/records/tasks/definitions/evil.task" ]

    # --- running
    said=$(task build 2>&1); code=$?
    check "build runs the task named build and follows its output" \
        [ $code = 0 -a -n "$(has "$said" "built in $home/projects/site" && echo y)" -a -n "$(has "$said" 'task build in space 1, Amity: no' && echo y)" -a -n "$(has "$said" '(build) finished' && echo y)" ]
    check "it ran as a user unit in Personal's slice, in its folder, with a time limit" \
        python3 -c "
import json, sys
asked = [json.loads(line) for line in open('$runtime/systemd-run.log')][-1]
need = ['--user', '--wait', '--pipe', '--slice=app-AmitySpace1.slice', '--working-directory=$home/projects/site', '--property=RuntimeMaxSec=60', '--setenv=AMITY_PROJECT_TASK=build']
sys.exit(0 if all(n in asked for n in need) and any(a.startswith('--unit=amity-task-s1-') for a in asked) else 1)"
    task define fail sh -c 'echo going wrong; exit 3' >/dev/null
    said=$(task run fail 2>&1); code=$?
    check "a task's exit status is the command's" [ $code = 3 -a -n "$(has "$said" 'failed (3)' && echo y)" ]
    said=$(task run nothing 2>&1); code=$?
    check "a task that is not defined is not run" [ $code = 1 -a -n "$(has "$said" 'There is no task called nothing: nothing was run.' && echo y)" ]
    task define missing no-such-tool >/dev/null
    said=$(task run missing 2>&1)
    check "a program that is not installed is said" has "$said" "no-such-tool is not installed."
    task define slow sh -c 'sleep 5' --seconds 1 >/dev/null
    said=$(task run slow 2>&1); code=$?
    check "a task that runs past its time limit is stopped" [ $code = 1 -a -n "$(has "$said" 'ran out of time' && echo y)" ]
    task define big python3 -c 'print("x" * 40000)' >/dev/null
    task run big >/dev/null 2>&1
    said=$(task 2>&1)
    check "only the first 32 KiB of a job's output are kept" has "$said" "big finished output=32768 (truncated)"

    # --- stopping, and the limits on jobs at once
    task define wait sh -c 'echo waiting; sleep 30' --seconds 120 >/dev/null
    task run wait >"$runtime/wait1.out" 2>&1 &
    local first=$!
    task run wait >"$runtime/wait2.out" 2>&1 &
    for _ in $(seq 1 50); do [ "$(ls "$runtime/units" 2>/dev/null | wc -l)" = 2 ] && break; sleep 0.1; done
    said=$(task run wait 2>&1); code=$?
    check "a third job at once in one Space is refused" [ $code = 1 -a -n "$(has "$said" 'At most 2 tasks run at once in a Space.' && echo y)" ]
    local id; id=$(task 2>&1 | awk '/ wait is running/ {print $1; exit}')
    said=$(task cancel "$id" 2>&1)
    check "a running job is stopped" has "$said" "Job $id stopped."
    wait $first
    check "and says so when it ends" grep -qF "was stopped" "$runtime/wait1.out"
    task cancel "$((id + 1))" >/dev/null 2>&1
    wait
    said=$(task log 1 2>&1)
    check "a job's output is kept to be read again" has "$said" "built in $home/projects/site"
    said=$(task remove build 2>&1)
    check "a task is removed; its output stays" [ -n "$(has "$said" 'Task build removed' && echo y)" -a ! -e "$root/1/records/tasks/definitions/build.task" -a -n "$(task log 1 2>&1)" ]

    # --- a workspace's tasks, from the control group of its terminal
    local group=/sys/fs/cgroup/user.slice/user-0.slice/user@0.service/app.slice/app-AmitySpace2.slice/tasks-test.scope
    if mkdir -p "$group" 2>/dev/null && echo $$ >"$group/cgroup.procs" 2>/dev/null; then
        echo $$ >/sys/fs/cgroup/cgroup.procs 2>/dev/null
        spaced() {  # spaced ARGUMENT…: amity-task from the Web workspace's control group
            (echo $BASHPID >"$group/cgroup.procs" && cd "$home/projects/site" && exec env -i HOME="$home" PATH="$tools:$bin:/usr/bin:/bin" \
                XDG_RUNTIME_DIR="$runtime/run" AMITY_STANDIN_VOLUME="$runtime/volume" "$bin/amity-task" "$@")
        }
        said=$(spaced 2>&1)
        check "a workspace has its own tasks" [ -n "$(has "$said" 'Project tasks in Web' && echo y)" -a -z "$(has "$said" 'fail' && echo y)" ]
        spaced define home sh -c 'echo "home $HOME"; echo "space $AMITY_SPACE"' >/dev/null
        said=$(spaced run home 2>&1)
        check "its job runs with the workspace's home and name, in its slice" \
            [ -n "$(has "$said" "home $root/2/home" && echo y)" -a -n "$(has "$said" 'space 2' && echo y)" -a -n "$(grep -F 'app-AmitySpace2.slice' "$runtime/systemd-run.log" && echo y)" ]
        local web; web=$(spaced 2>&1 | awk '/ home finished/ {print $1; exit}')
        said=$(task log "$web" 2>&1); code=$?
        check "another Space does not see its jobs" [ $code = 1 -a -n "$(has "$said" "There is no job $web in this Space." && echo y)" ]
        rmdir "$group" 2>/dev/null
    else
        echo "NOT RUN: a workspace has its own tasks (no control groups here)"
    fi

    rm -rf "$runtime"
    return $status
}

main "$@"
