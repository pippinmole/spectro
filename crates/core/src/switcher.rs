//! Decides which preset should be on. It never touches a display: the tray
//! passes events in, then calls [`Switcher::poll`] and applies what it returns.
//!
//! Priority: preview, then a manual choice, then the focused game, then Default.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::{Adjustment, Config, DisplayTarget};

/// Focus must settle for this long, so that alt-tab does not flicker.
const DEBOUNCE: Duration = Duration::from_millis(300);
/// Games may reset the colours as they start, so apply once more after this.
const REAPPLY: Duration = Duration::from_secs(2);
/// A preview nobody keeps undoes itself, in case the screen is unreadable.
const PREVIEW: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Choice {
    /// The built-in preset with NVIDIA's own default values.
    Default,
    /// ID of a preset in the config.
    Preset(String),
}

/// Where a manual choice was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    Tray,
    Window,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    Manual(Origin),
    /// The named game got focus.
    Game(String),
    /// The named game lost focus.
    AfterGame(String),
}

/// What the displays should show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Nothing has been turned on yet: leave or put displays as they were found.
    Original,
    /// NVIDIA's defaults, on every display the app has changed.
    Default,
    Set {
        adjustment: Adjustment,
        displays: DisplayTarget,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("there is no preset with the ID {0:?}")]
pub struct UnknownPreset(String);

struct Preview {
    adjustment: Adjustment,
    displays: DisplayTarget,
    ends: Option<Instant>,
}

pub struct Switcher {
    config: Config,
    /// Exe in the foreground, once settled.
    foreground: Option<String>,
    pending: Option<(Option<String>, Instant)>,
    /// The game that last got focus and has not lost it. Frozen while paused.
    game: Option<String>,
    preview: Option<Preview>,
    manual: Option<(Choice, Origin)>,
    automatic: Option<(Choice, Reason)>,
    /// Why Default is on when nothing else is. `None` until something has been
    /// turned on, because the app changes nothing before then.
    fallback: Option<Reason>,
    /// What was picked by hand in each game, so that alt-tab brings it back.
    last_used: HashMap<String, Choice>,
    reapply: Option<Instant>,
    applied: Target,
}

impl Switcher {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            foreground: None,
            pending: None,
            game: None,
            preview: None,
            manual: None,
            automatic: None,
            fallback: None,
            last_used: HashMap::new(),
            reapply: None,
            applied: Target::Original,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The window in front now belongs to this exe, or to nothing known.
    pub fn focus(&mut self, exe: Option<&str>, now: Instant) {
        if self.game_of(exe) == self.game_of(self.foreground.as_deref()) {
            self.pending = None;
            return;
        }
        // Moving between windows of no interest must not restart the wait.
        let due = match &self.pending {
            Some((waiting, due)) if self.game_of(waiting.as_deref()) == self.game_of(exe) => *due,
            _ => now + DEBOUNCE,
        };
        self.pending = Some((exe.map(Into::into), due));
    }

    /// Turns a preset on by hand. Picking `Default` is "off".
    pub fn pick(
        &mut self,
        choice: Choice,
        origin: Origin,
        now: Instant,
    ) -> Result<(), UnknownPreset> {
        if let Choice::Preset(id) = &choice
            && self.config.preset(id).is_none()
        {
            return Err(UnknownPreset(id.clone()));
        }
        self.preview = None;
        if choice == Choice::Default && self.game.is_none() {
            // Off, with no game to override: leave nothing in the way of the next one.
            self.manual = None;
            self.automatic = None;
            self.fallback = Some(Reason::Manual(origin));
        } else {
            self.manual = Some((choice, origin));
        }
        self.reapply = Some(now);
        Ok(())
    }

    /// Pauses or resumes automatic switching. What is on stays on.
    pub fn set_paused(&mut self, paused: bool, now: Instant) {
        self.config.settings.automatic = !paused;
        self.follow_focus(now);
    }

    /// Shows values that are not saved. Each call restarts the countdown.
    pub fn preview(&mut self, adjustment: Adjustment, displays: DisplayTarget, now: Instant) {
        self.preview = Some(Preview { adjustment, displays, ends: Some(now + PREVIEW) });
    }

