//! What the window shows and what its controls do, without any GPUI types.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use spectro_core::{
    Adjustment, BackendError, Choice, Config, DisplayTarget, Game, Gamma, Origin, Percent, Preset,
    Problem, Reason, Settings, Status, Stored, Theme,
};

/// The process that owns the display. The window only ever asks it.
pub trait Tray {
    fn status(&mut self) -> Status;
    fn apply(&mut self, choice: Choice);
    fn preview(&mut self, adjustment: Adjustment, displays: DisplayTarget);
    fn keep_preview(&mut self);
    fn cancel_preview(&mut self);
    fn recheck(&mut self);
    /// The config file has changed.
    fn reload(&mut self, config: &Config);
    /// How long until the preview in `status` undoes itself, unless kept.
    fn preview_left(&self, status: &Status) -> Option<Duration>;
}

pub trait Platform {
    /// Programs with a window, to pick a game from.
    fn running_apps(&self) -> Vec<App>;
    fn starts_with_windows(&self) -> bool;
    fn set_starts_with_windows(&mut self, on: bool) -> Result<(), String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    pub exe: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Editor,
    /// Shown instead of the editor when there is no NVIDIA card or driver.
    NoCard,
    /// Shown instead of the editor until there is a profile.
    NoProfiles,
    Settings,
    Intro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slider {
    Brightness,
    Contrast,
    Gamma,
    Vibrance,
}

impl Slider {
    pub const ALL: [Self; 4] = [Self::Brightness, Self::Contrast, Self::Gamma, Self::Vibrance];

    pub fn label(self) -> &'static str {
        match self {
            Self::Brightness => "Brightness",
            Self::Contrast => "Contrast",
            Self::Gamma => "Gamma",
            Self::Vibrance => "Digital vibrance",
        }
    }

    /// Lowest value, highest value and step.
    pub fn range(self) -> (f64, f64, f64) {
        match self {
            Self::Gamma => (0.3, 2.8, 0.01),
            _ => (0.0, 100.0, 1.0),
        }
    }

    pub fn get(self, adjustment: &Adjustment) -> f64 {
        match self {
            Self::Brightness => adjustment.brightness.get().into(),
            Self::Contrast => adjustment.contrast.get().into(),
            Self::Gamma => adjustment.gamma.get(),
            Self::Vibrance => adjustment.vibrance.get().into(),
        }
    }

    pub fn text(self, adjustment: &Adjustment) -> String {
        match self {
            Self::Gamma => format!("{:.2}", self.get(adjustment)),
            _ => self.get(adjustment).to_string(),
        }
    }

