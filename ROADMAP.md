# Roadmap

Spectro is a free, open source Windows app that switches brightness, contrast,
gamma and digital vibrance on NVIDIA cards, by hand or when a game takes focus.

The settings window works, but on a mock display. The NVIDIA code is written and
has never run on real hardware. This page lists what is left, in order.

## 1. Test on a Windows PC with an NVIDIA card

Use `probe`, and write the findings in `docs/hardware.md`.

First session: run `probe list` and `probe status`. Set 55 / 70 / 2.0 in NVIDIA's
own settings and photograph a dark scene. Reset, run `probe set 55 70 2.0 --keep`,
compare, and check NVIDIA's sliders.

- [ ] Do our colours match NVIDIA's for the same values?
- [ ] Do the sliders follow us, in both the old Control Panel and the NVIDIA App?
- [ ] Does a game reset the colours? Test borderless and fullscreen.
- [ ] Does it work under HDR? If not, show a clear message.
- [ ] Do f.lux, Night Light or ICC loaders interfere?
- [ ] Does NVIDIA round as we do? Set 51 and 52 in its app and compare `probe status`.
- [ ] Is the driver's default vibrance what NVIDIA's app shows as 50?
- [ ] Is Tarkov's exe still `EscapeFromTarkov.exe`?

## 2. Tray app

Done when a profile works from the tray, and killing the app then starting it
again restores the display.

- [ ] Tray icon and native menu: profiles with Default first, Pause automatic
      switching, Settings, Quit
- [ ] Drive the NVIDIA backend from the tray process
- [ ] Named pipe between the settings window and the tray, for the current user
      only: `Preview`, `KeepPreview`, `CancelPreview`, `Apply`, `TurnOff`,
      `SetPaused`, `Recheck`, `Reload`, `GetStatus`
- [ ] Stop a preview if the settings window disconnects. The tray runs the
      15-second timer, so it works even if the window hangs
- [ ] Allow only one tray at a time, with a named mutex
- [ ] Save the original colours before the first change, and restore them on
      Quit, logoff and panic
- [ ] Restore them at launch after an unclean exit. Otherwise change nothing at
      launch
- [ ] `spectro --reset`, which applies Default when the screen is unreadable
- [ ] Reapply after sleep, display changes and driver resets
- [ ] Say so in the tray tooltip when the driver rejects a change
- [ ] Start with Windows, off by default
- [ ] Log the driver version with every failure

## 3. Automatic switching

The rules are in `core`. What is missing is telling it which game has focus.

- [ ] Listen with `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, …, WINEVENT_OUTOFCONTEXT)`
- [ ] Find the exe name with `CreateToolhelp32Snapshot`, never `OpenProcess`
- [ ] Reapply once shortly after a game gets focus, never in a loop
- [ ] List running programs in "Add profile"

## 4. Release

Done when a clean PC can install and uninstall it.

- [ ] README: what it does, that it changes display settings only, and that
      users are responsible for each game's rules
- [ ] Test on an ARM PC with an NVIDIA GPU. The undocumented driver calls may not
      exist there
- [ ] Per-user installer that needs no admin, and a winget package
- [ ] Code signing, since unsigned builds trigger SmartScreen. Look into
      SignPath Foundation and the Microsoft Store
- [ ] Check that the name is free on winget
- [ ] Ask Battlestate and BattlEye in writing before promoting it for Tarkov
- [ ] Measure the targets: tray idle under 15 MB and about 0% CPU, and a profile
      applied within 100 ms of a click

## Later

- Hotkeys
- Duplicating and reordering profiles

## Not planned

AMD or Intel cards, a Windows gamma ramp fallback, map detection, overlays,
crosshairs, filters or LUTs, scheduling, cloud sync, accounts, telemetry, or a
paid tier.
