//! The user's presets and settings, stored as TOML.

use std::{
    collections::HashSet,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{Adjustment, DisplayTarget};

const VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("could not read or write {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("the config is not valid: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("the config has no version number")]
    MissingVersion,
    #[error("the config is version {0}, but this app only knows versions up to {VERSION}")]
    UnknownVersion(i64),
    #[error("the config is not valid: {0}")]
    Invalid(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    version: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub games: Vec<Game>,
    #[serde(default)]
    pub presets: Vec<Preset>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Switch when a game gets focus. Off is the same as "paused".
    pub automatic: bool,
    /// Go back to Default when the game loses focus.
    pub restore_on_focus_loss: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { automatic: true, restore_on_focus_loss: true }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub name: String,
    pub exe: Vec<String>,
    /// ID of the preset to turn on when the game gets focus.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_preset: Option<String>,
    #[serde(default = "yes")]
    pub auto: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    /// Name of a game in `games`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
    #[serde(flatten)]
    pub adjustment: Adjustment,
    #[serde(default)]
    pub displays: DisplayTarget,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: VERSION,
            settings: Settings::default(),
            games: Vec::new(),
            presets: Vec::new(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        // Check the version first: another version may not fit these structs.
        let table: toml::Table = toml::from_str(text)?;
        let version = table.get("version").and_then(toml::Value::as_integer);
        match version.ok_or(ConfigError::MissingVersion)? {
            // Migrations from older versions go here once there is a version 2.
            v if v == i64::from(VERSION) => {}
            other => return Err(ConfigError::UnknownVersion(other)),
        }
        let config: Self = toml::from_str(text)?;
        config.validate()?;
        Ok(config)
    }

    /// Reads the config, or returns the defaults if there is no file yet.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(ConfigError::Io { path: path.into(), source }),
        }
    }

    /// Replaces the file in one step and keeps the previous one as `.bak`.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        self.validate()?;
        let text = toml::to_string_pretty(self).expect("the config always fits TOML");
        let write = || {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            let temporary = path.with_added_extension("tmp");
            let mut file = fs::File::create(&temporary)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            drop(file);
            if path.exists() {
                fs::copy(path, path.with_added_extension("bak"))?;
            }
            fs::rename(&temporary, path)
        };
        write().map_err(|source| ConfigError::Io { path: path.into(), source })
    }

    pub fn preset(&self, id: &str) -> Option<&Preset> {
        self.presets.iter().find(|preset| preset.id == id)
    }

    pub fn game(&self, name: &str) -> Option<&Game> {
        self.games.iter().find(|game| game.name == name)
    }

    /// The game an exe name such as `Game.exe` belongs to, ignoring case.
    pub fn game_for_exe(&self, exe: &str) -> Option<&Game> {
        self.games.iter().find(|game| game.exe.iter().any(|name| same_exe(name, exe)))
    }

    fn validate(&self) -> Result<(), ConfigError> {
        let check = |ok: bool, problem: String| {
            if ok { Ok(()) } else { Err(ConfigError::Invalid(problem)) }
        };
        let mut games = HashSet::new();
        let mut exes = HashSet::new();
        for game in &self.games {
            check(games.insert(&game.name), format!("two games are called {:?}", game.name))?;
            for exe in &game.exe {
                check(exes.insert(exe.to_lowercase()), format!("two games use {exe:?}"))?;
            }
        }
        let mut ids = HashSet::new();
        for preset in &self.presets {
            check(!preset.id.is_empty(), format!("preset {:?} has no ID", preset.name))?;
            check(ids.insert(&preset.id), format!("two presets have the ID {:?}", preset.id))?;
            if let Some(game) = &preset.game {
                check(
                    games.contains(game),
                    format!("preset {:?} is for a game that is not listed, {game:?}", preset.id),
                )?;
            }
        }
        for game in &self.games {
            let Some(id) = &game.default_preset else { continue };
            check(
                self.preset(id).is_some_and(|preset| preset.game.as_ref() == Some(&game.name)),
                format!("game {:?} uses {id:?}, which is not one of its presets", game.name),
            )?;
        }
        Ok(())
    }
}

