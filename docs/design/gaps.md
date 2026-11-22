# Design gaps and conflicts

For the owner's review. Four lists:

1. where the screenshots contradict each other, and which version is followed;
2. where the screenshots contradict the product brief, and what is followed;
3. screens and states that are needed but not in the screenshots, designed to fit the
   system;
4. changes made for accessibility, and technical limits.

Numbers are screenshot numbers from [inventory.md](inventory.md).

Two rulings by the owner on 2026-11-21 apply to everything below:

- **Every screen has to match its reference almost exactly.** Each one is captured from
  the running system at the reference's size and compared; a deviation is acceptable
  only if it is listed in this file.
- **Screens work for real in Phase 4.** The system code behind each screen (network,
  sound, displays, updates, workspaces, the Amity service and so on) is written with the
  screen instead of in Phases 5 to 8.
- **Real content only, and one build** (ruling of 2026-11-21, late). The intent is "to
  copy the layout and style of the reference images but with real data from the user's
  computer". Nothing of a reference's sample content is in the programs, and no second
  build exists for comparisons: a reference is compared with the running build as it
  is. Until then the programs could be switched to show a reference's content
  (`AMITY_SHELL_FIXTURE`, `AMITY_FIXTURE`); that is removed. A part of a screen whose
  system code is not written is not drawn, and
  [verification/README.md](verification/README.md) lists what is missing.

## 1. Screenshots that contradict each other

The rule is to follow the majority. Where the majority would not work as a product, the
entry says so and is marked **owner decision**.

