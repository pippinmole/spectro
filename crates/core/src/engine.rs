//! Puts the switcher's decisions on the displays, and puts them back after.

use std::{collections::BTreeMap, time::Instant};

use serde::{Deserialize, Serialize};

use crate::{
    Adjustment, BackendError, Choice, Config, Display, DisplayBackend, DisplayId, DisplayState,
    DisplayTarget, Origin, Reason, Switcher, Target, UnknownPreset,
};

/// A change the driver did not make.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// The preset that was being turned on, unless it was a preview.
    pub choice: Option<Choice>,
    pub error: BackendError,
    /// The colours changed, but digital vibrance did not.
    pub vibrance_only: bool,
}

/// Everything the settings window shows about the display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub displays: Result<Vec<Display>, BackendError>,
    /// The preset last accepted by the driver, ignoring any preview.
    pub on: Option<(Choice, Reason)>,
    pub previewing: bool,
    /// When the preview undoes itself, unless it was kept.
    pub preview_ends: Option<Instant>,
    pub paused: bool,
    pub problem: Option<Problem>,
}

pub struct Engine<B> {
    backend: B,
    switcher: Switcher,
    displays: Result<Vec<Display>, BackendError>,
    /// How each display was before the app first changed it.
    originals: BTreeMap<DisplayId, DisplayState>,
    on: Option<(Choice, Reason)>,
    problem: Option<Problem>,
}

impl<B: DisplayBackend> Engine<B> {
    pub fn new(backend: B, config: Config) -> Self {
        let displays = backend.displays();
        Self {
            backend,
            switcher: Switcher::new(config),
            displays,
            originals: BTreeMap::new(),
            on: None,
            problem: None,
        }
    }

    pub fn backend(&mut self) -> &mut B {
        &mut self.backend
    }

    pub fn switcher(&mut self) -> &mut Switcher {
        &mut self.switcher
    }

    pub fn status(&self) -> Status {
        Status {
            displays: self.displays.clone(),
            on: self.on.clone(),
            previewing: self.switcher.previewing(),
            preview_ends: self.switcher.preview_ends(),
            paused: !self.switcher.config().settings.automatic,
            problem: self.problem.clone(),
        }
    }

    /// Turns a preset on by hand. A refusal shows up in `status().problem`.
    pub fn apply(
        &mut self,
        choice: Choice,
        origin: Origin,
        now: Instant,
    ) -> Result<(), UnknownPreset> {
        self.switcher.pick(choice, origin, now)?;
        self.tick(now);
        Ok(())
    }

    /// Swaps in an edited config and applies any difference.
    pub fn set_config(&mut self, config: Config, now: Instant) {
        self.switcher.set_config(config, now);
        self.tick(now);
    }

    /// Looks for displays again, then reapplies what is on.
    pub fn recheck(&mut self, now: Instant) {
        self.displays = self.backend.displays();
        self.switcher.reapply(now);
        self.tick(now);
    }

    /// Runs due timers and applies the result. Call after every event.
    pub fn tick(&mut self, now: Instant) {
        let target = self.switcher.poll(now);
        let previewing = self.switcher.previewing();
        match target.map(|target| self.show(&target)) {
            None => {}
            Some(Ok(vibrance)) => {
                let choice = self.switcher.active().map(|(choice, _)| choice);
                self.problem = vibrance.err().map(|error| Problem {
                    choice: choice.filter(|_| !previewing),
                    error,
                    vibrance_only: true,
                });
            }
            Some(Err(error)) => {
                let choice = self.switcher.active().map(|(choice, _)| choice);
                let choice = choice.filter(|_| !previewing);
                // The card or a monitor may be gone.
                self.displays = self.backend.displays();
                self.problem = Some(Problem { choice, error, vibrance_only: false });
            }
        }
        // While a change is refused or previewed, the last accepted preset stands.
        if !previewing && self.problem.as_ref().is_none_or(|problem| problem.vibrance_only) {
            self.on = self.switcher.active();
        }
    }

