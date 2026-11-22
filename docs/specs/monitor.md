# The System Monitor

Design screenshot 12. `apps/monitor`, the program `amity-monitor`, desktop entry
`org.amityos.Monitor`. Checked by `tooling/monitor_test.sh`; the comparison is in
`docs/design/verification/`.

## 1. Sampling

Once a second, on a thread of its own, the monitor reads:

- the processors' use from the `cpu` line of `/proc/stat` (busy over all time, idle and
  waiting for input or output not busy), their number and mean speed from `/proc/cpuinfo`;
- memory from `/proc/meminfo` (all, and used: all less available);
- each interface's bytes from `/proc/net/dev` (the total leaves out the loopback);
- every process that is not a kernel thread: its name and parent and processor time from
  `/proc/PID/stat`, resident memory from `statm`, user from `status`, command line from
  `cmdline`. A process's share of the processors is its time since the last sample over
  the time between samples and the number of processors; one that started since then
  counts over its age;
- the bytes of every TCP connection (`tcp_info`, through `NETLINK_SOCK_DIAG`), added up on
  the sockets each of the user's processes has open (`/proc/PID/fd`), for each process's
  network rate.

The network's name is asked of NetworkManager (`nmcli`) every ten seconds; Amity's state of
`amityd` with each sample. The charts keep the last 60 samples.

## 2. Who started a process

- **Amity · workspace**: the user's process whose environment holds `AMITY_TASK`. Amity's
  task runner (specs/tasks.md, not built yet) sets it on the processes it starts, and
  their children keep it. A task is counted by its first process (its parent is not of
  the same task).
- **System**: another user's process, or one of the session's own programs
  (the compositor, the shell, `amityd` and the like).
- **You**: the user's other processes.

Stop all Amity tasks stops the user's `amity-task-*` units through `systemctl --user` and
signals every process of every task (SIGTERM).

## 3. Tabs

- **Overview**: the four cards (processors, memory, network, Amity Cloud) and the six
  busiest processes; rows of Amity's tasks are highlighted.
- **Processes**: every process; a press on a heading sorts by it, a press on a row selects
  it, and End process asks it to end (SIGTERM; another user's process cannot be).
- **Network**: the interfaces with their rates and totals; the processes using the network.
- **Amity activity**: the activity log of `amityd`, newest first.

Processes are named after the AmityOS program or the installed application whose entry
runs them; a command typed in a shell or run by Amity is shown as its words.

## 4. For tests

`AMITY_MONITOR_STATE_FILE` names a file the monitor writes what it shows to after every
change: the tab, the number of samples, the system's numbers, the interfaces, the network's
name, the tasks, every process with its name, use and who started it, the selection, the
sort and the last notice.
