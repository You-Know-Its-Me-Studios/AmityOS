# Updates

How AmityOS is updated (decision [0009](../decisions/0009-signed-ab-updates.md)). The
configuration is in `image/release/`; the release is built by `tooling/image_release.sh`
with keys from `tooling/release_keys.sh`. **None of it has been built, booted, updated or
rolled back yet.** What is written and what is not is listed at the end.

## 1. What a computer has on its disk

| Partition | Size | Contents | Written by |
|---|---|---|---|
| ESP (boot) | 1 GB | systemd-boot; one signed unified kernel image (UKI) per OS version, at most two | the image; updates add the new UKI |
| `/usr` slot A: verity signature | small | PKCS#7 signature of the slot's verity root hash | the image, or an update |
| `/usr` slot A: verity hash tree | 256 MB | dm-verity hashes of the slot's `/usr` | the image, or an update |
| `/usr` slot A | 10 GB | the operating system, read-only EROFS (compressed) | the image, or an update |
| root | the rest | btrfs: `/etc`'s changes, `/var`, `/home`, `/opt`, `/srv`, `/root` | the first boot (or the installer); the computer and its users |
| `/usr` slot B (three partitions) | as slot A | empty until the first update; then the other version | updates |

This is an installed disk, laid out by the installer ([installer.md](installer.md)); the
root partition is last on it. A disk written straight from the image (a USB stick, a
virtual machine's disk) has the ESP and slot A only; its first boot adds a root partition
in the free space (systemd-repart in the initrd, the definitions in `/usr/lib/repart.d`).
Such a disk is a live system: it has no slot B and is not updated.

A slot's partitions are named after the version they hold (`amityos_0.2.0`,
`amityos_0.2.0_verity`, `amityos_0.2.0_verity_sig`); an empty slot's are named `_empty`.
The `/usr` partition's UUID is derived from its verity root hash.

## 2. How a version starts

1. systemd-boot lists the UKIs in `/EFI/Linux` and starts the newest that has tries left
   (or has been marked good). It checks the UKI's Secure Boot signature when Secure Boot is
   on.
2. The UKI's kernel command line names the version's `/usr` by its verity root hash
   (`usrhash=`). In the initrd, systemd finds the `/usr` partition with the matching UUID,
   sets up dm-verity with its hash partition and checks the root hash's signature against
   the AmityOS certificate. A `/usr` that does not match is not mounted and the boot stops.
3. On the first boot of a disk written from the image, systemd-repart (in the initrd)
   makes its root partition.
