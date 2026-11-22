# 0006: amityd, the Amity AI runtime

Status: accepted (default from the owner's brief); **amended by the owner on 2026-11-21,
see the next section. Where the two differ, the amendment wins.**

## Amendment, 2026-11-21: Amity runs in the cloud

The owner ruled that the design screenshots are right and the brief's text is wrong on
where the model runs: Amity is a cloud service ("Amity Cloud"), and no model is
downloaded to the user's computer.

- The **remote provider is the product**, not a stub. No local model backend is planned
  or built; llama.cpp and ONNX Runtime are dropped from the dependency plan.
- The `ModelProvider` trait, the D-Bus and socket APIs, the permission model and the
  "ask before acting" rule stay as described below.
- "Nothing leaves the machine unless the user enables a remote provider" becomes: nothing
  is sent except what a granted permission covers for a task the user started (the
  wording of screenshot 34).
- VRAM scheduling no longer applies, as no model is loaded locally.
- When Amity Cloud cannot be reached, the system shows the offline state of screenshot
  15 and queues requests.
- The address, protocol and sign-in of Amity Cloud are not defined. Nothing about the
  service is invented here.

### Amity Cloud is stubbed, 2026-11-21

The owner ruled the same day: "Stub Amity cloud cause it's not a real thing yet".

- `crates/amityd` has what AmityOS asks of Amity Cloud (the `Provider` trait: the state
  of the link, and a request with its answer) and a stand-in that answers in the
  service's place (`StandIn`). `amityd::provider()` returns the stand-in: it is the only
  provider there is.
- The stand-in says what it is. Its status names it as the source and reports no
  account, no model, no response time and no usage; its answer to any request is one
  sentence that says Amity Cloud is not available yet and repeats the request. It
  claims and simulates no ability of Amity.
- For building and checking the screens that show those states, the environment
  variable `AMITY_CLOUD_STAND_IN` makes it act `offline` or `signed-out`. With
  `file:/an/absolute/path` it acts as that file says, read at every question, so that a
  check can take it offline and bring it back while a session runs.
- Requests made while Amity cannot be reached wait in `amityd::Queue`: a file of the
  user's state directory (`amity-queue.json`, readable by the user only, 50 requests at
  most). The shell owns the queue until the daemon exists (shell-behaviour.md 3.7).
- The interface is AmityOS's own, not the service's protocol. When Amity Cloud exists,
  a second provider speaks to it behind the same interface, and the interface grows
  with what the screens need (streamed answers, tasks, tools).
- The daemon, its D-Bus and socket APIs and the permission model below are still to be
  built; until then callers link the provider directly.

### The daemon, built 2026-11-22 (Phase 6)

- `amityd` (crate `amityd-service`) runs in every session as the user service
  `amityd.service`. It serves the local socket `$XDG_RUNTIME_DIR/amityd.sock` (mode 0600,
  one JSON object a line, version 1: `status`, `ask`, `explain`; `amityd::wire`) and the
  D-Bus API `org.amityos.Amity1` at `/org/amityos/Amity1` (`Status`, `Ask`, `Explain`,
  whose strings are the socket's JSON). It is a user service, not a system one: Amity's
  requests, activity log and queue are the user's.
- `amityd::provider()` goes through the daemon when its socket is there and to the
  provider itself when not, so every program of the session talks to Amity through one
  process without changing callers.
- "Explain this" (`amityd::explain`): a unit's `systemctl` state and journal, a project
  task's job and output, a process's state and journal, or text; `amity-task explain ID`,
  the daemon's `Explain`, and the VS Code extension's "Explain This" use it.
- The VS Code extension (`integrations/vscode-amity`, plain JavaScript): "Ask Amity",
  "Explain This" (the selection), "Explain the File's Problems" (the diagnostics), and the
  link in the status bar, through the socket. The image puts it in
  `/usr/share/amityos/vscode` and links it into new accounts' `~/.vscode/extensions`.
- Not built: the permission model's per-Space grants inside the daemon (Settings keeps
  the allowances, and Amity Code applies them), the queue in the daemon (the shell keeps
  it, shell-behaviour 3.7), the Unity, Unreal and Blender plugin stubs.

## Decision

`crates/amityd` is a Rust system daemon (a systemd service).

- **Providers:** a `ModelProvider` trait (chat, completion, tool calls, embeddings, model
  management) so that future Amity models plug in without changing callers. There are
  two backends:
  - **Local:** llama.cpp through a maintained Rust binding, running CPU, CUDA, ROCm or
    Vulkan builds. ONNX Runtime is the alternative if the binding is unmaintained when
    pinned.
  - **Remote:** an API stub, off by default.

  The default model is a small open model. It is labelled as a placeholder everywhere,
  including in Settings (screenshot 07 shows "[MODEL NAME]"). No Amity model capability
  is claimed or simulated.
- **APIs:** a versioned D-Bus API and a local Unix socket API.
- **Context and privacy:** context reaches the model only through explicit per-Space
  grants. The grantable sources are files in the Space, terminal output, the focused
  window title, task results and diagnostics. Settings controls them as in screenshots
  07 and 34 ("Allowed / Ask", "Remember project context", "Use clipboard and screen").
  Nothing leaves the machine unless the user enables a remote provider.
- **Actions:** commands, commits and installs show the exact action and wait for approval
  (design principle "Ask before acting", screenshot 04). The agent states (Ready,
  Working, Waiting on you, Stopped) appear in the taskbar tray.
- **GPU memory:** the daemon keeps a VRAM budget and yields to user applications. It
  unloads or offloads models before a game engine or renderer fails to allocate.
- **Consumers:** the shell assistant surface, "Explain this" (over journald, systemd unit
  state and process state), a VS Code extension (built first), and stubs for the
  Unity, Unreal and Blender plugins.

## Licences

| Component | Licence | Linked? |
|---|---|---|
| llama.cpp | MIT | yes (static or dynamic) |
| Rust binding (chosen when pinned) | must be MIT/Apache-2.0 | yes |
| ONNX Runtime (alternative) | MIT | yes |
| Placeholder model weights | per model; must allow commercial redistribution or be downloaded at first run | data |
