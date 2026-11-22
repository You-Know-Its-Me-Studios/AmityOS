# First-run setup

Design screenshot 06. `apps/setup`, the program `amity-setup`. Checked by
`tooling/setup_test.sh`; the comparison is in `docs/design/verification/`.

## 1. When it runs

At the first start of an installed computer, before any account exists:
`amity-start.service` (enabled on release images) starts `amity-setup.service` while
`/var/lib/amityos/setup-done` is missing. That unit runs the graphical session as the system
user `amity-setup` with `AMITY_SETUP=1`: the shell shows only the setup (shell behaviour
2.26). When the session ends, `amity-start` runs again: with the setup done it starts
`amity-session@ACCOUNT.service`, the session of the account the setup made; otherwise the
setup again. The development image keeps its account (`amity`) and marks the setup done.

## 2. Steps

1. **Language & region**: the language (glibc's supported UTF-8 locales, by their names),
   keyboard layout (XKB's list) and time zone (`zone1970.tab`, else `tzdata.zi`, and UTC);
   it starts on what is set, else English (US), US and UTC.
2. **Network**: connected to, or the networks in reach to join, with a password when the
   network is secured (NetworkManager through `amity-net`). It can be skipped.
3. **Your account**: your name, the user name (made from the name until it is typed) and the
   password twice. Continue says what is wrong: no name, a user name that is not allowed or
   is taken, a password shorter than 8 characters or two that differ.
4. **Amity model**: what answers Amity's requests, the default. Amity Cloud is not
   available, so its stand-in is the only one (gap 2.104).
5. **What you build**: web apps, games, mobile apps, design, any or none. Web apps install
   Node.js, npm and Git; games and mobile apps Git; the Store has the rest.
6. **Permissions**: what Amity may do without asking (files, commands, packages: Allowed,
   Ask, Never), whether it remembers what you work on, and whether Amity Cloud may use
   conversations to improve Amity. Settings > Amity's defaults.
7. **Ready**: what was chosen. Start AmityOS applies it.

Back goes to the step before; the sidebar goes to any step reached.

## 3. Applying

`amity-setup --apply PLAN` runs as root through pkexec. A polkit rule
(`50-amity-setup.rules`) allows it without a password only for the user `amity-setup`; it
refuses once `/var/lib/amityos/setup-done` exists. The plan (a file only that user can
read, removed after) has the choices; the password comes on standard input and is written
nowhere but by chpasswd. In order:

- `systemd-firstboot --force --locale=… --timezone=…`
- `/etc/default/keyboard` (the layout, for the console and the session)
- `useradd --create-home --shell /bin/bash --comment NAME --groups sudo,video,audio,input,render USER`
  (the groups that exist), then `chpasswd`
- `~USER/.config/amityos/amity.json` (Amity's settings) and `setup.json` (what is built),
  owned by the user
- `pkcon -y install` of what is built (failures are left to the Store)
- `/var/lib/amityos/setup-done` with the user name

`AMITY_SETUP_ROOT` names another root to apply to, without pkexec (the checks'
own).

## 4. For tests

`AMITY_SETUP_STATE_FILE` names a file the setup writes what it shows to after every change:
the step and the furthest reached, how many languages, layouts and zones there are, the
choices, the network, the account (not the password), what is built, Amity's settings,
whether it is applying and the last problem. `AMITY_SETUP_I18N` names glibc's `i18n`
folder (the build root has none).
