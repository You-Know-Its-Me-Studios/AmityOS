# Design inventory

Every image in the owner's reference folder (`C:\Users\Josh\Downloads\AmityOS-Screens`,
38 PNG files) was opened and looked at for this inventory; nothing here is inferred from a
file name. Each entry gives the file, the screen and state it shows, and the components
visible in it. The design system extracted from these images is in
[system.md](system.md); missing screens and conflicts between images are in
[gaps.md](gaps.md).

The images are 2880 x 1800 pixels (logical 1440 x 900 at 2x), except 04, which is
2880 x 2360. They are not copied into the repository (45.6 MB together).

Text in quotation marks is the text visible in the image.

## 01 - Desktop.png

**Screen:** the desktop with no window open; one desktop item selected; one notification
showing.

- **Wallpaper:** the Amity emblem (three orbs joined by glowing loops in violet, blue and
  orchid) over dark blue and violet waves.
- **Desktop items**, two columns at the top left, icon above a centred label: "Home"
  (house icon), "PROJECT" (app-tile icon, **selected**: rounded rectangle with a lighter
  fill and a border around icon and label), "README.txt" (document icon), folders
  "IQ202035", "IQ202745", "IQ203432", "Modern review 000427", "Modern review 002037",
  "Modern review 012816" (two-line labels).
- **Notification** card, top right: square icon tile with a green check; title
  "Build passed"; time "2 min ago" right-aligned; monospace line
  "amity-web · main · 48s"; buttons "Open preview" (primary) and "View log" (secondary).
- **Taskbar**, floating, rounded, full width with a margin, translucent:
  - Amity button (emblem on a raised tile).
  - A vertical separator.
  - Application icons: Files (active: lighter tile, wide violet indicator below), code
    editor (`</>`, small dot indicator), terminal (`>_`, small dot indicator), browser
    (globe), an image or design application, a notes or text application, a settings-like
    gear target icon.
  - Prompt field in the centre: spark icon, placeholder "Ask Amity, open an app, or run a
    command", key caps "Super" and "Space".
  - Agent state: green dot, "amity · cloud" in monospace.
  - Status icons: Wi-Fi, volume, battery.
  - A vertical separator.
  - Workspace button: grid-plus icon, caption "Workspace", name "Personal".
  - Clock: "23:09", below it "Fri 20 Nov".

## 02 - Amity Launcher.png

**Screen:** the launcher open, centred over a dimmed, blurred desktop; a prompt typed;
first workspace card and first recent project highlighted.

- **Panel:** large rounded rectangle, translucent dark, thin border.
- **Prompt field** with a focus ring: Amity emblem, text "Scaffold a Godot 2D platformer
  with a save system", primary button "Run with Amity" with a return-key glyph.
- **Context chips** under the field: green dot "Amity · cloud"; folder icon "~/projects"
  (monospace); wrench icon "Tools: Terminal, Files, Browser"; lock icon "Ask before
  running commands".
- A horizontal divider.
- **Section "START A WORKSPACE":** four cards, each an outline icon, a title and a muted
  description: "Web app" (selected: violet-tinted fill and border) "Next.js · Tailwind ·
  Postgres"; "Game dev" "Godot · Unity · asset pipeline"; "Mobile app" "React Native ·
  Swift · Kotlin"; "Design" "UI kits · brand · prototypes".
- **Section "RECENT PROJECTS":** rows with a two-letter avatar tile, name, monospace path
  and a time: "amity-web" "~/projects/amity-web" "2m" (highlighted row);
  "skyline-platformer" "~/games/skyline" "1h"; "tidy-mobile" "~/projects/tidy-mobile"
  "Yesterday". Avatar tiles "AW", "SK", "TM" in different tints.
- **Section "ACTIONS":** rows with an outline icon, a label and a shortcut tag:
  "Run last build" "Ctrl R"; "Open terminal in amity-web" "Ctrl `"; "Clone repository…".
- **Footer** after a divider: key cap "Enter" "Run with Amity"; key cap "Tab" "Search apps
  and files"; key cap "Esc" "Close".

## 03 - Dev Workspace.png

**Screen:** a development workspace: the code editor on the left, the Amity assistant
panel docked on the right, the agent waiting for approval.

- **Window "Amity Code — amity-web":** title bar with application icon, title, a branch
  indicator "feat/project-api" with a branch icon, and minimize, maximize, close controls.
  - **Explorer** sidebar, heading "EXPLORER": tree with disclosure triangles: "app",
    "api/projects", "route.ts" (selected row), "layout.tsx", "page.tsx", "components",
    "lib", "tests", "package.json", "tsconfig.json".
  - **Tabs:** "route.ts" (active: violet line above, unsaved dot), "page.tsx",
    "projects.test.ts".
  - **Editor:** line numbers 1 to 17, TypeScript with syntax colours; lines 10 to 14 marked
    as changed (green bar at the left, tinted background).
  - **Bottom panel** tabs: "Terminal" (active, underlined), "Problems", "Output",
    "Ports · 1". Terminal text: prompt "amity-web feat/project-api ❯ npm test -- projects",
    three passed tests with check marks, "Tests 3 passed (3) Duration 1.21s", a prompt
    with a block cursor.
  - **Status bar:** "TypeScript", "UTF-8", "Ln 11, Col 3"; at the right a green dot and
    "Amity indexed 412 files".
- **Assistant panel "Amity":** header with emblem, title "Amity", subtitle "Working in
  amity-web · Amity Cloud", a history button and a new-conversation (+) button.
  - User message bubble (violet): "Add validation to the projects API and cover it with
    tests."
  - Assistant text: "I added a zod schema to route.ts and three tests. Invalid input now
    gets a 422 response." (file name in monospace).
  - **Step list** card with check marks: "Read route.ts, lib/db.ts"; "Edited route.ts"
    with "+9" (green) and "−2" (red); "Created projects.test.ts"; "Ran npm test: 3 passed".
  - Buttons: "Keep changes" (primary), "Review diff" (secondary), "Undo" (quiet).
  - **Approval card** (amber border): lock icon, "Amity wants to run a command"; code block
    `git commit -m "feat: validate project input"`; buttons "Allow once" (light fill),
    "Always for git" (secondary), "Deny" (quiet).
  - **Composer:** field "Ask Amity to build, fix or explain…" with a violet send button;
    context chips "@route.ts", "@terminal"; label "Agent mode" at the right.
