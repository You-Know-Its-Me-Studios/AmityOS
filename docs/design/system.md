# AmityOS design system

Dark theme, version 1. Extracted from the 38 design screenshots listed in
[inventory.md](inventory.md); the code form is `crates/amity-ui`.

Screenshot 04 ("Shell Design Language") states part of the system in words. Everything
else here was measured on the full-resolution screenshots (2x, so one logical pixel is two
image pixels): edges and fills by pixel sampling, corner radii by fitting the corner
curve, font sizes and weights by rendering the same text with the real font files and
comparing width, height and ink density. Where the screens and the sheet disagree, the
value used follows the majority of screens and the disagreement is listed in
[gaps.md](gaps.md).

Three kinds of values are marked:

- **(sheet)** written on screenshot 04;
- **(measured)** taken from the screens, with the screenshot numbers;
- **(inferred)** not visible in a still image (motion, some shadow parameters, states
  that no screenshot shows). These are design decisions made to fit the system and are
  open to review.

All sizes are logical pixels at 100% scale.

## 1. Colour

Only a dark theme is shown. No light variant exists in the screenshots, so none is
defined (see gaps.md).

### 1.1 Surfaces

| Token | Value | Use | Source |
|---|---|---|---|
| `ground` | `#07071A` | darkest layer: terminal and code backgrounds, boot screen | sheet |
| `sunken` | `#0B0A1C` | sidebars, tab rows, the sheet's page background | measured 04, 07, 19 |
| `surface` | `#0E0D22` | window content, dialogs, dropdown wells | sheet |
| `raised` | `#131230` | title bars, cards, status bars | sheet |
| `glass` | `#0E0C22` at 74% | taskbar, launcher, popups, menus, toasts; the compositor blurs what is behind it | sheet |

### 1.2 Text

| Token | Value | Use |
|---|---|---|
| `text` | `#F4F2FF` | titles, labels, values (sheet) |
| `body` | `#C9C6E4` | body text, window control glyphs, unselected segments (sheet) |
| `muted` | `#A9A6C8` | descriptions, captions, section labels, placeholders (sheet) |
| `on_accent` | `#FFFFFF` | text on a filled accent button (measured 01, 14) |

### 1.3 Accents

| Token | Value | Use |
|---|---|---|
| `violet` | `#8B5CF6` | primary accent: switches, slider fill, selection borders, indicators (sheet) |
| `violet_action` | `#8456F5` | fill of buttons that carry white text. The sheet's violet gives white text a contrast of 4.23:1; this value gives 4.54:1 (see section 9) |
| `violet_soft` | `#C4B5FD` | links, code names in text, headings in previews, focus rings (sheet) |
| `violet_mid` | `#A78BFA` | active taskbar indicator, "working" state, selected-tile outline (measured 01, 04, 28) |
| `violet_deep` | `#4C1D95` | avatar fill, the user's chat bubble (measured 14, 16) |
| `blue` | `#60A5FA` | secondary accent in artwork and syntax colours (sheet) |
| `orchid` | `#F0ABFC` | tertiary accent (sheet) |

The accent is a user setting (screenshot 28) with four choices: violet `#8B5CF6`, blue
`#3B82F6`, cyan `#06B6D4`, magenta `#D946EF`. Tints, rings and fills below are derived
from the chosen accent; text on an accent fill is white or `ground`, whichever passes
4.5:1.

### 1.4 States

| Token | Value | Meaning | Source |
|---|---|---|---|
| `success` | `#4ADE80` | ready, connected, passed, level meter | sheet, 32 |
| `working` | `#A78BFA` with a 4 px ring of the same colour at 30% | agent is working | sheet |
| `warning` | `#FBBF24` | waiting on the user, unsaved work, permission prompts | sheet, 14, 22 |
| `danger` | `#F87171` | stopped, offline, errors, destructive actions | sheet, 15, 20 |

### 1.5 Lines and tints

Lines and tints are translucent, so they work on every surface. The alpha values were
derived from the composite colours in the screens.

