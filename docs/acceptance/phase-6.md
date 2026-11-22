# Phase 6 acceptance: the Amity runtime

Date: 2026-11-22. Branch `phase-4-redesign`.

Acceptance criterion from the brief: *"amityd, the provider trait, a local model running on
GPU where one is available, the shell assistant surface, "Explain this" for a failed task,
and the VS Code extension talking to amityd."* The owner amended decision 0006 on
2026-11-21: Amity runs in the cloud and no model runs locally; Amity Cloud does not exist yet
and is stubbed.

**Result: met, with the local model replaced by the owner's ruling and Amity Cloud by its
stand-in. The extension's client was checked against a server speaking the daemon's
protocol, not inside VS Code; nothing was run on a booted image.**

| Criterion | Built | Checked by | Result |
|---|---|---|---|
| amityd | `amityd` user service: socket `$XDG_RUNTIME_DIR/amityd.sock` (JSON lines, version 1) and D-Bus `org.amityos.Amity1`; every program's `amityd::provider()` goes through it when it runs | `tooling/amityd_test.sh` (15 checks): socket only for the user, status, a request answered and logged, offline said, other versions refused, the D-Bus API's Ask, Status and Explain, programs through it and without it, one daemon a session, a stale socket replaced | Pass |
| The provider trait | `amityd::Provider` (status, ask), with proposals in answers (Phase 4); the stand-in is the only provider | unit tests of `amityd` (11) | Pass |
| A local model on the GPU | Not built: the owner's ruling of 2026-11-21 (decision 0006): Amity runs in the cloud | — | Replaced by the ruling |
| The shell assistant surface | The launcher's Amity answers (02), Amity's window (16), Amity Code's panel (03), the offline state (15), the taskbar's link | `launcher_test.sh`, `chat_test.sh`, `code_test.sh` | Pass (Phase 4) |
| "Explain this" for a failed task | `amityd::explain`: a project task's job and output, a unit's state and journal, a process, text; a failed `amity-task` job says `amity-task explain ID`, which asks through the daemon | `amityd_test.sh`; the Terminal's Explain (17) and Amity Code's problems | Pass |
| The VS Code extension talking to amityd | `integrations/vscode-amity`: Ask Amity, Explain This, Explain the File's Problems, the link in the status bar; staged into the image and linked into new accounts | `node --test test/client.test.js` (4 tests, Node 22 on Windows) against a server that answers as the daemon's socket does | Pass for the client; **not run inside VS Code** |

Runs of 2026-11-22: `amityd_test.sh` 15; `tasks_test.sh` 20; `code_test.sh` 30 (twice);
`chat_test.sh` 14; the extension's 4 tests; licence check (319 linked crates).

## Not done

- The permission model inside the daemon (per-Space grants checked by amityd); the
  allowances are kept by Settings and applied by Amity Code (03).
- The queue in the daemon; the shell keeps it.
- Plugin stubs for Unity, Unreal and Blender.
- Everything on a booted image (the service starting at sign-in, VS Code loading the
  extension).