4. The root partition is mounted at `/`, `/usr` over it, and `/etc` as an overlay: the
   lower layer is the version's own `/etc` (`/usr/share/factory/etc`), the upper layer is
   `/var/lib/amityos/etc` on the root partition (the initrd's `sysroot-etc.mount`).
5. After switching to the system, systemd-tmpfiles copies into `/var` whatever the version
   brings that `/var` does not have yet (`/usr/share/factory/var`); nothing that exists is
   overwritten.
6. When the system reaches `boot-complete.target`, `systemd-bless-boot` marks the UKI good.

## 3. How an update is made and installed

### Building and publishing (AmityOS)

1. `tooling/image_release.sh VERSION` builds the release with mkosi from
   `image/release/mkosi.conf`, which includes the shared package list. mkosi signs
   systemd-boot and the UKI (`SecureBoot=yes`), embeds signed expected PCR values in the UKI
   (`SignExpectedPcr=yes`), signs the verity root hash (`Verity=signed`), and writes the
   parts separately (`SplitArtifacts=uki,partitions,roothash`).
2. The script writes `SHA256SUMS` over the UKI and the three `/usr` parts and signs it with
   the release key (`SHA256SUMS.gpg`, OpenPGP).
3. Publishing (not automated yet): the parts are copied to the update folder at the address
   given at build time (`AMITY_UPDATE_URL`, written into the image's update definitions),
   and that folder's `SHA256SUMS` and `SHA256SUMS.gpg` are replaced with a signed list of
   every part published there.

### Installing (each computer)

1. `systemd-sysupdate` (started by its timer, or by Settings > Updates through `updatectl`)
   reads the update folder's `SHA256SUMS`, checks `SHA256SUMS.gpg` against the AmityOS
   release key (`/usr/lib/systemd/import-pubring.pgp`), and finds the newest version for
   which all four parts are listed (`/usr/lib/sysupdate.d/*.transfer`).
2. It writes the version's verity signature, hash tree and `/usr` into the empty slot, or
   into the slot of the older of the two versions; never into the running one
   (`ProtectVersion=%A`). Each download is checked against the list as it is written.
3. Last, it puts the new UKI into the ESP with three tries (`amityos_VERSION+3.efi`) and
   removes the oldest UKI beyond two.
4. The next boot starts the new version. The old version stays in its slot.

Settings > Updates (screenshot 37) shows the version, what is available and when it was
last looked for, and offers to install and restart; the shell installs scheduled and
automatic updates (`updatectl update`, at night). Beside each version the update folder
has `amityos_VERSION.notes.json`: `{"notes": [lines], "size": bytes, "url": address}`,
which the page shows (the release script does not write it yet).

## 4. Going back

- **By itself:** a new UKI has three tries. Each start of it counts one down; it is marked
  good once the system has reached `boot-complete.target`. A version that fails to get
  there three times is passed over, and systemd-boot starts the previous one, which is
  still in its slot. (What counts as a good boot can be extended with units that the
  boot-complete target waits for, e.g. that the session started.)
- **By hand:** the boot menu (hold Space while starting) lists both versions.
- **What is not undone:** changes made to the root partition while the new version ran
  (files, settings, a migrated database) stay. Version-specific data must keep working
  with the previous version for one release.

## 5. Keys

| Key | Signs | Where its public part is | Made by |
|---|---|---|---|
| Signing key and certificate (RSA 2048) | systemd-boot and every UKI (Secure Boot); expected PCR values; each `/usr`'s verity root hash | the computer's Secure Boot database (enrolled once); `/usr/lib/verity.d/amityos.crt` in the image | `tooling/release_keys.sh` |
| Release key (OpenPGP, Ed25519) | the list of an update's parts (`SHA256SUMS.gpg`) | `/usr/lib/systemd/import-pubring.pgp` in the image | `tooling/release_keys.sh` |

- Development keys are in `.deps/keys/dev/` (git-ignored). They protect nothing.
- Production keys are made and kept outside this machine (a hardware token or a signing
  service); the build is given their paths (`AMITY_RELEASE_KEYS`).
- Enrolling: on a computer in Secure Boot setup mode, systemd-boot enrolls the AmityOS keys
  from the ESP (`SecureBootAutoEnroll=yes`: automatically in a virtual machine, from a menu
  entry on hardware). With only Microsoft's keys enrolled, AmityOS starts only with Secure
  Boot off until a Microsoft-signed shim is used (not part of this work).
- Rotating the release key needs an update that carries both public keys before the old
  one stops being used.

## 6. Software that is not part of the image

| What | How it is installed and updated |
|---|---|
| Applications | Flatpak (Flathub and AmityOS's own remote), in `/var/lib/flatpak`; updated by Flatpak |
| Host tools that need `/usr` (Docker, ROCm, NVIDIA's driver) | system extensions (`systemd-sysext`) in `/var/lib/extensions`, built per OS version by AmityOS from the vendors' packages and signed with the signing key, published beside each version (not built yet; decision 0009) |
| Programs installed by hand | `/usr/local` (a link to `/var/usrlocal`) and `/opt` |
| Developer toolchains | the home folder (rustup, nvm, pyenv, the Android SDK), as on any Linux system |
| A whole other distribution | podman and distrobox |

`apt` and `dpkg` remain for asking what is installed; they cannot change `/usr`.

## 7. To check on the first build

These are written from the documentation of mkosi v27.1 and systemd and have not been seen
working:

1. `image/release/mkosi.conf` includes `../mkosi.conf` and builds; the extra trees apply in
   the stated order (the release's `10-root.conf` replaces the shared one).
2. The split file names match the transfer definitions' `MatchPattern=`
   (`amityos_VERSION.usr-x86-64.UUID.raw` etc.); otherwise rename in the script or change
   the patterns.
3. The UKI's command line gets `usrhash=`, and the initrd finds and verifies `/usr`; where
   the kernel (or systemd) takes the certificate from for the signature check (the plan:
   the Secure Boot database certificate, which the kernel loads into its platform keyring,
   and `/usr/lib/verity.d`).
4. systemd-repart runs in the initrd before the root is mounted, finds the boot disk
   without a root partition and creates it after slot A.
5. The `/etc` overlay mounts before the system needs `/etc`, the first boot's machine ID
   lands in the upper layer, and user accounts created later work with the userdb records
   (`libnss-systemd`).
6. `C+` in tmpfiles copies into the existing `/var` without overwriting.
7. EROFS with zstd compression mounts on the image's kernel; otherwise `Compression=lz4hc`.
8. On a disk laid out with `install.repart.d` (a second virtual disk, from a VM started
   from the image), systemd-sysupdate writes a version into slot B from a local copy of the
   update folder (`mkosi sysupdate` or a file server), the new UKI boots, and a UKI that
   fails three times falls back to the previous version.

## 8. What exists and what does not

| Item | State |
|---|---|
| Decision 0009 | written |
| `image/release/` (configuration, partition definitions, initrd additions, finalize script, transfer definitions) | written, not built |
| `tooling/release_keys.sh`, `tooling/image_release.sh` | written, not run |
| A release image, an update, a rollback | not done |
| Publishing to an update server | not done; there is no server yet |
| Settings > Updates (screenshot 37) | not built |
| System extensions for Docker, ROCm, NVIDIA | not built |
| Deltas (downloading only what changed) | not part of this; a later improvement |
