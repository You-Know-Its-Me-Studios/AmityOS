# Installer

How AmityOS is installed on a computer (decision [0010](../decisions/0010-installer.md)).
**The installer is built and checked with stand-ins; nothing has been installed:** the
release image it runs from has not been built.

## 1. What the user has

The release disk image, `amityos_VERSION.raw` (see [updates.md](updates.md)), written to a
USB stick with any image writer (or `dd`). The computer starts from it with UEFI; with
Secure Boot on, the AmityOS keys have to be enrolled first, or Secure Boot turned off
(updates.md §5).

Started from the stick, the first boot adds a root partition in the stick's free space (a
stick of 8 GB is enough; the stick has no slot B and is never updated) and the installer
starts in the first-run setup's session (decision 0010, amendment): no account is needed
on the stick. Nothing is written to the computer's disks until the user confirms in the
installer. The installed system gets its account from the first-run setup.

## 2. Steps and screens

| Step | What the user sees and does | What happens |
|---|---|---|
| 1. Welcome | Language and keyboard layout | The choices are kept for the installed system's first-run setup |
| 2. Disk | The computer's disks (name, size, and what is on each: partitions and their labels, other operating systems found by their partitions); one is chosen | Nothing yet. Disks smaller than 32 GB are not offered; the stick itself is not offered |
| 3. Encryption | "Encrypt AmityOS" (on by default) with a passphrase and its repetition; "Unlock with this computer's TPM" when one is there | Nothing yet |
| 4. Summary | The disk, that everything on it will be erased (named again), encryption; "Yes, erase this disk"; "Erase and install" | The user confirms; polkit lets the setup session's user do it without a password |
| 5. Installing | "Laying out the disk and copying AmityOS…" (one step: systemd-repart reports no progress) | `systemd-repart` lays out the disk (§3) |
| 6. Done | "Remove the stick and restart"; "Restart" | The computer starts from the disk; the first-run setup (screenshot 06) asks for the account, privacy choices for Amity, diagnostics and toolchains |

None of the design references shows the installer. Its screens are built from the
first-run setup's (06) layout and listed in `docs/design/gaps.md` when they are.

## 3. Laying out the disk

`amity-install` copies the definitions in `/usr/lib/amityos/install.repart.d` to a
private folder, fills in the three places marked `@...@`, and runs, as root through its
polkit helper:

```
systemd-repart --empty=force --dry-run=no --definitions=FOLDER DISK
    with a passphrase:     --key-file=FILE
    unlocked by the TPM:   --tpm2-device=auto --tpm2-public-key=KEY --tpm2-public-key-pcrs=11
```

`KEY` is the public half of the key that signs the expected PCR values of AmityOS's UKIs
(in the running UKI, and exported by `tooling/release_keys.sh`), so the disk unlocks for
any signed AmityOS version, not only the one installed.

| Definition | Partition | How it is filled |
|---|---|---|
| `00-esp.conf` | ESP, 1 GB | copied block for block from the stick's ESP (`CopyBlocks=` the device whose partition UUID systemd-boot reports in `LoaderDevicePartUUID`) |
| `10`, `11`, `12` | `/usr` slot A: verity signature, verity hash tree (256 MB), `/usr` (10 GB) | copied block for block from the partitions the stick started from (`CopyBlocks=auto`), with the running version's labels; the `/usr` partition keeps its UUID, which the copied UKI finds it by |
| `20`, `21`, `22` | `/usr` slot B | empty, for the first update |
| `40-root.conf` | root, the rest of the disk | made new: btrfs with the top folders and the installer's `/etc` files (below); encrypted with LUKS2 when chosen (`Encrypt=key-file`, the passphrase given in a file only root can read, removed afterwards; or `Encrypt=tpm2`) |

The installed system's `/etc` and `/var` are filled on its first boot from
`/usr/share/factory`, as on any release disk. The language and keyboard chosen in step 1
are written by the installer as `locale.conf` (`LANG=`) and `vconsole.conf` (`KEYMAP=`,
`XKBLAYOUT=`) into the root partition's `/etc` layer (`CopyFiles=` to
`/var/lib/amityos/etc/upper`), so the installed system starts with them and the
first-run setup shows them as already chosen.

## 4. Errors

- A disk that cannot be written (read-only, in use, too small): said in step 2, not
  offered.
- `systemd-repart` fails: its message is shown in plain words with what was written (the
  disk may now hold partial partitions); "Try again" lays it out again from the start.
- The stick is removed during copying: the copy fails and is said so; the disk is left
  unusable until installing again.

## 5. Privileges and licences

`amity-install` runs as the live session's user. One helper, started through polkit, runs
`systemd-repart` on the chosen disk and nothing else (it checks that the disk is a whole
disk that is not the stick). systemd-repart (LGPL-2.1-or-later) and the libraries it uses
run as a separate program; nothing GPL is linked into AmityOS's code.

## 6. What exists and what does not

| Item | State |
|---|---|
| Decision 0010 | written |
| `image/release/mkosi.extra/usr/lib/amityos/install.repart.d/` | written, not run |
| `amity-install` (`apps/install`), its privileged part (`--apply`, through pkexec) and the polkit rule | built; `tooling/installer_test.sh` (14 checks, stand-ins for `lsblk` and `systemd-repart`) |
| Starting it from the stick (`amity-start`) | built; not run (no release image yet) |
| The installer's screens | built in the first-run setup's layout (none in the references) |
| The TPM unlock's PCR policy | `--tpm2-pcrs=7` for now: the signed PCR policy of §3 waits for the release keys |
| Installing beside another operating system | not part of Phase 8 |
