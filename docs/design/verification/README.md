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

## How behaviour is checked

A comparison says how a screen looks, not what it does. What the shell does on a key or
a press is checked on the same headless compositor, which takes keys and pointer input
for tests on its debug socket (`/key`, `/type`, `/click`; only that backend does, a
session with real devices cannot be typed into this way). The shell writes what it shows
to a file after every change, and the checks read that:

- `tooling/shell_test.sh`: stored settings take effect on the desktop (10 checks).
- `tooling/launcher_test.sh`: the launcher, Amity offline, the shortcut sheet with the shortcuts' keys, and
  the power dialog, by keyboard and pointer
  (78 checks). The home directory, the applications, `xdg-open`, `systemctl` and
  `loginctl` are stand-ins made for the test, which record what they were asked to do.

- `tooling/settings_test.sh`: Settings > Keyboard & shortcuts under presses and keys, and what
  the compositor and the shell do with what it stores (31 checks). Settings has no
  file that says what it shows: the checks read the settings' files, the compositor's
  state and the shell's.

All run inside the build root: `tooling/dev.sh run bash tooling/launcher_test.sh`.

"Largest offset" below is the furthest any measured part is from its place in the
reference, in logical pixels. The mean difference is over all pixels, on a scale of 0 to
255; text anti-aliasing and the wallpaper's scaling account for about 1.

## Status

"Works" says what the screen does in a running system and how that was checked.
"Fixture only" marks content that exists only for the comparison, because the system
behind it is not built yet.

