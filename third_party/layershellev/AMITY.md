# layershellev 0.19.1, with one change

This is the source of the crate `layershellev` 0.19.1 as published on crates.io
(https://github.com/waycrate/exwlshelleventloop, MIT, see `LICENSE`), with one change.
The workspace uses it in place of the published crate (`[patch.crates-io]` in the
workspace's `Cargo.toml`). `iced_layershell`, which the shell is built on, uses it.

## The change

A key belongs to the surface that has the keyboard: the one the compositor last sent
`wl_keyboard.enter` for. The published crate gives every key to its "current surface",
which is the surface that was created or pressed last. The shell has several surfaces
and only one of them, an open dialog, ever has the keyboard. As soon as another surface
appeared (a notification), was removed, or was pressed while a dialog was open, what was
typed went to that surface and never reached the dialog's field. Seen on the headless
compositor: with the launcher open and "ab" typed, a notification appeared, and "cd"
typed after it did not arrive.

The changed places are marked `AmityOS:` in `src/seat.rs` and `src/lib.rs`:

- `WindowState` remembers the surface of the last `wl_keyboard.enter` until `leave`
  (`keyboard_surface`, `keyboard_surface_id`);
- keys, key repeats and modifier changes are sent to that surface, and to the current
  surface only while no surface has the keyboard.

Nothing else differs from the published source. The example and the files Cargo
generates on publishing (`Cargo.toml.orig`, `Cargo.lock`) are left out.

## Keeping it

When `iced_layershell` is updated, this copy has to be replaced by the matching
`layershellev` with the same change, or dropped if the published crate has it by then.
The check is in `tooling/launcher_test.sh`: text typed into the launcher after a
notification appeared.
