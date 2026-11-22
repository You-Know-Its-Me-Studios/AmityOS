# 0010: The installer copies the running image to the disk with systemd-repart

Status: accepted for Phase 8 (decided 2026-11-22 under the owner's directive to finish
every phase and record the decisions; open to the owner's review). The installer is built
and checked on the headless compositor with stand-ins; it has not installed a computer
yet: see `docs/specs/installer.md`.

## Amendment, 2026-11-22: the stick starts the installer

Started from the stick, AmityOS shows the installer in the first-run setup's session (the
shell's setup mode, as the system user `amity-setup`) instead of a live desktop:
`amity-start` sees one `/usr` partition on the disk it started from and sets
`AMITY_SETUP_PROGRAM=amity-install`. This needs no live account and no password: the
polkit rule that lets the setup session's user run `amity-setup --apply` as root also lets
it run `amity-install --apply`, which refuses unless AmityOS runs from its stick. Trying
AmityOS from the stick before installing is not offered.

## Decision

- **One image to start from and to install:** the release disk image
  (`amityos-<version>.raw`, decision 0009) is written to a USB stick as it is (with any
  image writer, or `dd`). Started from the stick, it is a complete AmityOS: the user can
  try it, and the installer is one of its applications. There is no separate installer
  image and no ISO.
- **Installing is copying:** the installer, `amity-install` (Rust, AmityOS's own), lays
  out the chosen disk with `systemd-repart` and a set of partition definitions shipped in
  the image (`/usr/lib/amityos/install.repart.d`). The boot partition and the `/usr` slot
  A with its verity partitions are copied block for block from the stick
  (`CopyBlocks=`); slot B is left empty for the first update; the root partition is made
  new (btrfs), optionally encrypted. Because the copied `/usr` is the signed, verified
  image, the installed system is exactly the one that was tested.
- **Steps (and screens):** language and keyboard; the disk (the whole disk is used: what
  is on it is listed and the user confirms erasing it); encryption of the root partition
  (a passphrase, optionally unlocked by the TPM); a summary to confirm; progress; done,
  with "Restart". The account, privacy choices for Amity, diagnostics and toolchains are
  not asked by the installer: they are the first-run setup on the installed system
  (screenshot 06).
- **Screens:** none of the design references shows the installer. Its screens are designed
  from the first-run setup's (06) layout and recorded in `docs/design/gaps.md` when they are
  built.
- **Privileges:** `amity-install` runs as the live session's user and asks for the
  administrator's password once, through polkit, for the one privileged step (a helper
  that runs `systemd-repart` on the chosen disk). The live session has no password set; the
  authentication agent of screen 22 asks for none there and says so.

## Why

| Need | How this meets it |
|---|---|
| The installed system is the released one | Its `/usr` and boot partition are copies of the signed image; nothing is unpacked or configured file by file. |
| Little to maintain | systemd-repart already makes and fills GPT partitions, copies blocks, formats and encrypts (LUKS2, TPM2), and is in the image. The installer is a front end and a list of definitions. |
| Fast | Copying three partitions and making one is a matter of a minute on an SSD. |
| Licence rules (brief §5) | systemd-repart (LGPL-2.1-or-later, with libcryptsetup) runs as a separate program; nothing GPL is linked into `amity-install`. |

## Rejected

| Alternative | Why not |
|---|---|
| **Calamares** (the installer most derivatives use) | GPL-3.0 and Qt: fine as a separate program, but it installs a classic writable system file by file, which is not the A/B image of decision 0009, and its look is not the design's. |
| **Ubuntu's installer (Subiquity and its desktop front end)** | Installs Ubuntu's own layout, not ours; built around snaps and curtin. |
| **A hybrid ISO** | Only needed for BIOS booting and optical media. AmityOS boots with UEFI only (systemd-boot), and every image writer writes a raw image to USB. One artefact fewer to build and sign. |
| **Installing beside another operating system** | Wanted later; Phase 8 uses the whole disk. Resizing another system's partitions safely is a feature of its own. |

## What is not done

`amity-install` is built (`apps/install`) and checked by `tooling/installer_test.sh` with
stand-ins for `lsblk` and `systemd-repart`. The release image it runs from has not been
built, so the partition definitions have not been run by the real systemd-repart and
nothing has been installed.