- **Taskbar** (differs from 01): Amity button; separator; application icons (code editor
  active with indicator, browser with dot, Files); in the centre a **workspace switcher**
  with segments "Personal", "Web · amity-web" (active), "Game · skyline" and "+"; at the
  right an amber dot and "amity · waiting on you"; separator; clock "23:14", "Fri 20 Nov".
  No prompt field, status icons or workspace button.

## 04 - Shell Design Language.png

**Screen:** not a product screen: the design-language sheet "AmityOS shell", "Design
language for the desktop, launcher, windows and the Amity agent", "v1 · dark theme".

- **COLOR:** swatches with names and values: "Ground" #07071A, "Surface" #0E0D22,
  "Raised" #131230, "Glass" #0E0C22 · 74%; "Violet · primary" #8B5CF6, "Violet · soft"
  #C4B5FD, "Blue" #60A5FA, "Orchid" #F0ABFC. Text samples: "Aa Text · #F4F2FF",
  "Aa Body · #C9C6E4", "Aa Muted · #A9A6C8".
- **TYPE:** "Display" Space Grotesk 600 · 32/40; "Window title" Inter 600 · 20/28; "Body
  and controls" Inter 400/500 · 14/22; "Caption and meta" Inter 500 · 12/16;
  "const amity = await boot()" JetBrains Mono · 13/22.
- **AMITY AGENT STATES:** "Amity is a system service. Its state always shows in the
  taskbar tray, so you know what it is doing without opening anything." Four state cards
  with a coloured dot: "Ready" (green) "Connected to Amity Cloud, idle"; "Working"
  (violet, ringed) "Reading, editing, running"; "Waiting on you" (amber) "Needs approval
  to act"; "Stopped" (red) "Error or no connection".
- **SHAPE AND DEPTH:** corner-radius samples "6 · keys, tags", "9 · buttons",
  "14 · windows", "20 · taskbar", "24 · launcher". Button samples: "Primary" (violet
  fill), "Secondary" (outline), "Quiet" (text only), "Focus ring" (outline with a violet
  ring outside it).
- **PRINCIPLES:** four cards: "Amity is the OS, not an app" "One prompt in the taskbar and
  launcher reaches files, terminals, windows and settings."; "Ask before acting"
  "Commands, commits and installs show the exact action and wait for approval."; "A
  workspace per project" "Each workspace keeps its windows, terminal, branch and Amity
  context together."; "Keyboard first" "Super + Space opens Amity. Every surface shows its
  shortcuts."

## 05 - Lock & Sign-in.png

**Screen:** the lock screen with the sign-in controls showing.

- **Wallpaper** as on the desktop, not dimmed.
- **Clock** at the top left: "23:09" in a very large, light display face; below it
  "Friday, 20 November".
- **Section "WHILE YOU WERE AWAY":** two cards, each an icon tile, a title and a muted
  line: Amity emblem, "Amity finished 2 tasks", "Tests fixed in amity-web · Assets
  optimized in skyline"; amber lock tile, "1 action waiting for approval", "Sign in to
  review".
- **Sign-in**, centred low: round avatar with the initial "A" (violet, ringed); name
  "Amity User"; password field "Password" with a violet arrow button at its right end;
  link "Use security key instead".
- **Corner buttons**, bottom right, square with rounded corners: Wi-Fi, accessibility,
  power.

## 06 - First-run Setup.png

**Screen:** first-run setup, step 4 of 7 (choosing the Amity model), first option selected.

- **Backdrop:** dark with blurred violet and blue glows; no wallpaper artwork.
- **Dialog:** large rounded panel in two panes.
- **Left pane:** emblem and "AmityOS"; step list: "Language & region", "Network", "Your
  account" (done: green circle with a check); "Amity model" (current: highlighted row,
  ringed number 4); "What you build" (5), "Permissions" (6), "Ready" (7) (pending: grey
  ringed numbers).
- **Right pane:** caption "Step 4 of 7"; title "Choose your default Amity model"; text
  "Amity runs on Amity Cloud. Files are only sent when Amity needs them for a task you
  started. You can switch models any time."
- **Option cards** with a radio button: "Amity" with a green tag "Recommended" (selected:
  violet border and tinted fill, filled radio) "The all-round model for coding, design,
  writing and running your desktop."; "Amity Code" "Tuned for software, game and app
  development: large codebases, refactors and debugging."; "Amity Vision" "Reads designs,
  mockups and screenshots. Best for web design and UI work."
- **Buttons:** "Back" (secondary, left), "Continue" (primary, right).

## 07 - Settings.png

**Screen:** Settings, page "Amity".

- **Window "Settings":** title bar with a round application icon, title, and minimize,
  maximize, close controls.
- **Sidebar:** search field "Search settings"; navigation rows, each an outline icon and a
  label: "Amity" (active: violet-tinted row), "Appearance", "Desktops & workspaces",
  "Displays", "Network & Wi-Fi", "Sound", "Keyboard & shortcuts", "Privacy & permissions",
  "Storage", "Developer", "Updates", "About AmityOS".
- **Page title** "Amity" in the display face.
- **Account card:** emblem; "Amity Cloud" with a green dot and "Connected"; monospace line
  "Default model: [MODEL NAME] · signed in as Amity User"; figures "Response time"
  "120 ms" and "Usage this month" "[USAGE]"; button "Change model" (secondary). The
  bracketed texts are placeholders in the design itself.
- **Section "WHAT AMITY MAY DO WITHOUT ASKING":** one card of rows separated by hairlines,
  each a title, a muted description and a control at the right: "Read and edit files"
  "Only inside the active workspace folder" (dropdown "Allowed"); "Run terminal commands"
  "Tests and builds are allowed; everything else asks" (dropdown "Ask"); "Install
  packages" "npm, cargo, pip and system packages" (dropdown "Ask"); "Control windows and
  apps" "Open, arrange and close windows for you" (switch, on).
- **Section "MEMORY":** "Remember project context" "Amity keeps notes about each workspace
  between sessions" (switch, on); "Use clipboard and screen" "Lets Amity see what you copy
  or point at" (switch, off).
- **Taskbar** (reduced form): Amity button; prompt field "Ask Amity, open an app, or run a
  command" in the centre without key caps; clock "23:20", "Fri 20 Nov". No application
  icons, agent state, status icons or workspace button.

## 08 - Files.png

