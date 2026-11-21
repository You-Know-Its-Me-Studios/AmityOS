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
- Open: the address, protocol and sign-in of Amity Cloud. The owner has to supply them;
  nothing about the service is invented here.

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