| # | Screen | Comparison | Largest offset | Mean difference | Works |
|---|---|---|---|---|---|
| 01 | Desktop | [01-desktop.jpg](01-desktop.jpg) | 1.0 | 0.96 | Taskbar buttons for open windows, clock, window switcher: carried over from Phase 3 (tested there in the VM; not re-run on this build). The Amity button and the prompt open the launcher (02). Wallpaper, taskbar position, prompt on/off follow Settings: `tooling/shell_test.sh`, 10 of 10 checks. Desktop items, the notification, agent state, status icons and workspace: fixture only. |
| 02 | Launcher | [02-amity-launcher.jpg](02-amity-launcher.jpg) | 1.0 | 2.80 | Checked by `tooling/launcher_test.sh` with keys and presses: Super+Space opens it with the keyboard; typing and Enter send the request, and the stand-in for Amity Cloud answers as what it is (decision 0006); the recent projects are found on the disk, most recently used first; Up and Down move through them; Ctrl+\` starts the terminal in the highlighted project; Tab turns it to a search of applications and of files by name, Enter starts the application or opens the file; "Clone repository…" refuses what is not an address, reports a repository that cannot be reached, and clones one served on the test machine into the projects folder; a press chooses a kind of workspace, opens a project, or (beside the panel) closes it; Escape closes it. **Not working yet:** "Run last build" (builds are not remembered; shown disabled), and starting a workspace (the chosen kind only goes with the request; gaps.md 2.12). The states without a reference (answer, search, cloning) were looked at in captures (gaps.md 3.31 to 3.35). The search of the earlier phases as one types is now behind Tab (gaps.md 2.14), and the VM suite was changed for that but not re-run. |
| 04 | Shell design language | [04-shell-design-language.jpg](04-shell-design-language.jpg) | 1.0 | 1.36 | `amity-gallery` draws the sheet with the real tokens and components. |
| 07 | Settings: Amity | [07-settings.jpg](07-settings.jpg) | 1.0 | 1.31 | Window, sidebar, page switching, search of pages. Outside the comparison the account card shows what the stand-in for Amity Cloud reports (decision 0006; seen in a capture, also acting offline): "Stand-in", no model, no account, no usage. The permission values are not stored yet. |
| 14 | Power dialog | [14-shut-down-restart.jpg](14-shut-down-restart.jpg) | 1.0 | 2.48 | Checked by `tooling/launcher_test.sh` with keys and presses: Ctrl+Alt+Delete opens it on "Shut down" with the keyboard; Left and Right, and a press on a tile, choose; Enter carries the choice out (the test's stand-in for `systemctl` was asked to `reboot`) and the dialog closes; signing out without a known session is refused and said so, and no session is ended; "Cancel" and Escape close it and run nothing. It shows the user's name from the passwd file and when the session started. The power key opens it too (unit test of the shortcut only). **Not run:** the real `systemctl` and `loginctl`, which need a booted system. Fixture only: the list of unsaved work (applications cannot report it yet, so "Save" and "Save all" do nothing) and Amity's running tasks. |
| 15 | Amity offline | [15-amity-offline.jpg](15-amity-offline.jpg) | 0.5 | 1.05 | Checked by `tooling/launcher_test.sh` with keys and presses, with the stand-in for Amity Cloud taken offline and brought back by the test: within seconds the taskbar shows the offline field and "amity · offline"; a request made in the launcher then waits (kept in a file only the user can read) and the dialog takes the launcher's place, saying why and when Amity last answered; "View" lists what waits; "Try again" while Amity is still away changes nothing; Escape closes the dialog and a press on the taskbar's field opens it again; "Network settings" starts Settings on its network page (the test's stand-in for Settings recorded `--page network`; the page itself is screen 31, not built); when Amity is back the request is sent, a notification offers the answer and the file is gone. Unit tests: the queue (order, limit, a place that cannot be written, a file that is not a queue, the file's mode), what the shell does with answers that come late or not at all, a request made just before the launcher closed, the dialog closed from outside, the three answers offered at once, the default-route check, the dialog's place and height, the dash positions of the field. **Not run:** a real loss of the network (the check reads the kernel's route tables; seen only with this machine's, where a route exists), and anything on a booted system. The waiting requests of the comparison are the fixture's; the reference shows only their number. |
| 27 | Keyboard shortcuts | [27-keyboard-shortcuts.jpg](27-keyboard-shortcuts.jpg) | 1.0 | 2.23 | Checked by `tooling/launcher_test.sh` with keys: Super+/ opens the sheet with the keyboard in its search field and all 30 rows; typing searches them; the same keys, Escape and the close button's message close it; the launcher and the sheet take each other's place. The keys are the ones the system acts on: the test then gives "Ask Amity" and the sheet other keys in `shortcuts.json` and adds a shortcut of its own, and within two seconds the new keys work, the old ones do not, the sheet shows the changed keys, and the added shortcut runs its command; Super+I starts Settings and Ctrl+Alt+T a terminal in the home directory (stand-ins that record how they were started). Unit tests: how keys are written and read, that no two shortcuts share keys, changed and added shortcuts, the search, matching on a layout where a key needs Shift. **Not working:** the 14 shortcuts whose screens are not built (gaps.md 2.19); outside the comparison they are shown fainter. **Not run:** a keyboard layout other than US, anything on a booted system. |
| 28 | Settings: Appearance | [28-settings-appearance.jpg](28-settings-appearance.jpg) | 1.0 | 0.94 | Every control stores its setting (`~/.config/amityos/appearance.json`) and the shell follows within a second: wallpaper, taskbar position, prompt (checked by `tooling/shell_test.sh`); accent, glass transparency, icon size and auto-hide are applied by the same path but not checked by a test. "Add..." needs the file dialog (screen 21). **Found on 2026-11-21:** the page is longer than its window, and until then the capture had the toolkit's grey scroll bar along the window's right edge, which the reference does not have and no probe looked at; the saved comparison of that time showed it. Scroll bars are now the design's own and are not drawn while the pointer is elsewhere (gaps.md 3.9). |
| 33 | Settings: Keyboard & shortcuts | [33-settings-keyboard-shortcuts.jpg](33-settings-keyboard-shortcuts.jpg) | 0.5 | 0.74 | Checked by `tooling/settings_test.sh` (31 checks) with presses and keys on the page itself, in a window that fills a tall screen so that all of it is in view: a press on a slider's track stores the repeat rate and the delay, and the compositor repeats keys that way from the next key on; a press on a shortcut's keys makes it wait for keys and turns the system's shortcuts off; keys that are taken are refused with whose they are (nothing opens, nothing is stored), a key of the number pad is refused as one, the window switcher's keys never reach the page; free keys are stored and the compositor acts on them at once (the launcher opens on its new keys and no longer on its old ones); Escape, the keyboard going elsewhere and the window's close button end the wait; "Add custom shortcut" adds a row whose name and command are typed and whose keys then run the command; its × removes it; a layout chosen from the menu (Albanian, the first) is stored, the compositor has it with English (US) beside it, what is typed afterwards is typed on it, and a key that only that layout has ("ë") is stored and acted on as the key English has there. `tooling/launcher_test.sh` checks the compositor's side again from files written by the test: a German layout, Super+Shift+Space, and that another repeat rate keeps the layout that was switched to. Unit tests: keys taken or refused with the reason, keys of other scripts, keys that Shift turns into another shortcut's, two windows of Settings, a file that cannot be read, the user's own shortcuts, the clock of an earlier wait, the list of layouts. An independent review found five defects (two windows of Settings undoing each other, number-pad keys, a broken file written over, the shell running a custom shortcut by its place in a list that could have changed, the layout put back by any change); all are fixed and covered by these checks. **Not run:** a slider dragged or moved by keys; the wait running out after 20 seconds on the page (the compositor's side of it is checked); the page scrolled; a real second window of Settings; a keyboard other than the test input's; anything on a booted system. **Not working:** "Talk to Amity" (nothing can listen; drawn off and disabled outside the comparison, gaps.md 2.24); variants of a layout cannot be chosen; shortcuts whose screens are not built can be given keys, which then do nothing (2.19). **Known and left:** Super+I opens another window of Settings each time; the other pages of Settings still store what they read when the window opened; a window closed from elsewhere than its close button while a shortcut waits leaves the system's shortcuts off for up to 20 seconds. |
| 35 | Settings: Storage | [35-settings-storage.jpg](35-settings-storage.jpg) | 1.0 | 1.28 | The disk's size and free space, and what uses it (system, applications, the user's files, caches), are measured from the file system when the page is first shown; seen with a prepared home directory in a capture. Build caches are `node_modules` of projects with a lock file and Cargo `target` directories, looked for in the visible folders of the home directory only. "Free ..." deletes those of projects in which nothing was changed or read for 30 days, checked again at the moment of deleting; "Clean up" deletes the build caches of its row, empties `~/.cache` or the trash, and opens Downloads without deleting. Deleting runs off the interface's thread. "Empty Trash automatically" is stored, and the shell deletes items that were in the trash for 30 days (`tooling/shell_test.sh`). Unit tests against real directories: `amity-fs` 13, the page 5, including what must never be deleted (applications' own `node_modules`, links, `~/.gradle`, anything when the home directory is unknown). Not run: the buttons pressed with a pointer, a very large home directory, anything on a booted system. Limit: on a file system mounted `noatime`, a project that is only run and never changed looks unused. |
| 36 | Settings: Developer | [36-settings-developer.jpg](36-settings-developer.jpg) | 1.0 | 0.98 | The versions come from the tools themselves (`rustc`, `rustup`, `node`, `python3`, `git`), the Git identity from Git's own settings, the shells from `/etc/shells`, the variables from `~/.config/environment.d/60-amityos.conf` (applied by systemd at the next sign-in), the SSH key from `~/.ssh`: seen with this build environment's values in a capture. What is typed in the Git and variable fields is stored 0.6 s after typing pauses; the Git identity is stored and read back with real Git, and the variables file written and read back, in unit tests (`amity-settings` 23 in all). The default shell and developer mode are stored (`developer.json`); nothing reads them yet (the Terminal will). "Copy public key" puts the key on the clipboard: not exercised by a test, and the fingerprint was not seen for real (no `ssh-keygen` in the build environment). **Not working yet**, and drawn disabled outside the comparison: "Manage" (gaps.md 3.28) and "Kernel debug log" (it needs administrator rights, which nothing in AmityOS can ask for yet). The shell's name and the text of the kernel row differ from the reference on purpose (gaps.md 2.3, 2.4). |
| 38 | Settings: About AmityOS | [38-settings-about-amityos.jpg](38-settings-about-amityos.jpg) | 1.0 | 1.39 | Version, device name, processor, memory, storage, graphics and kernel are read from the system (seen with this machine's values in a capture; the parsing has unit tests). "Copy system info" puts them on the clipboard and "Licenses" shows the licence ledger (both not exercised by a test). Renaming calls `hostnamectl` (not run: needs a booted system). The Amity Cloud card shows what the stand-in reports ("Stand-in", no account, "Manage account" disabled; seen in a capture); "Report a problem" has no service behind it and is disabled. The kernel tile shows "Linux [VERSION]" where the reference names a kernel that does not exist (gaps.md 2.3). |

Not yet implemented: 03, 05, 06, 08 to 13, 16 to 26, 29 to 32, 34, 37.

## Known differences

- **Opacity in steps (found and fixed).** Until the compositor's list of buffer formats
  was put in order (decision 0003, "Buffer formats announced to clients"), one start of
  the compositor in several had the shell draw with two bits of opacity: scrims a third
  too dark and shadows with a hard edge. `tooling/launcher_test.sh` now checks the
  format.
- **Whole pixels.** The edges of boxes are drawn on whole device pixels (iced's `crisp`
  feature), as the browser that drew the references does. Text is not: a line of text
  can sit a fraction of a pixel from its place in the reference.

- **Glass and shadows in a session.** The comparisons use the headless backend, which
  draws blur and the shadows of glass. The DRM/KMS and nested backends do not draw them
  yet: in the VM the taskbar is translucent without blur, and the desktop behind the
  launcher and the power dialog is darkened but not blurred. The shadow of those two
  panels is the shell's own and is drawn on every backend.
- **The backdrop of 02 and 14.** The blurred, darkened desktop behind the panel is
  fitted to the reference, not copied from it: what is left is a mean difference of
  about 2.6 of 255 outside the panel, most of it where the reference's own wallpaper
  glows differently (its glow at the top right of the launcher is brighter than a blur
  of the bundled wallpaper gives).
- **Text rendering.** Glyph shapes come from the same fonts; anti-aliasing differs
  slightly from the browser that drew the references.
- Deliberate deviations (button fill for contrast, focus ring) are in
  [gaps.md](../gaps.md) section 4.