| Token | Value | Use | Example composite |
|---|---|---|---|
| `hairline` | `text` at 8% | window, card and taskbar borders | `#252440` on raised (07) |
| `separator` | `text` at 6% | lines between rows, sidebar divider | `#201F3C` on raised (07) |
| `control_border` | `text` at 16% | secondary buttons, dropdowns, choice tiles | `#323140` on sunken (04) |
| `field_fill` | `text` at 5% | text fields, segmented control track | `#171627` on sunken (07) |
| `hover_fill` | `text` at 8% | active taskbar button, key caps, hover (inferred for hover) | `#1D1D37` on glass (01) |
| `prompt_border` | `violet_soft` at 27% | the taskbar prompt | `#47426A` (01, 07) |
| `selection` | accent at 20% | selected sidebar row, selected list row | `#241A47` on sunken (07) |
| `selection_strong` | accent at 30% | active segment, highlighted menu row, tags | `#3F3072` (28), `#2E205A` (20) |
| `accent_card_fill` | accent at 10% | Amity cards, connected-network card | `#1A1437` (23) |
| `accent_card_border` | accent at 40% | border of the same cards | `#41356E` (23) |
| `warning_fill` / `warning_border` | warning at 8% / 45% | warning cards and prompts | `#261E29` / `#785C23` (14) |
| `danger_fill` | danger at 14% | icon tile of error dialogs | `#2F1B2F` (15) |
| `track` | `#2A2750` | unfilled part of sliders, meters, usage bars | 28, 32, 35 |
| `switch_off` | `#3A3760`, knob `#C9C6E4` | switch in the off position | 07 |

### 1.6 Desktop dimming

With a window or a dialog standing on the desktop, the wallpaper is under a veil. Fitted
on the wallpaper around what stands there, together with its shadow (5.1):

| Token | Veil | Where |
|---|---|---|
| `veil::WINDOW` | `#040416` at 44% | an application window is open (07, 17, 28, 35 to 38) |
| `veil::DIALOG` | `#04010F` at 35% | a dialog of the shell stands on the desktop (15) |

The fit leaves a mean error of 0.4 (windows) and 0.7 (dialog) levels of 255 on the
wallpaper; a plain black veil of 40%, which was used before, left 2.9. The taskbar is
above the veil. Popups and menus do not veil the desktop (20, 24, 25). Launcher, power
dialog and shortcut sheet blur it beyond recognition (02, 14, 27; see 5.2).

## 2. Typography

Families, all under the SIL Open Font License 1.1:

| Role | Family | Version shipped |
|---|---|---|
| Display | Space Grotesk | 2.0.0 (variable font, weight axis) |
| Text | Inter | 4.1 (Ubuntu `fonts-inter`) |
| Code | JetBrains Mono | 2.304 (Ubuntu `fonts-jetbrains-mono`) |

Styles. "Line" is the line height. Sizes and weights are measured unless marked.

