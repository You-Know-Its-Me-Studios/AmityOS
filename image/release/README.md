# AmityOS release image

The configuration of a signed AmityOS release with A/B updates of a read-only `/usr`
([decision 0009](../../docs/decisions/0009-signed-ab-updates.md),
[updates.md](../../docs/specs/updates.md)). Built with `tooling/image_release.sh VERSION`
(keys from `tooling/release_keys.sh`). **Not built yet.** The development image is the
configuration one folder up.

| Path | Purpose |
|---|---|
| `mkosi.conf` | includes `../mkosi.conf` (distribution, packages, boot settings); adds signing, split artifacts, the initrd, packages a release needs |
| `mkosi.repart/` | the built disk: ESP and `/usr` slot A (signature, verity hash tree, EROFS `/usr`) |
| `mkosi.extra/usr/lib/repart.d/` | the first boot of a disk written from the image (a live system): makes the root partition |
| `mkosi.extra/usr/lib/amityos/install.repart.d/` | the disk the installer lays out ([installer.md](../../docs/specs/installer.md)) |
| `mkosi.extra/usr/lib/tmpfiles.d/amityos-factory.conf` | copies the image's `/var` into the computer's where nothing is yet; `/var/usrlocal` |
| `mkosi.images/initrd/` | the initrd: systemd-repart before the root is mounted; `/etc` as an overlay of the image's `/etc` |
| `mkosi.finalize.chroot` | moves `/etc` and `/var` into `/usr/share/factory`, links `/usr/local` into `/var`, writes userdb records for system users |
| `sysupdate.d/*.transfer.in` | the update definitions; the build fills in the update address |