**Screen:** Files showing a project folder in grid view, one file selected, preview pane
open.

- **Window** without a title row: its top row is the toolbar. Back and forward buttons;
  breadcrumb "Home / games / skyline-platformer" (last part emphasised); tag
  "main · 3 changed" (monospace, blue tint); search field "Search, or ask "where is jump
  handled?""; view switch with grid (active) and list; close button.
- **Sidebar:** "PLACES": "Home", "Desktop", "Downloads", "Trash". "WORKSPACES": "amity-web"
  (violet square), "skyline-platformer" (blue square, active row), "tidy-mobile" (cyan
  square). "DEVICES": "System disk" with a usage bar and "412 GB free of 1 TB".
- **Grid:** folders "assets", "scenes", "scripts", "export", "addons"; files "player.gd"
  (selected tile; yellow badge "M"), "save_system.gd" (green badge "A"), "sky_bg.png"
  (picture icon), "README.md" (document icon), "project.godot" (tile "cfg"; yellow badge
  "M"). Script files show a dark tile with ".gd".
- **Preview pane:** name "player.gd"; "GDScript · 4.2 KB · edited 12 min ago"; a code
  excerpt card with syntax colours; card "Amity summary" (emblem, violet border) "Player
  movement with coyote time and jump buffering. Used by 3 scenes. Changed today: jump
  height lowered from −480."; buttons "Open in Amity Code" (primary, full width) and "Show
  changes" (secondary, full width).
- **Status bar:** "10 items · 1 selected".
- **Taskbar** in the reduced form of 07; clock "23:24".

## 09 - Control Center & Notifications.png

**Screen:** the desktop with the control centre and the notification list open above the
right end of the taskbar.

- **Control centre** panel, bottom right:
  - **Toggle tiles**, two columns: "Wi-Fi" "Studio 5G" (on: violet fill); "Amity" "Cloud ·
    connected" (on: violet fill, emblem); "Bluetooth" "Off" (off: dark fill); "Focus"
    "Silence until 01:00" (off, moon icon).
  - **Four square action buttons** with icons: sun, record (red dot in a ring), screenshot
    frame, pencil.
  - **Sliders** in one card: brightness (sun icon) and volume (speaker icon), violet-soft
    fill on a dark track.
  - **Meters** in one card: "CPU" "34%" (violet bar), "Memory" "61%" (blue bar).
  - **Footer:** battery icon, "86% · 5h 10m left"; square buttons settings (gear), lock,
    power (red tint).
- **Notifications**, to the left of the control centre: heading "Notifications" and button
  "Clear all"; cards:
  - Emblem and "AMITY" as source label, time "now"; title "Approval needed in amity-web";
    code block `git commit -m "feat: validate project input"`; buttons "Allow" (light
    fill) and "Open" (secondary).
  - Green check tile; "Build passed"; "amity-web · main · 48s" (monospace); time "2m".
  - Download-arrow tile; "Update ready"; "AmityOS [VERSION] installs on next restart"
    (placeholder in the design); time "1h".
- **Taskbar** (reduced form): Amity button; prompt field; at the right a pressed pill
  (violet tint) holding a Wi-Fi icon and the clock "23:26", "Fri 20 Nov".

## 10 - Workspace Overview & Snapping.png

**Screen:** the workspace overview with the snap-layout popup open on one window.

- **Backdrop:** dark with blurred violet and blue glows.
- **Workspace strip** at the top: thumbnails with a label below: "Personal" (wallpaper),
  "Web · amity-web" (selected: violet border, label emphasised; schematic of two windows),
  "Game · skyline" (blue), and a dashed tile "+" "New".
- **Window previews**, each with an icon and a title above it:
  - "Amity Code — route.ts": large schematic preview, selected (violet border).
  - "Browser — localhost:3000": light schematic preview, with the popup over it.
  - "Terminal": small preview with green monospace text "✓ 3 passed", "❯ npm run dev",
    "ready on :3000".
  - "Amity" (emblem): small schematic preview.
- **Popup "SNAP LAYOUT":** six layout tiles in two rows (two halves; wide left with narrow
  right, selected; three columns; left half with two stacked; four quarters; two on top
  with one wide below); below them a row with the emblem and "Let Amity arrange this
  workspace".
- **Hints** at the bottom: key caps "Super" "Tab" "Overview"; "Super" "← →" "Switch
  workspace"; "Super" "Z" "Snap layouts".
- No taskbar.

## 11 - Amity Store.png

**Screen:** Amity Store, page "Discover".

- **Window** without a title row or window controls.
- **Sidebar:** emblem and "Amity Store"; rows "Discover" (active), "Toolchains", "Game
  dev", "Design", "Mobile", "Amity models", "Amity skills"; a divider; "Installed" with a
  round count badge "3".
- **Search field:** "Search apps, toolchains and models — or describe what you want to
  build".
- **Featured banner** (violet-tinted card): caption "FEATURED · STARTER KIT"; title "Game
  Dev Kit"; text "Engine, sprite editor, audio tools and an Amity skill that knows your
  scenes. One install, ready in a few minutes."; buttons "Install kit" (primary) and "See
  what's inside" (secondary); four coloured icon tiles (headset, grid, music note, emblem).
- **Section "Toolchains"** with link "See all": four cards, each a two-letter tile, a
  name, a monospace-like description and a full-width button: "Rs" "Rust" "rustc, cargo,
  rust-analyzer" button "Installed" (green tint); "JS" "Node.js" "node, npm, pnpm" button
  "Update" (primary); "Py" "Python" "python, pip, venv" button "Install" (secondary);
  "Git" "Git" "git, lfs, credential helper" button "Install".
- **Section "Amity models"** with link "Compare models": cards with the emblem: "Amity"
  "General · cloud · default" (outlined as current); "Amity Code" "Coding specialist ·
  cloud" button "Enable"; "Amity Vision" "Reads designs and screens · cloud" button
  "Enable".
- **Taskbar** in the reduced form; clock "23:31".

## 12 - System Monitor.png

**Screen:** System Monitor, tab "Overview".

- **Window:** top row with the title "System Monitor", a segmented control "Overview"
  (active), "Processes", "Network", "Amity activity", and a close button.
