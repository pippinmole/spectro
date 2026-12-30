# Display preset switcher: build plan

Working name: `gammatray` (placeholder; check it is free on GitHub, crates.io and winget before publishing).

## Goal

A free, open source, native Windows tray app that switches brightness, contrast, gamma and digital vibrance presets by hand, or automatically when a game takes focus.

Principles:
- No paid tier, preset limits, accounts or telemetry.
- No webview, V8 or .NET runtime.
- Never touches a game: no injection, hooks inside games, overlays, memory reads or handles to game processes.
- Always leaves the display as it found it.

## v1 scope

In:
- Unlimited presets in a flat list, each linked to a game or to none
- A built-in Default preset with NVIDIA's own default values: brightness 50, contrast 50, gamma 1.00, and the driver's default vibrance (shown as 50). Always first in the list; cannot be edited or deleted
- Tray menu: Presets (Default first), Pause auto-switching, Settings, Quit. Picking Default is "off"
- Per-game default preset, applied on focus; back to Default on focus loss (a setting, on by default)
- Per-monitor targeting
- Digital vibrance on NVIDIA
- Live preview in settings, which undoes itself after 15 seconds unless kept
- Import/export of presets as TOML
- Start with Windows, off by default

Out: hotkeys of any kind (planned for later), AMD and Intel support, map detection, overlays, crosshairs, filters/LUTs, scheduling, HDR tone changes, cloud sync.

**NVIDIA only.** If no supported NVIDIA driver or display is found, show a clear message and change nothing. There is no Windows gamma ramp fallback.

## Unknowns that need the Windows machine

Settle these in milestone 2, before polishing anything. Nothing below has been run on hardware by us yet; it comes from reading other projects' source.

1. **Does the NVAPI backend work on this GPU and driver?** Apply 55/70/2.0 and compare by eye with the same values set in NVIDIA's own settings.
2. **Do NVIDIA's sliders follow us?** Check the old Control Panel and the newer NVIDIA App separately. The reports we have are about the Control Panel.
3. **Does a game reset it?** Test borderless and fullscreen with another game first, then Tarkov.
4. **HDR:** one project reports that NVIDIA's own sliders work under HDR while the Windows ramp does not; another says its NVAPI engine needs SDR. Test it, and show a clear message if it fails.
5. **Do other tools interfere?** Check behaviour with f.lux, Night Light and ICC loaders running.
6. **Does NVIDIA round?** The registry holds whole numbers, so one slider step (0.4) does not always change the stored value: 50 and 51 both give 100. We use the rounded values for the driver call too. Set 51 and 52 in NVIDIA's app and compare what `probe status` shows.
7. **Vibrance range:** check that the default `probe status` reports is what NVIDIA's app shows as 50.

## Architecture

Cargo workspace:

| Crate | Purpose | Runs on Mac |
|---|---|---|
| `core` | Preset model, TOML config and migrations, ramp maths, switching state machine, `DisplayBackend` trait, mock backend | Yes |
| `platform-win` | NVAPI colour and vibrance, NVIDIA registry sync, monitor enumeration, focus events, autostart | Type-check only |
| `ui` | GPUI settings window, written against `core` | Yes, with the mock |
| `app` | Single binary: tray by default, settings with `--settings` | Partly |
| `probe` | Command-line tool to capture and test ramps on real hardware | Type-check only |

### Two processes, one binary

The tray process owns all display state and never loads the GUI toolkit. "Settings" launches the same exe with `--settings`, which exits fully when closed. This keeps idle memory low.

- Settings talks to the tray over a named pipe restricted to the current user: `Preview`, `KeepPreview`, `CancelPreview`, `Apply`, `TurnOff`, `SetPaused`, `Recheck`, `Reload`, `GetStatus`.
- If settings disconnects mid-preview, the tray restores the previous state.
- The tray also runs the 15-second preview timer, so it works even if the settings window hangs. Each change restarts it; `KeepPreview` stops it.
- A named mutex enforces a single tray instance.

### Backend trait

