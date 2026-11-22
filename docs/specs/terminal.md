# The Terminal

Design screenshot 17. `apps/terminal`, the program `amity-terminal`, desktop entry
`org.amityos.Terminal` (a TerminalEmulator, which the shell opens folders in). Checked by
`tooling/terminal_test.sh`; the comparison is in `docs/design/verification/`.

## 1. Shells

`amity-terminal [--working-directory FOLDER]` starts the user's shell (`$SHELL`, else
bash) in a pseudo-terminal of alacritty_terminal (Apache-2.0) with `TERM=xterm-256color`
and `COLORTERM=truecolor`. A thread per pane reads what the shell writes into the
terminal's state; the window draws the visible cells on a canvas (JetBrains Mono 13 on
21 px rows, 7.8 px cells, the palette of screenshot 17) and answers the programs'
questions (cursor position, device attributes) through the terminal's events. The shell
is told its size when its pane changes, once a drag of the divider ends.

## 2. Tabs and panes

- Ctrl+Shift+T: a tab in the folder of the pane with the keyboard; the + button too.
- Ctrl+Shift+D or the split button: a pane beside the others, up to four. The divider of
  two panes is dragged to share the width (between a fifth and four fifths).
- Ctrl+Shift+W closes the pane with the keyboard (the tab, when it is the only one); the
  × on the active tab closes it. A shell that ends closes its pane; the last closes the
  window.
- Ctrl+Tab and Ctrl+Shift+Tab, Ctrl+PageDown and Ctrl+PageUp go between tabs; Alt+Shift+
  Left and Right between panes; a press in a pane gives it the keyboard.
- A tab is named after the folder of its pane with the keyboard, else the title programs
  set, else the shell.

## 3. Text

Shift+PageUp and Shift+PageDown, and the wheel, scroll back (10 000 lines); in a
full-screen program the wheel sends arrow keys. Typing returns to the newest lines. A drag
selects; Ctrl+Shift+C copies the selection, Ctrl+Shift+V pastes (bracketed when the
program asks for it; escape characters are taken out of what is pasted). Keys send
xterm's sequences, with application cursor keys when the program asks.

## 4. The shell's integration and Amity

bash is started with `--rcfile` of a file in `$XDG_RUNTIME_DIR/amity-terminal` that reads
the user's ~/.bashrc and then adds: `PS0` writes OSC 133;C when a command is read (not for
an empty line), and a prompt command writes OSC 633;E with the command (from the history)
and OSC 133;D with its status, then OSC 7 with the folder. zsh gets the same through
`ZDOTDIR` (the user's files are read from the home folder) with `preexec` and `precmd`
hooks. Other shells start as they are, without them.

When a command that started ends with a status other than 0 and 130, Amity's card stands
above the prompt: what failed, Explain and Dismiss. Explain, or Ctrl+Shift+E, sends the
command, its status, the folder and the screen's last 40 lines to Amity through `amityd`
(written to the activity log) and shows the answer. The next command takes the card away.
The status bar shows the shell, the encoding, the number of panes, and "Amity watching for
errors" while the pane's shell speaks through its hooks.

## 5. The AmityOS prompt

`/usr/share/amityos/bash/prompt.sh`, brought in by new users' ~/.bashrc (the image's
`/etc/skel`): the folder in violet, the Git branch in blue (put in by name, so that a
branch's name cannot run anything), a red ✗ after a command that failed, then ❯.

## 6. For tests

`AMITY_TERMINAL_STATE_FILE` names a file the Terminal writes what it shows to after every
change: its tabs, their panes with the shell, folder, size, whether the hooks speak,
whether a command runs, the screen's text, and the failure with Amity's card.
