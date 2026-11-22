# 0009: Signed A/B updates of a read-only /usr with systemd-sysupdate

Status: accepted for Phase 8 (decided 2026-11-22 under the owner's directive to finish
every phase and record the decisions; open to the owner's review). Nothing of it has
been built or run yet: see "What is not done" below and `docs/specs/updates.md`.

The brief asks for "signed updates (an A/B or OSTree-style image is acceptable, so record
the choice)". This is the choice.

## Decision

- **What is updated:** the whole operating system under `/usr`, as one read-only image per
  version. A computer has two slots for it, A and B. An update writes the new version into
  the slot that is not running, and the next boot starts it. The running version is never
  touched, so a failed or interrupted update changes nothing.
- **What is not updated:** everything the user owns lives on one writable partition, the
  root partition: `/etc` (as an overlay over the image's own `/etc`), `/var`, `/home`,
  `/opt`, `/srv`, `/root`. Flatpak applications are in `/var/lib/flatpak` and are updated
  by Flatpak, not by this mechanism.
- **Disk layout:** the boot partition (ESP, 1 GB: systemd-boot and one unified kernel
  image per version), then for each slot a `/usr` partition (EROFS, compressed, 10 GB),
  its dm-verity hash partition and its verity signature partition, then the root
  partition (btrfs, all remaining space). The disk image carries the ESP and slot A only,
  so it is no larger than one version. Written to a USB stick or a virtual disk it is a
  live system: `systemd-repart` adds a root partition on its first boot, and it has no
  slot B and is not updated. The installer (decision 0010) lays out a disk with both
  slots.
- **Integrity:** each `/usr` partition is protected by dm-verity. The verity root hash is
  signed (PKCS#7) with the AmityOS verity key, and the kernel command line inside the
  signed unified kernel image (UKI) names that hash (`usrhash=`). A changed block of
  `/usr` cannot be read; a `/usr` that was not built and signed by AmityOS is not mounted.
- **Boot chain:** systemd-boot and every UKI are signed with the AmityOS Secure Boot key
  (`SecureBoot=yes` in mkosi). Each UKI also carries signed expected TPM2 PCR values
  (`SignExpectedPcr=`), so that later the root partition can be encrypted with a key that
  only a genuine AmityOS boot can unlock.
- **Transport and its signature:** `systemd-sysupdate` downloads the four parts of a
  version (the `/usr` image, its verity hash and signature, the UKI) over HTTPS from the
  AmityOS update server, with a `SHA256SUMS` file that lists them and a detached OpenPGP
  signature of that file (`SHA256SUMS.gpg`) made with the AmityOS release key. The public
  release key is in the image at `/usr/lib/systemd/import-pubring.pgp`; sysupdate refuses
  a download whose list is not signed by it or whose parts do not match the list.
- **Rollback:** a new UKI is installed with three tries (`TriesLeft=3`). systemd-boot
  counts a try at each boot of it; `systemd-bless-boot` marks it good once the system has
  reached `boot-complete.target`. A version that does not boot three times is skipped and
  the previous one, still in its slot, starts. Two versions are kept (`InstancesMax=2`);
  the boot menu lists both, so the user can also go back by hand.
- **Building:** mkosi builds the release from a separate configuration
  (`image/release/`), which includes the shared package list of `image/mkosi.conf` and
  adds the layout, the signing and the sysupdate definitions. `SplitArtifacts=` writes the
  parts of a version as separate files; `tooling/image_release.sh` signs the list and puts
  everything a release needs in one folder.

## Native packages under a read-only /usr

Decision 0007 says Docker, the NVIDIA driver and CUDA, and ROCm come as native `.deb`
packages. With `/usr` read-only, `apt` cannot install into the running system. This
decision changes how those arrive, not what arrives:

- **System extensions:** host-level tools that need `/usr` are delivered as
  `systemd-sysext` images: read-only images that `systemd-sysext` merges over `/usr`.
  AmityOS builds one per tool and per OS version from the vendors' `.deb` packages (for
  example `docker`, `rocm`), signs it with the verity key, and offers it in the first-run
  setup and the Store. They are kept in `/var/lib/extensions` and updated together with
  the OS (a version's extensions are published beside it).
- **NVIDIA:** the open kernel modules have to match the kernel of each version and be
  signed for Secure Boot, so they are built into an `nvidia` system extension per version.
  The proprietary user-space part is not redistributed until its terms are recorded
  (decision 0003); until then the first-run setup builds that extension on the user's
  computer from NVIDIA's own packages, and it is allowed because the user asked for it
  (an image policy for `/var/lib/extensions` that admits it). To be checked on the first
  build of an image: that policy, and module signing with a key of the user's own (MOK)
  in that case.
- **Toolchains that install into `/usr/local` or `/opt`:** `/usr/local` is a link to
  `/var/usrlocal` and `/opt` is on the root partition, so vendor installers and
  `make install` work. Developer toolchains (rustup, nvm, pyenv, the Android SDK) install
  into the home folder as they do on any Linux system.
- **Containers:** Podman and Distrobox are in the image for anything that needs a full
  mutable distribution.

`apt` and `dpkg` stay in the image for querying what is installed, but cannot change the
running system.

## Why

| Need | How this meets it |
|---|---|
| An update never leaves a half-updated system | The new version is written beside the running one; switching is one boot entry. |
| A broken update can be undone | Boot counting falls back to the previous version by itself; both are in the boot menu. |
| Updates are signed | The download list is OpenPGP-signed; `/usr` is verity-signed; the UKI is Secure Boot-signed. |
| The system that runs is the one that was tested | `/usr` is byte-for-byte the released image, checked block by block by dm-verity. |
| Built with the tools already in use | mkosi (decision 0002) builds verity-signed `/usr` partitions, split artifacts and signed UKIs itself, and has a `sysupdate` verb for testing. |
| Licence rules (brief §5) | systemd-sysupdate, systemd-repart, systemd-boot (LGPL-2.1-or-later), EROFS tools (GPL-2.0, build tool), gpg (GPL-3.0) and OpenSSL (Apache-2.0) are separate programs or build tools. Nothing is linked into AmityOS's own code. |

## Rejected

| Alternative | Why not |
|---|---|
| **OSTree** (content-addressed trees, static deltas, signed commits) | Smaller downloads, but: mkosi does not produce OSTree commits, there is no Debian/Ubuntu tooling to compose and layer packages (rpm-ostree is for RPM), its boot integration with signed UKIs and Secure Boot is less mature than systemd-boot's own, and `/usr` would not be verity-protected. More moving parts for the one advantage of deltas. |
| **btrfs snapshots of a normal, writable Ubuntu** (apt upgrade into a new snapshot, boot the snapshot, roll back to the old one) | Keeps `apt` and `.deb` packages as they are, but it is not an image: every computer drifts into its own state, nothing is verified at boot, and an update is only as reliable as the package scripts it runs. The brief asks for an image. |
| **A/B of the whole root partition with verity** (root, `/etc` included, read-only) | `/etc` read-only does not suit a desktop where NetworkManager, users and printers write configuration. A read-only `/usr` with a writable root gives the same integrity for the system's own files. |
| **RAUC or Mender** | Capable A/B updaters, but they bring their own bootloader integration and formats; systemd-sysupdate is part of systemd, already in the image, and is what mkosi is built to feed. |

## Consequences and costs

- **Download size:** sysupdate fetches whole partition images, compressed. An update is
  about the size of the compressed `/usr` (measured when the first release is built;
  expected 2-3 GB). Chunk-based deltas are a later improvement and are not part of this
  decision.
- **`/etc` in updates:** the image's `/etc` is the lower layer of an overlay; what the
  user changes is the upper layer on the root partition. A default that the user never
  changed follows the image; one the user changed stays theirs. System users and groups
  are recorded in `/usr/lib/userdb` at build, so that a version that adds a system user
  works on a computer whose `/etc/passwd` the user has changed.
- **Secure Boot keys:** a computer accepts AmityOS's signatures only once AmityOS's keys
  are enrolled. In Phase 8 that is done by systemd-boot's key enrollment (automatic in a
  virtual machine, a menu entry on hardware in setup mode). Running with Microsoft's keys
  only needs a shim signed by Microsoft, a business step outside this decision.
- **Keys:** two keys, both created by `tooling/release_keys.sh`: one signing certificate
  for Secure Boot, the expected PCR values and the verity root hashes (once enrolled in the
  Secure Boot database the kernel trusts it for verity as well), and an OpenPGP release
  key for the list of an update's parts. Development keys live in `.deps/keys/` and are
  never committed. Production keys belong in a hardware token or a signing service; the
  build takes their paths, never their contents.

## What is not done

No release image has been built, booted, updated or rolled back. The configuration in
`image/release/` and the scripts `tooling/release_keys.sh` and `tooling/image_release.sh`
are written but have not been run. The points to check on the first build are listed in
`docs/specs/updates.md` ("To check on the first build").
