# Amity Code

Design screenshot 03. `apps/code`, the program `amity-code`, desktop entry
`org.amityos.Code`. Checked by `tooling/code_test.sh`; the comparison is in
`docs/design/verification/`.

`amity-code [FOLDER] [FILE…]` opens the folder as the workspace (else the folder it
starts in) and the files in tabs (else the workspace's first file).

## 1. The code window

- **Title bar**: the workspace's name, Git's branch, minimize, maximize and close.
- **Explorer**: the workspace's folders and files, folders first, by name; hidden entries
  and build output (`node_modules`, `target`, `dist`, …) left out; a folder that holds only
  one folder is shown with it ("api/projects"). A press opens a folder or a file; the open
  file's row is chosen.
- **Tabs**: the open files; a dot marks one with changes not saved; the active tab, saved,
  has a close button. Ctrl+Tab and Ctrl+PageUp/PageDown go between them, Ctrl+W closes,
  Ctrl+S saves (in one step: a new file renamed over the old).
- **Editor**: line numbers, the code coloured by its language, and the lines new or
  changed since the last commit marked with a bar and a tint (`git diff -U0 HEAD`; every
  line of a file Git does not know).
- **Panel**: Terminal (the user's shell in the workspace, with the AmityOS prompt and the
  shell integration of the Terminal app; Ctrl+J gives it the keyboard), Problems (what
  compilers wrote in the terminal; a press opens the file at the line), Output (Amity's
  activity log for the workspace), Ports (what the terminal's programs listen on).
- **Status bar**: the language, the encoding, the line and column; and what Amity may
  read here, as Settings > Amity says.

## 2. Amity

Beside the code: the workspace's conversation (kept in `$AMITY_STATE_DIR/code`), the
composer (Ctrl+L), the chips that attach the open file and the terminal's screen to a
request, and Agent mode (Amity may propose work, with the tools Files and Terminal) or Ask
mode (it only answers). The clock shows earlier requests; + starts anew.

What Amity proposes (`amityd::Proposal`) is done in order:

| Proposal | Done |
|---|---|
| Read files | listed as a step |
| Change or make a file (in the workspace only) | as Settings > Amity allows files: at once, after asking (Allow, Deny), or never |
| Run a command | as Settings > Amity allows commands: at once, after asking (Allow once, Always for PROGRAM, Deny), or never; in the terminal panel, and its step says how it ended |

Changes can be kept (Keep changes), looked at as a diff in a tab (Review diff) or undone
(Undo: files put back as they were, files made removed, unless they changed since). The
programs allowed always are kept in Amity's settings (`allowed_programs`). Keys:
Ctrl+Shift+Y (allow once), Ctrl+Shift+L (always), Ctrl+Shift+N (deny), Ctrl+Shift+K (keep),
Ctrl+Shift+R (review), Ctrl+Shift+U (undo).

Amity Cloud is not available; its stand-in proposes nothing. For checks only,
`AMITY_CLOUD_STAND_IN_PROPOSALS` names a JSON list of proposals the stand-in attaches.

## 3. For tests

`AMITY_CODE_STATE_FILE` names a file Amity Code writes what it shows to after every change:
the workspace, branch, explorer rows, tabs, the active file's text, changed lines and
cursor, the panel, focus, the terminal's screen, ports, problems, how much Output has, the
file count, Amity's turns (request, answer, steps, changes, what it asks, outcome), the
composer, chips and mode, and the programs allowed always.