- **Four metric cards**, each a label, a large figure in the display face, a small chart
  and a caption: "CPU" "34%" (violet line with fill) "16 cores · 4.2 GHz"; "Memory"
  "19.6 GB" (blue fill) "of 32 GB · 61%"; "Network" "2.4 MB/s" (cyan line with fill)
  "Studio 5G · mostly Amity Cloud"; "Amity Cloud" with emblem "118 ms" (green line)
  "Connected · 2 tasks running" (violet border).
- **Process table:** column headings "PROCESS", "CPU", "MEMORY", "NETWORK", "STARTED BY";
  rows with an icon: "Amity Code" 8.2% 1.9 GB 0.1 MB/s "You"; "npm run dev" (monospace;
  highlighted row) 12.4% 820 MB 0.3 MB/s "Amity · amity-web" (emblem, violet text);
  "godot --export skyline" (highlighted) 9.7% 1.2 GB 0 MB/s "Amity · skyline"; "Browser"
  3.1% 2.4 GB 1.6 MB/s "You"; "amityd" with muted "Amity service" 0.6% 140 MB 0.4 MB/s
  "System"; "Compositor" 1.8% 310 MB 0 MB/s "System".
- **Table footer:** a violet square and "Highlighted rows were started by Amity"; button
  "Stop all Amity tasks" (red outline and text).
- **Taskbar** in the reduced form; clock "23:35".

## 13 - Boot.png

**Screen:** the boot splash while services start.

- Near-black background without artwork.
- Centred: the Amity emblem; the wordmark "AmityOS" in the display face; a thin progress
  bar (violet fill, about three fifths, on a dark track); "Starting system services...".
- At the bottom: "Press F2 for recovery options" (small, muted).

## 14 - Shut Down & Restart.png

**Screen:** the power dialog with "Shut down" chosen and unsaved work listed.

- **Backdrop:** dark with blurred glows; the desktop is not recognisable.
- **Dialog header:** round avatar "A"; "Amity User"; "Signed in since 09:12".
- **Four choice tiles**, each an outline icon above a label: "Shut down" (selected: violet
  border and tint), "Restart", "Sleep", "Sign out".
- **Warning card** (amber border): warning triangle and "2 apps have unsaved work" in
  amber; rows with an application icon, the application name, a monospace file name and a
  small button "Save": "Amity Code" "route.ts"; "Editor" "notes.md". After a hairline:
  emblem and "Amity has 1 running task. It will pause and continue when you sign back in."
- **Buttons**, right-aligned: "Cancel" (secondary), "Save all and shut down" (primary).

## 15 - Amity Offline.png

**Screen:** the desktop with a dialog explaining that the assistant cannot be reached.

- **Dialog** over the wallpaper, which is veiled (35 %, measured; system.md 1.6): red-tinted tile with
  a crossed-out cloud;
  title "Amity can't reach Amity Cloud" in the display face; "No internet connection · last
  connected 23:02"; text "Amity runs in the cloud, so it will be back when you reconnect.
  Everything else keeps working offline:".
- **Three tiles** with a green check: "Apps", "Files", "Terminal & builds".
- **Queued-requests row** (violet-tinted card): clock icon, "2 requests will send when
  you're back online", link "View".
- **Buttons:** "Network settings" (secondary), "Try again" (primary).
- **Taskbar** (reduced form, offline state): Amity button; the prompt field replaced by a
  dashed-outline field with a crossed-out cloud and "Amity is offline · apps and commands
  still work"; at the right a red dot and "amity · offline" in red monospace; separator;
  clock "23:40".

## 16 - Amity Chat.png

**Screen:** the Amity chat application with a conversation open.

- **Window** without a title row.
- **Sidebar:** emblem and "Amity"; a square "+" button; dropdown "All workspaces" (grid
  icon); heading "TODAY" with rows "Onboarding flow for tidy-mobile" "tidy-mobile · 2 min
  ago" (active), "Validate projects API" "amity-web · 1h", "Coyote time tuning" "skyline ·
  3h"; heading "THIS WEEK" with rows "Brand colour palette ideas" "Personal · Wed", "Sprite
  sheet export script" "skyline · Tue", "Landing page hero copy" "amity-web · Mon".
- **Conversation header:** title "Onboarding flow for tidy-mobile"; monospace path
  "~/projects/tidy-mobile"; close button.
- **Messages:** user bubble (violet, right) "Design a 3-screen onboarding for tidy-mobile:
  welcome, pick your rooms, set a reminder. Use our existing button component."; assistant
  message with emblem "Here's a first pass. I reused PrimaryButton and kept each screen to
  one decision." (component name in monospace, violet).
- **Attachment placeholder:** dashed violet-tinted box with a picture icon and "[MOCKUP
  IMAGE] · 3 onboarding screens" (placeholder in the design).
- **Code card:** header with the monospace file name "screens/Welcome.tsx" and actions
  "Copy" (quiet) and "Insert into project" (tinted button); a TSX excerpt with syntax
  colours.
- Assistant text "Want me to build the other two screens and wire up navigation?"
- **Composer:** multi-line field "Reply to Amity…"; inside it at the bottom an attach
  button (paperclip), a model dropdown "Amity Code" with emblem, tool chips "Files",
  "Terminal", "Browser", and a violet send button at the right.
- **Taskbar** in the reduced form; clock "23:42".

## 17 - Terminal.png

**Screen:** Terminal with two tabs and two panes; a failed build with an Amity suggestion.

- **Window:** the top row holds the tabs and the window controls. Tabs with a `>_` icon:
  "amity-web" (active, with a close ×), "skyline", and "+". Controls at the right: split
  pane, minimize, close.
- **Left pane** (monospace, coloured): prompt "amity-web feat/project-api ❯ cargo build
  --release"; green "Compiling" lines; an amber "warning: unused variable: `retries`" with
  source excerpt and "help: prefix it with an underscore"; a red "error[E0308]: mismatched
  types" with source excerpt and carets; "error: could not compile `amity-core` (1 error,
  1 warning)".
- **Suggestion bar** above the prompt (violet border, rounded): emblem; "**Amity:** the
  build failed because `Workspace::open` returns a Result. Add ? on line 88. Run fix?"
  (code in monospace, violet); buttons "Run fix" (primary) and "Explain" (secondary).
- Prompt below it: "amity-web feat/project-api ✗ ❯" (red ✗ for the failed command).
- **Right pane:** "amity-web ❯ git log --graph --oneline" and a commit graph with yellow
  hashes and coloured references.
- **Status bar:** "zsh", "UTF-8", "2 panes"; at the right a green dot and "Amity watching
  for errors".
