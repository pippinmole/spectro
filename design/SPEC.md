# Spectro UI spec

Written from the HTML/CSS in this folder, for rebuilding natively with GPUI and
`gpui-component`. The HTML is a visual reference only: never embed it.

- The design decides how the UI looks. `../PLAN.md` decides architecture, scope
  and behaviour. Where they disagreed, see
  [Changes from the design](#changes-from-the-design), already applied below.
- All sizes are logical pixels.
- The design says **profile** where PLAN.md says **preset**. UI text says
  "profile"; code and config keep `preset`.

## Source files

Copied unchanged on 2026-12-30 from version `1798643369-92f1` of the
[Gammatray UI canvas](https://claude.ai/code/artifact/a5ccbb10-f088-4d0e-a504-de9724763cf9).
The pages load a `support.js` that belongs to the canvas, so they do not render
from this folder. View them at the link; read them here for exact values.

| File | What it is |
|---|---|
| `Window.dc.html` | The main window and every one of its views. **Source of truth** |
| `ui.css` | Tokens and control states. **Source of truth** |
| `Light`, `AddProfile`, `Settings`, `FirstRun`, `Empty`, `Unsaved`, `LivePreview`, `NoCard`, `Rejected`, `Paused`, `MinSize` | `Window` opened in one view |
| `TrayMenu.dc.html` | Tray menu |
| `StyleSheet.dc.html` | Tokens, control states, toast |
| `canvas.json` | Board positions and titles |
| `Main.dc.html`, `DirectionB.dc.html` | Superseded first directions. Do not build from these |

The mock-ups use the app's old name, Gammatray. The app is now called Spectro.

Profile names, games, exe names and values in the mock-ups are sample data. Do
not ship them (PLAN.md: no game-branded presets by default).

## Tokens

### Colour

| Token | Dark | Light | Use |
|---|---|---|---|
| `chrome` | `#141517` | `#ebecee` | Window and title bar |
| `side` | `#17181a` | `#ebecee` | Sidebar |
| `panel` | `#1c1d20` | `#f8f8f9` | Main panel, dialog, curve background, ring round slider thumb |
| `well` | `#141517` | `#ffffff` | Inputs, preview box, banner, game list |
| `line` | `#303338` | `#d3d5da` | Dividers, box borders, disabled outlines |
| `edge` | `#6f747d` | `#7d828b` | Input border, slider track, switch off, radio border |
| `ctl` | `#2e3136` | `#e0e2e5` | Button |
| `ctl-h` | `#3a3e44` | `#d2d5d9` | Button, hover |
| `ctl-p` | `#25282c` | `#c6c9ce` | Button, pressed |
| `sel` | `#2c2f34` | `#dcdee2` | Selected row; hover on ghost buttons, links and list options |
| `text` | `#eceded` | `#1b1c1f` | Text |
| `muted` | `#a9adb4` | `#555a63` | Secondary text, input border on hover, slider default mark |
| `dis` | `#8b9098` | `#6b7079` | Disabled text, neutral curve, idle status dot |
| `grid` | `#2b2e33` | `#e3e5e8` | Curve grid |
| `accent` | `#82aeef` | `#2b62b5` | Primary button, slider fill, switch on, focus ring, curve |
| `accent-h` | `#9bbff3` | `#24549c` | Primary, hover |
| `accent-p` | `#6d9ce2` | `#1d4684` | Primary, pressed |
| `ink` | `#14161a` | `#ffffff` | Text on accent, knob of a switch that is on |
| `thumb` | `#eceded` | `#2b2d31` | Slider thumb |
| `warn` | `#e0b060` | `#855600` | Warning |
| `err` | `#f0908a` | `#b3261e` | Error |
| `scrim` | `rgba(8,9,10,.64)` | `rgba(40,42,46,.48)` | Behind the dialog |

The knob of a switch that is off is `#ffffff` in both themes. There are no
gradients or shadows.

### Type

IBM Plex Sans, falling back to Segoe UI. Tabular figures everywhere. The design
loads the font from Google; the app must bundle weights 400, 500 and 600 (SIL
OFL 1.1, include its licence) and never fetch it.

| Size / line | Weight | Use |
|---|---|---|
| 24 / 32 | 600 | First-run title |
| 20 / 24 | 600 | Profile name, dialog title, message title, Settings title (40 line) |
| 14 / 16 | 400 | Text and controls |
| 14 / 16 | 500 | Slider labels, status title, banner title, links |
| 14 / 16 | 600 | App name, primary button |
| 14 / 24 | 400 | Paragraphs in messages and first run (headings 600) |
| 12 / 16 | 400 | Help text, game name under a profile, preview labels |

### Spacing

| px | Use |
|---|---|
| 4 | Label to its slider |
| 8 | Between controls, icon to text |
| 16 | Between groups, panel top and bottom |
| 24 | Panel sides, dialog padding |
| 32 | Between slider columns |

### Corner radius

| px | Use |
|---|---|
| 4 | Tone strips, curve, tray menu rows |
| 6 | Buttons, inputs, rows |
| 8 | Window, preview box, dialog, banner, game list; top-left of the main panel |
| 12 | Switches |

## Components

Focus on every control is a 2px `accent` outline, 2px outside the edge, for
keyboard focus only.

| Component | Default | Hover | Pressed / selected | Disabled | Error |
|---|---|---|---|---|---|
| **Primary button**: 32 high (40 on first run), 24 side padding, radius 6, weight 600 | `accent`, `ink` text | `accent-h` | `accent-p` | No fill, 1px inset `line`, `dis` text | – |
| **Button**: 32 high, 16 side padding, radius 6 | `ctl` | `ctl-h` | `ctl-p` | No fill, 1px inset `line`, `dis` text | – |
| **Ghost button / row**: radius 6 | No fill | `sel` | `sel` when selected | – | – |
| **Link button**: 24 high, 8 side padding, weight 500, underline offset 3 | No fill | `sel` | – | – | – |
| **Input / select**: 32 high, 8 side padding, radius 6, 1px border | `well`, `edge` border | `muted` border | – | `dis` text, `line` border | `err` border, 2px in total |
| **Switch**: 40 x 24, radius 12, 16 knob inset 4 | Off: `edge`, white knob. On: `accent`, `ink` knob at right | – | – | No fill, 1px inset `dis`, `dis` knob | – |
| **Radio**: 16, 2px `edge` border on `well` | – | – | Selected: 5px `accent` ring | – | – |

**Slider.** Hit area 24 high. Track 8 high, radius 4, `edge`, with `accent` from
the left to the thumb. Thumb 8 x 20, radius 4, `thumb`, with a 2px `panel` ring.
Disabled is 50% opacity. For a position `t` from 0 to 1, the thumb centre is at
`4 + (width - 8) * t`. A 1 x 4 `muted` mark sits just under the hit area at the
default value.

| Slider | Range | Step | Default | Shown as |
|---|---|---|---|---|
| Brightness | 0–100 | 1 | 50 | Whole number |
| Contrast | 0–100 | 1 | 50 | Whole number |
| Gamma | 0.30–2.80 | 0.01 | 1.00 | Two decimals |
| Digital vibrance | 0–100 | 1 | 50 | Whole number |

The number box beside each slider is 64 wide, right-aligned, with no spinner. It
applies while typing if the value is in range, and clamps when it loses focus.

**Icons** are 16 x 16 outlines, 1.5 stroke (tick 2, game list 1.25), in the
current text colour. Paths are in the source. The app mark is a circle with its
right half filled.

## Screens

### Window frame

960 x 640 by default, 800 x 560 minimum. Custom title bar, 40 high.

- **Sidebar**: 224 wide, or 208 when the window is narrower than 900. App mark
  and name (40 high), scrolling list (8 padding), then a footer with "Add
  profile" (40 high) and a 40 x 40 settings gear.
- **Profile row**: 48 high. 16-wide slot for an `accent` tick when that profile
  is on; name, with a 6px `muted` dot after it when it has unsaved changes; game
  name below at 12px, or "No game". Long text ends in an ellipsis.
- **Title bar**, right of the sidebar: 24 left padding, 8px status dot, status
  title, reason in `muted` (truncates first), link button. Then minimise,
  maximise and close, 48 x 40 each. Close is labelled "Close to tray".
- **Main panel**: `panel`, top-left radius 8, padding 16 top and bottom, 24 at
  the sides, 16 between groups. Scrolls if needed.

### Status

| State | Dot | Title | Reason | Link |
|---|---|---|---|---|
| Profile on | Filled `accent` | "{name} is on" | "Manual, turned on from the tray" / "Manual, turned on from this window" / "Automatic, for {game}" | Turn off |
| Previewing | Hollow `accent` | "Previewing {name}" | "{other} comes back when you stop", or "Not saved or applied yet" | Stop preview |
| Default on | Filled `accent` | "Default is on" | As for "Profile on", or "Automatic, after {game}" | – |
| Nothing applied yet | Hollow `dis` | "No profile is on" | "Your display is using its normal colours" | – |
| No card or driver | Hollow `warn` | "Can't change colours" | "No NVIDIA card or driver found" | – |

First match wins, in this order: no card, previewing, on, nothing applied.
"Previewing" needs live preview on, and the selected profile either not on or
with unsaved changes.

### Editor

Top to bottom:

1. **Header**: name as an editable field (up to 232 wide, 40 high, 20px
   semibold), "Unsaved changes" in `muted` when dirty, then Reset, Save
   (disabled unless dirty) and Apply (primary). Reset sets 50 / 50 / 1.00 / 50
   and marks the profile dirty; it does not save.
2. **Banner**, only when needed. See [States](#states).
3. **Preview box**: `well`, 1px `line`, radius 8, 15 padding, 24 gap. Grows to
   fill, from a 184 base.
   - Left, up to 232 wide: output against input. 4 x 4 `grid` lines, dashed
     (4, 4) `dis` neutral diagonal, 2px `accent` curve. "Dark" and "Bright"
     below.
   - Right (1.6 times the flex): "Dark tones, normal" strip above a "Dark tones,
     with {name}" strip. Each has 10 equal greys for inputs `i * 7 / 255`, `i`
     from 0 to 9. Below, the "Live preview" switch and "Hold to compare".
4. **Sliders**: 2 x 2 grid, 8 row gap, 32 column gap, in the order of the table
   above.
5. **Game and monitor**: 1px `line` above, then two equal columns, 32 gap. Game
   has the "Use automatically" switch on its label row, disabled for "No game".
   Turning it on for one profile turns it off for that game's others. Monitor
   lists each monitor, marks the primary, and ends with "All monitors".

The curve and strips must use the ramp function in `core`, not the formula in
`Window.dc.html`. They match for the Labs values (within 0.001) but drift apart
below 50 contrast (by up to 0.16 near black).

**Hold to compare** shows normal colours only while held by pointer, Space or
Enter, and ends on release, pointer leaving or loss of focus. While held, the
curve goes neutral and the second strip's label reads "Showing normal colours".

### Add profile

Dialog over `scrim`: 480 wide, up to 528 high, 24 padding, 16 gap, radius 8.

- Name, placeholder "For example, Night raids".
- Game, with "Running now" at the right: a scrolling radio list, 40 per row,
  icon, name and exe. The last option is "No game, I'll switch by hand". Then
  "Browse for an .exe".
- Start from: "Normal colours", or "Copy of {profile}".
- Cancel, and "Add profile" (primary, disabled while the name is blank). Adding
  selects the new profile in the editor.

### Settings

Same frame, gear selected, no profile row selected. Rows are at least 56 high
with a 1px `line` above; label with 12px help text below.

| Row | Help text | Control |
|---|---|---|
| Start with Windows | Opens in the tray, without a window | Switch. Drawn on, but **off** by default (PLAN.md) |
| Automatic switching | Turns a profile on when its game gets focus | Switch, same state as the tray's pause |
| Restore colours when the game loses focus | Goes back to Default | Switch, on by default |
| Theme | – | Select, 176 wide: Dark, Light, Same as Windows |
| Profiles file | Back up your profiles or move them to another PC | Import, Export |
| About Spectro | Version {version}. Free and open source, GPL-3.0 | Source code |

### First run

No sidebar and no status; the app name sits in the title bar. Centred column, up
to 480 wide, 32 gap: "Before you start", three heading-and-paragraph pairs (24
apart), then "Got it" (40 high), which leads to the empty state. Use the wording
in `Window.dc.html`, except the last paragraph, which becomes: "Right-click the
tray icon and choose Default to get your normal colours back."

### Tray menu

280 wide, rows 32 high. Profiles in one flat list, Default first, with a tick on the active one;
separator; "Pause automatic switching"; separator; "Settings",
"Quit". This is a native menu, so the drawn colours and sizes are only a guide.

### Toast

Dropped. If the driver rejects a switch while the window is closed, the tray
icon's tooltip says so, and the banner shows when the window next opens.

## States

| State | What changes |
|---|---|
| **Only Default** | Default in the sidebar, then "No profiles yet". Message: "Add your first profile", button "Add profile" |
| **Unsaved changes** | Dot in the sidebar, "Unsaved changes" in the header, Save enabled |
| **Live preview on** | Switch on, status shows "Previewing" |
| **No NVIDIA card or driver** | Message replaces the editor: `warn` triangle, "No NVIDIA card or driver found", "Check again" (primary) and "Get the driver". Sidebar still lists profiles |
| **Driver rejected the change** | Banner, `err` border and icon: "The NVIDIA driver rejected this change. {name} is still on." or "Your display hasn't changed." Buttons "Report a problem" (link), "Copy details" (ghost) and "Try again" |
| **Automatic switching paused** | Banner, `line` border, pause icon: "Automatic switching is paused. You can still switch from the tray." Button "Resume" |
| **On automatically** | Status reads "Automatic, for {game}" |

Rejected wins over paused if both apply. Banner: at least 48 high, `well`, radius
8. Messages: centred, up to 400 wide, 32px icon, 20px title, 24-line text.

## Changes from the design

Decided on 2026-12-30. These override the HTML in this folder.

| Topic | Decision |
|---|---|
| Hotkeys | None for now: no preset, "next preset" or reset hotkey. Remove the Settings row, the tray shortcut and the first-run mention |
| Sidebar and tray list | Flat, as drawn |
| Default | A built-in profile with NVIDIA's own default values (50 / 50 / 1.00 / 50). Always first in the list, not editable or deletable |
| Game loses focus | Goes back to Default, never to the previous profile |
| Turn off | The link in the title bar switches to Default. The tray has no "Turn off", because its Default row does the same |
| Live preview | Undoes itself 15 seconds after the last change unless kept, and the switch turns off. While it counts down, the status reason reads "Goes back in {n} s" with "Keep" beside "Stop preview" |
| Toast | Dropped. See [Toast](#toast) |
| Tray menu | Native menu through `muda`. Same tick and order, with Default first and no "Turn off"; Windows decides the look |
| Buttons that act on the display | The settings window sends `Apply`, `KeepPreview`, `TurnOff`, `SetPaused` and `Recheck` to the tray |
| Driver errors | The banner also has a "Report a problem" link to the issue tracker |

## Not drawn

Built in milestone 3 without a design. Change these if you want them otherwise:

| Topic | What it does |
|---|---|
| Default selected | Same editor with every control disabled, except Apply, "Live preview" and "Hold to compare" |
| Deleting a profile | Right-click it, or press Delete, then confirm |
| Unsaved changes | Kept per profile while the window is open. Closing asks: Cancel, "Don't save" or Save |
| Apply | Saves any changes first, then turns the profile on |
| Failed save | Red banner: "Your changes couldn't be saved.", and the changes stay in the window |
| Import and export | The result replaces the row's help text. Identical profiles are skipped, and a changed one is added beside yours, never over it |
| Vibrance refused, colours accepted | Red banner: "Digital vibrance couldn't be changed. The other colours were." |
| Monitor not connected | Stays in the list as "Not connected ({id})" |
| Blank name | Red border; Save and Apply are disabled |

Still open:

- Duplicating or reordering profiles
- HDR message, if the milestone 2 tests show one is needed
- How the 0–100 vibrance slider maps onto the driver's own range, which PLAN.md
  says to read from the driver