```rust
pub trait DisplayBackend {
    fn displays(&self) -> Result<Vec<Display>>;
    fn snapshot(&self, id: &DisplayId) -> Result<DisplayState>;
    fn apply(&mut self, id: &DisplayId, adj: &Adjustment) -> Result<Applied>;
    fn restore(&mut self, id: &DisplayId, state: &DisplayState) -> Result<()>;
}
```

`Applied` reports that the driver accepted the values. It is not proof of what is on screen, because the live curve cannot be read back.

### Suggested crates

`windows`, `tray-icon`, `muda`, `gpui`, `gpui_platform`, `gpui-component`, `serde`, `toml`, `thiserror`, `tracing`. Check current versions and licences when adding them. Run a normal Win32 message loop on the tray's main thread.

## Colour backend: NVAPI

Same driver call as NVIDIA's Control Panel, according to nvBrightness, which worked it out. `NvAPI_DISP_SetTargetGammaCorrection` is undocumented.

Load `nvapi64.dll` from System32 only, get `nvapi_QueryInterface`, then resolve by ID:

| Function | ID |
|---|---|
| `NvAPI_Initialize` | `0x0150E828` |
| `NvAPI_GetErrorMessage` | `0x6C2D048C` |
| `NvAPI_DISP_GetDisplayIdByDisplayName` | `0xAE457190` |
| `NvAPI_DISP_SetTargetGammaCorrection` | `0x7082A053` |
| `NvAPI_SYS_GetLUIDFromDisplayID` | `0xD4A859F2` |
| Display handle from display ID | `0x96437923` |
| `NvAPI_GetDVCInfoEx` / `NvAPI_SetDVCLevelEx` (vibrance) | `0x0E45002D` / `0x4A82C2B1` |

```rust
#[repr(C)]
struct GammaCorrection {
    version: u32,            // size_of::<Self>() | (1 << 16)
    ramp: [[f32; 3]; 1024],  // RGB, 0.0-1.0
    unknown: u32,            // must be 1
}
// unsafe extern "C" fn(display_id: u32, *mut GammaCorrection) -> i32   (0 = OK)
```

**Units.** NVIDIA stores brightness and contrast as 80-120 with 100 neutral, and gamma times 100:

```
stored_b = 100 + (slider_b - 50) * 0.4
stored_c = 100 + (slider_c - 50) * 0.4
stored_g = gamma * 100
```

So 55 / 70 / 2.0 is stored as 102 / 108 / 200.

**Curve**, for i in 0..1024:

```
x = i / 1023 - 0.5
c = (stored_c - 100) / 100
x = if c <= 0 { x * (1 + c) } else { x / (1 - c) }
y = clamp(x + 0.5 + (stored_b - 100) / 100, 0, 1)
out = y ^ (100 / stored_g)
```

**Keeping NVIDIA's sliders in sync.** After the driver call succeeds, write DWORDs under
`HKCU\Software\NVIDIA Corporation\Global\NVTweak\Devices\<id>-0\Color`:

- `3538946`-`3538948`: brightness R, G, B
- `3538949`-`3538951`: contrast R, G, B
- `3538952`-`3538954`: gamma R, G, B
- `NvCplGammaSet` = 1

`<id>` is the second DWORD of the GUID from `GetLUIDFromDisplayID`, XOR `0xF0000000`, in decimal. Missing values mean neutral.

- The registry alone does not change the screen; the driver call does.
- The driver may reapply these values at startup, so restoring must reset them too.
- There is no known way to read the live curve back. Treat the registry as "last requested", not proof of what is on screen.
- An open Control Panel only re-reads values when its colour page is reopened. Do not automate its window in v1.

### Tests

- Neutral settings give an identity curve
- Output is non-decreasing and within 0-1 for every slider combination
- 55/70/2.0 converts to 102/108/200, and a 10% input gives about 0.29
- `size_of::<GammaCorrection>()` is 12296

## Switching

- Listen with `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, ..., WINEVENT_OUTOFCONTEXT)`.
- Map PID to exe name with `CreateToolhelp32Snapshot`. Do not call `OpenProcess` on the game.
- Debounce by about 300 ms so alt-tab does not flicker.
- Priority: preview > manual choice > game rule > Default. Never fall back to the previously used preset.
- A manual choice lasts until the user picks Default or the matched game loses focus. Remember the last preset picked by hand in each game, until the app quits, and bring it back the next time that game gets focus.
- The live curve cannot be read, so reapply once shortly after the game gains focus, and after display changes. Do not reapply in a loop.

