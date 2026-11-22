# 0011: Spaces, tasks and session restore on Linux mechanisms

Status: accepted (Phase 5). The system code is in `crates/amity-spaces` (the catalogue,
places, slices and launching, Landlock confinement, quotas, session records) and
`crates/amity-tasks` (project tasks, not written yet); what is implemented and what is
not is in [spaces](../specs/spaces.md), [tasks](../specs/tasks.md) and
[session-restore](../specs/session-restore.md).

## Decision

| Concept | Linux mechanism | Needs root? |
|---|---|---|
| A Space's files | A folder per Space, `~/.local/share/amityos/spaces/<id>/` (honouring `XDG_DATA_HOME`), with `home/` (the Space's home, which holds its projects) and `state/` (its applications' settings, data, caches and state, and the Space's own records). On btrfs the folder is a **subvolume**, created by the user without privileges. | No |
| The catalogue of Spaces | `spaces.json` beside the folders: id, name, quota, shares, the visible Space. Written whole to a new file, synced, then renamed over the old one. Ids only grow and are never reused. | No |
| A quota | A **btrfs qgroup limit** on the Space's subvolume (`btrfs qgroup limit <bytes> <subvolume>`), usage read from `btrfs qgroup show`. Hard: the file system refuses a write that would pass it, and a failed write leaves the old content. | **Yes**: enabling quotas and setting a limit need `CAP_SYS_ADMIN`. A system service (`amity-spacesd`, not built yet) runs these commands for the session's user after a polkit check. Without it, or on a file system other than btrfs, the quota is stored and shown as "not enforced". |
| Apps grouped by Space | A **systemd user slice per Space**, `app-AmitySpace<id>.slice` inside `app.slice`. An application started in a Space is a transient user service in that slice (the same `app-AmityOS-<app>-<n>.service` units as today, with `--slice`). A process's Space is read from its control group (`/proc/<pid>/cgroup`), which it cannot change, never from what it says. | No |
| Switching Spaces | Changes only which Space is shown and recorded as visible. No unit is stopped, frozen or moved, so switching never kills or pauses an application. | No |
| A Space's environment | Applications started in a Space get `HOME` = the Space's home, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME` and `XDG_STATE_HOME` inside its state folder (per-Space app profiles), `TMPDIR` in its state folder, and `AMITY_SPACE=<id>`. | No |
| Isolation | **Landlock**, applied by a small wrapper (`amity-space-run`) between systemd and the application: read access to the system (`/usr`, `/etc`, `/opt`, `/var`, `/proc`, `/sys`, the fonts and icons of the user), read and write access to the Space's folder, the session's runtime folder, `/tmp` and `/dev`, and to each folder shared into the Space as its share allows. The user's other Spaces and the rest of the real home are not reachable. Landlock needs no privileges and cannot be undone by the application. | No (kernel 5.13 or later with Landlock enabled; without it the wrapper says so and the application runs without the rule) |
| Sharing a folder into a Space | A **symbolic link** in the target Space's home, `Shared/<alias>` → the source folder, plus a **Landlock rule** for the source folder: read-only or read and write. Recorded in the catalogue. Removing a share removes the link and the rule for applications started afterwards. | No |
| Project tasks | A **transient systemd user service per job**, `amity-task-<space>-<n>.service`, in the Space's slice, with `RuntimeMaxSec` as the time limit and the job's output appended to a file in the Space's state folder, read back with a 32 KiB cap. Cancel stops the unit, which ends its whole process tree. | No |
| Session restore | A record of each Space's windows (application, window id, minimized/maximized/active, geometry in logical pixels, the application's last state) in the Space's state folder, written whole and renamed, by the compositor after changes and at shutdown. After a reboot the records are turned into launches in the right Spaces; the geometry is clamped to the screen. | No |

## Why not something else

| Alternative | Why not |
|---|---|
| XFS project quotas | The image's root is btrfs (decision 0002); XFS would need its own partition and still root for `xfs_quota`. |
| ext4 project quotas | Need root to set, the `quota` feature at mkfs time, and give no per-subvolume snapshots. Kept only as "not enforced" on file systems that are not btrfs. |
| Bind mounts for shares and the Space's home | Need root or a mount and user namespace per application; namespaces break some applications' own sandboxes (Chromium, Electron) and bind mounts do not survive a reboot without being made again. A link plus Landlock gives the same reach without privileges. |
| A mount namespace per Space | As above, and a process cannot move between namespaces, which a shell that starts applications in several Spaces would need to manage per process. |
| Freezing the slices of hidden Spaces | "Switch Spaces without killing apps" also means without stopping them: downloads, builds and calls must go on in a Space that is not shown. |
| Flatpak instances as the Space boundary | Flatpak isolates per application, not per Space, and native tools (compilers, Docker) are not Flatpaks. Per-Space Flatpak overrides remain the way to give Flatpak applications their grants (decision 0007). |
| The journal for task output | The original kept task output out of system logs; a file in the Space's state folder stays in the Space and is removed with it. |

## Consequences

- Quotas are only enforced once the privileged service exists and only on btrfs. Until
  then a Space shows its quota as "not enforced" and its usage as measured by walking its
  folder. This is said on the screen, never hidden.
- Moving a file between Spaces copies it across subvolumes (a rename gives `EXDEV`); the
  charge moves with the copy.
- A share follows its source by path, not by identity: renaming the source breaks the link
  and the rule until the share is made again. The original followed the folder's identity.
- Open file descriptors are not revoked when a share is removed; applications already
  started keep the access their Landlock rule gave them until they exit.
- Deleting a Space is not offered (as in the original); a Space without a Desktop entry is
  kept as retained storage. Whether to add a real delete is an owner decision.
