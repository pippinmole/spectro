//! Opens the window in one of the design's states, with sample data and a mock
//! display:
//!
//! ```sh
//! cargo run -p ui --example demo -- rejected
//! cargo run -p ui --example demo -- --shots target/shots
//! ```
//!
//! The second form saves a picture of every state instead.

use std::{path::Path, sync::Arc, time::Duration};

use gammatray_core::{Choice, Config, Origin, Theme};
use gpui::{
    HeadlessAppContext, InputEvent as _, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    point, px, size,
};
use ui::{
    mock::{MockPlatform, MockTray},
    model::{App, Model, Slider},
};

const VIEWS: [&str; 16] = [
    "main", "auto", "settings", "add", "first", "empty", "unsaved", "live", "nocard", "rejected",
    "paused", "light", "minsize", "default", "delete", "closing",
];

/// Pictures of the main view after a click.
const MENUS: [(&str, f32, f32, MouseButton); 3] = [
    ("menu-game", 400., 608., MouseButton::Left),
    ("menu-monitor", 760., 608., MouseButton::Left),
    ("menu-profile", 120., 168., MouseButton::Right),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--shots", folder] => save_pictures(Path::new(folder)),
        [] => ui::run(model("main")),
        [view] if VIEWS.contains(&view) => ui::run(model(view)),
        _ => eprintln!("Choose one of: {}", VIEWS.join(", ")),
    }
}

fn model(view: &str) -> Model {
    let mut config = Config::parse(include_str!("sample.toml")).expect("the sample is valid");
    match view {
        "first" => config.settings.intro_seen = false,
        "empty" => {
            config.presets.clear();
            config.games.clear();
        }
        "light" => config.settings.theme = Theme::Light,
        _ => {}
    }
    let tray = MockTray::new(config.clone());
    let preset = |id: &str| Choice::Preset(id.into());
    match view {
        "auto" => {
            tray.engine().switcher().focus(Some("EscapeFromTarkov.exe"), tray.now());
            tray.skip(Duration::from_secs(1));
        }
        "first" | "empty" | "nocard" => {}
        _ => tray.engine().apply(preset("labs"), Origin::Tray, tray.now()).expect("it exists"),
    }
    tray.engine().backend().unplug(view == "nocard");
    tray.engine().recheck(tray.now());
    let platform = MockPlatform {
        apps: vec![App { name: "Notepad".into(), exe: "notepad.exe".into() }],
        starts_with_windows: false,
    };
    let mut model = Model::new(config, None, Box::new(tray.clone()), Box::new(platform));
    match view {
        "settings" => model.open_settings(),
        "add" => {
            model.open_add();
            model.edit_add(|form| form.name = "Night raids".into());
        }
        "unsaved" | "closing" => {
            model.slide(Slider::Gamma, 2.2);
            model.slide(Slider::Brightness, 58.0);
            if view == "closing" {
                model.may_close();
            }
        }
        "live" => {
            model.select(preset("interchange"));
            model.slide(Slider::Gamma, 1.85);
            model.set_live(true);
        }
        "rejected" => {
            tray.engine().backend().reject_changes(true);
            model.select(preset("interchange"));
            model.apply();
            tray.engine().backend().reject_changes(false);
        }
        "paused" => model.set_automatic(false),
        "default" => model.select(Choice::Default),
        "delete" => model.ask_delete("customs".into()),
        _ => {}
    }
    model
}

fn save_pictures(folder: &Path) {
    std::fs::create_dir_all(folder).expect("the folder can be created");
    let platform = gpui_platform::current_platform(true);
    let mut cx = HeadlessAppContext::with_platform(
        platform.text_system(),
        Arc::new(ui::Assets),
        gpui_platform::current_headless_renderer,
    );
    cx.update(ui::init);
    let views = VIEWS.map(|view| (view, None));
    let menus = MENUS.map(|(view, x, y, button)| (view, Some((point(px(x), px(y)), button))));
    for (view, click) in views.into_iter().chain(menus) {
        let (width, height) = if view == "minsize" { (800., 560.) } else { (960., 640.) };
        let window = cx
            .open_window(size(px(width), px(height)), |window, cx| {
                ui::build(model(view), window, cx)
            })
            .expect("the window opens");
        cx.run_until_parked();
        if let Some((position, button)) = click {
            cx.update_window(window.into(), |_, window, _| window.activate_window())
                .expect("the window is open");
            cx.run_until_parked();
            let events = [
                MouseMoveEvent { position, ..Default::default() }.to_platform_input(),
                MouseDownEvent { position, button, click_count: 1, ..Default::default() }
                    .to_platform_input(),
                MouseUpEvent { position, button, click_count: 1, ..Default::default() }
                    .to_platform_input(),
            ];
            for event in events {
                cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_event(event, cx);
                })
                .expect("the window is open");
                cx.run_until_parked();
            }
            // Menus fade in, by a clock that stands still here.
            cx.advance_clock(Duration::from_secs(1));
            cx.update_window(window.into(), |_, window, _| window.refresh())
                .expect("the window is open");
            cx.run_until_parked();
        }
        let picture = cx.capture_screenshot(window.into()).expect("the window draws");
        picture.save(folder.join(format!("{view}.png"))).expect("the picture can be saved");
    }
}
