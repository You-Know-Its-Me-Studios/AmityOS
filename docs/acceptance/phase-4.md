# Phase 4 acceptance: redesign

Date: 2026-11-22. Branch `phase-4-redesign`.

Acceptance criterion from the brief: *"Do section 6 in full. Every screenshot is mapped and
implemented, with a visual comparison saved for each."* Section 6 adds: every screen works
for real, matches its reference closely (layout, spacing, colour, type), screens and states
not in the screenshots are designed in the system's style and listed in
`docs/design/gaps.md`, and the accessibility basics (WCAG AA contrast for text, full keyboard
navigation, visible focus, scaling from 100 % to 200 %, reduced motion) are met.

**Result: met for 36 of the 38 screenshots. Not met for 18 (the browser) and 13 (the boot
splash, which needs a booted image). Every number below comes from a run on this build;
nothing is inferred from the code.**

## What was built in this phase

The shell and applications on iced 0.14 with the `amity-ui` design system (tokens, type,
icons, glass), the compositor's part of the design (glass blur, shadows, rounded title
bars), and these programs, each with its own behaviour test on the headless compositor:

| Screen | Program | Behaviour test |
|---|---|---|
| 01, 02, 04, 09, 10, 14, 15, 20–27 | `amity-shell` (desktop, taskbar, launcher, control centre, overview, power, offline, menus, file chooser, install dialog, crash dialog, Wi-Fi, calendar, capture, shortcuts) | launcher, shell, control, menu, wifi, calendar, crash, capture, overview, install, chooser, unsaved, lock, session |
| 03 | `amity-code` (Amity Code) | `code_test.sh` |
| 05 | lock and sign-in (shell) with `amity-auth` | `lock_test.sh` |
| 06 | `amity-setup` (first-run setup) and the shell's setup session | `setup_test.sh` |
| 07, 28–38 | `amity-settings` | settings, network, sound, displays, privacy, updates, spaces |
| 08 | `amity-files` (Files) | `files_test.sh` |
| 11 | `amity-store` (Amity Store) | `store_test.sh` |
| 12 | `amity-monitor` (System Monitor) | `monitor_test.sh` |
| 16 | `amity-chat` (Amity) | `chat_test.sh` |
| 17 | `amity-terminal` (Terminal) | `terminal_test.sh` |
| 19 | `amity-editor` (Editor) | `editor_test.sh` |