### Reference: how others detect games

- **tarkov-auto-nvidia-settings** is the reference for automatic switching; see `Program.cs`. It looks for the `EscapeFromTarkov` process every 3 s, applies its preset when found and restores on exit. An optional `focusOnly` mode checks the foreground window every 100 ms and is marked experimental. Our design uses focus events instead of polling, and covers any game with several presets each.
- **NvidiaColorProfile** has no automatic switching. It is the reference for the driver calls (`src/nvidia.rs`), hotkeys and tray.

## Restoring safely

- Before the first change, save NVIDIA's nine registry values (noting any that were absent), `NvCplGammaSet` and vibrance.
- Picking Default, or a game losing focus, applies the Default preset, not the saved values.
- Restore the saved values on Quit, logoff and panic. Change nothing at launch until a preset is applied.
- On launch, if an unclean-shutdown marker exists, restore the saved state first.
- Provide `gammatray --reset`, which applies Default, for when a preset makes the screen unreadable.
- Re-enumerate and reapply after sleep, display changes and driver resets.

## Config

`%APPDATA%\gammatray\config.toml`, written atomically (temp file, then rename), keeping one backup.

```toml
version = 1

[settings]
automatic = true              # false while paused
restore_on_focus_loss = true

[[games]]
name = "Escape from Tarkov"
exe = ["EscapeFromTarkov.exe"]
default_preset = "tarkov-labs"
auto = true

[[presets]]
id = "tarkov-labs"
name = "Labs"
game = "Escape from Tarkov"
brightness = 55
contrast = 70
gamma = 2.0
vibrance = 50
displays = "primary"
```

Confirm the exe name on Windows.

## UI

If a design has been handed off, it is the source of truth for layout, spacing, colour and states, and this section is the fallback. The design is HTML/CSS: recreate it with GPUI and `gpui-component`. Do not embed HTML or add a webview.

One window with three areas: games and presets on the left, the selected preset on the right (four sliders with numeric entry, game, monitor), app settings behind a gear icon. Use `gpui-component` widgets with a custom theme, light and dark. Show a ramp curve preview, and a compare toggle for before/after.

### Why GPUI

Discord's Phoenix client and the Zed editor both use it. It is Apache-2.0 and renders natively, with no webview. It got its own repository and crates.io release (0.3.0) in December 2026.

- It is pre-1.0 with breaking changes. Pin exact versions and commit `Cargo.lock`.
- Before writing any UI, confirm that the pinned `gpui-component` and `gpui` versions work together.
- Keep GPUI types inside the `ui` crate, so the toolkit can be swapped. Fallback: egui.
- It must never be initialised in the tray process.
- First UI task: one window with four sliders, built and launched on both macOS and Windows CI. If that is not working after two days, switch to egui.

## Digital vibrance

Uses the DVC calls in the table above. Read min, max and default from `GetDVCInfoEx` rather than assuming 0-100.

## Surviving driver updates

These calls are undocumented, so any driver update could break them.
- If a function ID does not resolve or a call fails, disable that feature, tell the user plainly, and link to the issue tracker.
- Never patch, hook or inject into NVIDIA's software.
- Keep all of this in one module, and log the driver version with every failure.

## Working from the Mac

```sh
rustup target add x86_64-pc-windows-msvc
cargo test -p core
cargo run -p app -- --settings                    # real config file, mock display
cargo run -p ui --example demo -- rejected        # one of the design's states, sample data
cargo run -p ui --example demo -- --shots shots   # a picture of every state
cargo check -p platform-win -p probe --target x86_64-pc-windows-msvc
```

Linting `ui` and `app` for Windows on a Mac needs `llvm-rc` (`brew install llvm`), because GPUI embeds a Windows resource file. Building them needs Windows, so CI does that. Put Windows-only dependencies under `[target.'cfg(windows)'.dependencies]`. For a full Windows build, use GitHub Actions on `windows-latest` and upload the exe as an artifact (`cargo-xwin` is the local option). CI and VMs have no real NVIDIA display, so they prove it builds, not that colours work.