| # | Subject | What the screenshots show | Followed |
|---|---|---|---|
| 1.1 | Taskbar content | Full form in 01 (applications, prompt with key caps, agent state, status icons, workspace button, clock). Workspace-switcher form in 03 (applications, workspace segments, agent state, clock; no prompt). Reduced form in 24 screens (Amity button, prompt, clock; no applications although a window is open). 20 adds two applications to the reduced form. 15 replaces the prompt by an offline notice. | **Decided by the owner, 2026-11-21: the full form of 01** is the product taskbar. The majority form has no buttons for open windows, so windows could not be found or restored from it. The verification captures switch sections off to match each screenshot. |
| 1.2 | Text wrapping in the taskbar | In 01 the placeholder, the agent label and the date each wrap onto two lines. In every other screenshot they are on one line. | One line (majority). When the prompt is too narrow for its placeholder and key caps, the placeholder is shortened with an ellipsis. |
| 1.3 | Window corner radius | The sheet (04) says 14 for windows. Measured: windows and toasts 16 (07, 01, 17), cards inside windows 14. | 16 for windows, 14 for cards (majority of screens). |
| 1.4 | Dialog and popup radius | 20 (21), 22 (15, 22, 23, 24), 24 (14). The sheet gives 24 for the launcher only. | 22 for dialogs and popups; 24 for the launcher. |
| 1.5 | Display type size | The sheet says Display is 32/40. Page titles are 28 (28 to 38), dialog titles 22 (22, 23) or 24 (15), popup titles 18 (24), the boot wordmark and the sheet's own title 40. | One style per use, as measured (system.md section 2). Dialog titles 22. |
| 1.6 | "Window title" style | The sheet says Inter 600 20/28. Title bars use Inter 500 13 (07, 19). 20/28 appears as a heading inside windows ("Save as", 21). | Title bars 13; 20/28 kept as the heading style. |
| 1.7 | Section label size | 14 on the sheet, 13 in Settings (28 to 38), 12 in table headers (29) and menus (20). | 13 for section labels, 12 inside tables and menus. |
| 1.8 | Window top row | Title bar with minimize, maximize, close (07, 19, 03). Tabs with split, minimize, close and no maximize (17). Tabs with close only (18). Toolbar with close only (08). Title, segmented control, close (12). Header with close (16). No controls at all (11). | Each application as its own screenshot shows it. Where a screenshot has no minimize or maximize button the action stays available from the keyboard and the taskbar. 11 (Store) has no way to close with the mouse as drawn; a close button is added at the top right like 16. |
| 1.9 | Title bar height | 44 (07, 17), 42 (18, 19). | 44. |
| 1.10 | Glass opacity | 74% on the sheet, 70% as the slider value in 28. | 74% is the default; the slider shows the real value. |
| 1.11 | Two shortcuts for a terminal | "New terminal: Ctrl `" (27), "Open terminal here: Ctrl `" (20), "Open Terminal: Ctrl Alt T" (33). | Ctrl ` (majority); Ctrl Alt T is kept as a second binding because 33 lists it as editable. |
| 1.12 | Agent state wording | "Ready / Working / Waiting on you / Stopped" on the sheet; "amity · cloud" (01), "amity · waiting on you" (03), "amity · offline" (15) in the taskbar. | Taskbar label is `amity · <state>` in lower case, with the sheet's four states. "cloud" in 01 is treated as the name of the connection (see 2.1). |
| 1.13 | Sample values | The connected network has IP 192.168.1.24 and 866 Mbps in 24, 192.168.1.42 and 1.2 Gbps in 31. Clock times differ per screenshot. | Sample data only: the running system shows its own values. |
| 1.14 | Wallpaper brightness | Full brightness on the bare desktop and behind popups (01, 20, 24, 25), about 60% behind windows and dialogs (07 to 23). | Followed as shown: the desktop dims while a window or dialog is open. |
| 1.15 | Position of the page title | On 36 the title stands 4 px higher than on 07, 28 and 35: there it shares its line with the "Developer mode" switch. | Each page as its own screenshot has it. |
| 1.16 | Slips inside 36 | The heading "VALUE" stands 42 px left of the column of values, and the crosses that remove a variable touch the card's edge. | Followed as drawn. Say so if these are slips to correct. |
| 1.17 | Section labels | Spaced out by 0.06 em in Settings (28 to 38); not spaced out in the launcher (02). | Each as its own screenshot has it. |
| 1.18 | Key caps | 23 high on the sheet and in the taskbar (04, 01); 19 high in the launcher's footer (02). | Each as its own screenshot has it. |
| 1.19 | The scrim behind a panel | A veil of 54% and a more colourful blur behind the launcher (02); 60% and a plainer blur behind the power dialog (14); 75% behind the shortcut sheet (27). | The veil is each screenshot's own. The blur is the compositor's and is one for both, with the colourfulness between the two. |
| 1.20 | The crossed-out cloud | In the dialog of 15 a whole cloud with a stroke through it; in the taskbar of the same screenshot only the part of the cloud left of the stroke. | Each as it is drawn: two symbols of AmityOS's own (`cloud-slash`, `cloud-cut`). |
| 1.21 | The taskbar's shadow | On the bare desktop the taskbar casts a shadow (01); where the desktop is veiled, behind a window or a dialog, there is none around it (07, 15, 17). | As measured: a shadow on the bare desktop only. |
| 1.22 | A terminal by keys | "New terminal: Ctrl `" on the shortcut sheet (27), under "Terminal"; "Open Terminal: Ctrl Alt T" in Settings > Keyboard & shortcuts (33). | Both: Ctrl+Alt+T starts a terminal from anywhere (33). The sheet's "Terminal" and "Files" cards list the shortcuts of those applications, which they will have when they are built; in the launcher Ctrl+` opens a terminal in the highlighted project (02). |
| 1.23 | Key caps | Outlined and 23 high in the sheet's rows; filled, 20 high and without outline in the line under its title (27); 19 high in the launcher's footer (02). | Each as its own screenshot has it. |
| 1.24 | The names of two shortcuts | "Ask Amity" and "Overview" on the shortcut sheet (27); "Open Amity" and "Workspace overview" in Settings (33). | Each as its own screenshot has it. |
| 1.25 | Slider tracks | 6 high in Appearance (28) and on the sheet (04); 8 high, with the filled part in `violet_soft` and a white knob, in Keyboard & shortcuts (33). | Each as its own screenshot has it. |
| 1.26 | The text of key caps | Weight 500 on the shortcut sheet (27); weight 400 in Keyboard & shortcuts (33), where the caps are also 25 high instead of 23. | Each as its own screenshot has it. |
| 1.27 | The space under a page's last card | 33 ends 18 under its last card, at the window's lower edge. 28's page is longer than its window; no other page shows where one ends. | 18 for every page of Settings. |
| 1.28 | Where the clock's text stands | With the calendar open (25) the clock's two lines stand 4 further left than in the same taskbar with nothing open (07, 15): in the middle of the filled button. | Each as its own screenshot has it: the text moves 4 to the left while the calendar is open. |
| 1.29 | The colour of the clock's date | `muted` (01, 07, 15); `body` on the filled button of the open calendar (25). | Each as its own screenshot has it. |
| 1.30 | Digits | Inter's digits are each as wide as they are in the clock and in the times of events; the days of the month and the times of the world clocks have its tabular digits, all equally wide and the 1 with a foot (all in 25). | Each as it is drawn (4.7 says how). |