    /// Puts every display back as it was found. For quitting.
    pub fn restore(&mut self) -> Result<(), BackendError> {
        let mut result = Ok(());
        let backend = &mut self.backend;
        self.originals.retain(|id, state| {
            let restored = backend.restore(*id, state);
            let failed = restored.is_err();
            if result.is_ok() {
                result = restored;
            }
            failed
        });
        result
    }

    /// The outer error means nothing may have changed, the inner one that only
    /// digital vibrance failed.
    fn show(&mut self, target: &Target) -> Result<Result<(), BackendError>, BackendError> {
        let changed: Vec<DisplayId> = self.originals.keys().copied().collect();
        let mut vibrance = Ok(());
        match target {
            Target::Original => self.restore()?,
            Target::Default => {
                let ids = if changed.is_empty() {
                    self.backend.displays()?.iter().map(|display| display.id).collect()
                } else {
                    changed
                };
                for id in ids {
                    vibrance = vibrance.and(self.write(id, &Adjustment::DEFAULT)?);
                }
            }
            Target::Set { adjustment, displays } => {
                let wanted: Vec<DisplayId> = self
                    .backend
                    .displays()?
                    .iter()
                    .filter(|display| displays.includes(display))
                    .map(|display| display.id)
                    .collect();
                if wanted.is_empty() {
                    return Err(match displays {
                        DisplayTarget::One(id) => BackendError::UnknownDisplay(*id),
                        _ => BackendError::NoDisplay,
                    });
                }
                for id in &wanted {
                    vibrance = vibrance.and(self.write(*id, adjustment)?);
                }
                // Last, so that a refused preset leaves the old one alone.
                for id in changed.iter().filter(|id| !wanted.contains(id)) {
                    vibrance = vibrance.and(self.write(*id, &Adjustment::DEFAULT)?);
                }
            }
        }
        Ok(vibrance)
    }