    /// Stops the countdown, so the preview stays until cancelled.
    pub fn keep_preview(&mut self) {
        if let Some(preview) = &mut self.preview {
            preview.ends = None;
        }
    }

    pub fn cancel_preview(&mut self) {
        self.preview = None;
    }

    pub fn previewing(&self) -> bool {
        self.preview.is_some()
    }

    /// When the preview undoes itself, unless kept.
    pub fn preview_ends(&self) -> Option<Instant> {
        self.preview.as_ref()?.ends
    }

    /// Asks for the current target again, for example after a display change.
    pub fn reapply(&mut self, now: Instant) {
        self.reapply = Some(now);
    }

    /// Swaps in an edited config. A deleted preset that was on becomes Default.
    pub fn set_config(&mut self, config: Config, now: Instant) {
        self.config = config;
        let exists = |choice: &Choice| match choice {
            Choice::Default => true,
            Choice::Preset(id) => self.config.preset(id).is_some(),
        };
        let was_on = self.manual.is_some() || self.automatic.is_some();
        self.manual.take_if(|(choice, _)| !exists(choice));
        self.automatic.take_if(|(choice, _)| !exists(choice));
        self.last_used.retain(|_, choice| exists(choice));
        if was_on {
            self.fallback.get_or_insert(Reason::Manual(Origin::Window));
        }
        self.follow_focus(now);
    }

    /// The preset that is on, ignoring any preview, and why.
    pub fn active(&self) -> Option<(Choice, Reason)> {
        let manual = self.manual.clone().map(|(choice, origin)| (choice, Reason::Manual(origin)));
        let fallback = || self.fallback.clone().map(|reason| (Choice::Default, reason));
        manual.or_else(|| self.automatic.clone()).or_else(fallback)
    }

    /// Runs any timers that are due. Returns the target if it must be applied.
    pub fn poll(&mut self, now: Instant) -> Option<Target> {
        if let Some((exe, _)) = self.pending.take_if(|(_, due)| *due <= now) {
            self.foreground = exe;
            self.follow_focus(now);
        }
        self.preview.take_if(|preview| preview.ends.is_some_and(|ends| ends <= now));
        let again = self.reapply.take_if(|due| *due <= now).is_some();
        let target = self.target();
        if target == self.applied && !(again && target != Target::Original) {
            return None;
        }
        self.applied = target.clone();
        Some(target)
    }

    /// When to call [`Switcher::poll`] next if no event arrives before then.
    pub fn next_wake(&self) -> Option<Instant> {
        let pending = self.pending.as_ref().map(|(_, due)| *due);
        [pending, self.preview_ends(), self.reapply].into_iter().flatten().min()
    }

    fn game_of(&self, exe: Option<&str>) -> Option<&str> {
        self.config.game_for_exe(exe?).map(|game| game.name.as_str())
    }

    fn target(&self) -> Target {
        if let Some(Preview { adjustment, displays, .. }) = self.preview {
            return Target::Set { adjustment, displays };
        }
        match self.active() {
            None => Target::Original,
            Some((Choice::Default, _)) => Target::Default,
            Some((Choice::Preset(id), _)) => match self.config.preset(&id) {
                Some(p) => Target::Set { adjustment: p.adjustment, displays: p.displays },
                None => Target::Default,
            },
        }
    }

    /// Reacts to the settled foreground window, unless paused.
    fn follow_focus(&mut self, now: Instant) {
        let game = self.game_of(self.foreground.as_deref()).map(String::from);
        if !self.config.settings.automatic || game == self.game {
            return;
        }
        if let Some(old) = self.game.take() {
            self.leave(old);
        }
        if let Some(new) = game {
            self.enter(new, now);
        }
    }

    fn enter(&mut self, name: String, now: Instant) {
        if let Some(game) = self.config.game(&name).filter(|game| game.auto) {
            let default = || game.default_preset.clone().map(Choice::Preset);
            if let Some(choice) = self.last_used.get(&name).cloned().or_else(default) {
                self.automatic = Some((choice, Reason::Game(name.clone())));
            }
        }
        self.game = Some(name);
        if self.active().is_some() {
            self.reapply = Some(now + REAPPLY);
        }
    }

