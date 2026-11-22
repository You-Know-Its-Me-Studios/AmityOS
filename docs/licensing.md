# Licensing

AmityOS is a commercial product. Rules:

- Never link GPL code into a component that may stay closed: `amity-comp`, `amity-shell`,
  `amity-ui`, `amity-ipc`, `amity-spaces`, `amity-apps`, `amity-tasks`, `amityd`, and the
  Amity apps.
- MIT, Apache-2.0, BSD, Zlib and MPL-2.0 may be linked. LGPL may be linked dynamically
  only.
- Linux kernel changes are GPL-2.0 and are published when distributed.
- NVIDIA, CUDA and ROCm components are installed at first run, not bundled in a
  distributed image, until their redistribution terms are recorded here.
- Every new dependency is recorded in the same change that adds it.

## Owned code

All crates in `crates/` and `apps/` are AmityOS code (`LicenseRef-AmityOS-Proprietary` in
`Cargo.toml`, `publish = false`).

One part of `crates/amity-comp` did not start as AmityOS code: the compositor core was
copied from Smithay's example compositor "anvil" at Smithay v0.7.0 and reworked. It is
MIT-licensed (© 2017 Victor Berger and Victoria Brekenfeld); the licence text is kept as
`crates/amity-comp/LICENSE-SMITHAY.txt` and must ship with the compositor. See
[decision 0004](decisions/0004-compositor-smithay.md).

## Rust dependencies

The full list, one row per crate with version, licence and the programs it is linked
into, is generated: **[licensing/crates.md](licensing/crates.md)**.

```powershell
.\AmityOS.ps1 licenses    # regenerates the list and fails on a licence the rules forbid
```

The generator (`tooling/licenses.py`) reads `cargo metadata` for the Linux target with the
versions pinned in `Cargo.lock`. It separates crates that end up in a program from those
that only run while compiling (build scripts, procedural macros), and it fails when a
linked crate has no licence the rules allow. Run it whenever `Cargo.lock` changes.

**For the owner to confirm.** The brief names MIT, Apache-2.0, BSD, Zlib and MPL-2.0.
One linked crate is available only under a different permissive licence: `libloading`
(ISC), which loads the system's Wayland and xkbcommon libraries at run time. ISC is
equivalent in effect to the two-clause BSD licence: no copyleft, nothing that restricts
keeping AmityOS closed. The gate accepts it but reports it as "permissive, not named"
in the generated list instead of treating it as covered by the brief. The same applies to
the other licences in `OTHER_PERMISSIVE` in `tooling/licenses.py` (0BSD, BSL-1.0,
CC0-1.0, Unicode-3.0 and similar) should a future dependency need one. To refuse one,
remove it from that set; the gate then fails until the crates that need it are replaced.

### Direct dependencies