| Token | Family | Weight | Size / line | Use | Source |
|---|---|---|---|---|---|
| `display_xl` | Space Grotesk | 600 | 40 / 48 | boot wordmark, sheet title | 13, 04 |
| `display` | Space Grotesk | 600 | 32 / 40 | largest in-app heading | sheet |
| `page_title` | Space Grotesk | 600 | 28 / 36 | Settings page titles | 28 to 38 |
| `dialog_title` | Space Grotesk | 600 | 22 / 28 | dialog titles (24 px in 15) | 15, 22, 23 |
| `popup_title` | Space Grotesk | 600 | 18 / 24 | popup titles ("Wi-Fi") | 24 |
| `heading` | Inter | 600 | 20 / 28 | headings inside windows ("Save as"); the sheet's "Window title" | sheet, 21 |
| `subheading` | Inter | 600 | 18 / 24 | user name in the power dialog | 14 |
| `clock` | Inter | 600 | 16 / 20 | taskbar clock | 01, 07 |
| `label_strong` | Inter | 600 | 14 / 20 | button labels, toast titles, tile labels | 01, 14 |
| `label` | Inter | 500 | 14 / 20 | row titles, sidebar items, controls | 28 |
| `body` | Inter | 400 | 14 / 22 | body text, menu rows, placeholders | sheet, 20 |
| `small` | Inter | 400 | 13 / 18 | descriptions under row titles | 28 |
| `window_title` | Inter | 500 | 13 / 18 | title bar text | 07 |
| `overline` | Inter | 600 | 13 / 16, upper case, +0.05 em | section labels (12 px in table headers, 14 px on the sheet) | 28, 29, 04 |
| `caption` | Inter | 500 | 12 / 16 | key caps, tags (a menu's keys are 400: 8.4) | sheet, 20, 33 |
| `micro` | Inter | 400 | 11 / 14 | date under the clock, "Workspace" caption | 01, 07 |
| `code` | JetBrains Mono | 400 | 13 / 22 | terminal, code, paths, versions, addresses | sheet, 17 |

Numbers in tables and meters use the text face; paths, file names, versions, IP
addresses and commands use the code face (16, 21, 24, 31, 35).

Digits. Inter draws each digit as wide as it is. Where numbers stand under each other
(the days of the calendar, the times of its world clocks, 25) the reference has Inter's
tabular digits: all equally wide, the 1 with a foot. Those are drawn with
`family::DIGITS`, the face "Amity Digits": the digits and the colon of Inter 4.1 in
their tabular forms, in the weights 400, 500 and 600 (gaps.md 4.7).

## 3. Spacing

A 4 px grid with 2 px and 6 px for small insets:

`2, 4, 6, 8, 12, 16, 20, 24, 28, 32, 40`

| Measurement | Value | Source |
|---|---|---|
| Menu padding (inside its border); rows' insets; a separator's margins (5 above and below it, 6 in from the rows' edges) | 6 | 20 |
| Inset of segments in a segmented control | 3 | 28 |
| Gap between key caps | 4 | 01 |
| Gap between taskbar buttons | 4 | 01 |
| Taskbar inner padding | 10 horizontal, 7 vertical | 01 |
| Sidebar padding, gap between cards and tiles | 12 | 07, 14 |
| Taskbar side margin | 16 | 01 |
| Card row padding (horizontal) | 19 including the border | 07 |
| Toast and popup margin from the screen edge | 20 | 01 |
| Dialog padding | 28 | 14, 15 |
| Page padding in a window | 40 | 07 |

## 4. Shape

| Token | Radius | Use | Source |
|---|---|---|---|
| `key` | 6 | key caps, tags, menu rows, checkboxes (4) | sheet; 01, 20 |
| `control` | 9 | buttons, sidebar rows, segmented controls, dropdowns (8), fields (10) | sheet; 04, 07 |
| `card` | 14 | cards, tiles, the taskbar prompt and buttons | 04, 07 |
| `window` | 16 | application windows, toasts | 07, 01 (sheet: 14) |
| `taskbar` | 20 | the taskbar | sheet; 07 |
| `overlay` | 22 | dialogs and popups (measured 20 to 24) | 14, 15, 21 to 24 |
| `launcher` | 24 | the launcher | sheet |
| `menu` | 14 | the shell's menus (measured 13.8 to 14.0 on four corners), their rows 8; a dropdown's list inside a window keeps 10 (no reference shows one open) | 20 |

Borders are 1 px `hairline` unless stated. A selected tile has a 2 px accent border
(14, 28, 30).

## 5. Depth

### 5.1 Shadows

Shadows are hard to see on the dark wallpaper, but they can be measured: the wallpaper
around an element is darker than the bundled wallpaper by what the shadow takes. Three
of the four are fitted that way; a blur is twice the Gaussian's deviation, as in CSS.

| Token | Offset y | Blur | Colour | Use | From |
|---|---|---|---|---|---|
| `shadow_window` | 36 | 96 | black at 60% | application windows; a dialog on the desktop | fitted on 07 and 17; fits 15 |
| `shadow_overlay` | 20 | 56 | black at 50% | popups, menus | **(inferred)** |
| `shadow_popup` | 24 | 96 | black at 50% | a popup above the taskbar (the calendar) | fitted on 25 |
| `shadow_menu` | 14 | 92 | black at 78% | menus | fitted on 20 (under the "Open with" menu) |
| `shadow_toast` | 12 | 48 | black at 50% | notifications, the taskbar | fitted on 01 |
| `shadow_dialog` | 36 | 110 | black at 85% | a dialog or the launcher on its scrim | fitted on 02 and 14 |

The taskbar casts its shadow on the bare desktop only (01). Where the desktop is veiled,
by a window or a dialog, the wallpaper around the taskbar is as bright as the veil alone
leaves it (07, 15, 17): no shadow.

A popup's shadow falls on the desktop, not on the taskbar it stands above: in 25 the
taskbar under the calendar is as bright as beside it. The popup is drawn in the room the
taskbar leaves, and its shadow ends there.

`shadow_dialog` was fitted on the backdrops of 02 and 14, where a panel stands on a scrim
(with the shadow the fit leaves a mean error of 2.6 levels of 255, without it 3.2 to
3.3). The shell's own panels cast their shadows through `amity_ui::shadow::cast`: a
blurred copy of the panel's box, like a browser's box shadow. The toolkit's own shadows
fall off differently and cannot be darker than half their colour. Windows, the taskbar
and notifications get theirs from the compositor.

### 5.2 Blur and translucency

**Scrim.** Behind a dialog or the launcher the whole desktop, taskbar included, is
blurred until it is soft glows and darkened by a veil (02, 14). Fitted on those two
screenshots: a Gaussian blur of 48 px, and a veil of `#040310` at 54% behind the launcher
(with the blur's colour saturation at 1.2) and of `#040412` at 60% behind the power dialog
(saturation 1.0). The compositor blurs (one setting for both, saturation 1.1); the shell
draws the veil.

**Panels on a scrim** are nearly opaque, and what glows behind them still shows a little:
the launcher is `#100D26` at 88%, the power dialog `#100E26` at 90%. Their borders and the
fills of their parts are washes of the text colour over the panel, so that the glow shows
in them too.

Glass surfaces are `#0E0C22` at 74% over a blurred copy of what is behind them (sheet).
The taskbar fill changes with the wallpaper under it (01: `#0A0B28` over dark blue,
`#0E092D` over the purple band), which matches 74%. The blur radius cannot be measured
from a still; 32 px is used **(inferred)**. The opacity is a user setting, "Glass
transparency" (28), default 70% in that screenshot against 74% on the sheet; the sheet's
value is the default.

Where the compositor cannot blur (software rendering under load), glass falls back to
`#0E0C22` at 92%, so text stays readable.

## 6. Iconography

Outline icons on a 24 px grid: 2 px stroke at 24 px, round caps and joins, no fill,
drawn in the current text colour (sidebar 07, menus 20, dialogs 14). Sizes used: 16
(buttons, menus, title bar), 18 (sidebar, rows), 20 (taskbar status), 24 (tiles).

The set is Feather 4.29 (MIT). Icons Feather lacks are drawn to the same rules and kept
in `crates/amity-ui/assets/icons/own/`.

The Amity emblem is the multi-colour mark from the wallpaper artwork. It marks
everything the assistant says or offers (cards, menu rows, buttons) and is never
recoloured.

Application icons are rounded-square tiles with a coloured glyph (01, 20). Third-party
applications show their own icon from the installed icon theme.

## 7. Motion (inferred)

No screenshot shows motion. These values follow from the design language: quiet, fast,
nothing bouncing.

| Token | Duration | Curve | Use |
|---|---|---|---|
| `instant` | 80 ms | linear | hover and press feedback |
| `quick` | 140 ms | ease-out (0.2, 0, 0, 1) | switches, checkboxes, selection, focus ring |
| `standard` | 200 ms | ease-out (0.2, 0, 0, 1) | popups, menus, toasts, dialogs: fade and 8 px rise |
| `window` | 240 ms | ease-out (0.2, 0, 0, 1) | window open and close: fade and scale from 96% |
| `workspace` | 320 ms | ease-in-out (0.4, 0, 0.2, 1) | workspace slide (29: "Switch animation: Slide") |

Reduced motion: movement and scaling are removed; what remains is a cross-fade of at
most 80 ms. The spinner in the prompt becomes a static icon.

## 8. Components

Heights include borders. "Tint" means the `selection` colour.

### 8.1 Buttons

| Variant | Fill | Border | Label | Source |
|---|---|---|---|---|
| Primary | `violet_action` | none | `on_accent`, `label_strong` | sheet, 01, 14 |
| Secondary | transparent | `control_border` | `text`, `label` | sheet, 14 |
| Quiet | transparent | none | `body`, `label` | sheet, 23 |
| Tinted | `selection_strong` | none | `text`, `label` | 16, 18 |
| Light | `text` | none | `ground`, `label_strong` | 22 ("Allow once") |
| Danger outline | transparent | `danger` at 60% | `danger`, `label` | 34 |
| Danger text | transparent | none | `danger`, `label` | 20, 29 |

| Size | Height | Horizontal padding | Radius | Use |
|---|---|---|---|---|
| Large | 44 | 18 | 10 | dialog footers (14, 15) |
| Default | 36 | 14 | 9 | pages, cards (04, 07, 29) |
| Compact | 32 | 12 | 9 | toasts, cards inside dialogs (01, 23) |
| Inline | 30 | 10 | 8 | buttons in list rows ("Edit", "Manage", "Save") |

States **(inferred, except focus)**: hover lightens the fill by 6% (or adds `hover_fill`
to transparent variants); pressed darkens by 6%; disabled is 45% opacity without hover.
Focus: a 2 px `violet_soft` ring separated from the control by nothing, plus a 4 px halo
of the accent at 20% (the sheet shows the halo and a 1 px border; the ring is
strengthened for contrast, see section 9).

### 8.2 Inputs

- **Text field:** height 40, radius 10, fill `field_fill`, border `hairline`, text
  `body` 14, placeholder `muted`. With a leading icon the text starts at 40 (07, 21).
  Focused: border `violet_soft`, 4 px halo.
- **Small field:** height 30, radius 8, code face (36).
- **Dropdown:** height 34, radius 8, fill `surface`, border `control_border`, label
  `label`, chevron 14 at the right, padding 12 (07, 28).
- **Switch:** 48 x 28, knob 22 inset 3. On: accent track, white knob. Off: `switch_off`
  (07).
- **Checkbox:** 16 x 16, radius 4. Checked: accent fill, white check. Unchecked:
  `control_border` at double strength (23, 19).
- **Slider:** track 6 high, radius 3; filled part accent, rest `track`; knob 18,
  `text` colour. Without a knob it is a read-only meter (28, 32).
- **Segmented control:** track height 36, radius 9, fill `field_fill`; segments height
  30, radius 8, inset 3, padding 12; active segment `selection_strong` with `text`,
  others `body` (28, 30).
- **Key cap:** height 24, radius 6, padding 8, fill `hover_fill`, border `text` at 16%,
  `caption` text (01, 33).
- **Tag:** height 18, radius 6, padding 6, fill `selection_strong`, `caption` text (29).
  Neutral tags use `hover_fill` and the code face (18 "DEV", 37).

### 8.3 Containers

- **Card:** radius 14, fill `raised`, border `hairline`. Rows inside are 64 apart: 63
  of content and a 1 px `separator`; row padding 19 (07, 28).
- **Accent card:** `accent_card_fill`, `accent_card_border`, with the emblem; used
  wherever Amity reports or offers something (17, 23, 31, 35).
- **Warning card:** `warning_fill`, `warning_border` (14, 22).
- **Tile:** radius 14, fill `text` at 4%, border `control_border`; selected: accent
  border 2 px and `selection` fill (14). Fact tiles are 52 high with a `micro` caption
  and a `label_strong` value (22, 38).
- **Icon tile:** 48 x 48 (36 in toasts), radius 12, tinted with the state colour (15,
  23, 01).
- **Avatar:** 48 circle, `violet_deep`, initial in `violet_soft` (14).

### 8.4 Lists, menus, tabs

- **Sidebar row:** height 38, 40 apart, radius 9, icon 18, label `label`; selected:
  `selection` fill, `text` colour (07).
- **Menu** (measured on 20): `#0F0D26` at 97% (nearly opaque glass), radius 14, border
  `text` at 12% (fainter than `control_border`), padding 6 inside the border. Header in
  capitals, Inter 12 / 500 without letter spacing, `muted`, 24 above the first row.
  Rows height 34, 35 apart, radius 8; symbol 16 in `accent_soft`, 10 from the row's
  edge; label `body` at 14 (37 from the row's edge with a symbol, 10.5 without); keys
  Inter 12 / 400 `muted`, 10.5 from the right. Highlighted row `selection_strong`.
  Separators `separator`, 1 px, 6 from the rows above and below and 6 in from their
  edges. Destructive rows in red 300 `#FCA5A5`, not `danger`. A recent file's name in
  the code face at 13. Shadow `shadow_menu`.
- **Table:** header row 36 with `overline` 12; rows 60; selected row `selection` (29).
- **Tabs in a tab row:** row height 38 on `sunken`; active tab on `surface` with a 2 px
  accent line on top; an unsaved file shows a dot (19).
- **Underline tabs:** active label `text` with a 2 px accent underline (18).

### 8.5 Windows

- **Frame:** radius 16, border `hairline`, `shadow_window`, content `surface`.
- **Title bar:** height 44, fill `raised`, 1 px `separator` below. Application icon 16
  at 20 from the left, title `window_title` after it. Controls at the right, 42 apart,
  the last one centred 25 from the edge: minimize (9 px line), maximize (10 px rounded
  square), close (8 px cross), 1.5 px strokes in `body` (07).
- **Status bar:** height 28, fill `raised`, 1 px `separator` above, `caption` text in
  `muted` (17, 19).
- **Sidebar:** width 260 in Settings, fill `sunken`, 1 px `separator` at the right (07).
- **Settings > Network & Wi-Fi (31):** the title row 36 with "Wi-Fi" (14 px in `body`)
  and a switch 12 after it at the right. 20 below: the connected network's card, 86
  high, radius 16; an icon tile 48 (accent at 22%, radius 12) with the Wi-Fi symbol 24
  in `violet_soft`; the name 17 px in weight 600, a 7 px `success` dot and "Connected"
  12 px in `success_text`; under them the address, security and band in the 13 px code
  face in `muted`; "Signal" and "Link speed" 12 px in `muted` over 15 px values in
  weight 600, starting 94 and 81.5 before "Details" (outlined, 36 high). 20 below: the
  accent card of Amity Cloud, fainter than elsewhere (the accent at 7%, border
  `violet_mid` at 30%), 65 high, the emblem 26, the title 14 px in weight 500, a
  6 px dot and the state 13 px in the state's colour, "Test" (outlined, 32 high). 20
  below: two columns 419 wide, 20 apart, each an `overline` heading and 10 below it a
  card: kept networks in rows 41 high (16 at the left, names 14 px, "Auto-join" 12 px
  in `muted`), and the connections in rows 54 high (15.5 at the sides, titles 14 px,
  lines 12 px in `muted`, outlined buttons 32 high, a dropdown 30 high, switches).

Applications draw their own frame, so each can have the layout its screenshot shows
(tabs in the title row for Terminal, a toolbar for Files). Windows of other
applications get the title bar above from the compositor.

### 8.6 Shell

- **Taskbar:** height 64, radius 20, glass, border `hairline`, 16 from the sides and 12
  from the bottom of the screen (01).
  - Amity button 48 x 48, radius 14, accent at 18% with the emblem.
  - Application buttons 48 x 48, 52 apart; the active one has `hover_fill` and a 16 x 3
    `violet_mid` bar 3 above its lower edge; other running applications have a 5 x 3
    `muted` bar.
  - Prompt 440 x 44, radius 14, fill `text` at 6%, border `prompt_border`, placeholder
    `body` in `muted`, key caps at the right 8 from the edge.
  - Agent state: 7 px dot in the state colour and a code-face label.
  - Status icons 18 across, 24 and 21 apart. The Wi-Fi symbol (01, 24): three arcs about the
    point (12, 20) of a 24 unit box, radii 15.75, 10.25 and 5, half-angles 44.5, 50 and
    55 degrees, stroke 2, round ends; the dot under them has a radius of 2.1. In the
    taskbar it is 17 across with its dot (01). It is a button 40 x 40, radius 10: clear,
    `text` at 6% under the pointer, the accent at 29% while the Wi-Fi picker is open (24).
  - Clock: `clock` over `micro`, right-aligned. It is a button 82 x 48 with radius 12
    that reaches 18 left and 10 right of its text: clear, `text` at 6% under the
    pointer, and the accent at 29% while the calendar is open, when the text stands 4
    further left and the date is in `body` (25).
  - Separators: 1 px `hairline`, 28 high.
- **Toast:** 344 wide, radius 16, glass, border `hairline`, padding 16, 20 from the
  screen edges; icon tile 36; title `label_strong`, detail in the code face, time
  `caption`; compact buttons (01).
- **Popup:** radius 22, border `text` at 12%, `shadow_popup`; 16 above the taskbar and
  16 from the screen's side, over its taskbar button. Its panel is `#0E0C22` at 92%
  over what the compositor blurs behind it (24, 25).
- **Calendar (25):** 720 x 430; padding 21 at the sides and 20.5 at the top; a column
  of 320 for the month and one of 338 for the rest, 20 apart.
  - Today: the weekday in 13 px `violet_soft`; the date in the display face, 26 px in
    weight 600.
  - The month's name 14 px in weight 600; two buttons 32 x 32, radius 8, 4 apart, fill
    `text` at 6% (11% under the pointer), chevrons 14 in `#E4E1F7`. Weekdays 13 px in
    `muted`. Days in boxes 42.3 x 36, 4 apart: numbers 13 px in weight 500 in
    `#E4E1F7`, tabular. Today's box is filled with the accent, radius 10, its number
    white in weight 600. A day with an event has a line of 2 in `violet_mid` along its
    box's lower edge that follows the box's corners.
  - Headings of the right column: `overline` at 12 px in `muted`.
  - Event cards 54 high, 8 apart, radius 12, fill `text` at 5%; a bar 3 x 33 in the
    calendar's colour 12 from the card's left; title 14 px in weight 500, the line
    under it 12 px in `muted`. Calendar colours in order: `#A78BFA`, `#60A5FA`,
    `#F0ABFC`, `#34D399`, `#FBBF24`.
  - World clocks: tiles 107, 108 and 107 wide, 57 high, 8 apart, radius 11, fill `text`
    at 5%; the city 12 px in `muted`; the time 16 px in weight 600, tabular.
  - Focus timer: a card 75 high, radius 14, the accent at 12%, border `violet_mid` at
    34%; symbol 22 in `violet_soft`; title 14 px in weight 600; two lines of 12 px in
    `body`; the time in the display face, 20 px in weight 500; a primary button 59 x
    34, radius 9, label 13 px in weight 600.
- **Control centre (09):** 414 x 449, radius 18, glass as the popups, 17 above the
  taskbar and 17 from the screen's right; padding 18. Tiles 184 x 60, 10 apart, radius
  14: on, the accent with white words (the line `#EDE6FD`); off, `text` at 6%. The
  symbol 18 at 15 from the tile's left, the title 14 px in weight 600 and the line 12
  px 13.5 after it. Four buttons 87 x 52, 10 apart, radius 14, `text` at 6%, symbols 18
  (the pencil 15). A card of `text` at 5%, radius 14, 76 high with two rows 12 apart: a
  symbol 15 in `body` and a slider of 6 without a knob in `violet_soft` on `#2A2750`. A
  card 50 high: "CPU" and "Memory" 12 px in `muted` with the share 12 px in weight 500
  at the right, meters of 4 in `violet_mid` and `#60A5FA`. The battery 16 and its line
  13 px in `body`; buttons 38 x 38, 6 apart, radius 10, the power one `danger` at 16%
  with its symbol in `danger`.
- **Notification column (09):** 380 wide, 17 left of the control centre, its cards from
  the panel's lower edge upwards, 10 apart: glass, radius 14, border `text` at 10%,
  padding 15; a symbol tile 32 (the kind's colour at 16%, radius 9), the title 14 px
  in weight 600, the line 13 px in `body`, the age 12 px in `muted` at the right; 66
  high, 106 with buttons 30 high (the first white with dark words, the others outlined).
  Above them "Notifications" 15 px in weight 600 and "Clear all" 12.5 px on `#535260`
  at 92%, radius 8.
- **Wi-Fi picker (24):** 380 wide, as high as what it shows (566 with a connected
  network, four others and one of them opened); its right edge 3 before its button.
  Padding 21 at the top and 17 at the sides; text that stands alone 5 further in.
  - Heading "Wi-Fi" in the popup title style at 18 px; the switch 48 x 28 at the right.
  - The connected network: a card 122 high, radius 14, the accent at 14%, border
    `violet_mid` at 38%. Its symbol 19 across with the dot in `#DDD6FE`, 14.5 from the
    card's left; the name 14 px in weight 600 12 below the card's top, the line under it
    12 px in `body`; Disconnect 85 x 30, radius 8, border `text` at 18%, 12 px in weight
    500. Under them, from 72.4 below the card's top: three figures 108 and 107.5 apart,
    the caption 12 px in `muted`, the value 12 px in weight 500 (the address in the code
    face).
  - "OTHER NETWORKS" in `overline` at 12 px in `muted`, 15 under the card.
  - Networks: rows 40 high, 5.2 apart, radius 13, `text` at 5% under the pointer; the
    symbol 19 across without the dot in `#E4E1F7` (arcs not reached at 32%), the name 14
    px in weight 500, a lock 13 in `muted` or "Open" 12 px in `muted` 10.5 from the
    right. An opened network: a card 132.5 high, radius 13, `text` at 5%, with its
    field 40 high (radius 11, `#100E1C` at 55%, border `violet_mid` at 50%, text 14 px,
    placeholder `#757575`, the eye 15 in `body`), then Cancel (13 px in `body`) and
    Connect (80.5 x 32, radius 8, the accent, 13 px in weight 600) 10.5 under it.
  - A line of `text` at 7% 14.4 under the list; under it "Join other network..." in 13
    px `body` and "Network settings" in 13 px `violet_soft`, underlined.
- **Dialog:** radius 22 to 24, nearly opaque on a scrim (5.2), border `text` at 10%,
  `shadow_dialog`, padding 28, large buttons right-aligned in the footer (14, 15, 23).
  The power dialog (14): 640 wide, radius 24, 150 from the top of a 900 high screen;
  choice tiles 112 high, radius 16, 12 apart, the chosen one with a 2 px accent border
  and an accent wash of 16%; the list of what would be lost in an amber card (fill 7.5%,
  border 40% of `warning`).
- **Dialog on the desktop (15):** 560 wide, radius 22, 170 from the top of a 900 high
  screen; the desktop is veiled (`veil::DIALOG`) and not blurred; the panel is `#100E26`
  at 92% over what the compositor blurs behind it, and casts `shadow_window`. Parts are
  20 apart.
  - Symbol tile 56, radius 16, the state colour at 14%, symbol 28 (here `danger`, the
    symbol in `#FCA5A5`). Title in the display face, 24 px in weight 600; a line of 14 px
    in `muted` under it. Text 15 px on lines of 23.25 in `body`.
  - Tiles 160 to 161 wide, 75 high, radius 12, 10 apart, fill `text` at 4%, border
    `text` at 12%; a check mark of 21 px in `success` over a label of 14 px in weight 500.
  - A card of what waits: 56 high, radius 12, accent at 10%, border `violet_mid` at 30%;
    symbol 16 and link in `violet_soft`, text 14 px in `#E4E1F7`.
  - Large buttons 44 high, radius 10, 10 apart, right-aligned.
- **Taskbar while Amity is offline (15):** in the prompt's place a field of the prompt's
  size with fill `text` at 3% and a dashed outline (1 px, `text` at 18%, dashes of 3 with
  gaps of 2, `amity_ui::dashed`), the cut cloud symbol at 16 and 14 px text in `muted`,
  centred in the bar. Amity's state: a 7 px dot in `danger` and the label in `#FCA5A5`.
  Without status icons and workspace the state is one line, followed by a separator.
- **Keyboard & shortcuts (33):** rows of the keyboard card 63 (with a description) and
  45 high. A slider between the words for its ends (12 px, `muted`), 12 apart and 604
  wide with them: track 8 high, filled part `violet_soft`, knob 18 and white. Rows of the
  list of shortcuts 57 high, names 14 px in weight 400. Key caps 25 high, radius 5.5,
  `text` at 8%, border `text` at 12.5%, 12 px in weight 400, 9 at each side of the text
  with the border, 4 apart. The keys of a row stand in a box that reaches 5 beyond them;
  while new keys are waited for it has a 1 px `violet_mid` border, radius 8, and a 3 px
  halo of the accent at 20%, the row is filled with the accent at 7.5%, and "Press new
  keys…" stands 13 left of the halo in 12 px `violet_soft`. The button of the heading:
  174 x 34, radius 8, `control_border`, a 14 px plus in `violet_soft`, 13 px label.
  "Talk to Amity": a card 65 high with a border of `violet_mid` at 30%, the emblem 25.
- **Scroll bar:** a thumb 6 wide and round, 3 from the edge, no rail: `text` at 18%
  while the pointer is over what scrolls, at 36% while it is on the bar or drags it,
  not drawn otherwise (no reference shows one; gaps.md 3.9).
- **Shortcut sheet (27):** the whole screen on a scrim (veil `#050412` at 75%), content
  64 from the sides and 41 from the top.
  - Title `display` (32 px); under it a line of 14 px in `body` with filled key caps (20
    high, radius 6.5, `text` at 10%, 12 px text). Search field 380 x 44, radius 12, `text`
    at 6%, border `violet_mid` at 40%, symbol 16 in `violet_soft`, placeholder in the
    browser's grey `#757575`. Close button 44 x 44, radius 12, `text` at 8%, symbol 20.
  - Cards 427, 426 and 427 wide, 251 high, 16 apart, radius 16: the panel colour
    `#100D25` at 85.5% over the scrim, border `text` at 10%. Headings 13 px in weight 600,
    upper case, not spaced out, `violet_soft`. Rows 38 apart, labels 14 px in `#E4E1F7`.
  - Key caps of the rows: 23 high, radius 5.5, `text` at 8%, border `text` at 15%, 12 px
    in weight 500, 8.95 at each side of the text, 4.4 apart.
- **Launcher (02):** 802 wide, 96 from the top, radius 24, on a scrim.
  - Field 56 high, radius 16, fill `text` at 5%, border `violet_mid` at 55%, always with
    the 4 px focus halo; emblem 34; text 18 px in weight 500; a compact primary button
    with the Return symbol.
  - Chips 30 high, radius 8, fill `text` at 4%, border `text` at 16%, text 12 px, symbols
    12 to 13 px in `violet_soft`, 8 apart.
  - Section labels 13 px in weight 600, upper case, **not** spaced out (unlike Settings).
  - Workspace cards 182 to 183 wide, 129 high, radius 14, 10 apart; symbol 28 px in the
    colour of its kind (web `#A78BFA`, game `#60A5FA`, mobile `#67E8F9`, design
    `#F0ABFC`); title 14 px in weight 600; details 12 px on lines of 17. Chosen: accent
    wash of 14.5%, border `violet_mid` at 50%.
  - Two columns of 370, 20 apart; rows 52 high, 4 apart, radius 10.5, highlighted with
    `text` at 6%. Project tile 32, radius 8, initials 12 px in weight 600, tinted by the
    project's kind. Shortcut tags 21 high, radius 5, fill `text` at 9%.
  - Footer 44 high, a shade lighter than the panel, key caps 19 high.
- **Desktop icon:** 104 x 104 cell, icon 36 to 48, label `small` in weight 500;
  selected: `selection` fill, accent border at 40%, radius 12 (01).

Launcher, lock screen, setup, control centre, overview, capture tool and the
applications use these parts. Their layout dimensions are recorded with each screen's
verification in `docs/design/verification/`.

## 9. Accessibility

- **Contrast.** Text meets WCAG 2.1 AA (4.5:1; 3:1 for text of 24 px or 19 px bold and
  for interface parts). Checked in `crates/amity-ui` unit tests for every text colour
  on every surface it is used on. One design value fails and is adjusted: white on
  `#8B5CF6` is 4.23:1, so filled buttons use `#8456F5` (4.54:1), which differs by seven
  levels of red and six of green.
- **Focus.** Every interactive part can take keyboard focus and shows it with a 2 px
  `violet_soft` ring (10.4:1 against `surface`) and a halo. The ring is drawn only for
  keyboard focus, not on mouse press.
- **Keyboard.** Tab and Shift+Tab move between controls; arrow keys move inside a
  group (menu, segmented control, tabs, list, grid); Enter or Space activates; Escape
  closes the innermost popup, menu or dialog.
- **Scaling.** Layouts hold from 100% to 200% output scale; text and icons are vector.
- **Reduced motion.** See section 7.
- **Colour is never the only signal.** State dots carry a label; destructive rows carry
  their wording; the unsaved dot has a tooltip.