- **Taskbar** in the reduced form; clock "23:44".

## 18 - Browser.png

**Screen:** Browser showing a local development site with the developer console open.

- **Window:** tab row with "Tidy — home, sorted" (active, green favicon square, close ×),
  "API reference" (violet favicon square), "+", and a window close button.
- **Toolbar:** back, forward, reload; address field with a tag "DEV" and "localhost:3000"
  (monospace); button "Ask Amity about this page" (violet tint, emblem).
- **Page content** (the website, light theme, not AmityOS design): logo "tidy"; links
  "Features", "Pricing", "Sign in"; green button "Get the app"; heading "A tidy home, one
  room at a time."; text; buttons "Start free" and "See how it works"; a green box
  "[APP SCREENSHOT]" (placeholder in the design).
- **Console panel** (dark): tabs "Console" (active, underlined), "Network", "Elements",
  "Performance"; at the right a red dot "1 error" and an amber dot "2 warnings"; lines
  "[vite] connected.", two amber warning lines, a red error line "✗ GET /api/rooms 500
  (Internal Server Error)" followed by the link "Ask Amity why".
- **Taskbar** in the reduced form; clock "23:46".

## 19 - Text Editor.png

**Screen:** Editor with a Markdown file in split view; text selected and the Amity
selection toolbar showing.

- **Window "Editor — ~/games/skyline":** title bar with a document icon, title, path, and
  minimize, maximize, close controls.
- **Tab row:** "notes.md" (active: violet line above, unsaved dot), "todo.txt",
  "CHANGELOG.md"; at the right a segmented control "Source", "Split" (active), "Preview".
- **Source pane** (monospace): "# Skyline — level ideas" (violet); a paragraph selected
  (violet-tinted block); task list lines "- [ ] Wind gust telegraph (flag sway)", "- [ ]
  Checkpoint at tower 3", "- [x] Moving platform script"; "## World 3: Storm rails" (blue);
  muted text.
- **Selection toolbar** floating above the selection: emblem; "Rewrite" (active segment),
  "Shorten", "Turn into tasks", a divider, "Ask…".
- **Preview pane:** heading "Skyline — level ideas" in the display face; subheadings
  "World 2: Cloud docks" and "World 3: Storm rails" (violet-soft); body text; checkboxes
  (two empty, one checked violet with struck-through text); muted text.
- **Status bar:** "Markdown", "182 words", "Ln 5, Col 1 · 27 words selected"; at the right
  "Autosaved 23:47".
- **Taskbar** in the reduced form; clock "23:47".

## 20 - Right-click Menus.png

**Screen:** a composite showing three context menus at once: desktop, file (with a
submenu), and taskbar item.

- **Desktop menu**, heading "DESKTOP": rows with an outline icon, a label and a shortcut:
  "New folder" "Ctrl Shift N" (highlighted row), "New file" "Ctrl N", "Open terminal here"
  "Ctrl `"; divider; "Ask Amity to tidy desktop" (emblem); divider; "Change wallpaper",
  "Display settings".
- **Files window** (partly visible) "Files — skyline-platformer / scripts" in list view:
  columns "Name", "Size", "Modified"; rows "enemy.gd" "2.1 KB" "Yesterday", "player.gd"
  (selected row) "12 min ago", "save_system.gd", "hud.gd".
- **File menu:** "Open" (bold) "Enter"; "Open with" with a chevron (highlighted); divider;
  "Ask Amity about this file" (emblem) "Ctrl J"; divider; "Rename" "F2", "Copy path" "Ctrl
  Shift C"; divider; "Move to Trash" (red text) "Del".
- **Submenu "Open with":** "Amity Code" with a muted tag "Default" (highlighted), "Text
  Editor", "Godot" (each with an icon); divider; "Choose another app…".
- **Taskbar item menu**, heading "RECENT": rows with a monospace file name and a muted
  workspace name: "route.ts" "amity-web", "player.gd" "skyline", "App.tsx" "tidy-mobile";
  divider; "New window" "Ctrl Shift N", "Unpin from taskbar", "Close all windows" (red
  text).
- **Taskbar:** Amity button; separator; code editor icon (active, with indicator) and
  Files icon; prompt field; clock "23:40".

## 21 - Open & Save Dialog.png

**Screen:** a "Save as" dialog over a dimmed editor window.

- **Behind it**, dimmed: a window "Amity Code — Untitled-1.md" with Markdown text.
- **Dialog header:** title "Save as"; close button.
- **Fields:** label "File name" above a field with "onboarding-spec.md" (focused: violet
  ring); label "Format" above a dropdown "Markdown (.md)".
- **Suggestion chip** (violet outline, emblem): "Suggested: ~/projects/tidy-mobile/docs"
  (path in monospace); beside it, muted: "Matches the other specs in this project".
- **Sidebar:** "PLACES": "Home", "Desktop", "Documents", "Downloads". "WORKSPACES":
  "amity-web", "skyline-platformer", "tidy-mobile" (active row).
- **File list:** breadcrumb "projects / tidy-mobile / docs" (last part emphasised); button
  "New folder" with a folder-plus icon; column headings "Name", "Kind", "Modified"; rows
  "designs" (folder icon) "Folder" "Tue"; "auth-spec.md" "Markdown" "Nov 12";
  "sync-spec.md" "Markdown" "Nov 9"; "roadmap.md" "Markdown" "Oct 30".
- **Footer:** "Cancel" (secondary), "Save" (primary).
- **Taskbar** in the reduced form; clock "23:42".

The file name says "Open & Save"; only the save state is shown.

## 22 - Install & Permission Prompt.png

**Screen:** two prompts shown together: an install dialog and a runtime permission prompt.

- **Install dialog:** application icon tile (magenta, grid icon); title "Install Pixel
  Forge?"; "Sprite and tileset editor · from Amity Store".
  - **Three fact tiles:** "Publisher" "Forge Labs" with a green check; "Size" "184 MB";
    "Version" "[VERSION]" (placeholder in the design).
  - **Section "IT ASKS FOR":** a card of rows, each an outline icon, a title, a muted
    description and a switch: "Files in your workspaces" "To open and save sprites in your
    projects" (on); "Network" "For asset packs and updates" (on); "Microphone" "Optional ·
    for recording sound effects" (off).
  - **Buttons:** "Cancel" (secondary), "Install" (primary).
