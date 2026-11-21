# 0003: Graphics, audio and portal stack

Status: accepted (default from the owner's brief).

## Decision

| Layer | Choice | Licence | Notes |
|---|---|---|---|
| AMD/Intel GPU | Mesa (radeonsi, RADV, iris, ANV) | MIT | from the Ubuntu archive |
| NVIDIA GPU | NVIDIA open kernel modules + NVIDIA userspace | GPL-2.0/MIT (modules), proprietary (userspace) | Installed at first run, not bundled, until redistribution terms are recorded in `docs/licensing.md` |
| Vulkan | Khronos loader + vendor ICDs | Apache-2.0 | |
| X11 apps | XWayland, started by `amity-comp` on demand | MIT | Unity, older tools |
| Audio, screen capture | PipeWire + WirePlumber | MIT | |
| Portals | xdg-desktop-portal + an Amity portal backend for screenshot/screencast/file chooser where the design needs it (screenshots 21, 26) | LGPL-2.1+ (portal, separate process) | Backend is our own Rust code |
| Compute | CUDA (NVIDIA), ROCm/HIP (AMD) | proprietary / mixed | First-run install; tested in Phase 7 where the hardware exists |

## Buffer formats announced to clients (Phase 4)

`amity-comp` announces only eight-bit shared-memory formats (ARGB8888, XRGB8888 and their
BGR twins), and lists the eight-bit dmabuf formats before all others
(`crates/amity-comp/src/formats.rs`). This holds on all three backends, and for every list
a client may read first: the main list and, on the DRM backend, the lists a surface is
asked to prefer.

Why: Vulkan's Wayland platform lists surface formats in the order the compositor
announced them, and iced's wgpu renderer, which the shell and the Amity applications use,
takes the first one it can draw to. Smithay keeps the shared-memory formats in a hash
set, so with every format the renderer can read on offer, the first one differed from run
to run. When a ten-bit format came first, the shell drew with two bits of opacity:
scrims a third too dark and shadows with a hard edge. This was seen on the headless
backend with software rendering, on the launcher and the power dialog. Measured: with
every format announced, the shell's surfaces were ABGR2101010 in 2 of 10 starts of the
compositor; with the eight-bit list, ABGR8888 or ARGB8888 in 8 of 8.

What is given up: a client that draws with the CPU can no longer hand over ten-bit,
floating-point or 16-bit-colour shared-memory buffers. Every client supports the two
mandatory eight-bit formats. Clients that draw with a GPU are not limited: all dmabuf
formats stay on offer, only their order changes.

Checked: unit tests of the two lists; `tooling/launcher_test.sh` checks that the shell's
surfaces use an eight-bit format on the headless backend. Not checked: the nested and DRM
backends, which were only compiled with this change, and the order a hardware driver's
Vulkan reports, which needs a machine with a GPU (Phase 7).

## Consequences

No GPL code is linked into owned components. The portal backend talks D-Bus to
xdg-desktop-portal. QEMU development uses virtio-gpu (no GPU compute). CUDA and ROCm
acceptance needs real hardware.