    fn leave(&mut self, name: String) {
        let manual = self.manual.take();
        if let Some((choice, _)) = &manual {
            self.last_used.insert(name.clone(), choice.clone());
        }
        let on = manual
            .map(|(choice, origin)| (choice, Reason::Manual(origin)))
            .or(self.automatic.take());
        if on.is_some() && self.config.settings.restore_on_focus_loss {
            self.fallback = Some(Reason::AfterGame(name));
        } else {
            self.automatic = on;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Game, Percent, Preset};

    const TARKOV: Option<&str> = Some("Tarkov.exe");
    const HUNT: Option<&str> = Some("Hunt.exe");
    const DESKTOP: Option<&str> = Some("explorer.exe");

    /// A switcher with a clock. `after` moves the clock, then polls.
    struct Bench {
        switcher: Switcher,
        now: Instant,
    }

    impl Bench {
        /// Tarkov turns on "labs" and also has "inter". Hunt turns on "hunt".
        fn new() -> Self {
            Self::with(|_| {})
        }

        fn with(change: impl FnOnce(&mut Config)) -> Self {
            let mut config = Config::default();
            for (game, exe, default) in
                [("Tarkov", "Tarkov.exe", "labs"), ("Hunt", "Hunt.exe", "hunt")]
            {
                config.games.push(Game {
                    name: game.into(),
                    exe: vec![exe.into()],
                    default_preset: Some(default.into()),
                    auto: true,
                });
            }
            for (id, game, brightness) in
                [("labs", "Tarkov", 55), ("inter", "Tarkov", 60), ("hunt", "Hunt", 65)]
            {
                config.presets.push(Preset {
                    id: id.into(),
                    name: id.into(),
                    game: Some(game.into()),
                    adjustment: brightness_of(brightness),
                    displays: DisplayTarget::Primary,
                });
            }
            change(&mut config);
            Self { switcher: Switcher::new(config), now: Instant::now() }
        }

        fn after(&mut self, ms: u64) -> Option<Target> {
            self.now += Duration::from_millis(ms);
            self.switcher.poll(self.now)
        }

        /// Focus that settles. Returns what must be applied.
        fn focus(&mut self, exe: Option<&str>) -> Option<Target> {
            self.switcher.focus(exe, self.now);
            self.after(300)
        }

        fn pick(&mut self, choice: Choice) -> Option<Target> {
            self.switcher.pick(choice, Origin::Tray, self.now).unwrap();
            self.after(0)
        }

        fn preview(&mut self, brightness: u8) -> Option<Target> {
            self.switcher.preview(brightness_of(brightness), DisplayTarget::Primary, self.now);
            self.after(0)
        }
    }

    fn brightness_of(value: u8) -> Adjustment {
        Adjustment { brightness: Percent::new(value).unwrap(), ..Adjustment::DEFAULT }
    }

    fn set(brightness: u8) -> Option<Target> {
        let adjustment = brightness_of(brightness);
        Some(Target::Set { adjustment, displays: DisplayTarget::Primary })
    }

    fn preset(id: &str) -> Choice {
        Choice::Preset(id.into())
    }

    const LABS: u8 = 55;
    const INTER: u8 = 60;
    const HUNTING: u8 = 65;

    #[test]
    fn nothing_changes_until_something_is_turned_on() {
        let mut bench = Bench::new();
        assert_eq!(bench.after(0), None);
        assert_eq!(bench.focus(DESKTOP), None);
        assert_eq!(bench.switcher.active(), None);
        assert_eq!(bench.switcher.next_wake(), None);
    }

    #[test]
    fn a_game_turns_its_preset_on_and_leaving_goes_to_default() {
        let mut bench = Bench::new();
        assert_eq!(bench.focus(TARKOV), set(LABS));
        let on = (preset("labs"), Reason::Game("Tarkov".into()));
        assert_eq!(bench.switcher.active(), Some(on));
        assert_eq!(bench.focus(DESKTOP), Some(Target::Default));
        let off = (Choice::Default, Reason::AfterGame("Tarkov".into()));
        assert_eq!(bench.switcher.active(), Some(off));
    }

    #[test]
    fn a_quick_alt_tab_does_nothing() {
        let mut bench = Bench::new();
        bench.focus(TARKOV);
        bench.switcher.focus(DESKTOP, bench.now);
        assert_eq!(bench.after(299), None);
        bench.switcher.focus(TARKOV, bench.now);
        assert_eq!(bench.after(1), None);
        assert_eq!(bench.switcher.active().unwrap().0, preset("labs"));
    }

    #[test]
    fn moving_between_other_windows_does_not_delay_leaving() {
        let mut bench = Bench::new();
        bench.focus(TARKOV);
        bench.switcher.focus(DESKTOP, bench.now);
        assert_eq!(bench.after(200), None);
        bench.switcher.focus(Some("other.exe"), bench.now);
        assert_eq!(bench.after(100), Some(Target::Default));
    }

    #[test]
    fn going_straight_from_one_game_to_another_switches_once() {
        let mut bench = Bench::new();
        bench.focus(TARKOV);
        assert_eq!(bench.focus(HUNT), set(HUNTING));
    }

    #[test]
    fn a_game_gets_its_colours_once_more_shortly_after_focus() {
        let mut bench = Bench::new();
        bench.focus(TARKOV);
        assert_eq!(bench.switcher.next_wake(), Some(bench.now + REAPPLY));
        assert_eq!(bench.after(1999), None);
        assert_eq!(bench.after(1), set(LABS));
        assert_eq!(bench.after(60_000), None);
        assert_eq!(bench.switcher.next_wake(), None);
    }

    #[test]
    fn a_manual_choice_beats_the_game_until_the_game_loses_focus() {
        let mut bench = Bench::new();
        assert_eq!(bench.pick(preset("hunt")), set(HUNTING));
        assert_eq!(bench.focus(DESKTOP), None);
        bench.focus(TARKOV);
        assert_eq!(bench.switcher.active(), Some((preset("hunt"), Reason::Manual(Origin::Tray))));
        assert_eq!(bench.focus(DESKTOP), Some(Target::Default));
    }

    #[test]
    fn a_game_remembers_what_was_picked_in_it() {
        let mut bench = Bench::new();
        bench.focus(TARKOV);
        assert_eq!(bench.pick(preset("inter")), set(INTER));
        assert_eq!(bench.focus(DESKTOP), Some(Target::Default));
        assert_eq!(bench.focus(TARKOV), set(INTER));
        bench.focus(DESKTOP);
        assert_eq!(bench.focus(HUNT), set(HUNTING), "other games are not affected");
    }

    #[test]
    fn picking_default_in_a_game_turns_it_off_for_that_game() {
        let mut bench = Bench::new();
        bench.focus(TARKOV);
        assert_eq!(bench.pick(Choice::Default), Some(Target::Default));
        assert_eq!(bench.switcher.active(), Some((Choice::Default, Reason::Manual(Origin::Tray))));
        bench.focus(DESKTOP);
        bench.focus(TARKOV);
        assert_eq!(bench.switcher.active().unwrap().0, Choice::Default);
    }

    #[test]
    fn picking_default_on_the_desktop_leaves_automatic_switching_working() {
        let mut bench = Bench::new();
        bench.pick(preset("inter"));
        assert_eq!(bench.pick(Choice::Default), Some(Target::Default));
        assert_eq!(bench.focus(TARKOV), set(LABS));
    }

    #[test]
    fn picking_again_applies_again() {
        let mut bench = Bench::new();
        assert_eq!(bench.pick(preset("labs")), set(LABS));
        assert_eq!(bench.pick(preset("labs")), set(LABS));
    }

    #[test]
    fn picking_an_unknown_preset_changes_nothing() {
        let mut bench = Bench::new();
        bench.pick(preset("labs"));
        assert!(bench.switcher.pick(preset("gone"), Origin::Tray, bench.now).is_err());
        assert_eq!(bench.after(0), None);
        assert_eq!(bench.switcher.active().unwrap().0, preset("labs"));
    }

    #[test]
    fn a_game_with_automatic_off_is_left_alone() {
        let mut bench = Bench::with(|config| config.games[0].auto = false);
        assert_eq!(bench.focus(TARKOV), None);
        assert_eq!(bench.focus(DESKTOP), None);
        assert_eq!(bench.switcher.active(), None);
    }

    #[test]
    fn colours_stay_after_the_game_if_restoring_is_off() {
        let mut bench = Bench::with(|config| config.settings.restore_on_focus_loss = false);
        bench.focus(TARKOV);
        bench.pick(preset("inter"));
        assert_eq!(bench.focus(DESKTOP), None);
        assert_eq!(bench.switcher.active().unwrap().0, preset("inter"));
        assert_eq!(bench.focus(HUNT), set(HUNTING), "the next game still switches");
        assert_eq!(bench.focus(DESKTOP), None);
        assert_eq!(bench.pick(Choice::Default), Some(Target::Default));
    }

    #[test]
    fn pausing_freezes_what_is_on_and_resuming_catches_up() {
        let mut bench = Bench::new();
        bench.focus(TARKOV);
        bench.after(2000);
        bench.switcher.set_paused(true, bench.now);
        assert!(!bench.switcher.config().settings.automatic);
        assert_eq!(bench.focus(DESKTOP), None);
        assert_eq!(bench.focus(HUNT), None);
        assert_eq!(bench.pick(preset("inter")), set(INTER), "picking still works");
        bench.pick(Choice::Default);
        bench.switcher.set_paused(false, bench.now);
        assert_eq!(bench.after(0), set(HUNTING));
    }

    #[test]
    fn a_preview_undoes_itself_15_seconds_after_the_last_change() {
        let mut bench = Bench::new();
        bench.pick(preset("labs"));
        assert_eq!(bench.preview(10), set(10));
        assert_eq!(bench.after(14_000), None);
        assert_eq!(bench.preview(20), set(20));
        assert_eq!(bench.switcher.next_wake(), Some(bench.now + PREVIEW));
        assert_eq!(bench.after(14_999), None);
        assert_eq!(bench.after(1), set(LABS));
        assert!(!bench.switcher.previewing());
    }

    #[test]
    fn a_kept_preview_stays_until_cancelled() {
        let mut bench = Bench::new();
        bench.preview(10);
        bench.switcher.keep_preview();
        assert_eq!(bench.after(60_000), None);
        bench.switcher.cancel_preview();
        assert_eq!(bench.after(0), Some(Target::Original), "nothing was on before it");
    }

    #[test]
    fn a_preview_beats_a_game_and_a_pick_ends_it() {
        let mut bench = Bench::new();
        bench.preview(10);
        assert_eq!(bench.focus(TARKOV), None);
        assert_eq!(bench.pick(preset("inter")), set(INTER));
        assert!(!bench.switcher.previewing());
    }

    #[test]
    fn display_changes_apply_the_target_again_if_there_is_one() {
        let mut bench = Bench::new();
        bench.switcher.reapply(bench.now);
        assert_eq!(bench.after(0), None, "untouched displays stay untouched");
        bench.pick(preset("labs"));
        bench.switcher.reapply(bench.now);
        assert_eq!(bench.after(0), set(LABS));
    }

    #[test]
    fn editing_the_active_preset_applies_it() {
        let mut bench = Bench::new();
        bench.pick(preset("labs"));
        let mut config = bench.switcher.config().clone();
        config.presets[0].adjustment = brightness_of(70);
        bench.switcher.set_config(config, bench.now);
        assert_eq!(bench.after(0), set(70));
    }

    #[test]
    fn deleting_the_active_preset_goes_to_default() {
        let mut bench = Bench::new();
        bench.pick(preset("inter"));
        let mut config = bench.switcher.config().clone();
        config.presets.remove(1);
        bench.switcher.set_config(config, bench.now);
        assert_eq!(bench.after(0), Some(Target::Default));
    }
}