    /// Sets the nearest allowed value.
    fn set(self, adjustment: &mut Adjustment, value: f64) {
        if value.is_nan() {
            return;
        }
        let (min, max, _) = self.range();
        let value = value.clamp(min, max);
        let percent = || Percent::new(value.round() as u8).expect("clamped above");
        match self {
            Self::Brightness => adjustment.brightness = percent(),
            Self::Contrast => adjustment.contrast = percent(),
            Self::Gamma => adjustment.gamma = Gamma::new(value).expect("clamped above"),
            Self::Vibrance => adjustment.vibrance = percent(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dot {
    On,
    Previewing,
    Idle,
    Warning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    TurnOff,
    StopPreview,
    KeepPreview,
    TryAgain,
    CopyDetails,
    Report,
    Resume,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusLine {
    pub dot: Dot,
    pub title: String,
    pub why: String,
    pub links: Vec<(&'static str, Action)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    pub is_error: bool,
    pub title: String,
    pub text: String,
    /// Secondary actions, then the main one last.
    pub actions: Vec<(&'static str, Action)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub choice: Choice,
    pub name: String,
    pub detail: String,
    pub selected: bool,
    pub on: bool,
    pub dirty: bool,
}

/// A preset as the editor shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub preset: Preset,
    /// Turn on when the preset's game gets focus.
    pub auto: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddForm {
    pub name: String,
    pub apps: Vec<App>,
    /// Index into `apps`, or `None` for no game.
    pub picked: Option<usize>,
    /// The preset to copy, or `None` for normal colours.
    pub from: Option<String>,
    /// What was wrong with the file that was browsed for.
    pub problem: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    Add(AddForm),
    /// Confirm deleting the preset with this ID.
    Delete(String),
    /// The window is closing with unsaved changes.
    Unsaved,
}

pub struct Model {
    config: Config,
    /// Where the config is saved, or nowhere.
    path: Option<PathBuf>,
    tray: Box<dyn Tray>,
    platform: Box<dyn Platform>,
    status: Status,
    settings_open: bool,
    selected: Choice,
    drafts: HashMap<String, Draft>,
    live: bool,
    /// The preview the tray was last asked for.
    sent: Option<(Adjustment, DisplayTarget)>,
    comparing: bool,
    dialog: Option<Dialog>,
    /// A problem the user has moved on from.
    dismissed: Option<Problem>,
    /// Title and text of a save that went wrong.
    failure: Option<(&'static str, String)>,
    file_note: Option<String>,
}

impl Model {
    pub fn new(
        config: Config,
        path: Option<PathBuf>,
        mut tray: Box<dyn Tray>,
        platform: Box<dyn Platform>,
    ) -> Self {
        let status = tray.status();
        let on = status.on.as_ref().map(|(choice, _)| choice.clone());
        let first = config.presets.first().map(|preset| Choice::Preset(preset.id.clone()));
        Self {
            selected: on
                .filter(|choice| *choice != Choice::Default)
                .or(first)
                .unwrap_or(Choice::Default),
            config,
            path,
            tray,
            platform,
            status,
            settings_open: false,
            drafts: HashMap::new(),
            live: false,
            sent: None,
            comparing: false,
            dialog: None,
            dismissed: None,
            failure: None,
            file_note: None,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn page(&self) -> Page {
        if !self.config.settings.intro_seen {
            Page::Intro
        } else if self.settings_open {
            Page::Settings
        } else if self.status.displays.is_err() {
            Page::NoCard
        } else if self.config.presets.is_empty() {
            Page::NoProfiles
        } else {
            Page::Editor
        }
    }

    pub fn rows(&self) -> Vec<Row> {
        let on = self.status.on.as_ref().map(|(choice, _)| choice);
        let row = |choice: Choice, name: &str, detail: &str, dirty| Row {
            selected: !self.settings_open && choice == self.selected,
            on: on == Some(&choice),
            name: name.into(),
            detail: detail.into(),
            choice,
            dirty,
        };
        let mut rows = vec![row(Choice::Default, "Default", "Normal colours", false)];
        rows.extend(self.config.presets.iter().map(|saved| {
            let draft = self.drafts.get(&saved.id);
            let preset = draft.map_or(saved, |draft| &draft.preset);
            let game = preset.game.as_deref().unwrap_or("No game");
            row(Choice::Preset(saved.id.clone()), &preset.name, game, draft.is_some())
        }));
        rows
    }

    pub fn status_line(&self) -> StatusLine {
        let line = |dot, title: String, why: String, links| StatusLine { dot, title, why, links };
        if self.status.displays.is_err() {
            let why = "No NVIDIA card or driver found".into();
            return line(Dot::Warning, "Can't change colours".into(), why, vec![]);
        }
        if self.status.previewing {
            let mut links = vec![("Stop preview", Action::StopPreview)];
            let other = self.status.on.as_ref().filter(|(choice, _)| *choice != self.selected);
            let why = if let Some(left) = self.tray.preview_left(&self.status) {
                links.insert(0, ("Keep", Action::KeepPreview));
                format!("Goes back in {} s", left.as_secs_f64().ceil())
            } else if let Some((choice, _)) = other {
                format!("{} comes back when you stop", self.name_of(choice))
            } else {
                "Not saved or applied yet".into()
            };
            let title = format!("Previewing {}", self.name_of(&self.selected));
            return line(Dot::Previewing, title, why, links);
        }
        let Some((choice, reason)) = &self.status.on else {
            let why = "Your display is using its normal colours".into();
            return line(Dot::Idle, "No profile is on".into(), why, vec![]);
        };
        let why = match reason {
            Reason::Manual(Origin::Tray) => "Manual, turned on from the tray".into(),
            Reason::Manual(Origin::Window) => "Manual, turned on from this window".into(),
            Reason::Game(game) => format!("Automatic, for {game}"),
            Reason::AfterGame(game) => format!("Automatic, after {game}"),
        };
        let links = match choice {
            Choice::Default => vec![],
            Choice::Preset(_) => vec![("Turn off", Action::TurnOff)],
        };
        line(Dot::On, format!("{} is on", self.name_of(choice)), why, links)
    }

    pub fn banner(&self) -> Option<Banner> {
        if let Some((title, text)) = &self.failure {
            let title = title.to_string();
            return Some(Banner { is_error: true, title, text: text.clone(), actions: vec![] });
        }
        if let Some(problem) =
            self.status.problem.as_ref().filter(|p| self.dismissed != Some((*p).clone()))
        {
            let title = match problem {
                Problem { vibrance_only: true, .. } => "Digital vibrance couldn't be changed.",
                Problem { error: BackendError::UnknownDisplay(_), .. } => {
                    "This profile's monitor isn't connected."
                }
                Problem { error: BackendError::NoTray, .. } => "Spectro's tray app isn't running.",
                _ => "The NVIDIA driver rejected this change.",
            };
            let text = match &self.status.on {
                _ if problem.error == BackendError::NoTray => {
                    "Colours can't change until it is. Try again to start it.".into()
                }
                _ if problem.vibrance_only => "The other colours were.".into(),
                Some((choice, _)) => format!("{} is still on.", self.name_of(choice)),
                None => "Your display hasn't changed.".into(),
            };
            let actions = vec![
                ("Report a problem", Action::Report),
                ("Copy details", Action::CopyDetails),
                ("Try again", Action::TryAgain),
            ];
            return Some(Banner { is_error: true, title: title.into(), text, actions });
        }
        self.status.paused.then(|| Banner {
            is_error: false,
            title: "Automatic switching is paused.".into(),
            text: "You can still switch from the tray.".into(),
            actions: vec![("Resume", Action::Resume)],
        })
    }

    /// Whether the banner is about a change that could not be saved.
    pub fn failed(&self) -> bool {
        self.failure.is_some()
    }

    // Editor

    pub fn select(&mut self, choice: Choice) {
        self.settings_open = false;
        self.failure = None;
        self.dismissed = self.status.problem.clone();
        self.selected = choice;
        self.sync_preview();
    }

    pub fn selected(&self) -> &Choice {
        &self.selected
    }

    /// Default cannot be edited.
    pub fn editable(&self) -> bool {
        self.selected != Choice::Default
    }

    /// The selected preset with any unsaved changes.
    pub fn draft(&self) -> Draft {
        let saved = match &self.selected {
            Choice::Default => None,
            Choice::Preset(id) => self
                .drafts
                .get(id)
                .cloned()
                .or_else(|| self.config.preset(id).map(|p| self.saved(p))),
        };
        saved.unwrap_or_else(|| Draft {
            preset: Preset {
                id: String::new(),
                name: "Default".into(),
                game: None,
                adjustment: Adjustment::DEFAULT,
                displays: DisplayTarget::All,
            },
            auto: false,
        })
    }

    pub fn dirty(&self) -> bool {
        matches!(&self.selected, Choice::Preset(id) if self.drafts.contains_key(id))
    }

    pub fn can_save(&self) -> bool {
        self.dirty() && !self.draft().preset.name.trim().is_empty()
    }

    /// Applying saves first, so changes that cannot be saved block it.
    pub fn can_apply(&self) -> bool {
        !self.dirty() || self.can_save()
    }

    /// Names of the profiles with unsaved changes, in the order of the list.
    pub fn unsaved(&self) -> Vec<String> {
        self.rows().into_iter().filter(|row| row.dirty).map(|row| row.name).collect()
    }

    pub fn rename(&mut self, name: &str) {
        self.edit(|draft| draft.preset.name = name.into());
    }

    pub fn slide(&mut self, slider: Slider, value: f64) {
        self.edit(|draft| slider.set(&mut draft.preset.adjustment, value));
    }

    pub fn set_game(&mut self, game: Option<String>) {
        self.edit(|draft| {
            draft.auto &= draft.preset.game == game;
            draft.preset.game = game;
        });
    }

    pub fn set_auto(&mut self, auto: bool) {
        self.edit(|draft| draft.auto = auto && draft.preset.game.is_some());
    }

    pub fn set_displays(&mut self, displays: DisplayTarget) {
        self.edit(|draft| draft.preset.displays = displays);
    }

    /// Names to choose a monitor from, including one that is not connected.
    pub fn monitors(&self) -> Vec<(String, DisplayTarget)> {
        let mut monitors: Vec<_> = self
            .status
            .displays
            .iter()
            .flatten()
            .map(|display| match display.primary {
                true => (format!("{} (primary)", display.name), DisplayTarget::Primary),
                false => (display.name.clone(), DisplayTarget::One(display.id)),
            })
            .collect();
        monitors.push(("All monitors".into(), DisplayTarget::All));
        let current = self.draft().preset.displays;
        if monitors.iter().all(|(_, target)| *target != current) {
            let name = match current {
                DisplayTarget::One(id) => format!("Not connected ({id})"),
                _ => "Primary monitor".into(),
            };
            monitors.push((name, current));
        }
        monitors
    }

    /// Sets the sliders to normal colours without saving.
    pub fn reset(&mut self) {
        self.edit(|draft| draft.preset.adjustment = Adjustment::DEFAULT);
    }

    pub fn save(&mut self) {
        if self.can_save()
            && let Choice::Preset(id) = &self.selected
        {
            let config = self.with_drafts(|draft| draft.preset.id == *id);
            self.commit(config);
        }
    }

    /// Saves any changes, then turns the selected preset on.
    pub fn apply(&mut self) {
        if self.dirty() {
            self.save();
            if self.dirty() {
                return;
            }
        }
        self.turn_on(self.selected.clone());
    }

    // Preview

    pub fn live(&self) -> bool {
        self.live
    }

    pub fn set_live(&mut self, live: bool) {
        self.live = live;
        self.sync_preview();
    }

    pub fn comparing(&self) -> bool {
        self.comparing
    }

    pub fn compare(&mut self, comparing: bool) {
        self.comparing = comparing;
    }

    /// The colours that the curve and the second tone strip show.
    pub fn shown(&self) -> Adjustment {
        if self.comparing { Adjustment::DEFAULT } else { self.draft().preset.adjustment }
    }

    // Dialogs

    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    pub fn close_dialog(&mut self) {
        self.dialog = None;
    }

    pub fn open_add(&mut self) {
        let games = self.config.games.iter().map(|game| App {
            name: game.name.clone(),
            exe: game.exe.first().cloned().unwrap_or_default(),
        });
        let mut apps: Vec<App> = games.collect();
        for app in self.platform.running_apps() {
            let listed = apps.iter().any(|other| other.exe.eq_ignore_ascii_case(&app.exe));
            if !listed && self.config.game_for_exe(&app.exe).is_none() {
                apps.push(app);
            }
        }
        let game = self.draft().preset.game;
        let picked = self.config.games.iter().position(|g| Some(&g.name) == game.as_ref());
        self.dialog = Some(Dialog::Add(AddForm {
            name: String::new(),
            apps,
            picked,
            from: None,
            problem: None,
        }));
    }

    pub fn edit_add(&mut self, edit: impl FnOnce(&mut AddForm)) {
        if let Some(Dialog::Add(form)) = &mut self.dialog {
            edit(form);
        }
    }

    /// Adds a game that is not running, and picks it.
    pub fn browse(&mut self, exe: &Path) {
        let text = |part: Option<&std::ffi::OsStr>| part.map(|s| s.to_string_lossy().into_owned());
        let (Some(name), Some(exe)) = (text(exe.file_stem()), text(exe.file_name())) else {
            return;
        };
        self.edit_add(|form| {
            let is_exe = exe.to_ascii_lowercase().ends_with(".exe");
            form.problem = (!is_exe).then_some("Choose a file that ends in .exe");
            if !is_exe {
                return;
            }
            let listed = form.apps.iter().position(|app| app.exe.eq_ignore_ascii_case(&exe));
            form.picked = Some(listed.unwrap_or(form.apps.len()));
            if listed.is_none() {
                form.apps.push(App { name, exe });
            }
        });
    }

    pub fn add(&mut self) {
        let Some(Dialog::Add(form)) = &self.dialog else { return };
        let name = form.name.trim();
        if name.is_empty() {
            return;
        }
        let mut config = self.config.clone();
        let game = form.picked.and_then(|index| form.apps.get(index)).map(|app| {
            if let Some(game) = config.game_for_exe(&app.exe) {
                return game.name.clone();
            }
            match config.games.iter_mut().find(|game| game.name == app.name) {
                // The same game, started from another file.
                Some(game) if !app.exe.is_empty() => game.exe.push(app.exe.clone()),
                Some(_) => {}
                None => config.games.push(Game {
                    name: app.name.clone(),
                    exe: vec![app.exe.clone()],
                    default_preset: None,
                    auto: true,
                }),
            }
            app.name.clone()
        });
        let from = form.from.as_ref().and_then(|id| self.config.preset(id));
        let id = config.new_id(name);
        config.presets.push(Preset {
            id: id.clone(),
            name: name.into(),
            game,
            adjustment: from.map_or(Adjustment::DEFAULT, |preset| preset.adjustment),
            displays: from.map_or(DisplayTarget::Primary, |preset| preset.displays),
        });
        self.dialog = None;
        if self.commit(config) {
            self.select(Choice::Preset(id));
        }
    }

    pub fn ask_delete(&mut self, id: String) {
        self.dialog = Some(Dialog::Delete(id));
    }

    pub fn delete(&mut self) {
        let Some(Dialog::Delete(id)) = self.dialog.take() else { return };
        let Some(index) = self.config.presets.iter().position(|p| p.id == id) else { return };
        let mut config = self.config.clone();
        config.presets.remove(index);
        for game in &mut config.games {
            game.default_preset.take_if(|preset| *preset == id);
        }
        if self.commit(config) {
            self.drafts.remove(&id);
            if self.selected == Choice::Preset(id) {
                let presets = &self.config.presets;
                let next = presets.get(index).or(presets.last());
                self.select(next.map_or(Choice::Default, |p| Choice::Preset(p.id.clone())));
            }
        }
    }

    /// Whether the window may close now. If not, a dialog asks about changes.
    pub fn may_close(&mut self) -> bool {
        if self.drafts.is_empty() {
            self.set_live(false);
            return true;
        }
        self.dialog = Some(Dialog::Unsaved);
        false
    }

    /// Answers that dialog. Returns whether the window may close now.
    pub fn close_with(&mut self, save: bool) -> bool {
        self.dialog = None;
        if save {
            if self.drafts.values().any(|draft| draft.preset.name.trim().is_empty()) {
                self.failure = Some((SAVE_FAILED, "A profile needs a name.".into()));
                return false;
            }
            let config = self.with_drafts(|_| true);
            if !self.commit(config) {
                return false;
            }
        }
        self.drafts.clear();
        self.set_live(false);
        true
    }

    // Settings

    pub fn open_settings(&mut self) {
        self.settings_open = true;
        self.file_note = None;
    }

    pub fn finish_intro(&mut self) {
        self.change_settings(|settings| settings.intro_seen = true);
    }

    pub fn set_automatic(&mut self, on: bool) {
        self.change_settings(|settings| settings.automatic = on);
    }

    pub fn set_restore(&mut self, on: bool) {
        self.change_settings(|settings| settings.restore_on_focus_loss = on);
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.change_settings(|settings| settings.theme = theme);
    }

    pub fn starts_with_windows(&self) -> bool {
        self.platform.starts_with_windows()
    }

    pub fn set_starts_with_windows(&mut self, on: bool) {
        let failed = |e| ("Windows didn't allow this change.", e);
        self.failure = self.platform.set_starts_with_windows(on).err().map(failed);
    }

    pub fn import(&mut self, path: &Path) {
        let read = fs::read_to_string(path).map_err(|e| e.to_string());
        let merged = read.and_then(|text| {
            let mut config = self.config.clone();
            let other = Config::parse(&text).map_err(|e| e.to_string())?;
            let added = config.import(other).map_err(|e| e.to_string())?;
            Ok((config, added))
        });
        self.file_note = match merged {
            Err(problem) => Some(format!("Couldn't import: {problem}")),
            Ok((_, 0)) => Some("All of these profiles are already here".into()),
            Ok((config, added)) => {
                self.commit(config).then(|| format!("Added {}", profiles(added)))
            }
        };
    }

    pub fn export(&mut self, path: &Path) {
        self.file_note = Some(match fs::write(path, self.config.to_toml()) {
            Ok(()) => format!("Exported {}", profiles(self.config.presets.len())),
            Err(problem) => format!("Couldn't export: {problem}"),
        });
    }

    /// How the last import or export went.
    pub fn file_note(&self) -> Option<&str> {
        self.file_note.as_deref()
    }

    // Everything else

    /// Runs an action from the status line or the banner. The view handles the
    /// ones that need the clipboard or a browser.
    pub fn act(&mut self, action: Action) {
        match action {
            Action::TurnOff => self.turn_on(Choice::Default),
            Action::StopPreview => self.set_live(false),
            Action::KeepPreview => {
                self.tray.keep_preview();
                self.refresh();
            }
            Action::TryAgain => {
                self.dismissed = None;
                match self.status.problem.as_ref().and_then(|problem| problem.choice.clone()) {
                    Some(choice) => self.turn_on(choice),
                    None => self.recheck(),
                }
            }
            Action::Resume => self.set_automatic(true),
            Action::CopyDetails | Action::Report => {}
        }
    }

    /// Technical text for a bug report.
    pub fn details(&self) -> String {
        let problem = self.status.problem.as_ref().map(|problem| problem.error.to_string());
        let problem = problem.unwrap_or_else(|| "no problem".into());
        format!("Spectro {}: {problem}", env!("CARGO_PKG_VERSION"))
    }

    pub fn recheck(&mut self) {
        self.tray.recheck();
        self.refresh();
    }

    /// Fetches the tray's status. Returns whether anything shown has changed.
    pub fn refresh(&mut self) -> bool {
        let shown =
            |model: &Self| (model.status_line(), model.banner(), model.rows(), model.page());
        let before = shown(self);
        self.status = self.tray.status();
        // The tray's menu can pause too, and must not be overruled by a save.
        self.config.settings.automatic = !self.status.paused;
        let ended = self.sent.is_some() && !self.status.previewing;
        if ended {
            self.sent = None;
            self.live = false;
        }
        ended || shown(self) != before
    }

    fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let mut config = self.config.clone();
        change(&mut config.settings);
        self.commit(config);
    }

    fn name_of(&self, choice: &Choice) -> String {
        match choice {
            Choice::Default => "Default".into(),
            Choice::Preset(id) => {
                self.config.preset(id).map_or_else(|| id.clone(), |preset| preset.name.clone())
            }
        }
    }

    fn saved(&self, preset: &Preset) -> Draft {
        let game = preset.game.as_ref().and_then(|name| self.config.game(name));
        let auto = game.is_some_and(|g| g.auto && g.default_preset.as_ref() == Some(&preset.id));
        Draft { preset: preset.clone(), auto }
    }

    fn edit(&mut self, edit: impl FnOnce(&mut Draft)) {
        let Choice::Preset(id) = self.selected.clone() else { return };
        let Some(saved) = self.config.preset(&id).map(|preset| self.saved(preset)) else { return };
        let mut draft = self.draft();
        edit(&mut draft);
        if draft == saved {
            self.drafts.remove(&id);
        } else {
            self.drafts.insert(id, draft);
        }
        self.sync_preview();
    }

    /// The config with some of the unsaved changes in it.
    fn with_drafts(&self, wanted: impl Fn(&Draft) -> bool) -> Config {
        let mut config = self.config.clone();
        for draft in self.drafts.values().filter(|draft| wanted(draft)) {
            let Preset { id, game: name, .. } = &draft.preset;
            for game in &mut config.games {
                if draft.auto && Some(&game.name) == name.as_ref() {
                    game.default_preset = Some(id.clone());
                    game.auto = true;
                } else {
                    game.default_preset.take_if(|preset| preset == id);
                }
            }
            if let Some(preset) = config.presets.iter_mut().find(|preset| preset.id == *id) {
                *preset = draft.preset.clone();
                preset.name = preset.name.trim().into();
            }
        }
        config
    }

    /// Saves the config and makes it the current one, or reports why not.
    fn commit(&mut self, config: Config) -> bool {
        let saved = self.path.as_ref().map_or(Ok(()), |path| config.save(path));
        self.failure = saved.err().map(|error| (SAVE_FAILED, error.to_string()));
        if self.failure.is_some() {
            return false;
        }
        self.config = config;
        // A draft that now matches what is saved is no longer a change.
        let drafts = std::mem::take(&mut self.drafts);
        self.drafts = drafts
            .into_iter()
            .filter(|(id, draft)| {
                self.config.preset(id).is_some_and(|preset| {
                    let mut trimmed = draft.clone();
                    trimmed.preset.name = trimmed.preset.name.trim().into();
                    self.saved(preset) != trimmed
                })
            })
            .collect();
        self.tray.reload(&self.config);
        self.sync_preview();
        true
    }

    fn turn_on(&mut self, choice: Choice) {
        self.dismissed = None;
        self.tray.apply(choice);
        // Applying ends any preview.
        self.sent = None;
        self.status = self.tray.status();
        if self.status.problem.as_ref().is_some_and(|problem| !problem.vibrance_only) {
            // Another preview would only be refused too, and hide the problem.
            self.live = false;
        }
        self.sync_preview();
    }

    /// Asks the tray for the preview that the switch, the selection and the
    /// sliders call for, if it is not the current one.
    fn sync_preview(&mut self) {
        let on = matches!(&self.status.on, Some((choice, _)) if *choice == self.selected);
        let needed = self.live && self.status.displays.is_ok() && (!on || self.dirty());
        let Preset { adjustment, displays, .. } = self.draft().preset;
        let wanted = needed.then_some((adjustment, displays));
        if wanted != self.sent {
            match wanted {
                Some((adjustment, displays)) => self.tray.preview(adjustment, displays),
                None => self.tray.cancel_preview(),
            }
            self.sent = wanted;
        }
        self.refresh();
    }
}

const SAVE_FAILED: &str = "Your changes couldn't be saved.";

fn profiles(count: usize) -> String {
    format!("{count} profile{}", if count == 1 { "" } else { "s" })
}

/// Output level for each of `count` evenly spaced input levels.
pub fn curve(adjustment: &Adjustment, count: usize) -> Vec<f32> {
    let stored = Stored::from(adjustment);
    (0..count).map(|i| stored.curve(i as f64 / (count - 1) as f64)).collect()
}

/// The ten dark greys of the preview strips, as levels from 0 to 1.
pub fn dark_tones(adjustment: &Adjustment) -> [f32; 10] {
    let stored = Stored::from(adjustment);
    std::array::from_fn(|i| stored.curve(i as f64 * 7.0 / 255.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{MockPlatform, MockTray};
    use spectro_core::{DisplayBackend, MockBackend};

    const CONFIG: &str = r#"
version = 1
[settings]
intro_seen = true
[[games]]
name = "Alpha"
exe = ["alpha.exe"]
default_preset = "night"
[[games]]
name = "Beta"
exe = ["beta.exe"]
[[presets]]
id = "night"
name = "Night"
game = "Alpha"
brightness = 55
contrast = 70
gamma = 2.0
vibrance = 50
[[presets]]
id = "day"
name = "Day"
brightness = 50
contrast = 55
gamma = 1.3
vibrance = 60
"#;

    fn with(config: Config) -> (Model, MockTray) {
        let tray = MockTray::new(config.clone());
        let app = |name: &str, exe: &str| App { name: name.into(), exe: exe.into() };
        let apps = vec![app("Alpha", "ALPHA.exe"), app("Gamma Quest", "gq.exe")];
        let platform = MockPlatform { apps, starts_with_windows: false };
        (Model::new(config, None, Box::new(tray.clone()), Box::new(platform)), tray)
    }

    fn model() -> (Model, MockTray) {
        with(Config::parse(CONFIG).unwrap())
    }

    fn preset(id: &str) -> Choice {
        Choice::Preset(id.into())
    }

    /// The gamma stored on the primary display, or `None` if never changed.
    fn screen(tray: &MockTray) -> Option<u32> {
        tray.engine().backend().snapshot(MockBackend::PRIMARY).unwrap().color.values[6]
    }

    #[test]
    fn default_is_listed_first_and_cannot_be_edited() {
        let (mut model, _) = model();
        let rows = model.rows();
        let names: Vec<_> = rows.iter().map(|row| (&*row.name, &*row.detail)).collect();
        assert_eq!(names, [("Default", "Normal colours"), ("Night", "Alpha"), ("Day", "No game")]);
        model.select(Choice::Default);
        model.slide(Slider::Gamma, 2.0);
        model.rename("Mine");
        assert!(!model.editable() && !model.dirty());
        assert_eq!(model.draft().preset.adjustment, Adjustment::DEFAULT);
    }

    #[test]
    fn editing_marks_a_preset_until_it_is_saved_or_undone() {
        let (mut model, _) = model();
        model.slide(Slider::Gamma, 2.2);
        assert!(model.dirty() && model.rows()[1].dirty && !model.rows()[2].dirty);
        assert_eq!(model.config().presets[0].adjustment.gamma.get(), 2.0);
        model.slide(Slider::Gamma, 2.0);
        assert!(!model.dirty(), "back at the saved value");
        model.rename("Dusk");
        model.save();
        assert!(!model.dirty());
        assert_eq!(model.config().presets[0].name, "Dusk");
    }

    #[test]
    fn unsaved_changes_survive_looking_at_another_preset() {
        let (mut model, _) = model();
        model.slide(Slider::Brightness, 80.0);
        model.select(preset("day"));
        assert!(!model.dirty());
        model.select(preset("night"));
        assert_eq!(model.draft().preset.adjustment.brightness.get(), 80);
    }

    #[test]
    fn sliders_clamp_to_their_range() {
        let (mut model, _) = model();
        model.slide(Slider::Brightness, 400.0);
        model.slide(Slider::Gamma, 0.0);
        model.slide(Slider::Contrast, f64::NAN);
        let shown = model.draft().preset.adjustment;
        assert_eq!((shown.brightness.get(), shown.gamma.get()), (100, 0.3));
        assert_eq!(shown.contrast.get(), 70, "nonsense is ignored");
    }

    #[test]
    fn a_blank_name_is_not_saved() {
        let (mut model, _) = model();
        model.rename("  ");
        assert!(model.dirty() && !model.can_save() && !model.can_apply());
        model.save();
        assert_eq!(model.config().presets[0].name, "Night");
    }

    #[test]
    fn reset_sets_normal_colours_without_saving() {
        let (mut model, _) = model();
        model.reset();
        assert_eq!(model.draft().preset.adjustment, Adjustment::DEFAULT);
        assert!(model.dirty());
    }

    #[test]
    fn applying_saves_and_turns_the_preset_on() {
        let (mut model, tray) = model();
        model.slide(Slider::Gamma, 2.2);
        model.apply();
        assert!(!model.dirty());
        assert_eq!(screen(&tray), Some(220));
        let line = model.status_line();
        assert_eq!((line.dot, &*line.title), (Dot::On, "Night is on"));
        assert_eq!(line.why, "Manual, turned on from this window");
        assert_eq!(line.links, [("Turn off", Action::TurnOff)]);
        model.act(Action::TurnOff);
        assert_eq!(screen(&tray), Some(100));
        assert_eq!(model.status_line().title, "Default is on");
        assert_eq!(model.status_line().links, []);
    }

    #[test]
    fn the_status_says_why_a_preset_is_on() {
        let (mut model, tray) = model();
        assert_eq!(model.status_line().title, "No profile is on");
        tray.engine().apply(preset("day"), Origin::Tray, tray.now()).unwrap();
        model.refresh();
        assert_eq!(model.status_line().why, "Manual, turned on from the tray");
        tray.engine().apply(Choice::Default, Origin::Tray, tray.now()).unwrap();
        tray.engine().switcher().focus(Some("alpha.exe"), tray.now());
        tray.skip(Duration::from_secs(1));
        assert!(model.refresh());
        assert_eq!(model.status_line().why, "Automatic, for Alpha");
        tray.engine().switcher().focus(None, tray.now());
        tray.skip(Duration::from_secs(1));
        model.refresh();
        assert_eq!(model.status_line().why, "Automatic, after Alpha");
    }

    #[test]
    fn live_preview_follows_the_sliders_and_the_selection() {
        let (mut model, tray) = model();
        model.set_live(true);
        assert_eq!(screen(&tray), Some(200));
        model.slide(Slider::Gamma, 2.5);
        assert_eq!(screen(&tray), Some(250));
        model.select(preset("day"));
        assert_eq!(screen(&tray), Some(130));
        let line = model.status_line();
        assert_eq!((line.dot, &*line.title), (Dot::Previewing, "Previewing Day"));
        assert_eq!(line.why, "Goes back in 15 s");
        let links = [("Keep", Action::KeepPreview), ("Stop preview", Action::StopPreview)];
        assert_eq!(line.links, links);
        model.act(Action::StopPreview);
        assert!(!model.live());
        assert_eq!(screen(&tray), None, "nothing was on before");
    }

    #[test]
    fn an_unkept_preview_turns_the_switch_off() {
        let (mut model, tray) = model();
        model.set_live(true);
        tray.skip(Duration::from_secs(15));
        assert!(model.refresh());
        assert!(!model.live());
        assert_eq!(model.status_line().dot, Dot::Idle);
    }

    #[test]
    fn a_kept_preview_stays_and_says_what_comes_back() {
        let (mut model, tray) = model();
        model.apply();
        model.select(preset("day"));
        model.set_live(true);
        model.act(Action::KeepPreview);
        tray.skip(Duration::from_secs(60));
        model.refresh();
        assert!(model.live());
        assert_eq!(model.status_line().why, "Night comes back when you stop");
        assert_eq!(model.status_line().links, [("Stop preview", Action::StopPreview)]);
    }

    #[test]
    fn a_preset_that_is_on_and_unchanged_needs_no_preview() {
        let (mut model, _) = model();
        model.apply();
        model.set_live(true);
        assert_eq!(model.status_line().title, "Night is on");
        model.slide(Slider::Gamma, 2.5);
        assert_eq!(model.status_line().title, "Previewing Night");
        model.apply();
        assert!(model.live());
        assert_eq!(model.status_line().title, "Night is on");
    }

    #[test]
    fn a_rejected_change_shows_a_banner_that_can_retry() {
        let (mut model, tray) = model();
        model.apply();
        tray.engine().backend().reject_changes(true);
        model.select(preset("day"));
        model.apply();
        let banner = model.banner().unwrap();
        assert!(banner.is_error);
        assert_eq!(banner.title, "The NVIDIA driver rejected this change.");
        assert_eq!(banner.text, "Night is still on.");
        assert!(model.details().contains("rejected by the mock"));
        model.act(Action::TryAgain);
        assert!(model.banner().is_some(), "still rejected");
        tray.engine().backend().reject_changes(false);
        model.act(Action::TryAgain);
        assert_eq!(model.banner(), None);
        assert_eq!(model.status_line().title, "Day is on");
    }

    #[test]
    fn choosing_another_preset_dismisses_the_banner() {
        let (mut model, tray) = model();
        tray.engine().backend().reject_changes(true);
        model.apply();
        assert_eq!(model.banner().unwrap().text, "Your display hasn't changed.");
        model.select(preset("day"));
        assert_eq!(model.banner(), None);
    }

    #[test]
    fn a_missing_card_replaces_the_editor_until_it_is_found() {
        let (mut model, tray) = model();
        tray.engine().backend().unplug(true);
        model.recheck();
        assert_eq!(model.page(), Page::NoCard);
        assert_eq!(model.status_line().title, "Can't change colours");
        assert_eq!(model.rows().len(), 3, "profiles stay listed");
        tray.engine().backend().unplug(false);
        model.recheck();
        assert_eq!(model.page(), Page::Editor);
    }

    #[test]
    fn pausing_shows_a_banner_that_can_resume() {
        let (mut model, _) = model();
        model.set_automatic(false);
        let banner = model.banner().unwrap();
        assert!(!banner.is_error);
        assert_eq!(banner.title, "Automatic switching is paused.");
        model.act(Action::Resume);
        assert_eq!(model.banner(), None);
        assert!(model.config().settings.automatic);
    }

    #[test]
    fn pausing_from_the_tray_is_not_undone_by_saving() {
        let (mut model, tray) = model();
        tray.engine().switcher().set_paused(true, tray.now());
        model.refresh();
        model.slide(Slider::Gamma, 2.5);
        model.save();
        assert!(!model.config().settings.automatic);
    }

    #[test]
    fn use_automatically_moves_between_a_games_presets() {
        let (mut model, _) = model();
        assert!(model.draft().auto);
        model.select(preset("day"));
        model.set_auto(true);
        assert!(!model.draft().auto, "there is no game to do it for");
        model.set_game(Some("Alpha".into()));
        model.set_auto(true);
        model.save();
        assert_eq!(model.config().games[0].default_preset.as_deref(), Some("day"));
        model.select(preset("night"));
        assert!(!model.draft().auto && !model.dirty());
    }

    #[test]
    fn moving_a_preset_to_another_game_stops_the_old_one_using_it() {
        let (mut model, _) = model();
        model.set_game(Some("Beta".into()));
        assert!(!model.draft().auto);
        model.save();
        assert_eq!(model.config().games[0].default_preset, None);
        assert_eq!(model.config().presets[0].game.as_deref(), Some("Beta"));
    }

    #[test]
    fn monitors_include_one_that_is_not_connected() {
        let (mut model, _) = model();
        let second = DisplayTarget::One(MockBackend::SECOND);
        let mut expected = vec![
            ("Monitor 1 (primary)".to_string(), DisplayTarget::Primary),
            ("Monitor 2".into(), second),
            ("All monitors".into(), DisplayTarget::All),
        ];
        assert_eq!(model.monitors(), expected);
        let gone = DisplayTarget::One(spectro_core::DisplayId(5));
        model.set_displays(gone);
        expected.push(("Not connected (0x00000005)".into(), gone));
        assert_eq!(model.monitors(), expected);
    }

    #[test]
    fn adding_offers_known_games_then_running_apps() {
        let (mut model, _) = model();
        model.open_add();
        let Some(Dialog::Add(form)) = model.dialog() else { panic!("no dialog") };
        let names: Vec<_> = form.apps.iter().map(|app| &*app.name).collect();
        assert_eq!(names, ["Alpha", "Beta", "Gamma Quest"]);
        assert_eq!(form.picked, Some(0), "the selected profile's game");
    }

    #[test]
    fn adding_a_preset_for_a_new_game_saves_both() {
        let (mut model, _) = model();
        model.open_add();
        model.add();
        assert!(model.dialog().is_some(), "a name is needed");
        model.edit_add(|form| {
            form.name = " Raids ".into();
            form.picked = Some(2);
            form.from = Some("night".into());
        });
        model.add();
        assert_eq!(model.dialog(), None);
        assert_eq!(model.selected(), &preset("raids"));
        let added = model.config().preset("raids").unwrap();
        assert_eq!((&*added.name, added.game.as_deref()), ("Raids", Some("Gamma Quest")));
        assert_eq!(added.adjustment.gamma.get(), 2.0);
        assert_eq!(model.config().game("Gamma Quest").unwrap().exe, ["gq.exe"]);
        assert!(!model.dirty());
    }

    #[test]
    fn browsing_adds_the_exe_and_picks_it() {
        let (mut model, _) = model();
        model.open_add();
        model.browse(Path::new("/games/Delta.exe"));
        model.browse(Path::new("/games/BETA.EXE"));
        let Some(Dialog::Add(form)) = model.dialog() else { panic!("no dialog") };
        assert_eq!(form.apps[3], App { name: "Delta".into(), exe: "Delta.exe".into() });
        assert_eq!((form.apps.len(), form.picked), (4, Some(1)), "Beta was already listed");
        model.browse(Path::new("/games/readme.txt"));
        let Some(Dialog::Add(form)) = model.dialog() else { panic!("no dialog") };
        assert_eq!((form.apps.len(), form.picked), (4, Some(1)));
        assert_eq!(form.problem, Some("Choose a file that ends in .exe"));
    }

    #[test]
    fn deleting_the_preset_that_is_on_goes_to_default() {
        let (mut model, tray) = model();
        model.apply();
        model.ask_delete("night".into());
        model.delete();
        assert_eq!(model.dialog(), None);
        assert_eq!(model.config().presets.len(), 1);
        assert_eq!(model.config().games[0].default_preset, None);
        assert_eq!(model.selected(), &preset("day"));
        assert_eq!(screen(&tray), Some(100));
    }

    #[test]
    fn without_presets_the_editor_asks_for_the_first_one() {
        let config = Config::parse("version = 1\n[settings]\nintro_seen = true").unwrap();
        let (model, _) = with(config);
        assert_eq!(model.page(), Page::NoProfiles);
        assert_eq!(model.rows().len(), 1);
    }

    #[test]
    fn the_intro_shows_until_it_is_read() {
        let (mut model, _) = with(Config::default());
        assert_eq!(model.page(), Page::Intro);
        model.finish_intro();
        assert_eq!(model.page(), Page::NoProfiles);
    }

    #[test]
    fn settings_open_from_any_page_and_a_profile_closes_them() {
        let (mut model, _) = model();
        model.open_settings();
        assert_eq!(model.page(), Page::Settings);
        assert!(model.rows().iter().all(|row| !row.selected));
        model.select(preset("day"));
        assert_eq!(model.page(), Page::Editor);
    }

    #[test]
    fn closing_asks_about_unsaved_changes() {
        let (mut model, _) = model();
        assert!(model.may_close());
        model.slide(Slider::Gamma, 2.5);
        model.select(preset("day"));
        model.slide(Slider::Gamma, 1.1);
        assert!(!model.may_close());
        assert_eq!(model.dialog(), Some(&Dialog::Unsaved));
        assert!(model.close_with(true));
        let gammas: Vec<_> =
            model.config().presets.iter().map(|p| p.adjustment.gamma.get()).collect();
        assert_eq!(gammas, [2.5, 1.1], "every changed preset is saved");
    }

    #[test]
    fn closing_without_saving_ends_the_preview() {
        let (mut model, tray) = model();
        model.set_live(true);
        model.slide(Slider::Gamma, 2.5);
        assert!(!model.may_close());
        assert!(model.close_with(false));
        assert_eq!(model.config().presets[0].adjustment.gamma.get(), 2.0);
        assert_eq!(screen(&tray), None);
    }

    #[test]
    fn a_failed_save_keeps_the_changes_and_says_so() {
        let folder = tempfile::tempdir().unwrap();
        let config = Config::parse(CONFIG).unwrap();
        let (mut model, _) = with(config);
        model.path = Some(folder.path().to_path_buf()); // a folder, not a file
        model.slide(Slider::Gamma, 2.5);
        model.save();
        assert!(model.dirty());
        assert_eq!(model.banner().unwrap().title, "Your changes couldn't be saved.");
        assert!(!model.close_with(true), "the window stays open");
        model.path = Some(folder.path().join("config.toml"));
        model.save();
        assert_eq!(model.banner(), None);
        let saved = Config::load(&folder.path().join("config.toml")).unwrap();
        assert_eq!(&saved, model.config());
    }

    #[test]
    fn exporting_then_importing_brings_presets_back() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("profiles.toml");
        let (mut model, _) = model();
        model.export(&file);
        assert_eq!(model.file_note(), Some("Exported 2 profiles"));
        model.import(&file);
        assert_eq!(model.file_note(), Some("All of these profiles are already here"));
        model.ask_delete("night".into());
        model.delete();
        model.import(&file);
        assert_eq!(model.file_note(), Some("Added 1 profile"));
        assert!(model.config().preset("night").is_some());
        fs::write(&file, "nonsense").unwrap();
        model.import(&file);
        assert!(model.file_note().unwrap().starts_with("Couldn't import"));
        assert_eq!(model.config().presets.len(), 2);
    }

    #[test]
    fn the_preview_strips_use_the_real_curve() {
        let labs = model().0.draft().preset.adjustment;
        assert_eq!(curve(&Adjustment::DEFAULT, 3), [0.0, 0.5, 1.0]);
        assert!(dark_tones(&labs)[5] > dark_tones(&Adjustment::DEFAULT)[5] + 0.1);
    }
}
