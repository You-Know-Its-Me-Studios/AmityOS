# The Editor

Design screenshot 19. `apps/editor`, the program `amity-editor`, desktop entry
`org.amityos.Editor` (the image's default for `text/plain` and `text/markdown`). Checked by
`tooling/editor_test.sh`; the comparison is in `docs/design/verification/`.

## 1. Documents

`amity-editor [FILE...]` opens each file in a tab (a file that does not exist yet is
created when it is saved; a folder, a file over 16 MB and a file that is not UTF-8 are
refused, and the status bar says why). Without files it starts an untitled document. The
title bar shows the active document's folder, with the home folder as `~`.

- Tabs: the active one has the accent line above it; a dot follows the name of a document
  with unsaved changes.
- Ctrl+S saves (in one step: a file beside it takes its place, with its permissions).
  Saving an untitled document asks where, through the file chooser (screenshot 21, shell
  behaviour 2.24), with a name made from its first heading or line ("# Planting notes"
  gives `planting-notes.md`). Ctrl+Shift+S saves as; Ctrl+O opens files (a file that is
  open already is shown). The Editor asks through the desktop portal
  (`org.freedesktop.portal.FileChooser`) when it runs, else the shell's chooser directly.
  Without a session bus, and when the power dialog asks for an untitled document to be
  saved, it is saved as the first free `~/Documents/Untitled.md`.
- Ctrl+W closes the document, asking first when it has changes (Save, Don't save,
  Cancel; Escape cancels). Closing the last opens an untitled one.
- Closing the window (its button, or the compositor's request) asks the same about all
  documents with changes.
- Ctrl+N starts an untitled document; Ctrl+Tab / Ctrl+PageDown and Ctrl+Shift+Tab /
  Ctrl+PageUp go to the next and previous; Ctrl+Z and Ctrl+Shift+Z (or Ctrl+Y) undo and
  redo, in steps (typing and deleting are grouped while they go on, under a second apart).
- PageUp and PageDown move by the height of the pane.

## 2. Autosave and recovery

Two seconds after typing stops, a document's text is kept in a recovery copy:
`$AMITY_STATE_DIR/editor/recovery/<FNV-1a hash of the file's path>`, else
`$XDG_STATE_HOME/amity/editor/recovery/…`, else `~/.local/state/amity/editor/recovery/…`.
The status bar then says "Autosaved HH:MM". The file is written only when the user saves.
When a file is opened and its recovery copy differs from it, the copy's text comes back,
unsaved, with the time it was kept; when they are the same the copy is removed. Saving and
"Don't save" remove the copy.

## 3. Markdown

A Markdown document (by its name: `.md`, `.markdown`) can be shown as Source, Split or
Preview (the segmented control in the tab row); anything else is shown as source.

- Source: JetBrains Mono 14 on 26 px lines; headings of the first level in violet, others
  in blue, list items bright, paragraphs and quotes muted, fenced and indented code in
  orchid. Selected words are bright. A selection of whole lines is drawn as one rounded
  block behind the text.
- Preview: read with pulldown-cmark (CommonMark with task lists and strikethrough). A press
  on a task's box changes `[ ]` to `[x]` (and back) in the source, as a step that can be
  undone. Links open with `xdg-open`.

## 4. Amity's tools

With text selected, a toolbar stands just above the selection (below it when there is no
room): Rewrite, Shorten, Turn into tasks, Ask…. Each sends the selection with an
instruction, or with the question typed after Ask…, to Amity through `amityd` (the request
names the document's folder and goes to the activity log). The answer is shown in a card
over the selection, with "Replace selection" only for an answer from Amity Cloud itself
(its stand-in only says that it is not available). Offline or signed out, the toolbar says
so. Escape or Dismiss puts the toolbar back. Editing the text dismisses an answer.

## 5. Unsaved work and the shell

On the session bus the Editor serves `org.amityos.Document` at `/org/amityos/Document`:
`Save(document: s) -> b` saves the document of that name and answers whether it was saved
(true when nothing was unsaved). When a document comes to have unsaved changes the Editor
calls `org.amityos.Shell.Unsaved("org.amityos.Editor", name)`, and `Saved(name)` when it
no longer has (saved, undone back to the file, or closed). The power dialog (screenshot
14, shell behaviour 2.23) lists those documents with Save, and "Save all and …" asks the
Editor to save them before the choice is carried out.

## 6. For tests

`AMITY_EDITOR_STATE_FILE` names a file the Editor writes what it shows to after every
change: the tabs, the mode, the active document's text, cursor and selection, the
toolbar's place, Amity's state, the preview's tasks, the status and whether it is on the bus.
