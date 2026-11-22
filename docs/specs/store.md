# Amity Store

Design screenshot 11. `apps/store`, the program `amity-store`, desktop entry
`org.amityos.Store`. Checked by `tooling/store_test.sh`; the comparison is in
`docs/design/verification/`.

## 1. What it offers

- **Applications**: the desktop applications of the Flatpak remotes' AppStream data (the
  user's and the system's, `appstream.xml` or `appstream.xml.gz`, with their 128 or 64 px
  pictures). Installed ones come from `flatpak list --app`. Install asks the shell
  (`org.amityos.Shell.Install`), which shows its install dialog (screenshot 22) with what
  the application asks for; Remove runs `flatpak uninstall`; Open runs `flatpak run`.
- **Kits**: `amityos/store/kits.json` in the system's data folders (`$XDG_DATA_DIRS`, the
  first found): a name, a kind, words, the shelf it belongs on and the applications' ids.
  The first is featured on Discover; See what's inside lists its applications; Install kit
  asks the shell for each one not installed, which shows them one after another.
- **Shelves** (Game dev, Design, Mobile): the kits of the shelf and the applications whose
  AppStream categories and words belong there.
- **Toolchains** (Rust, Node.js, Python, Git): sets of the system's packages, through
  PackageKit: `pkcon resolve` says what is installed, `pkcon get-updates` what can be
  updated, `pkcon -y install` and `pkcon -y update` act (polkit asks an administrator).
- **Amity models**: what answers Amity's requests (`amityd`): Amity Cloud, or its stand-in.
  **Amity skills**: none are offered yet.
- **Installed**: the installed applications (Open, Remove) and toolchains; the sidebar
  shows how many applications are installed.

## 2. Search

Words find applications (by name, summary and keywords) and toolchains (by name and what
they hold). A description that finds nothing is asked of Amity with Enter ("What should I
install to build this?"), and the answer is shown.

## 3. Staying current

What the Store knows is read again every four seconds (the install dialog may have
installed something) and after every action. What happened is said in a bar at the bottom.

## 4. For tests

`AMITY_STORE_STATE_FILE` names a file the Store writes what it shows to after every change:
the page, whether it has read the system, the applications, the installed ones, the kits,
the toolchains' states, what is being installed, the search and its results, the shelf's
applications, Amity's answer, the last notice and whether it is on the session bus.