| Dependency | Licence | Used by | Why |
|---|---|---|---|
| Rust standard library | MIT OR Apache-2.0 | all crates | |
| smithay, smithay-drm-extras | MIT | `amity-comp` | compositor building blocks ([0004](decisions/0004-compositor-smithay.md)) |
| libdisplay-info (Rust bindings) | MIT | `amity-comp` | monitor names from EDID |
| xkbcommon, x11rb, xcursor | MIT, MIT OR Apache-2.0, MIT | `amity-comp` | keyboard layouts, XWayland window management, cursor themes |
| tracing, tracing-subscriber, profiling, thiserror, bitflags | MIT, MIT OR Apache-2.0 | `amity-comp` | logging and utilities |
| iced | MIT | `amity-shell`, `amity-ui` | UI toolkit ([0005](decisions/0005-ui-toolkit-iced.md)) |
| iced_layershell | MIT | `amity-shell` | layer-shell surfaces for iced |
| image (PNG and JPEG decoders only) | MIT OR Apache-2.0 | `amity-shell`, `amity-files` | the wallpaper; Files' thumbnails |
| chrono | MIT OR Apache-2.0 | `amity-shell` | the clock |
| tz-rs | MIT OR Apache-2.0 | `amity-shell` | the clocks of other places: reads the system's zone files for the calendar's events and world clocks |
| serde, serde_json | MIT OR Apache-2.0 | `amity-ipc`, `amity-comp` | shell channel messages |
| pulldown-cmark | MIT | `amity-markdown` (the Editor, Amity's window, Amity Code) | reading Markdown for the Editor's preview (screenshot 19) and Amity's answers (screenshot 16) |
| sha2 | MIT OR Apache-2.0 | `amity-tasks` | the integrity check of kept task definitions |
| alacritty_terminal | Apache-2.0 | `amity-terminal`, `amity-code` | the terminal's state, its escape sequences and the pseudo-terminal (screenshots 17 and 03) |

### Patched third-party code in this repository

| Code | Licence | Where | The change |
|---|---|---|---|
| layershellev 0.19.1 | MIT (`third_party/layershellev/LICENSE`) | `third_party/layershellev`, used in place of the published crate through `[patch.crates-io]` | A key goes to the surface that has the keyboard, not to the surface that was created or pressed last: what was typed into a dialog of the shell was lost as soon as a notification appeared beside it. Described in `third_party/layershellev/AMITY.md`; the changed places are marked in the source. |

(Phase 3 carried a patched copy of softbuffer for the software renderer; it was removed when
the shell moved to wgpu in Phase 4.)

### System libraries loaded at run time (dynamic linking)

| Library | Licence | Loaded by |
|---|---|---|
| glibc, libgcc | LGPL-2.1-or-later; GPL-3.0-or-later with the GCC Runtime Library Exception | every program |
| libwayland-server, libwayland-client, libwayland-egl, libxkbcommon | MIT | `amity-comp`, `amity-shell` |
| libseat, libinput, libgbm and the Mesa EGL/GLES libraries, libdisplay-info, pixman | MIT | `amity-comp` |
| libudev (systemd) | LGPL-2.1-or-later | `amity-comp` |

LGPL libraries are linked dynamically only, as the rules require.

## Bundled assets

| Asset | Licence | Notes |
|---|---|---|
| `assets/wallpapers/amity-default.png` and the Amity emblem cut from it | owner-supplied artwork; rights remain with the owner | see `assets/icons/BRAND-SOURCE.md`; installed in the image as the default wallpaper |
| `assets/icons/source/*.svg` | MIT (`assets/icons/LICENSE`) | original designs |
| `crates/amity-comp/resources/cursor.rgba`, `numbers.png` | MIT (from Smithay's anvil) | fallback pointer image when no cursor theme is installed; the digit sheet is unused |
| `crates/amity-ui/assets/icons/feather/*.svg` | MIT (`feather/LICENSE`) | a subset of Feather 4.29.0, unmodified; compiled into the shell and the Amity apps |
| `crates/amity-ui/assets/icons/own/*.svg`, `crates/amity-ui/assets/apps/*.svg` | the repository's licence | AmityOS drawings: symbols Feather lacks or draws in other proportions, and the application icons |
| `crates/amity-ui/assets/fonts/SpaceGrotesk-Variable.ttf` | OFL-1.1 (`SpaceGrotesk-OFL.txt` beside it) | Space Grotesk 2.0.0, unmodified; compiled into the shell and the Amity apps as the display face |
| `crates/amity-ui/assets/fonts/AmityDigits-Regular.otf`, `-Medium.otf`, `-SemiBold.otf` | OFL-1.1 (`Inter-OFL.txt` beside them) | a modified version of Inter 4.1 (The Inter Project Authors), made by `tooling/fonts/tabular_digits.py`: only the ten digits, the colon and the space, the digits and the colon in the forms of Inter's tabular-figures feature. Named "Amity Digits", as the licence asks of a modified version (Inter has no reserved font name); compiled into the shell and the Amity apps |
| `crates/amity-ui/assets/emblem/*.png` | owner-supplied artwork | the emblem at four sizes, cut by `tooling/brand_assets.py` from the wallpaper |

## Operating system image

The image is assembled from Ubuntu 26.04 packages plus the AmityOS programs. The packages
are separate programs; none is linked into an owned component except through the dynamic
libraries listed above. The full package list with versions for each build is the image
manifest (`image/out/*.manifest.json`; the Phase 2 manifest is in
`docs/acceptance/phase-2/`, and the package names and versions of the Phase 3 image are in
`docs/acceptance/phase-3/image-packages.json`). Each package's licence text is installed
under `/usr/share/doc/<package>/copyright` in the image.

| Component | Licence | Notes |
|---|---|---|
| Linux kernel (Ubuntu HWE 7.0) | GPL-2.0 | unmodified Ubuntu build; no AmityOS patches |
| `linux-firmware` | mixed, per-file redistributable firmware licences | from the Ubuntu archive |
| systemd, systemd-boot | LGPL-2.1-or-later | |
| systemd-coredump | LGPL-2.1-or-later | keeps crash reports; the shell runs `coredumpctl` as a separate program |
| dbus-bin (`dbus-send`) | AFL-2.1 or GPL-2.0-or-later | an application's service runs it to tell the shell how it ended: a separate program, nothing is linked |
| NetworkManager | GPL-2.0-or-later / LGPL-2.1-or-later | the shell's Wi-Fi picker and Settings run its `nmcli` as a separate program (`crates/amity-net`); nothing of it is linked |
| ufw | GPL-3.0 | the firewall; Settings reads its configuration and runs it through `pkexec` as a separate program |
| BlueZ, rfkill | GPL-2.0-or-later | Bluetooth; the control centre runs `rfkill` as a separate program |
| D-Bus | AFL-2.1 / GPL-2.0-or-later | the session bus; the shell talks to it with zbus (MIT), nothing of it is linked |
| pkexec (polkit) | LGPL-2.0-or-later | separate program |
| Mesa, XWayland, PipeWire, WirePlumber | MIT | the shell asks WirePlumber's `wpctl` for the volume, as a separate program; Settings > Sound runs `pw-dump`, `pw-record` and `pw-play` (pipewire-bin) as separate programs |
| sound-theme-freedesktop | GPL-2.0+, CC-BY-3.0 and CC-BY-SA-3.0 (by sound) | sound files that Settings and the shell hand to `pw-play` to be played: data, not linked into anything |
| Linux-PAM (libpam) | BSD-3-Clause or GPL-2.0-or-later | `amity-auth`, a separate program the shell runs for the lock screen, loads `libpam.so.0` when it runs (dlopen); nothing of PAM is in the shell |
| pam_u2f (libpam-u2f) | BSD-2-Clause | the lock screen's security key, loaded by PAM in `amity-auth` |
| Plymouth (plymouth, plymouth-label) | GPL-2.0-or-later | the boot splash: a system program that draws the AmityOS theme (a script and pictures, data); nothing of it is linked |
| ffmpeg (Ubuntu's build) | GPL-2.0-or-later (with libx264) | the compositor hands it the frames of a screen recording to encode: a separate program, nothing is linked |
| wl-clipboard | GPL-3.0-or-later | the capture tool runs `wl-copy` to put a capture on the clipboard: a separate program |
| xdg-desktop-portal, Flatpak | LGPL-2.1-or-later | Settings > Privacy & permissions runs `flatpak` as a separate program |
| foot (terminal until the Amity terminal exists) | MIT | separate program |
| adwaita-icon-theme (pointer cursors and application icons until the AmityOS icon set) | LGPL-3.0-or-later / CC-BY-SA-3.0 | data files, not linked; replaced in Phase 4 |
| Inter, JetBrains Mono, Noto fonts | OFL-1.1 | |

No longer in the image: labwc (GPL-2.0, the placeholder compositor of Phase 2), grim and
wlr-randr.

Not in the image: NVIDIA drivers, CUDA, ROCm, Chrome, VS Code and Blender. The user
installs those; they were installed inside test VMs only.

## Development tools (not distributed)

| Tool | Version | Licence |
|---|---|---|
| Rust toolchain | 1.91.1 | MIT OR Apache-2.0 |
| QEMU for Windows (VM launch) | 8.2.0 | GPL-2.0 (separate program) |
| edk2/OVMF firmware bundled with that QEMU (VM boot) | as bundled | BSD-2-Clause-Patent |
| mkosi (image build) | v27.1 | LGPL-2.1-or-later |
| Smithay source checkout (API reference while developing) | v0.7.0 | MIT |

## Planned components

Their licences are recorded in decision records
[0002](decisions/0002-base-os-and-image.md) to [0007](decisions/0007-apps-and-packaging.md)
and move into the tables above when the code that uses them lands: wgpu and cosmic-text
(MIT/Apache-2.0), alacritty_terminal (Apache-2.0), llama.cpp (MIT), and the font Space
Grotesk (OFL-1.1).
