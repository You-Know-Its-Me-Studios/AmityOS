# Files

Design screenshot 08. `apps/files`, the program `amity-files`, desktop entry
`org.amityos.Files` (the image's default for folders). Checked by `tooling/files_test.sh`;
the comparison is in `docs/design/verification/`.

## 1. A folder

`amity-files [FOLDER or FILE]` opens the folder (a file's folder, with the file selected),
else the home folder. Items are listed folders first, then by name with numbers by value
("file 2" before "file 10"); hidden items with Ctrl+H. The way from the home folder (or the
root) stands in the title bar; each step goes back to its folder. A folder that changes on
disk is read again within two seconds.

Inside a Git repository the title bar shows the branch and how many paths changed, and the
folder's items carry Git's letter: M changed, A added, D deleted, R renamed, ? not known to
Git; a folder in which something changed is marked M (`git status --porcelain`).

## 2. The sidebar

Places (Home, Desktop, Downloads when they exist, and the Trash), the user's workspaces
(the launcher's projects, each with a colour), and the system disk with its free space.
The place or workspace the folder is in is shown chosen.

## 3. Details

What is selected: its name, kind, size or number of items, and when it was edited; the start
of a text file or a picture's thumbnail; Amity's card ("Summarize with Amity": the file goes
with the request, through `amityd`); the application that opens it ("Open in Editor", from
`mimeapps.list` or the entries' MIME types; folders open in Files); and, for a file Git
sees changed, Show changes (Git's diff, Ctrl+D). In the trash: where it was, Put back, and
Empty the trash.

## 4. Search

Words narrow the folder as they are typed; Enter searches by name under it (at most 200
items, 20 000 folders; hidden folders and build output are skipped). Words that end with "?"
are a question, asked of Amity about the folder. Escape ends the search.

## 5. Keys and changes

Arrows move the selection (by a row of the grid up and down); Enter opens; Alt+Left and
Alt+Right, Backspace go back and forward, Alt+Up goes up; Ctrl+F searches; F2 renames;
Ctrl+C and Ctrl+X, then Ctrl+V, copy and move (a name that is there gets a number; nothing
goes into itself); Ctrl+Shift+N makes a folder and asks its name; Delete puts in the trash
(`$XDG_DATA_HOME/Trash`, with a note of where it was, as the freedesktop.org trash
specification says) and Ctrl+Z puts it back. The grid or the list (the buttons by the
search).

## 6. For tests

`AMITY_FILES_STATE_FILE` names a file Files writes what it shows to after every change:
the folder, its items, the selection, the view, the history, Git's state, the search,
Amity's card, the changes shown, the name being typed, the clipboard, the places,
workspaces and disk, the last notice and the application that opens the selection.
