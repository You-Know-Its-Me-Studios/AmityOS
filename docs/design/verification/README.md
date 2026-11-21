# Design verification

One comparison per design reference: the reference at the left, a capture of the running
interface at the right, both at half size. `results.json` has the pixel differences.

## How a comparison is made

1. The compositor runs with its headless backend at the reference's size
   (2880 x 1800, scale 2) with software rendering, so the result is the same on every
   machine. It starts the shell as in a session.
2. The shell (`AMITY_SHELL_FIXTURE=NN`) and the applications (`AMITY_FIXTURE=NN`) show the
   content of reference NN in place of the system's state. Nothing else differs from a
   session: the same programs draw the same components.
3. The compositor writes the frame it rendered (`GET /capture` on its debug socket).
4. `tooling/design/compare.py` compares the frame with the reference: the difference of
   every pixel, and for a list of measured parts (`tooling/design/probes/NN.txt`) how far
   each is from its place in the reference.

Run all of it with `tooling\design\screens.ps1 -Save`.

"Largest offset" below is the furthest any measured part is from its place in the
reference, in logical pixels. The mean difference is over all pixels, on a scale of 0 to
255; text anti-aliasing and the wallpaper's scaling account for about 1.

## Status

"Works" says what the screen does in a running system and how that was checked.
"Fixture only" marks content that exists only for the comparison, because the system
behind it is not built yet.

| # | Screen | Comparison | Largest offset | Mean difference | Works |
|---|---|---|---|---|---|
| 01 | Desktop | [01-desktop.jpg](01-desktop.jpg) | 1.0 | 1.09 | Taskbar buttons for open windows, clock, launcher, window switcher: carried over from Phase 3 (tested there in the VM; not re-run on this build). Wallpaper, taskbar position, prompt on/off follow Settings: `tooling/shell_test.sh`, 10 of 10 checks. Desktop items, the notification, agent state, status icons and workspace: fixture only. |
| 04 | Shell design language | [04-shell-design-language.jpg](04-shell-design-language.jpg) | 1.0 | 1.76 | `amity-gallery` draws the sheet with the real tokens and components. |
| 07 | Settings: Amity | [07-settings.jpg](07-settings.jpg) | 1.0 | 1.92 | Window, sidebar, page switching, search of pages. Outside the comparison the account card shows what the stand-in for Amity Cloud reports (decision 0006; seen in a capture, also acting offline): "Stand-in", no model, no account, no usage. The permission values are not stored yet. |
| 14 | Power dialog | [14-shut-down-restart.jpg](14-shut-down-restart.jpg) | 2.0 | 2.84 | Opens on the power key and on Ctrl+Alt+Delete (the compositor asks the shell; unit tests of the shortcut and of the message). Shows the user's name from the passwd file and when the session started. The tiles, the arrow keys, Enter and Escape choose; confirming runs `systemctl poweroff`, `reboot` or `suspend`, or `loginctl terminate-session` for this session only, and the dialog says so if that fails (the mapping has unit tests). **Not run:** opening it with a keyboard and the commands themselves, which need a booted system. Fixture only: the list of unsaved work (applications cannot report it yet, so "Save" and "Save all" do nothing) and Amity's running tasks. The backdrop is the desktop blurred by the compositor under a veil fitted to the reference; this blur exists on the headless backend only, like all glass. The 2 px is the small application icon in the list, which is drawn from AmityOS's own art. |
| 28 | Settings: Appearance | [28-settings-appearance.jpg](28-settings-appearance.jpg) | 1.0 | 1.83 | Every control stores its setting (`~/.config/amityos/appearance.json`) and the shell follows within a second: wallpaper, taskbar position, prompt (checked by `tooling/shell_test.sh`); accent, glass transparency, icon size and auto-hide are applied by the same path but not checked by a test. "Add..." needs the file dialog (screen 21). |
| 35 | Settings: Storage | [35-settings-storage.jpg](35-settings-storage.jpg) | 1.0 | 1.84 | The disk's size and free space, and what uses it (system, applications, the user's files, caches), are measured from the file system when the page is first shown; seen with a prepared home directory in a capture. Build caches are `node_modules` of projects with a lock file and Cargo `target` directories, looked for in the visible folders of the home directory only. "Free ..." deletes those of projects in which nothing was changed or read for 30 days, checked again at the moment of deleting; "Clean up" deletes the build caches of its row, empties `~/.cache` or the trash, and opens Downloads without deleting. Deleting runs off the interface's thread. "Empty Trash automatically" is stored, and the shell deletes items that were in the trash for 30 days (`tooling/shell_test.sh`). Unit tests against real directories: `amity-fs` 13, the page 5, including what must never be deleted (applications' own `node_modules`, links, `~/.gradle`, anything when the home directory is unknown). Not run: the buttons pressed with a pointer, a very large home directory, anything on a booted system. Limit: on a file system mounted `noatime`, a project that is only run and never changed looks unused. |
| 36 | Settings: Developer | [36-settings-developer.jpg](36-settings-developer.jpg) | 1.0 | 1.55 | The versions come from the tools themselves (`rustc`, `rustup`, `node`, `python3`, `git`), the Git identity from Git's own settings, the shells from `/etc/shells`, the variables from `~/.config/environment.d/60-amityos.conf` (applied by systemd at the next sign-in), the SSH key from `~/.ssh`: seen with this build environment's values in a capture. What is typed in the Git and variable fields is stored 0.6 s after typing pauses; the Git identity is stored and read back with real Git, and the variables file written and read back, in unit tests (`amity-settings` 23 in all). The default shell and developer mode are stored (`developer.json`); nothing reads them yet (the Terminal will). "Copy public key" puts the key on the clipboard: not exercised by a test, and the fingerprint was not seen for real (no `ssh-keygen` in the build environment). **Not working yet**, and drawn disabled outside the comparison: "Manage" (gaps.md 3.28) and "Kernel debug log" (it needs administrator rights, which nothing in AmityOS can ask for yet). The shell's name and the text of the kernel row differ from the reference on purpose (gaps.md 2.3, 2.4). |
| 38 | Settings: About AmityOS | [38-settings-about-amityos.jpg](38-settings-about-amityos.jpg) | 1.0 | 1.71 | Version, device name, processor, memory, storage, graphics and kernel are read from the system (seen with this machine's values in a capture; the parsing has unit tests). "Copy system info" puts them on the clipboard and "Licenses" shows the licence ledger (both not exercised by a test). Renaming calls `hostnamectl` (not run: needs a booted system). The Amity Cloud card shows what the stand-in reports ("Stand-in", no account, "Manage account" disabled; seen in a capture); "Report a problem" has no service behind it and is disabled. The kernel tile shows "Linux [VERSION]" where the reference names a kernel that does not exist (gaps.md 2.3). |

Not yet implemented: 02, 03, 05, 06, 08 to 13, 15 to 27, 29 to 34, 37.

## Known differences

- **Whole pixels.** The edges of boxes are drawn on whole device pixels (iced's `crisp`
  feature), as the browser that drew the references does. Text is not: a line of text
  can sit a fraction of a pixel from its place in the reference.

- **Glass and shadows in a session.** The comparisons use the headless backend, which
  draws blur and shadows. The DRM/KMS and nested backends do not draw them yet, so in the
  VM the taskbar is translucent without blur.
- **Text rendering.** Glyph shapes come from the same fonts; anti-aliasing differs
  slightly from the browser that drew the references.
- Deliberate deviations (button fill for contrast, focus ring) are in
  [gaps.md](../gaps.md) section 4.