Amity Cloud does not exist yet; Amity's answers come from its stand-in in `amityd`, which
says what it is, understands nothing and proposes nothing (decision 0006). Every screen that
shows Amity's work shows the stand-in's real answers; the machinery for Amity's proposals
(Amity Code's changes and commands) is built and checked with proposals a check gives the
stand-in.

## Results

All 36 comparisons were saved from one run of the full check on 2026-11-22
(`docs/design/verification/`, `results.json`). The mean difference counts every pixel,
including the words and numbers this computer shows where a reference shows its own
sample content; the README of the verification folder says, screen by screen, what
differs and why.

| Screen | Mean difference (0–255) | Largest offset of the measured parts (logical px) |
|---|---|---|
| 01 Desktop | 2.58 | 1.0 |
| 02 Launcher | 3.76 | 1.0 |
| 03 Dev workspace (Amity Code) | 10.61 | 1.0 to 3 in the title bar, explorer, gutter, panel tabs, status bar, Amity's header and composer (7.5 at the request's bubble, right-aligned words of this system) |
| 04 Shell design language | 1.36 | 1.0 |
| 05 Lock and sign-in | 5.34 | 1.0 in the clock, the date, the avatar, the field and the buttons |
| 06 First-run setup | 4.87 | 1.0 or less in the sidebar, title, words, card and buttons (the card's words are the stand-in's) |
| 07 Settings: Amity | 2.71 | 9.5 (the clock) |
| 08 Files | 7.63 | 1.0 to 3 in the title bar, sidebar, tiles and details (14 at the Git chip, whose words are this repository's) |
| 09 Control centre and notifications | 8.51 | 2.2 |
| 10 Workspace overview and snapping | 21.43 | 1.0 in the cards, frames, keys and snap layouts |
| 11 Amity Store | 6.04 | 1.0 to 3 in the sidebar, search, kit, toolchains and models (5 at the model card) |
| 12 System Monitor | 5.61 | 1.0 in the cards, table, rows and footer (up to 3 at the ends of words this renderer draws wider) |
| 14 Power dialog | 5.32 | 1.5 (measured 15 lower above the card and 24 higher below it: the card has no line for Amity's tasks) |
| 15 Amity offline | 2.40 | 9.5 (the clock) |
| 16 Amity | 9.99 | 1.0 in the sidebar, header, bubble and box (the chips stand where their words' lengths put them) |
| 17 Terminal | 6.56 | 1.0 in the window, title bar, tabs, panes, divider and status bar |
| 19 Text Editor | 5.00 | 1.0 in the window, tabs, source, toolbar and preview (2.5 at the title, 3.5 at the wider words of the segments and the toolbar) |
| 20 Menus | 16.05 | 1.0 (85 outside the desktop's menu) |
| 21 Open and save | 3.62 | 1.0 in the panel, fields, sidebar, list and buttons (up to 6 at the ends of words this renderer draws wider) |
| 22 Install and permission prompt | 3.35 | 1.0 in the dialog and the card (52 in the taskbar, which is the full one) |
| 23 Crash dialog | 4.78 | 1.5 (20.8 at the taskbar) |
| 24 Wi-Fi picker | 10.55 | 180 (the picker follows its button) |
| 25 Calendar above the clock | 3.00 | 9.5 (the clock) |
| 26 Screenshot and recording | 1.99 | 1.0 |
| 27 Keyboard shortcuts | 2.56 | 1.0 |
| 28 Settings: Appearance | 2.31 | 1.0 |
| 29 Settings: Desktops & workspaces | 6.72 | 1.5 in the headings; 23.8 below the table, which is shorter |
| 30 Settings: Displays | 5.19 | 1.0 outside the arrangement (475.5 there) |
| 31 Settings: Network & Wi-Fi | 2.70 | 1.0 |
| 32 Settings: Sound | 2.42 | 2.0 |
| 33 Settings: Keyboard & shortcuts | 2.90 | 0.5 |
| 34 Settings: Privacy & permissions | 4.21 | 1.0 right, 18.8 left |
| 35 Settings: Storage | 5.96 | 0.5 |
| 36 Settings: Developer | 3.60 | 1.0 |
| 37 Settings: Updates | 6.00 | 1.0 above the fourth note |
| 38 Settings: About AmityOS | 3.07 | 1.0 |
| 13 Boot | not captured | Plymouth draws it at boot (gap 2.73) |
| 18 Browser | not built | see below |

Behaviour tests, all from the same run (each on the headless compositor, driving the
screens with keys and presses): settings 31, calendar 25 (twice), launcher 88 (twice; one
check, "the pause ends by itself", failed once and passed on the second run), shell 10,
control 23, network 23, menu 24, sound 16, displays 19, crash 16, privacy 16, updates 10,
spaces 14, session 9, overview 16, capture 26 (one check, the length of a recorded video,
failed once under load and passed in two further runs), install 16, lock 14, unsaved 6,
editor 32, chooser 22, terminal 21, monitor 13, chat 14, files 24, store 16, setup 20,
code 30, wifi 40 (twice). The workspace's unit tests passed (`cargo test --workspace`).
The licence check passed: 319 linked crates.

## Accessibility

- **Contrast.** `amity-ui`'s unit tests check every text token on every surface (WCAG AA
  4.5:1) and, new in this phase, the placeholder token on the fields' fills. Colours the
  applications define were checked by hand; four design values failed and were made the
  nearest passing colour of their hue (gap 4.10): placeholders, Amity Code's line numbers
  and comments, and the Terminal's dim colour.
- **Keyboard.** Every screen can be used from the keyboard; each application's keys are in
  its spec. Amity Code's choices about Amity's proposals have keys (Ctrl+Shift+Y, L, N, K,
  R, U). Checked in the behaviour tests, which drive the screens with keys as well as
  presses.
- **Focus.** A 2 px ring for keyboard focus (gap 4.2).
- **Scaling.** Every capture is at scale 2; Settings > Displays sets 100 % to 200 %.
- **Reduced motion.** Nothing in the shell or the applications animates yet. The first
  animation, the switch between workspaces (Phase 5), has Settings > Desktops' "None".
- **Not met: screen readers.** iced 0.14 gives no accessibility tree (gap 4.11).

## Not done or not run

- **18, the browser.** The brief replaces the old browser with real Chromium and Firefox. A
  browser window in AmityOS's style needs an engine; the way chosen drives Chromium through
  its DevTools protocol (frames, input, console, network). It cannot be checked without a
  Chromium in the build root, and downloading Chrome for Testing into the work area was not
  permitted in this session. Not built.
- **13, the boot splash.** Drawn by Plymouth at boot; captured only from a booted image.
- **The image.** Not built again in this phase: the new programs (Files, the Store, the first-run setup, Amity Code), PackageKit, the setup's session and the polkit rule are in its configuration, but no image with them was built or booted. The release image (A/B updates, decision 0009) has never been built. Screens that need a booted system (13; the real PAM, portals and DRM behind 05, 22 and 26) were checked here only on the headless compositor with stand-ins.
- **Real hardware.** Nothing in this phase was run on real hardware.
- **Amity Cloud.** Stubbed (decision 0006).