/// Windows file names ignore case.
fn same_exe(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Gamma, Percent};

    const PLAN: &str = r#"
version = 1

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
"#;

    fn error(text: &str) -> String {
        Config::parse(text).unwrap_err().to_string()
    }

    #[test]
    fn reads_the_example_from_the_plan() {
        let config = Config::parse(PLAN).unwrap();
        let labs = config.preset("tarkov-labs").unwrap();
        assert_eq!(labs.adjustment.brightness, Percent::new(55).unwrap());
        assert_eq!(labs.adjustment.gamma, Gamma::new(2.0).unwrap());
        assert_eq!(config.games[0].default_preset.as_deref(), Some("tarkov-labs"));
        assert_eq!(config.settings, Settings { automatic: true, restore_on_focus_loss: true });
    }

    #[test]
    fn saving_and_loading_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gammatray").join("config.toml");
        let mut config = Config::parse(PLAN).unwrap();
        config.settings.restore_on_focus_loss = false;
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), config);
    }

    #[test]
    fn a_missing_file_means_defaults() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(Config::load(&folder.path().join("none.toml")).unwrap(), Config::default());
    }

    #[test]
    fn saving_keeps_one_backup_and_no_leftovers() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.toml");
        let first = Config::parse(PLAN).unwrap();
        first.save(&path).unwrap();
        Config::default().save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), Config::default());
        assert_eq!(Config::load(&folder.path().join("config.toml.bak")).unwrap(), first);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
    }

    #[test]
    fn an_invalid_config_is_never_written() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.toml");
        let mut config = Config::parse(PLAN).unwrap();
        config.save(&path).unwrap();
        config.presets.push(config.presets[0].clone());
        assert!(config.save(&path).is_err());
        assert_eq!(Config::load(&path).unwrap().presets.len(), 1);
    }

    #[test]
    fn other_versions_are_refused() {
        assert!(error("").contains("no version"));
        assert!(error("version = 2").contains("version 2"));
        assert!(error("version = 0").contains("version 0"));
    }

    #[test]
    fn mistakes_are_explained() {
        let twice = format!("{PLAN}{}", &PLAN[PLAN.find("[[presets]]").unwrap()..]);
        assert!(error(&twice).contains("tarkov-labs"));
        assert!(error(&PLAN.replace("\"tarkov-labs\"\nauto", "\"gone\"\nauto")).contains("gone"));
        assert!(
            error(&PLAN.replace("game = \"Escape from Tarkov\"", "game = \"Hunt\""))
                .contains("Hunt")
        );
        assert!(error(&PLAN.replace("gamma = 2.0", "gamma = 9.0")).contains('9'));
        assert!(error(&PLAN.replace("id = \"tarkov-labs\"", "id = \"\"")).contains("ID"));
    }

    #[test]
    fn a_game_cannot_use_another_games_preset() {
        let text = format!("{PLAN}\n[[games]]\nname = \"Hunt\"\nexe = [\"HuntGame.exe\"]\n");
        let mut config = Config::parse(&text).unwrap();
        config.games[1].default_preset = Some("tarkov-labs".into());
        assert!(config.validate().unwrap_err().to_string().contains("Hunt"));
    }

    #[test]
    fn two_games_cannot_share_an_exe() {
        let game = "\n[[games]]\nname = \"Copy\"\nexe = [\"escapefromtarkov.EXE\"]\n";
        assert!(error(&format!("{PLAN}{game}")).contains("escapefromtarkov.EXE"));
    }

    #[test]
    fn exe_names_ignore_case() {
        let config = Config::parse(PLAN).unwrap();
        assert!(config.game_for_exe("escapefromtarkov.exe").is_some());
        assert!(config.game_for_exe("tarkov.exe").is_none());
    }
}