## 2. Screenshots that contradict the brief

The brief decides what the system is; the screenshots decide how it looks. Where a
screenshot states something about the system that the brief rules out, the layout is
kept and the statement is not. Items marked **owner decision** need a ruling before the
phase that builds the feature.

| # | Subject | Screenshot | Brief | Followed |
|---|---|---|---|---|
| 2.1 | Where Amity runs | "Amity runs in the cloud, so it will be back when you reconnect" (15); "Amity runs on Amity Cloud" (06); "Connected to Amity Cloud, idle" (04); Amity Cloud account, connection tests and plans (07, 31, 34, 38); "cloud" models (11). | Section 4: a local model first; "Nothing leaves the machine unless the user enables a remote provider"; a remote provider is a stub. | **Decided by the owner, 2026-11-21: the screenshots are right.** Amity runs in the cloud; nobody downloads models. The brief's local-model text is wrong on this point (decision 0006 is amended). The screens keep their Amity Cloud wording. Open: the service's address, protocol and sign-in, which the owner has to supply. **Owner, 2026-11-21:** Amity Cloud is not real yet and is stubbed: a stand-in in `crates/amityd` answers in its place and says so (decision 0006). |
| 2.2 | Amity models | "Amity", "Amity Code", "Amity Vision" with stated abilities (06, 11); "[MODEL NAME]" (07). | "Don't invent or fake Amity model capabilities. Use a placeholder open model and label it as one." | The model lists show what Amity Cloud reports. Until the service is connected the three designed cards are not shown, and no ability is claimed. |
| 2.3 | Kernel | "Kernel: Amity kernel (Rust)" (38); "Write verbose kernel messages to /SYSTEM/LOGS" (36). | Linux kernel; no "original kernel" language anywhere. | About shows the running Linux kernel release. The debug-log row describes the kernel log level and the journal. |
| 2.4 | Shell | "Default shell: amsh" (36). | Mainstream Linux base. | The dropdown lists the shells in `/etc/shells`. "Default shell" is the shell that terminals start, a setting of the user; the shell of the account is not changed. |
| 2.5 | Store | "Amity Store" with its own catalogue, "Amity skills", starter kits (11, 22). | Flatpak with Flathub by default, plus .deb for tools that need it. | The Store screen is a front end to Flatpak and the toolchain installers. "Amity skills" and kits have no definition in the brief: **owner decision** before the Store is made functional. |
| 2.6 | "Amity Code" | A code editor application with a built-in Amity panel (03); the default application for source files (20, 21). | Repository layout has `apps/editor`; VS Code is a required third-party application with an extension. | **Owner decision** before Phase 6: whether Amity Code is VS Code with the AmityOS extension and theme, or a new editor. Phase 4 builds screen 03 as an Amity application window in the design's layout. |
| 2.7 | Browser | An AmityOS browser with developer tools (18). | Chrome is the required browser; no browser engine is named. | **Owner decision** before the browser is made functional: which engine. Phase 4 builds the window, tabs, toolbar and console panel; the page area is a placeholder. |
| 2.8 | Hardware features | HDR switch, 144 Hz (30). | Not mentioned. | Shown only when the compositor and display support them; `amity-comp` has no HDR support. |
| 2.9 | Developer mode | A switch in the header of the Developer page (36), on. | Not described. | **Owner decision:** what it turns on or off. Until then it is stored (`developer.json`), on by default, and switching it off makes the Developer page read-only. |
| 2.10 | Calendar events | "Sprint review", "Playtest skyline" and other events in the calendar popup (25). | No calendar, and no source of events, is described. | **Owner decision:** where events come from (a local calendar file, an account, Amity Cloud). Until then the popup can show the month, world clocks and the focus timer, and no events. |
| 2.11 | Emptying the trash by itself | The switch "Empty Trash automatically" is on in 35. | Not described. | On by default, as drawn: items are deleted for good after 30 days in the trash. Say so if a new installation should start with it off. |
| 2.12 | "Start a workspace" | Four kinds of workspace in the launcher (02), one of them chosen. | Spaces are described, but not what a kind of workspace sets up or what starting one does. | **Owner decision:** what a kind of workspace installs and creates. Until then the cards are a choice that goes with the request to Amity. |
| 2.13 | "Run last build" | An action of the launcher with the shortcut Ctrl R (02). | No build history is described. | Shown disabled: builds are not remembered until the task service exists. |
| 2.14 | Typing in the launcher | The field is a request to Amity, and "Tab: Search apps and files" (02). | The launcher of the earlier phases searched applications as one typed (shell-behaviour.md 3). | As the screenshot has it: the launcher opens asking Amity, and Tab turns it to the search. Starting an application by name is therefore Super+Space, Tab, the name, Enter. Say so if typing should search at once. |
| 2.15 | What Amity may do before it is told otherwise | Settings > Amity (07) shows "Read and edit files: Allowed", commands and packages "Ask", "Control windows and apps" on, "Remember project context" on, "Use clipboard and screen" off. | Whether a screenshot of a settings page is the product's defaults is not said. | **Owner decision:** these are permissions and privacy. Until decided, the values of the screenshot are what a new account starts with; nothing acts on them yet, because Amity is its stand-in (decision 0006). |
| 2.16 | Requests made while Amity cannot be reached | "2 requests will send when you're back online", with a link "View" (15). | Where they are kept, how many, in which order they are sent, and where their answers go is not said. | Kept in the user's state directory (`amity-queue.json`, readable by the user only), 50 at most, sent oldest first as soon as Amity answers again; each answer is offered in a notification. A 51st request is refused and said so. A request is sent at least once: if the session ends between an answer and the note of it, it is sent again. A file in the queue's place that is not a queue is set aside (`amity-queue.json.bad`), never written over. |
| 2.17 | Why Amity cannot be reached | "No internet connection · last connected 23:02" (15). | Only this cause is drawn. | "No internet connection" when the computer has no default route. Otherwise "The stand-in for Amity Cloud is acting offline" (while the stand-in answers, decision 0006), later "Amity Cloud does not answer"; "Nobody is signed in" when that is why. "last connected" is when Amity last answered in this session, and is left out when it has not. |
| 2.18 | "Network settings" | A button of the dialog (15). | Settings > Network & Wi-Fi is screenshot 31. | Starts Settings on that page. The page itself is not built yet. |
| 2.19 | Shortcuts for what is not built | The sheet (27) lists 30 shortcuts; 33 lets them be changed. | The lock screen, the control centre, screenshots, the overview, workspaces, snap layouts and Amity's requests do not exist yet. | Their keys are reserved (they cannot be given to something else) and do nothing: the key goes to the application as before. On the sheet they are shown fainter. Working now: Ask Amity, Settings, the shortcut sheet, a terminal, snapping left and right, maximize and restore, switching and closing windows, the power dialog. |
| 2.20 | Which shortcuts can be changed | 33 shows one being changed ("Press new keys…"). | Whether every shortcut can be is not said. | All but four: "Switch windows" (it works for as long as its modifier is held and steps on its key), and Amity's "Approve request", "Deny request" and "Ask about selection", which belong to the surface that shows a request. The power key always opens the power dialog. |
| 2.21 | Which shortcuts Settings lists | Five rows (33): Open Amity, Workspace overview, Snap layouts, Screenshot, Open Terminal. | The sheet (27) has many more. | All that can be changed, those five first; one whose screen is not built says "Not available yet" under its name. The page scrolls. |
| 2.22 | New keys for a shortcut | "Press new keys…" beside the outlined keys of one row (33). | How the wait begins and ends, and what happens with keys that are taken, is not shown. | A press on a shortcut's keys begins the wait; the keys pressed next are its new ones. Refused, with the reason in place of "Press new keys…": keys another shortcut has (it is named), keys without Super, Ctrl or Alt (typing), keys of the number pad, and the keys the compositor keeps (Alt+Tab with and without Shift, Ctrl+Alt with a function key). Escape, a second press, leaving the page, the keyboard going to another window, the window's close button, and 20 seconds end the wait. While it lasts the system's shortcuts are off, so that the keys reach Settings (the window switcher, the virtual terminals and the power key stay on). |
| 2.23 | "Switch layouts with Super + Shift + Space" | One layout can be chosen (33). | What there is to switch to is not said. | The chosen layout and English (US), which stays available beside any other layout: commands and code are written for it. With English (US) chosen there is nothing to switch to. The layouts offered are the ones the system has (xkb), about a hundred; variants of a layout cannot be chosen yet. |
| 2.24 | "Talk to Amity" | "Hold this key and speak. Release to send.", key "Right Alt", switch on (33). | Speech goes to Amity, which is its stand-in (decision 0006); nothing can listen. | The switch is off and cannot be turned on, and the row says "Not available yet: Amity cannot listen." |
| 2.25 | "Add custom shortcut" | A button (33). | What a custom shortcut is made of is not shown. | A name, a command to run and keys. It is started like an application from the launcher. At most 24. |
| 2.26 | The ranges of the two sliders | "Slow" to "Fast" at 70%, "Short" to "Long" at 35% (33). | No numbers. | 2 to 42 repeats a second and 200 to 700 ms; the knobs of the reference are then 30 a second and 375 ms, which are the defaults. The reference's first knob stands 0.7 px right of 70%. |
| 2.27 | Where the calendar's events come from | Three events with their times, a place or a project after "·", and a coloured bar each (25). | Nothing says whose calendars these are, and no screen sets one up. **Owner decision.** | Until it is decided: iCalendar files. Every `.ics` file in `~/.local/share/amityos/calendars` is a calendar, and so is every folder of `.ics` files there (as tools that keep a calendar in step with a server store one). They are read each time the calendar opens and never written. What follows "·" is the event's location. The bar has the colour of the event's calendar: the reference's three (violet, blue, orchid) and two more, in the order of the calendars' names. Accounts, invitations and adding an event are not there. |
| 2.28 | Which places the world clocks show | San Francisco, New York, Tokyo (25). | No screen chooses them. | `~/.config/amityos/clocks.json` names up to three places, each with a zone of the system's list (`America/Los_Angeles`); without the file, the three of the reference. No page of Settings changes it yet. A zone the system does not know shows "--:--". |
| 2.29 | The focus timer | "Silences notifications. Amity keeps working.", "25:00", "Start" (25). | What it does while it runs is not shown. | "Start" counts 25 minutes down by the second, and the button reads "Stop" meanwhile. Notifications nobody asked for (Amity's answers) are kept back (the newest 20) and shown when it ends or is stopped; what answers something the user has just done (an item that did not open, a program that did not start) is shown at once all the same. When its time is over, a notification says so. It goes on while the calendar is closed. Requests to Amity are not held up. Its length cannot be changed, and nothing outside the calendar shows that it runs. |
| 2.30 | The days of the month | A grid of days, four of them underlined (25). | What a press on a day does is not shown. | Nothing: the days are not buttons. A line under a day says that an event is on it. The list is always today's events and the next ones, three in all. |
| 2.31 | Weeks, names and times | "Mo" to "Su", "November", "15:49" (25). | Not said whether they follow a setting. | Weeks begin on Monday, days and months are named in English and times are written in 24 hours, as in every reference. |
| 2.32 | What stands on the desktop | "Home", a tile "PROJECT" (selected), "README.txt" and six folders in two columns (01). | Not said where they come from, how they are ordered, or what a press does. | The home folder first, then what is in the user's Desktop folder (the one `user-dirs.dirs` names, else `~/Desktop`), by name with capitals and small letters together; hidden entries are left out. A folder has the folder's picture and anything else the document's: no kind of entry has the reference's tile yet. A press selects an item, a press beside the items takes the selection away, and a second press within half a second opens the item with the application the system has for it (`xdg-open`); what nothing opens is said in a notification. A launcher (a `.desktop` file) is not started by a press: it says itself what to run. The desktop is read on a thread of its own, at the start and again within a second of a change in the folder. Items fill a column before the next begins: seven in a column on a screen 900 high, where the reference begins its second column after six. At most 200 entries are read, and only whole columns are drawn. Not there: moving through the items with the keyboard, the menu of a secondary press (20), dragging, renaming. |
| 2.33 | The status symbols | Wi-Fi, a loudspeaker and a battery at the right of the taskbar (01). | Not said what each stands for, or what is shown on a computer that lacks one. | Each says what the system says and is not drawn where the system says nothing. Wi-Fi: connected or not, when the kernel lists a Wi-Fi device (a computer on a cable only has no network symbol). Sound: the default output's volume as the sound server says it (`wpctl`), crossed out when muted, quieter below half; nothing without a sound server. Battery: the charge of the computer's own batteries and whether they are charging; nothing on a computer without one. The system is asked every three seconds, off the interface's thread. A press on a symbol does nothing yet: their popups are screens 24 and 09. |
| 2.34 | The text of a notification | "Build passed" over one line in the code face (01). | Not said what happens to longer texts. | A notification has one line of title and one line under it, and its card does not grow: a name in a title is shortened to 12 characters and the line under it to 33, each ending in "…", and neither line wraps. |

## 3. Needed but not in the screenshots

Designed from the system's parts. Each is implemented with its nearest screenshot as the
model and is open to review.

| # | Screen or state | Modelled on |
|---|---|---|
| 3.1 | Window switcher (Alt+Tab) | launcher panel (02), choice tiles (14) |
| 3.2 | Launcher: search results for applications and files ("Tab: Search apps and files", 02) | recent-projects rows (02) |
| 3.3 | Launcher: no results; nothing typed | 02 |
| 3.4 | Open dialog (21 shows saving only) | 21 without the file-name row |
| 3.5 | Lock screen without notifications; wrong password | 05 |
| 3.6 | First-run setup steps 1 to 3 and 5 to 7 (06 shows step 4) | 06 |
| 3.7 | Title bar for windows of other applications | 07 |
| 3.8 | Hover, pressed and disabled states of every control | sheet (04) shows default and focus only |
| 3.9 | Scroll bars: a thumb 6 wide and round, without a rail, 3 from the edge; shown while the pointer is over what scrolls, lighter while it is on the bar. Nothing is drawn at a window's edge otherwise: 28's page is longer than its window and its reference shows no bar | slider track (28) |
| 3.10 | Tooltips | menu (20) |
| 3.11 | Text selection and caret | selection in 19 |
| 3.12 | Taskbar with more applications than fit; taskbar on a second monitor | 01 |
| 3.13 | Notification list when empty | 09 |
| 3.14 | Power dialog without unsaved work; restart, sleep and sign-out selected | 14 |
| 3.15 | Permission prompt alone (22 shows it beside the install dialog) | 22 |
| 3.16 | Settings search results; Settings sub-pages behind "Details", "Edit", "Manage" | 07, 29 |
| 3.17 | Files in list view (grid in 08; a partial list in 20) | 20 |
| 3.18 | Store pages other than Discover; Monitor tabs other than Overview | 11, 12 |
| 3.19 | Light theme | not designed; not built |
| 3.20 | Installer | not designed; Phase 8 |
| 3.21 | Volume and brightness indicator when keys are pressed | toast (01) |
| 3.22 | Close button for the Store window | 16 |
| 3.23 | Storage: the list behind "Review" (35 shows the button only) | the paths are listed inside the same card, in the style of the folder rows' paths |
| 3.24 | Storage while the disk is being measured; the message after cleaning up | the card with an empty bar and a muted line of text; a muted line under the list |
| 3.25 | Storage: what "Clean up" does on the Downloads row | It opens the folder. Downloads are the user's own files: nothing there is deleted by one press. The other rows hold build caches, application caches and the trash, which are deleted. |
| 3.26 | About: the device name while it is edited; the licences page | a text field in place of the name; a card of monospaced text with a "Back" button |
| 3.27 | Developer: a tool chain that is not installed; no SSH key | "Not installed" in place of the version; "No SSH key" and "~/.ssh has no public key" in place of the name and fingerprint, the copy button disabled |
| 3.28 | Developer: what "Manage" opens | Not designed. Installing and updating tool chains is built with the first-run setup (06), which chooses them; until then the buttons are disabled. |
| 3.29 | Developer: when changed environment variables apply | They are written where systemd reads them and apply from the next sign-in. No hint for this is designed; none is shown. |
| 3.30 | Amity Cloud answered by its stand-in | The account cards of Settings > Amity and Settings > About show an amber dot and "Stand-in" where the designs show "Connected", and "Amity Cloud is not available yet. A stand-in answers in its place." where they show the model and the account. "Manage account" is disabled: the stand-in has no accounts. |
| 3.31 | Launcher: Amity's answer, and what an action reports | A card under the chips, in the accent's tint (the card Amity speaks through, 35); in the danger tint when something failed. "Working…" while a request or a clone is under way. |
| 3.32 | Launcher: the search (02 names it: "Tab: Search apps and files") | The field with the placeholder "Search apps and files" and the button "Open"; rows like those of the recent projects: an application's icon, name and description, or a document's icon, name and folder; nine at a time, with "10–18 of 23" in `muted` under the list when there are more. No chips. Footer: "Enter Open", "Tab Ask Amity", "Esc Close". |
| 3.33 | Launcher: cloning a repository (02 shows only the action) | The same launcher with the placeholder "Address of the repository to clone" and the button "Clone"; the footer says "Enter Clone into the projects folder". |
| 3.34 | Launcher: no projects; a project without a known kind; the other states of the chips | "No projects yet" in place of the rows; a neutral tile; "Amity · stand-in" with an amber dot, "Amity · offline" and "Amity · signed out" with a red one; "Runs commands without asking" and "Never runs commands"; "Tools: none". |
| 3.35 | Launcher: an action that cannot be used | Its symbol and label in `muted`, no highlight under the pointer. |
| 3.36 | Power dialog: an error | A line in the danger colour above the buttons. |
| 3.37 | Amity offline: the waiting requests ("View" names them, 15 does not show them) | Under the card, one line each in quotation marks, the oldest first, five at most and then "and N more", and under them a link "Forget these requests", which empties the queue (nothing in the design lets a request made by mistake be taken back); the link of the card reads "Hide" while they are listed. The dialog grows by their height. |
| 3.38 | Amity offline: "Try again" under way; fewer or no waiting requests | The button reads "Trying…" and cannot be pressed. "1 request will send…"; without waiting requests the card is not there and the dialog is shorter. |
| 3.39 | Amity is back: the answers to what waited | A notification as in 01 for each: the information symbol, "Amity answered", the request in the code face, the buttons "Show answer" (opens the launcher with the answer) and "Dismiss". Three at most are shown at once; an older one makes way, with its answer (answers are not kept anywhere else until Amity Chat, 16, exists). |
| 3.40 | The taskbar's Amity state where Amity is its stand-in | An amber dot and "amity · stand-in" (two lines in the full taskbar, as "amity · cloud" in 01). Offline in the full taskbar: the field of 15 in the prompt's place, a red dot and "amity · offline" in two lines. |
| 3.41 | Shortcut sheet: a search under way; nothing found | Only the cards with a matching row are shown, with those rows (all rows of a card whose title matches), in the same grid. "No shortcut matches “…”" in `muted` where the cards were. |
| 3.42 | Shortcut sheet: a shortcut whose screen is not built | The row's label and key caps at 45% of their colour. |
| 3.43 | A program that could not be started by its keys | A notification as in 01: the failure symbol, "… could not be started", the reason in the code face, "Dismiss". |
| 3.44 | Keyboard & shortcuts: keys that were refused | In place of "Press new keys…", in `warning`: "Super + Space is used by “Open Amity”", or "… is typing. Add Super, Ctrl or Alt." |
| 3.45 | Keyboard & shortcuts: a shortcut the user added | A row of the list with two fields in place of the name ("Name", "Command to run"), the keys or "Set keys" in `violet_soft`, and a small × that removes it. |
| 3.46 | Keyboard & shortcuts: the list of layouts | The menu of the dropdown, ten rows at a time, with a scroll bar (3.9). It opens at its top, not at the chosen layout. |
| 3.47 | Calendar: another month than this one | The month's name, with its year when that is not this year ("January 2027"); no day is filled; the lines under the days of that month's events. The two arrows and the Left and Right keys go from month to month; the calendar opens on this month. |
| 3.48 | Calendar: no events | "Nothing planned" in 13 px `muted`, in the middle of the room of the three cards. |
| 3.49 | Calendar: other events than the reference's | A later day says which ("Tomorrow 11:00", "Wed 25 Nov 09:30"); a whole day "All day"; an event without a title "Untitled event". Of more than three events today, those that are over make way first. A title longer than its card is cut at the card's edge. |
| 3.50 | Calendar: the focus timer while it runs | What is left in place of "25:00" ("24:59"); the button reads "Stop". |
| 3.51 | The clock under the pointer | The button of 25 filled with `text` at 6% in place of the accent. |
| 3.52 | The focus time is over | A notification as in 01: the information symbol, "Focus time is over", "25 minutes" in the code face, "Dismiss". |
| 3.53 | Calendar with the taskbar at the top | 16 below the taskbar, 16 from the screen's right side. |

## 4. Accessibility changes and technical limits

| # | Subject | Design | Change or limit |
|---|---|---|---|
| 4.1 | Text on primary buttons | White on `#8B5CF6` is 4.23:1, below WCAG AA (4.5:1). | Fill `#8456F5` (4.54:1). The other three accent choices fail with white (2.43 to 3.68:1); with them, button text is `#07071A` (5.4:1 or more). |
| 4.2 | Focus indicator | The sheet shows a 1 px border and a faint 4 px halo. | A 2 px `#C4B5FD` ring (10.4:1 on the window background) plus the halo, shown for keyboard focus. |
| 4.3 | Edges of fields and switches | Field borders are 1.2:1 and the off switch track 1.6:1 against their background, below the 3:1 that WCAG 1.4.11 asks of interface parts. | Not changed: the brief asks for AA contrast of text. Listed so the owner can decide. |
| 4.4 | Rounded corners of other applications' windows | 16 px on all four corners. | The compositor rounds the title bar it draws. The lower corners of a third-party window stay square. |
| 4.5 | Blur behind glass | Shown everywhere glass is used. | Done by the compositor. Under software rendering (the test VM) blur costs CPU time; if it is switched off, glass becomes 92% opaque. |
| 4.6 | Placeholders in the designs | "[MODEL NAME]", "[USAGE]", "[VERSION]", "[NEW VERSION]", "[PROCESSOR]", "[GRAPHICS]", "[PLAN]", "[NAME]", "[EMAIL]", "[KEY FINGERPRINT]", "[MOCKUP IMAGE]", "[APP SCREENSHOT]". | The running system shows the real value, or nothing where there is none. |
| 4.7 | Digits that are all equally wide | The days of the month and the times of the world clocks (25) are in Inter's tabular digits. | The toolkit cannot turn a font's features on. A small face, "Amity Digits", is made from Inter 4.1 by `tooling/fonts/tabular_digits.py`: the ten digits and the colon in their tabular forms, in the weights 400, 500 and 600 (4 KB each, OFL-1.1). It is compiled in beside Space Grotesk; all other text stays in the system's Inter. |
| 4.8 | Events that repeat | Events are listed and their days underlined (25). | Understood: every day, week, month or year, with an interval, a count, an end, the days of the week of a weekly event, dates that are left out and single dates that were changed. An event that repeats in another way ("the second Tuesday") is shown on the day it starts only. Read at most: 32 calendars, 2000 files, 4 MB a file, 5000 events a calendar and 20,000 in all, 1000 left-out dates an event. An event lasts 366 days at most, whatever its file says. An event with a count is stepped from its first day, 20,000 times at most (a daily one is lost after 54 years); all events together are given 400,000 steps each time the calendar is put together, which is done on the interface's thread. Events are looked for 60 days ahead. |