## Milestones

| # | Work | Where | Done when |
|---|---|---|---|
| 0 | Workspace, licence, CI (fmt, clippy, test, Windows build) | Mac | CI produces an exe |
| 1 | `core`, state machine, mock backend, `probe` | Mac | Tests pass; probe exe builds |
| 2 | Run `probe`, settle the unknowns above | **Windows + NVIDIA** | Findings in `docs/hardware.md`; maths confirmed or corrected |
| 3 | Settings UI on the mock backend | Mac | Presets can be created, edited, previewed and exported |
| 4 | Tray, NVAPI backend, restore logic | Write on Mac, verify on Windows | Labs preset works from the tray; killing the app then relaunching restores the display |
| 5 | Auto-switching and vibrance | Write on Mac, verify on Windows | Focus changes switch and revert reliably |
| 6 | Installer, winget, README, release | Either | A clean machine can install and uninstall |

Milestone 3 does not depend on 2, so do 0, 1 and 3 while away from Windows. Do not mark 4 or 5 done without a real hardware test.

### `probe` commands

`list`, `status` (driver version, which function IDs resolve, saved NVIDIA values), `set <b> <c> <g>`, `vibrance <n>`, `restore`. `set` saves the originals first and restores automatically after 15 seconds unless `--keep` is passed. `vibrance` does the same. `--display <id>` changes a display other than the primary one. The originals are kept in `%LOCALAPPDATA%\gammatray\probe-saved.toml` until `restore` succeeds.

First hardware session: `list` and `status`; then set 55/70/2.0 in NVIDIA's own settings and photograph a dark scene; reset; run `probe set 55 70 2.0 --keep`, compare, and check NVIDIA's sliders.

## Targets

- Tray process idle under 15 MB private memory and about 0% CPU
- One portable exe, plus a per-user installer that needs no admin
- Preset applied within 100 ms of a click

These are goals to measure, not claims for the README until measured.

## Licence and prior art

- GPL-3.0-or-later (decided), so distributed forks must stay open.
- [NvidiaColorProfile](https://github.com/Cristiaaaaan/NvidiaColorProfile) (Rust) and [nvBrightness](https://github.com/pbatard/nvBrightness) (C++) are GPL-3.0-or-later: reuse is fine, but keep their copyright notices and credit both. The colour backend above comes from them.
- [tarkov-auto-nvidia-settings](https://github.com/portyporty/tarkov-auto-nvidia-settings) (C#; the `.bat` files only launch it) has no licence file: learn from its behaviour, but do not copy its code.
- Gamma Manager is CC0: free to reuse.
- DispHub is GPL-3.0: reuse only if this project stays GPL-compatible.
- ScreenTuner is PolyForm Noncommercial: do not copy its code.
- Check the licence of anything else before reading code across.

## Anti-cheat and distribution

- In 2023 Battlestate Games blocked DWM_lut in Tarkov and warned that similar programs could lead to bans. This app works differently, but that is not approval.
- The app does not call the NVIDIA App. It calls NVIDIA's driver library (`nvapi64.dll`) and saves the values where NVIDIA's Control Panel keeps them. Describe it accurately when asking.
- The maintainer will test on their own Tarkov account, after testing other games first.
- Ask Battlestate and BattlEye in writing before promoting it for Tarkov. Never write "undetectable" or "ban-safe".
- README and first run: say it changes display settings only, and that users are responsible for each game's rules.
- Ship no game-branded presets by default until there is an answer.
- Unsigned builds trigger SmartScreen. Look into SignPath Foundation (free signing for open source) and the Microsoft Store. Publish checksums either way.

## Instructions for Claude Code

1. Read this file, then do milestones 0, 1 and 3 in order, stopping for review after each.
2. Keep `unsafe` inside `platform-win`, with a safety comment on every block.
3. Do not invent NVAPI IDs or struct layouts. Use the ones here, or cite a source.
4. Mark anything not tested on real hardware as unverified.
