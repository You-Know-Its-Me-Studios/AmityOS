# 0002: Ubuntu LTS base, built reproducibly with mkosi

Status: accepted (default from the owner's brief); confirmed and implemented in Phase 2.

## Decision

- **Base:** Ubuntu **26.04 LTS** (resolute). Confirmed as the current LTS (26.04.1) from
  Ubuntu's release metadata on 2026-11-20. It ships kernel 7.0. Whether NVIDIA CUDA,
  ROCm, the Unity Editor and Unreal support 26.04 is checked in Phase 7; if one does not,
  the blocker is recorded here and 24.04 LTS is the fallback. The archive snapshot is
  not pinned yet (see the Phase 2 acceptance note).
- **Kernel:** the distro HWE kernel at first. A custom config or our own patches come
  later and are published under GPL-2.0.
- **Image build:** mkosi v27.1 (pinned in `dependencies.lock.json`) from WSL Ubuntu
  24.04, with all caches and outputs under `F:\AmityOS`. mkosi runs in WSL2 without
  changes to the WSL system: the build happens on a loop-mounted ext4 file on F:, and
  the build tools come from an mkosi tools tree. The output is a GPT disk image
  (ESP + btrfs root, systemd-boot, unified kernel image), stored as compressed qcow2.
  The installable ISO comes with the installer in Phase 8.

## Why Ubuntu

It is the best-supported target for CUDA, ROCm, the Unity Editor, Unreal and Android
Studio. NVIDIA and AMD publish Ubuntu packages first.

## Licences

| Component | Licence | Linked into proprietary code? |
|---|---|---|
| Ubuntu packages | mixed (mostly GPL/LGPL/MIT/BSD) | No: separate programs |
| Linux kernel | GPL-2.0 | No: separate program; our patches are published |
| mkosi | LGPL-2.1-or-later | No: build tool only |

## The work filesystem is attached once

Found on 2026-11-21. WSL ends an idle instance of the distribution a few seconds after
its last command and starts a new one for the next command. After a large build the old
instance was still writing the work file's dirty pages when the next command came, and
`mount -o loop` in the new instance attached the same file to a second loop device
(`mount` does not recognise the file through the new instance's own mount of F:). Two
mounts of one ext4 file system damaged it: block bitmaps that did not match, blocks
claimed by two files, an unreadable library in Cargo's debug directory. `e2fsck -fy`
repaired it. Only Cargo's debug build cache had been written in that time; it was deleted
and built again, and the build root's installed files were checked against their packages
(`dpkg -V`: no file differs).

Since then (`tooling/work_env.sh`, `tooling/dev.sh`):

- The work file is mounted through the loop device it is already attached to, found by
  the file's inode and place. A device that has another file at that place stops the
  mount with a message instead of attaching the work file beside it.
- `dev.sh` writes everything to disk before it ends (`sync -f`), so that an instance
  that ends has nothing left to write.
- Cargo's debug directory had grown to 20 GB of the 40 GB and filled the work file;
  it can be deleted at any time (`dev.sh run rm -rf /work/target/debug`), the tests and
  the comparisons use the release build.
