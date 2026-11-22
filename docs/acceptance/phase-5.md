# Phase 5 acceptance: Spaces, applications and tasks

Date: 2026-11-22. Branch `phase-4-redesign` (Phase 5 continues on it).

Acceptance criterion from the brief: *"Port the concepts in section 3 onto Linux mechanisms.
Create a Space, set a quota, share a folder, launch an app inside a Space, switch Spaces
without killing apps, and restore a session after a reboot."* Spaces are the workspaces of
Settings > Desktops & workspaces (decision 0011).

**Result: met on the headless compositor in the build root, with two limits: a storage
limit is stored and checked but not enforced there (the build root has no btrfs volume),
and "after a reboot" was checked as two sessions in a row on one home, not as a reboot of a
booted image. Nothing in this phase was run in the VM or on hardware.**

## Results

| Criterion | How | Checked by | Result |
|---|---|---|---|
| Create a Space | Settings > Desktops & workspaces > New workspace: name, kind, project folder, applications; written to the catalogue (`spaces.json`) | `spaces_test.sh` | Pass |
| Set a quota | The workspace editor's storage limit (whole MiB); refused below what the workspace takes; saving makes its folders (a btrfs subvolume on btrfs) and runs `pkexec amity-space-quota`, which sets the qgroup limit for the asking user's own workspace only | `spaces_test.sh` (stored, refused, raised; the helper's refusals) | Pass for storing and checking. **Not run: enforcement**, which needs btrfs; the page says the limit is not enforced and why |
| Share a folder | A workspace's project folder is shared into it (`Shared/<name>` in its home), counted against Personal | `spaces_test.sh` | Pass |
| Launch an app inside a Space | A workspace's application starts in its slice (`app-AmitySpace<id>.slice`) with the workspace's home and folders, in its project, through the Landlock wrapper `amity-space-run` | `spaces_test.sh` | Pass (whether Landlock confines it is not checked there) |
| Switch Spaces without killing apps | Switching from the taskbar hides the other workspaces' windows, which keep running, and shows the chosen one's; with Slide its windows come in from its side | `spaces_test.sh` (hidden windows still running, the slide sampled) | Pass |
| Restore a session after a reboot | The compositor records each window (application, workspace, place, state); at the next sign-in the shell starts the applications and the compositor puts the windows back | `session_test.sh` (two sessions on one home) | Pass, as two sessions; **not run across a real reboot** |
| Project tasks | `amity-task`: definitions in the workspace's records, jobs as transient user units in its slice with its folders and limits, output kept, cancelling | `tasks_test.sh` (stand-ins for `systemd-run` and `systemctl`) | Pass; **not run under the real systemd** |

Runs of 2026-11-22: `spaces_test.sh` 21 passed, 1 NOT RUN (enforcement); `session_test.sh` 9;
`overview_test.sh` 16; `tasks_test.sh` 20; unit tests of `amity-spaces`, `amity-tasks`,
`amity-comp` and `amity-settings` passed.

## Not done

- The privileged daemon of decision 0011 (`amity-spacesd`) is a pkexec helper; the task
  service's D-Bus API (tasks spec §13) is not built: `amity-task` runs jobs itself.
- Fading between workspaces (Fade shows the other workspace at once, gap 2.65).
- Everything on a booted image: the image with this phase's programs was not built.