    fn write(
        &mut self,
        id: DisplayId,
        adjustment: &Adjustment,
    ) -> Result<Result<(), BackendError>, BackendError> {
        if !self.originals.contains_key(&id) {
            self.originals.insert(id, self.backend.snapshot(id)?);
        }
        Ok(self.backend.apply(id, adjustment)?.vibrance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Game, MockBackend, NvidiaColor, Percent, Preset};
    use std::time::Duration;

    const PRIMARY: DisplayId = MockBackend::PRIMARY;
    const SECOND: DisplayId = MockBackend::SECOND;

    fn brightness(value: u8) -> Adjustment {
        Adjustment { brightness: Percent::new(value).unwrap(), ..Adjustment::DEFAULT }
    }

    /// "one" changes the primary display, "two" the second.
    fn engine() -> (Engine<MockBackend>, Instant) {
        let preset = |id: &str, value, displays| Preset {
            id: id.into(),
            name: id.into(),
            game: Some("Game".into()),
            adjustment: brightness(value),
            displays,
        };
        let mut config = Config::default();
        config.games.push(Game {
            name: "Game".into(),
            exe: vec!["game.exe".into()],
            default_preset: Some("one".into()),
            auto: true,
        });
        config.presets.push(preset("one", 60, DisplayTarget::Primary));
        config.presets.push(preset("two", 70, DisplayTarget::One(SECOND)));
        (Engine::new(MockBackend::new(), config), Instant::now())
    }

    fn preset(id: &str) -> Choice {
        Choice::Preset(id.into())
    }

    fn color(engine: &mut Engine<MockBackend>, id: DisplayId) -> NvidiaColor {
        engine.backend().snapshot(id).unwrap().color
    }

    #[test]
    fn applying_changes_only_the_presets_display() {
        let (mut engine, now) = engine();
        let untouched = color(&mut engine, SECOND);
        engine.apply(preset("one"), Origin::Window, now).unwrap();
        assert_eq!(color(&mut engine, PRIMARY), (&brightness(60)).into());
        assert_eq!(color(&mut engine, SECOND), untouched);
        let on = Some((preset("one"), Reason::Manual(Origin::Window)));
        assert_eq!(engine.status().on, on);
    }

    #[test]
    fn a_display_the_next_preset_does_not_use_goes_to_default() {
        let (mut engine, now) = engine();
        engine.apply(preset("one"), Origin::Tray, now).unwrap();
        engine.apply(preset("two"), Origin::Tray, now).unwrap();
        assert_eq!(color(&mut engine, PRIMARY), (&Adjustment::DEFAULT).into());
        assert_eq!(color(&mut engine, SECOND), (&brightness(70)).into());
    }

    #[test]
    fn default_leaves_displays_the_app_never_changed() {
        let (mut engine, now) = engine();
        let untouched = color(&mut engine, SECOND);
        engine.apply(preset("one"), Origin::Tray, now).unwrap();
        engine.apply(Choice::Default, Origin::Tray, now).unwrap();
        assert_eq!(color(&mut engine, PRIMARY), (&Adjustment::DEFAULT).into());
        assert_eq!(color(&mut engine, SECOND), untouched);
    }

    #[test]
    fn default_picked_first_applies_to_every_display() {
        let (mut engine, now) = engine();
        engine.apply(Choice::Default, Origin::Tray, now).unwrap();
        assert_eq!(color(&mut engine, PRIMARY), (&Adjustment::DEFAULT).into());
        assert_eq!(color(&mut engine, SECOND), (&Adjustment::DEFAULT).into());
    }

    #[test]
    fn restoring_gives_back_the_colours_from_before_the_app() {
        let (mut engine, now) = engine();
        let _ = engine.backend().apply(PRIMARY, &brightness(40)).unwrap();
        let before = engine.backend().snapshot(PRIMARY).unwrap();
        engine.apply(preset("one"), Origin::Tray, now).unwrap();
        engine.apply(Choice::Default, Origin::Tray, now).unwrap();
        engine.restore().unwrap();
        assert_eq!(engine.backend().snapshot(PRIMARY).unwrap(), before);
    }

    #[test]
    fn an_unkept_preview_ends_with_the_original_colours() {
        let (mut engine, now) = engine();
        let before = color(&mut engine, PRIMARY);
        engine.switcher().preview(brightness(10), DisplayTarget::Primary, now);
        engine.tick(now);
        assert_eq!(color(&mut engine, PRIMARY), (&brightness(10)).into());
        assert!(engine.status().previewing);
        assert_eq!(engine.status().on, None);
        engine.tick(now + Duration::from_secs(15));
        assert_eq!(color(&mut engine, PRIMARY), before);
        assert!(!engine.status().previewing);
    }

    #[test]
    fn a_rejected_preset_leaves_the_old_one_on_until_it_works() {
        let (mut engine, now) = engine();
        engine.apply(preset("one"), Origin::Tray, now).unwrap();
        engine.backend().reject_changes(true);
        engine.apply(preset("two"), Origin::Window, now).unwrap();
        let status = engine.status();
        assert_eq!(status.on.unwrap().0, preset("one"));
        assert_eq!(status.problem.unwrap().choice, Some(preset("two")));
        engine.backend().reject_changes(false);
        engine.apply(preset("two"), Origin::Window, now).unwrap();
        assert_eq!(engine.status().on.unwrap().0, preset("two"));
        assert_eq!(engine.status().problem, None);
    }

    #[test]
    fn a_missing_card_is_reported_and_can_come_back() {
        let (mut engine, now) = engine();
        engine.backend().unplug(true);
        engine.recheck(now);
        assert_eq!(engine.status().displays, Err(BackendError::NoDriver));
        engine.backend().unplug(false);
        engine.recheck(now);
        assert_eq!(engine.status().displays.unwrap().len(), 2);
    }

    #[test]
    fn a_display_that_was_missing_gets_the_preset_when_it_returns() {
        let (mut engine, now) = engine();
        engine.backend().unplug(true);
        engine.recheck(now);
        engine.apply(preset("one"), Origin::Tray, now).unwrap();
        assert_eq!(engine.status().on, None);
        engine.backend().unplug(false);
        engine.recheck(now);
        assert_eq!(engine.status().on.unwrap().0, preset("one"));
        assert_eq!(color(&mut engine, PRIMARY), (&brightness(60)).into());
    }
}
