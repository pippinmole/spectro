//! Settings window. GPUI types stay inside this crate, and all behaviour that
//! does not need them is in `model`. See `design/SPEC.md` for the design.

mod controls;
mod dialogs;
mod icons;
pub mod mock;
pub mod model;
mod pages;
mod palette;
mod window;

use std::borrow::Cow;

use gpui::{
    App, AppContext as _, AssetSource, Bounds, Entity, SharedString, TitlebarOptions, Window,
    WindowBounds, WindowOptions, point, px, size,
};
use gpui_component::Root;

use model::Model;
use window::SettingsWindow;

/// Opens the window and returns when it has closed.
pub fn run(model: Model) {
    gpui_platform::application().with_assets(Assets).run(move |cx| {
        init(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(960.), px(640.)),
                cx,
            ))),
            window_min_size: Some(size(px(800.), px(560.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Gammatray".into()),
                appears_transparent: true,
                // The window draws its own buttons, so a Mac's go out of sight.
                traffic_light_position: Some(point(px(-100.), px(-100.))),
            }),
            app_owns_titlebar_drag: true,
            ..Default::default()
        };
        let window = cx.open_window(options, |window, cx| build(model, window, cx));
        cx.spawn(async move |cx| {
            window.await.expect("the settings window could not open");
            cx.update(|cx| cx.activate(true));
        })
        .detach();
    });
}

/// The icons that `gpui-component` looks up by name.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok((path == "icons/check.svg").then_some(Cow::Borrowed(icons::TICK.as_bytes())))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

/// Loads fonts, key bindings and styles. Call once, before `build`.
pub fn init(cx: &mut App) {
    gpui_component::init(cx);
    let fonts: [&[u8]; 3] = [
        include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf"),
        include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf"),
        include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf"),
    ];
    cx.text_system()
        .add_fonts(fonts.map(Cow::Borrowed).into())
        .expect("the bundled fonts are valid");
}

/// The window's content.
pub fn build(model: Model, window: &mut Window, cx: &mut App) -> Entity<Root> {
    let view = cx.new(|cx| SettingsWindow::new(model, window, cx));
    cx.new(|cx| Root::new(view, window, cx))
}