- **Permission prompt**, at the right under the caption "WHILE AN APP IS RUNNING": card
  with an amber border; terminal icon tile; "Terminal wants to access ~/Documents" (path in
  monospace); "Requested by ls ~/Documents" (command in monospace); buttons "Allow once"
  (light fill), "Always allow" (secondary), "Deny" (quiet); note "Change this later in
  Settings › Privacy & permissions".
- **Taskbar** in the reduced form; clock "23:44".

## 23 - Crash Dialog.png

**Screen:** the dialog shown when an application has crashed, technical details expanded.

- **Header:** red-tinted tile with a warning triangle; title "Pixel Forge quit
  unexpectedly" in the display face; "Your other apps are fine. Pixel Forge saved a
  recovery copy of hero_tileset.pxf 2 minutes before it closed." (file name in monospace).
- **Amity card** (violet border and tint): emblem and "Amity looked at the crash"; "It ran
  out of memory loading a 16k texture (sky_16k.png). Downscaling it to 4k or turning on
  tiled loading should stop this happening again."; buttons "Show fix" (primary) and "Ask a
  follow-up" (secondary).
- **Technical details** card: disclosure triangle (open) and "Technical details";
  monospace rows "process pixel-forge (pid 4182)", "signal out of memory · allocation of
  1.0 GiB failed", three "at" frames with function and file:line, "uptime 00:41:07".
- **Footer:** checkbox (checked, violet) "Include recovery details in report"; "Close"
  (quiet), "Send report" (secondary), "Reopen" (primary).
- **Taskbar** in the reduced form; clock "23:46".

## 24 - Wi-Fi Picker.png

**Screen:** the Wi-Fi popup open above the Wi-Fi button of the taskbar, one network
expanded for its password.

- **Popup header:** "Wi-Fi" in the display face; a switch (on).
- **Connected network card** (violet-tinted): Wi-Fi icon; "Studio 5G"; "Connected · secured
  · Amity Cloud reachable"; button "Disconnect" (secondary, small); three figures "Speed"
  "866 Mbps", "Band" "5 GHz", "IP" "192.168.1.24" (values in monospace).
- **Section "OTHER NETWORKS":** "Office Guest" with a lock icon, expanded: a password field
  "Password" with an eye button, and "Cancel" (quiet) and "Connect" (primary); then rows
  "Kerr Family" (lock), "Cafe Free WiFi" ("Open"), "Studio 2.4G" (lock), each with a
  signal-strength icon.
- **Footer** after a hairline: "Join other network…"; link "Network settings".
- **Taskbar** (reduced form): Amity button; prompt field; a Wi-Fi button (pressed: violet
  tint) and the clock "23:48".

## 25 - Calendar Popover.png

**Screen:** the calendar popup open above the clock of the taskbar.

- **Left half:** caption "Friday"; date "20 November 2026" in the display face; month
  heading "November" with previous and next buttons (square, chevrons); weekday row "Mo Tu
  We Th Fr Sa Su"; day grid 1 to 30. Day 20 is today (violet filled rounded square); days
  12, 18, 21 and 25 carry a violet underline (days with events).
- **Right half:**
  - "TODAY": event rows with a coloured bar at the left: "Sprint review" "10:00 – 10:45 ·
    amity-web" (violet bar); "Playtest skyline" "15:30 – 16:30 · build 0.4" (blue bar);
    "Design handoff: tidy-mobile" "Tomorrow 11:00" (orchid bar).
  - "WORLD CLOCKS": three tiles "San Francisco" "15:49", "New York" "18:49", "Tokyo"
    "08:49".
  - **Focus timer card** (violet border): stopwatch icon; "Focus timer"; "Silences
    notifications. Amity keeps working."; "25:00" in the display face; button "Start"
    (primary).
- **Taskbar** (reduced form): Amity button; prompt field; the clock "23:49", "Fri 20 Nov"
  shown pressed (violet-tinted pill).

## 26 - Screenshot & Recording.png

**Screen:** the capture tool with a region selected and the result notification of a
previous capture.

- **Selection rectangle** over the wallpaper: thin violet-soft outline with square handles
  at the corners; size tag "1180 × 640" (violet fill, monospace) at the top-left corner.
- **Tool bar**, floating at the bottom centre (rounded, translucent): mode buttons with an
  icon and a label: "Region" (active: tinted), "Window", "Full screen"; a divider; "Record
  screen", "Record region" (red dot icons); a divider; "No timer" (clock icon); "Save to"
  with a dropdown "~/Pictures" (monospace); a divider; "Ask Amity" (emblem); "Copy"
  (secondary); "Capture" (primary); a close ×.
- **Result card**, top right: thumbnail of the capture; "Screenshot saved";
  "~/Pictures/shot-2349.png" (monospace); buttons "Annotate" (primary) and "Share"
  (secondary).
- No taskbar.

## 27 - Keyboard Shortcuts.png

**Screen:** the full-screen shortcut sheet.

- **Backdrop:** dark with blurred glows.
- **Header:** "Keyboard shortcuts" in the display face; "Press Super / any time to show
  this" with key caps; a search field "Search shortcuts" (violet outline); a square close
  button.
- **Six cards** in two rows of three, each with a heading in violet-soft small capitals and
  rows of a label and key caps at the right:
  - "SYSTEM": "Lock screen" Super L; "Control center" Super A; "Screenshot" Super Shift S;
    "Settings" Super I; "Shortcut sheet" Super /.
  - "AMITY": "Ask Amity" Super Space; "Ask about selection" Ctrl J; "Approve request" Ctrl
    Enter; "Deny request" Esc; "Stop all Amity tasks" Super .
  - "WINDOWS & SNAPPING": "Snap left / right" Super ← →; "Maximize" Super ↑; "Snap layouts"
    Super Z; "Switch windows" Alt Tab; "Close window" Ctrl Q.
  - "WORKSPACES": "Overview" Super Tab; "Next / previous" Super Ctrl ← →; "Jump to
    workspace" Super 1–9; "New workspace" Super N; "Move window to workspace" Super Shift
    1–9.
  - "TERMINAL": "New terminal" Ctrl `; "New tab" Ctrl T; "Split pane" Ctrl Shift D; "Explain
    last error" Ctrl Shift E; "Clear" Ctrl L.
  - "FILES": "New folder" Ctrl Shift N; "Rename" F2; "Copy path" Ctrl Shift C; "Quick
    preview" Space; "Move to Trash" Del.
- No taskbar.

## 28 - Settings - Appearance.png

**Screen:** Settings, page "Appearance" (window and sidebar as in 07, "Appearance" active).
The page continues below the visible part.

- **Section "WALLPAPER":** five tiles: the default wallpaper (selected: violet-soft
  border), three plain colours (violet, blue, near-black), and a dashed tile "+" "Add...".
- **Section "ACCENT COLOR":** four round swatches: violet (selected: light ring), blue,
  cyan, magenta; beside them "Used for buttons, focus rings and the active workspace."
- **Section "TASKBAR":** "Position" (dropdown "Bottom"); "Auto-hide taskbar" "Slides away
  when a window is maximized" (switch, off); "Show Ask Amity box" "The prompt in the middle
  of the taskbar" (switch, on).
- **Section "LOOK & FEEL":** "Glass transparency" with a slider (violet fill, round white
  handle) and the value "70%"; "Icon size" with a segmented control "Small", "Medium"
  (active), "Large"; a further row cut off by the window edge (a dropdown is partly
  visible).
- **Taskbar** in the reduced form; clock "23:40".

## 29 - Settings - Desktops & Workspaces.png

**Screen:** Settings, page "Desktops & workspaces".

- **Header:** page title; button "+ New workspace" (primary) at the right.
- **Section "YOUR WORKSPACES":** a table with column headings "WORKSPACE", "FOLDER", "OPENS
  WITH", "AMITY CONTEXT"; rows with a coloured square, a name, a monospace folder, the
  applications, the context and actions:
  - "Personal" "~/" "Files, Browser" "General"; button "Edit".
  - "Web · amity-web" with a tag "Active" (highlighted row) "~/projects/amity-web" "Amity
    Code, Browser, Terminal" "Repo indexed · 412 files"; "Edit" and "Remove" (red text).
  - "Game · skyline" "~/games/skyline" "Godot, Amity Code, Files" "Scenes indexed · 86
    files"; "Edit", "Remove".
  - "Mobile · tidy-mobile" "~/projects/tidy-mobile" "Amity Code, Device preview" "Repo
    indexed · 238 files"; "Edit", "Remove".
- **Section "BEHAVIOR":** "Switch animation" "How the screen moves between workspaces"
  (dropdown "Slide"); "Restore windows when you sign in" "Reopens each workspace's apps,
  files and terminals" (switch, on); "Separate Amity memory per workspace" "Amity only uses
  notes from the workspace you're in" (switch, on); "Workspace templates" "Web app, Game
  dev, Mobile app, Design · 4 templates" (button "Manage templates").
- **Taskbar** in the reduced form; clock "23:41".

## 30 - Settings - Displays.png

**Screen:** Settings, page "Displays", with two displays; display 1 selected. The page
continues below the visible part.

- **Header:** page title; button "Identify displays" (secondary).
- **Arrangement card:** hint "Drag to arrange. Windows move across the shared edge."; two
  rectangles side by side: "2" "Built-in · 2560×1600" (plain) and "1" "External · 3840×2160
  · Primary" (selected: violet-soft border and tint, larger, a bar along its top edge).
  Numbers in the display face.
- **Section "DISPLAY 1 · EXTERNAL":** "Resolution" (dropdown "3840 × 2160 (recommended)");
  "Scale" (segmented control "100%", "125%", "150%" active, "200%"); "Refresh rate"
  (dropdown "144 Hz"); "HDR" "Brighter highlights in supported apps and games" (switch,
  on).
- **Section "NIGHT LIGHT":** "Warmer colors at night" "Sunset to sunrise · 21:00 to 07:00"
  (dropdown "Schedule" and a switch, on).
- **Taskbar** in the reduced form; clock "23:42".

## 31 - Settings - Network & Wi-Fi.png

**Screen:** Settings, page "Network & Wi-Fi".

- **Header:** page title; at the right the label "Wi-Fi" and a switch (on).
- **Connection card:** Wi-Fi icon tile; "Studio 5G" with a green dot and "Connected";
  monospace "192.168.1.42 · WPA3 · 5 GHz"; figures "Signal" "Excellent" and "Link speed"
  "1.2 Gbps"; button "Details" (secondary).
- **Amity Cloud card** (violet border): emblem; "Amity Cloud connection"; green dot and
  "Reachable · 118 ms"; button "Test" (secondary).
- **Two columns:**
  - "KNOWN NETWORKS": rows "Studio 5G" "Auto-join"; "Home Mesh" "Auto-join"; "Cafe Guest"
    "Ask first".
  - "CONNECTIONS & SECURITY": "Ethernet" "Cable not connected"; "VPN" "None set up" (button
    "Add VPN"); "Proxy" "Off" (dropdown "None"); "Firewall" "Blocks incoming connections"
    (switch, on).
- **Taskbar** in the reduced form; clock "23:43".

## 32 - Settings - Sound.png

**Screen:** Settings, page "Sound".

- **Two cards side by side:**
  - "OUTPUT" with a dropdown "Studio headphones"; a volume slider with a speaker icon,
    round white handle and "62%"; a "Level" meter of ten segments (five green, one amber,
    four unlit).
  - "INPUT" with a dropdown "USB microphone"; a slider with a microphone icon and "78%"; a
    "Mic level" meter (three green segments, seven unlit).
- **Section "APP VOLUME":** rows with an application icon, a name, a slider without a
  handle (violet-soft fill) and a value: "Browser" "80%"; "Amity Chat voice" "65%";
  "Terminal bell" "20%".
- **Section "ALERTS & AMITY VOICE":** "Alert sound" "Plays for approvals, failed builds and
  errors" (a square play button and a dropdown "Chime"); "Amity voice responses" "Amity
  reads short replies aloud when you speak to it" (switch, off).
- **Taskbar** in the reduced form; clock "23:44".

## 33 - Settings - Keyboard & Shortcuts.png

**Screen:** Settings, page "Keyboard & shortcuts", one shortcut being re-recorded.

- **First card:** "Keyboard layout" "Switch layouts with Super + Shift + Space" (dropdown
  "English (US)"); "Key repeat rate" with a slider labelled "Slow" and "Fast"; "Delay
  before repeat" with a slider labelled "Short" and "Long".
- **Section "SHORTCUTS"** with a button "+ Add custom shortcut" (secondary): rows of a
  label and key caps: "Open Amity" Super Space; "Workspace overview" Super Tab; "Snap
  layouts" Super Z (row highlighted, hint "Press new keys…", the key caps inside a focus
  ring: recording state); "Screenshot" Super Shift S; "Open Terminal" Ctrl Alt T.
- **Card "Talk to Amity"** (violet border, emblem): "Hold this key and speak. Release to
  send."; key cap "Right Alt"; switch (on).
- **Taskbar** in the reduced form; clock "23:40".

## 34 - Settings - Privacy & Permissions.png

**Screen:** Settings, page "Privacy & permissions", the first permission group expanded.

- **Left column "APP PERMISSIONS":** one card of rows, each an outline icon, a title, a
  value at the right and a chevron:
  - "Files & folders" "Amity, Amity Code, Terminal" "3 apps" (expanded): sub-rows with an
    application icon, a label and a switch: "Amity · active workspace only" (on); "Amity
    Code · ~/projects" (on).
  - "Camera" "No apps"; "Microphone" "Amity (push-to-talk)"; "Screen recording" "Screenshot
    tool"; "Location" "Off".
- **Right column "AMITY DATA":**
  - Card (violet border, emblem) "What Amity sends to Amity Cloud": "Your messages, and
    only the files, terminal output or screen content Amity needs for a task you started.
    Everything is encrypted in transit. Amity never reads files outside the folders you
    allow."; link "View Amity activity log".
  - Card of rows: "Keep conversation history" "Older conversations are deleted from Amity
    Cloud" (dropdown "30 days"); "Use my data to improve Amity" "Off by default. Your code
    is never used for training." (switch, off); "Delete Amity history" "Removes all
    conversations and project memory" (button "Delete history", red outline and text).
- **Taskbar** in the reduced form; clock "23:41".

## 35 - Settings - Storage.png

**Screen:** Settings, page "Storage".

- **Disk card:** "System disk"; at the right "588 GB used of 1 TB · 412 GB free" (first
  part emphasised); a segmented usage bar (white, blue, violet, amber segments, the rest
  unlit); legend with coloured squares "System 42 GB", "Apps 96 GB", "Projects 318 GB",
  "Caches 132 GB", "Free 412 GB".
- **Amity card** (violet border, emblem): "Amity found 18 GB you can free"; "Build caches
  and node_modules folders older than 30 days in projects you haven't opened."; buttons
  "Review" (secondary) and "Free 18 GB" (primary).
- **Section "LARGEST FOLDERS":** rows with an icon (amber folder, blue folder, download
  arrow), a name, a monospace path, a size and a button "Clean up" (secondary):
  "node_modules caches" "~/projects/*/node_modules" "46 GB"; "Godot exports"
  "~/games/skyline/export" "21 GB"; "Downloads" "~/Downloads" "14 GB".
- **Card:** "Empty Trash automatically" "Deletes items that have been in Trash for 30 days"
  (switch, on).
- **Taskbar** in the reduced form; clock "23:42".

## 36 - Settings - Developer.png

**Screen:** Settings, page "Developer".

- **Header:** page title; at the right the label "Developer mode" and a switch (on).
- **Left column:**
  - "TOOLCHAINS": rows with a two-letter tile, a name, a monospace version and a button
    "Manage": "Rs" "Rust" "stable [VERSION]"; "JS" "Node.js" "LTS [VERSION]"; "Py" "Python"
    "[VERSION]"; "Git" "Git" "[VERSION]" (version placeholders in the design).
  - "GIT IDENTITY": fields "Name" "[NAME]" and "Email" "[EMAIL]" (placeholders in the
    design).
- **Right column:**
  - "SHELL & ENVIRONMENT": "Default shell" (dropdown "amsh"); a small table with headings
    "VARIABLE" and "VALUE" and editable monospace fields: "EDITOR" "amity-code --wait";
    "CARGO_HOME" "~/.cargo"; "NODE_ENV" "development"; each row with a remove ×; link "+ Add
    variable".
  - "SSH & DEBUGGING": key icon, "id_ed25519", "[KEY FINGERPRINT]" (placeholder), button
    "Copy public key"; "Kernel debug log" "Write verbose kernel messages to /SYSTEM/LOGS"
    (switch, off).
- **Taskbar** in the reduced form; clock "23:43".

## 37 - Settings - Updates.png

**Screen:** Settings, page "Updates", an update available.

- **Header:** page title; at the right "You're on AmityOS [VERSION] · checked 10 min ago"
  (placeholder in the design).
- **Update card** (violet border and tint): download icon tile; "Update available"; tag
  "[NEW VERSION]" (monospace); "420 MB · restart required"; a bulleted list: "Smoother
  window animations and lower compositor memory use", "The Amity panel opens faster and
  keeps your place in long conversations", "Wi-Fi reconnects more reliably after sleep",
  "Security fixes"; buttons "Download & install" (primary) and "Schedule for tonight"
  (secondary); link "Full release notes".
- **Card of rows:** "Install updates automatically" "Installs while you're away and never
  closes unsaved work" (switch, on); "Update channel" "Stable, Beta or Nightly" (dropdown
  "Stable").
- **Section "UPDATE HISTORY":** rows with a green check, a name and a date at the right:
  "AmityOS [VERSION]" "Installed 6 Nov"; "Security update" "Installed 28 Oct"; "Wi-Fi driver
  update" "Installed 14 Oct".
- **Taskbar** in the reduced form; clock "23:44".

## 38 - Settings - About AmityOS.png

**Screen:** Settings, page "About AmityOS".

- **Header:** the large Amity emblem; "AmityOS" in the display face; "Version [VERSION] ·
  Stable channel" (placeholder in the design).
- **Six fact tiles** in two rows, each a caption and a value: "Device name" "amity-studio"
  (editable: dashed underline and a pencil icon); "Processor" "[PROCESSOR] · 16 cores";
  "Memory" "32 GB"; "Storage" "1 TB · 412 GB free"; "Graphics" "[GRAPHICS]"; "Kernel" "Amity
  kernel (Rust)".
- **Account card** (violet border): round avatar "A"; "Amity Cloud account" with a green
  dot and "Connected"; "Signed in as Amity User · Plan: [PLAN]" (placeholder); button
  "Manage account" (secondary).
- **Buttons:** "Copy system info" (copy icon), "Report a problem", "Licenses" (all
  secondary).
- **Taskbar** in the reduced form; clock "23:45".
