//! The window: its frame, and keeping the controls in step with the model.

use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _, FontFeatures,
    FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    WindowAppearance, WindowControlArea, div, prelude::FluentBuilder as _, px,
};
use gpui_base::{
    input::{InputEvent, InputState},
    slider::{SliderEvent, SliderState},
};
use gpui_component::{
    menu::{ContextMenuExt as _, PopupMenuItem},
    select::SelectEvent,
};

use gammatray_core::{Choice, DisplayTarget, Theme};

use crate::{
    controls::{Choices, Kind, bare_button, button},
    icons::{self, icon},
    model::{Dialog, Dot, Model, Page, Row, Slider},
    palette::{self, FONT, palette},
};

/// How often the tray is asked for its status.
const POLL: Duration = Duration::from_millis(250);

pub struct SettingsWindow {
    pub(crate) model: Model,
    pub(crate) name: Entity<InputState>,
    pub(crate) sliders: [(Slider, Entity<SliderState>, Entity<InputState>); 4],
    pub(crate) game: Choices<Option<String>>,
    pub(crate) monitor: Choices<DisplayTarget>,
    pub(crate) theme: Choices<Theme>,
    pub(crate) compare_focus: FocusHandle,
    pub(crate) new_name: Entity<InputState>,
    pub(crate) start_from: Choices<Option<String>>,
    pub(crate) dialog_focus: FocusHandle,
    /// What had focus before the dialog opened, while one is open.
    before_dialog: Option<Option<FocusHandle>>,
    dark: Option<bool>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsWindow {
    pub fn new(model: Model, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = vec![];
        let name = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(cx.subscribe_in(&name, window, |this, name, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                let name = name.read(cx).value();
                this.change(window, cx, |model| model.rename(&name));
            }
        }));

        let sliders = Slider::ALL.map(|slider| {
            let (min, max, step) = slider.range();
            let state =
                cx.new(|_| SliderState::new().min(min as f32).max(max as f32).step(step as f32));
            let number = cx.new(|cx| InputState::new(window, cx));
            subscriptions.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, event, window, cx| {
                    if let SliderEvent::Change(value) = event {
                        let value = value.end().into();
                        this.change(window, cx, |model| model.slide(slider, value));
                    }
                },
            ));
            subscriptions.push(cx.subscribe_in(
                &number,
                window,
                move |this, number, event, window, cx| {
                    let value = parse(&number.read(cx).value());
                    match event {
                        InputEvent::Change => {
                            let value = value.filter(|value| (min..=max).contains(value));
                            if let Some(value) = value {
                                this.change(window, cx, |model| model.slide(slider, value));
                            }
                        }
                        InputEvent::Blur | InputEvent::PressEnter { .. } => {
                            if let Some(value) = value {
                                this.change(window, cx, |model| model.slide(slider, value));
                            }
                            this.show_number(slider, window, cx);
                        }
                        InputEvent::Focus => {}
                    }
                },
            ));
            (slider, state, number)
        });

        let game = Choices::new(window, cx);
        subscriptions.push(cx.subscribe_in(&game.state, window, |this, _, event, window, cx| {
            let SelectEvent::Confirm(game) = event;
            let game = game.clone().flatten();
            this.change(window, cx, |model| model.set_game(game));
        }));
        let monitor = Choices::new(window, cx);
        subscriptions.push(cx.subscribe_in(
            &monitor.state,
            window,
            |this, _, event, window, cx| {
                if let SelectEvent::Confirm(Some(displays)) = *event {
                    this.change(window, cx, |model| model.set_displays(displays));
                }
            },
        ));
        let theme = Choices::new(window, cx);
        subscriptions.push(cx.subscribe_in(&theme.state, window, |this, _, event, window, cx| {
            if let SelectEvent::Confirm(Some(theme)) = *event {
                this.change(window, cx, |model| model.set_theme(theme));
            }
        }));
        let start_from = Choices::new(window, cx);
        subscriptions.push(cx.subscribe_in(
            &start_from.state,
            window,
            |this, _, event, window, cx| {
                let SelectEvent::Confirm(from) = event;
                let from = from.clone().flatten();
                this.change(window, cx, |model| model.edit_add(|form| form.from = from));
            },
        ));

        let new_name =
            cx.new(|cx| InputState::new(window, cx).placeholder("For example, Night raids"));
        subscriptions.push(cx.subscribe_in(&new_name, window, |this, name, event, window, cx| {
            match event {
                InputEvent::Change => {
                    let name = name.read(cx).value().to_string();
                    this.change(window, cx, |model| model.edit_add(|form| form.name = name));
                }
                InputEvent::PressEnter { .. } => this.change(window, cx, Model::add),
                _ => {}
            }
        }));

        let compare_focus = cx.focus_handle();
        subscriptions.push(cx.on_blur(&compare_focus, window, |this, window, cx| {
            this.change(window, cx, |model| model.compare(false));
        }));
        subscriptions.push(cx.observe_window_appearance(window, |this, window, cx| {
            this.sync(window, cx);
        }));

        let view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            view.update(cx, |this, cx| {
                let may_close = this.model.may_close();
                this.sync(window, cx);
                may_close
            })
            .unwrap_or(true)
        });
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let polled = this.update_in(cx, |this, window, cx| {
                    if this.model.refresh() {
                        this.sync(window, cx);
                    }
                });
                if polled.is_err() {
                    break;
                }
            }
        })
        .detach();

        let mut this = Self {
            model,
            name,
            sliders,
            game,
            monitor,
            theme,
            compare_focus,
            new_name,
            start_from,
            dialog_focus: cx.focus_handle(),
            before_dialog: None,
            dark: None,
            _subscriptions: subscriptions,
        };
        this.sync(window, cx);
        this
    }

    /// Changes the model, then shows the result.
    pub(crate) fn change<R>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Model) -> R,
    ) -> R {
        let result = change(&mut self.model);
        self.sync(window, cx);
        result
    }

    /// Closes the window, unless the model still has something to say.
    pub(crate) fn close(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.change(window, cx, |model| model.close_with(save)) {
            window.remove_window();
        }
    }

    /// Puts the model's values in the controls that keep their own.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let theme = self.model.config().settings.theme;
        let dark = match theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::System => matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        if self.dark != Some(dark) {
            self.dark = Some(dark);
            palette::set_dark(dark, cx);
        }

        let draft = self.model.draft();
        set_text(&self.name, &draft.preset.name, window, cx);
        for (slider, state, number) in self.sliders.clone() {
            let value = slider.get(&draft.preset.adjustment) as f32;
            state.update(cx, |state, cx| {
                if (state.value().end() - value).abs() > 0.001 {
                    state.set_value(value, window, cx);
                }
            });
            // Leave a number alone while it is being typed.
            if !number.focus_handle(cx).is_focused(window) {
                self.show_number(slider, window, cx);
            }
        }

        let games = self.model.config().games.iter();
        let games = games.map(|game| (game.name.clone(), Some(game.name.clone())));
        let games = std::iter::once(("No game".into(), None)).chain(games);
        self.game.set(games, &draft.preset.game, window, cx);
        self.monitor.set(self.model.monitors(), &draft.preset.displays, window, cx);
        let themes = [Theme::Dark, Theme::Light, Theme::System];
        let names = ["Dark", "Light", "Same as Windows"].map(String::from);
        self.theme.set(names.into_iter().zip(themes), &theme, window, cx);

        self.sync_dialog(window, cx);
        cx.notify();
    }

    fn sync_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::Add(form)) = self.model.dialog() {
            let (name, from) = (form.name.clone(), form.from.clone());
            set_text(&self.new_name, &name, window, cx);
            let presets = self.model.config().presets.iter();
            let copies = presets.map(|p| (format!("Copy of {}", p.name), Some(p.id.clone())));
            let options = std::iter::once(("Normal colours".into(), None)).chain(copies);
            self.start_from.set(options, &from, window, cx);
        }
        match (self.model.dialog(), &self.before_dialog) {
            (Some(dialog), None) => {
                self.before_dialog = Some(window.focused(cx));
                let focus = match dialog {
                    Dialog::Add(_) => self.new_name.focus_handle(cx),
                    _ => self.dialog_focus.clone(),
                };
                window.focus(&focus, cx);
            }
            (None, Some(_)) => {
                if let Some(Some(focus)) = self.before_dialog.take() {
                    window.focus(&focus, cx);
                }
            }
            _ => {}
        }
    }

    /// Writes a slider's value in its number box.
    fn show_number(&mut self, slider: Slider, window: &mut Window, cx: &mut Context<Self>) {
        let text = slider.text(&self.model.draft().preset.adjustment);
        for (_, _, number) in self.sliders.iter().filter(|(other, ..)| *other == slider) {
            set_text(number, &text, window, cx);
        }
    }

    fn sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let width = if window.viewport_size().width < px(900.) { 208. } else { 224. };
        let rows = self.model.rows();
        let only_default = rows.len() == 1;
        let rows: Vec<_> = rows
            .into_iter()
            .enumerate()
            .map(|(index, row)| self.row(index, row, window, cx).into_any_element())
            .collect();
        let settings = self.model.page() == Page::Settings;
        let list = div()
            .id("profiles")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(8.))
            .flex()
            .flex_col()
            .children(rows)
            .when(only_default, |this| {
                this.child(div().p(px(8.)).text_color(p.muted).child("No profiles yet"))
            });
        let add = bare_button(Kind::Ghost, "add", window, cx)
            .h(px(40.))
            .px(px(8.))
            .gap(px(8.))
            .on_click(cx.listener(|this, _, window, cx| this.change(window, cx, Model::open_add)))
            .child(icon(icons::PLUS, 16., p.text))
            .child("Add profile");
        let gear = bare_button(Kind::Ghost, "settings", window, cx)
            .accessibility_label("Settings")
            .size(px(40.))
            .when(settings, |this| this.bg(p.sel))
            .on_click(
                cx.listener(|this, _, window, cx| this.change(window, cx, Model::open_settings)),
            )
            .child(icon(icons::GEAR, 16., p.text));
        div()
            .w(px(width))
            .flex_none()
            .bg(p.side)
            .flex()
            .flex_col()
            .child(
                drag_area(div())
                    .h(px(40.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(16.))
                    .child(icon(icons::APP, 16., p.text))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Gammatray")),
            )
            .child(list)
            .child(
                div()
                    .p(px(8.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(add)
                    .child(gear),
            )
    }

    fn row(
        &self,
        index: usize,
        row: Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = palette(cx);
        let Row { choice, name, detail, selected, on, dirty } = row;
        let id = match &choice {
            Choice::Default => None,
            Choice::Preset(id) => Some(id.clone()),
        };
        let label = format!(
            "{name}, {detail}{}{}",
            if on { ", on" } else { "" },
            if dirty { ", unsaved changes" } else { "" }
        );
        let view = cx.entity().downgrade();
        let for_key = id.clone();
        let row = bare_button(Kind::Ghost, format!("profile-{index}"), window, cx)
            .debug_selector(move || format!("profile-{index}"))
            .accessibility_label(label)
            .h(px(48.))
            .w_full()
            .justify_start()
            .gap(px(8.))
            .px(px(8.))
            .when(selected, |this| this.bg(p.sel))
            .on_click(cx.listener(move |this, _, window, cx| {
                let choice = choice.clone();
                this.change(window, cx, |model| model.select(choice));
            }))
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                if let ("delete", Some(id)) = (&*event.keystroke.key, for_key.clone()) {
                    this.change(window, cx, |model| model.ask_delete(id));
                }
            }))
            .child(
                div()
                    .w(px(16.))
                    .flex_none()
                    .flex()
                    .when(on, |this| this.child(icon(icons::TICK, 16., p.accent))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().min_w_0().truncate().child(name))
                            .when(dirty, |this| {
                                let dot = div().flex_none().size(px(6.)).rounded(px(3.));
                                this.child(dot.bg(p.muted))
                            }),
                    )
                    .child(small(detail, cx).truncate()),
            );
        let Some(id) = id else { return row.into_any_element() };
        row.context_menu(move |menu, _, _| {
            let (view, id) = (view.clone(), id.clone());
            menu.item(PopupMenuItem::new("Delete").on_click(move |_, window, cx| {
                let id = id.clone();
                let ask = |this: &mut Self, cx: &mut Context<Self>| {
                    this.change(window, cx, |model| model.ask_delete(id));
                };
                let _ = view.update(cx, ask);
            }))
        })
        .into_any_element()
    }

    fn title_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let bar = drag_area(div())
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(24.));
        let bar = if self.model.page() == Page::Intro {
            bar.child(div().font_weight(FontWeight::SEMIBOLD).child("Gammatray"))
        } else {
            let line = self.model.status_line();
            let (dot, filled) = match line.dot {
                Dot::On => (p.accent, true),
                Dot::Previewing => (p.accent, false),
                Dot::Idle => (p.dis, false),
                Dot::Warning => (p.warn, false),
            };
            bar.child(
                div()
                    .flex_none()
                    .size(px(8.))
                    .rounded(px(4.))
                    .border_2()
                    .border_color(dot)
                    .when(filled, |this| this.bg(dot)),
            )
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .font_weight(FontWeight::MEDIUM)
                    .child(line.title),
            )
            .child(div().min_w_0().truncate().text_color(p.muted).child(line.why))
            .children(line.links.into_iter().map(|(label, action)| {
                button(Kind::Link, label, label, window, cx)
                    // Not part of the area that drags the window.
                    .occlude()
                    .debug_selector(move || label.into())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.act(action, window, cx);
                    }))
            }))
        };
        div().h(px(40.)).flex_none().flex().child(bar).child(self.window_buttons(window, cx))
    }

    fn window_buttons(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let (size_label, size_icon) = match window.is_maximized() {
            true => ("Restore", icons::RESTORE),
            false => ("Maximise", icons::MAXIMISE),
        };
        let buttons = [
            ("Minimise", icons::MINIMISE, WindowControlArea::Min),
            (size_label, size_icon, WindowControlArea::Max),
            ("Close to tray", icons::CLOSE, WindowControlArea::Close),
        ];
        div().flex().flex_none().children(buttons.map(|(label, shape, area)| {
            div()
                .id(label)
                .debug_selector(move || label.into())
                .role(gpui::Role::Button)
                .aria_label(label)
                .w(px(48.))
                .h(px(40.))
                .flex()
                .items_center()
                .justify_center()
                .hover(|style| style.bg(p.sel))
                // Windows runs these itself, from the area.
                .window_control_area(area)
                .when(!cfg!(windows), |this| {
                    this.on_click(cx.listener(move |this, _, window, cx| match area {
                        WindowControlArea::Min => window.minimize_window(),
                        WindowControlArea::Max => window.zoom_window(),
                        _ => {
                            if this.change(window, cx, Model::may_close) {
                                window.remove_window();
                            }
                        }
                    }))
                })
                .child(icon(shape, 10., p.text))
        }))
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let page = self.model.page();
        let content = match page {
            Page::Editor => self.editor(window, cx),
            Page::NoCard | Page::NoProfiles => self.note(window, cx),
            Page::Settings => self.settings(window, cx),
            Page::Intro => self.intro(window, cx),
        };
        div()
            .size_full()
            .relative()
            .flex()
            .bg(p.chrome)
            .text_color(p.text)
            .font_family(FONT)
            .font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
            .text_size(px(14.))
            .line_height(px(16.))
            .when(page != Page::Intro, |this| this.child(self.sidebar(window, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(self.title_bar(window, cx))
                    .child(content),
            )
            .children(self.dialog(window, cx))
    }
}

/// Lets an element move the window, and maximise it with a double click.
fn drag_area(area: Div) -> Div {
    let area = area.window_control_area(WindowControlArea::Drag);
    if cfg!(windows) {
        return area;
    }
    area.on_mouse_down(MouseButton::Left, |event, window, _| match event.click_count {
        2 => window.titlebar_double_click(),
        _ => window.start_window_move(),
    })
}

/// Help text.
pub(crate) fn small(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(px(12.)).text_color(palette(cx).muted).child(text.into())
}

fn set_text(state: &Entity<InputState>, text: &str, window: &mut Window, cx: &mut App) {
    state.update(cx, |state, cx| {
        if state.value() != text {
            state.set_value(SharedString::from(text.to_string()), window, cx);
        }
    });
}

fn parse(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{MockPlatform, MockTray};
    use gammatray_core::Config;
    use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
    use gpui_component::Root;

    const CONFIG: &str = r#"
version = 1
[settings]
intro_seen = true
[[presets]]
id = "night"
name = "Night"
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

    struct Test<'a> {
        view: Entity<SettingsWindow>,
        tray: MockTray,
        cx: &'a mut VisualTestContext,
    }

    fn open(cx: &mut TestAppContext) -> Test<'_> {
        cx.update(crate::init);
        let config = Config::parse(CONFIG).unwrap();
        let tray = MockTray::new(config.clone());
        let platform = MockPlatform { apps: vec![], starts_with_windows: false };
        let model = Model::new(config, None, Box::new(tray.clone()), Box::new(platform));
        let mut view = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let window_view = cx.new(|cx| SettingsWindow::new(model, window, cx));
            view = Some(window_view.clone());
            Root::new(window_view, window, cx)
        });
        cx.simulate_resize(gpui::size(px(960.), px(640.)));
        // Focus events only reach the active window.
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        Test { view: view.unwrap(), tray, cx }
    }

    impl Test<'_> {
        /// Clicks a control, `along` it from 0 to 1.
        fn click_at(&mut self, control: &'static str, along: f32) {
            let bounds = self.cx.debug_bounds(control).unwrap_or_else(|| panic!("no {control}"));
            let at = bounds.origin + point(bounds.size.width * along, bounds.size.height / 2.);
            self.cx.simulate_click(at, Modifiers::none());
            self.cx.run_until_parked();
        }

        fn click(&mut self, control: &'static str) {
            self.click_at(control, 0.5);
        }

        fn number(&mut self, slider: Slider) -> String {
            let sliders = self.view.read_with(self.cx, |this, _| this.sliders.clone());
            let (_, _, number) = sliders.iter().find(|(other, ..)| *other == slider).unwrap();
            number.read_with(self.cx, |number, _| number.value().to_string())
        }

        fn model<R>(&mut self, read: impl FnOnce(&Model) -> R) -> R {
            self.view.read_with(self.cx, |this, _| read(&this.model))
        }

        fn name(&mut self) -> String {
            let name = self.view.read_with(self.cx, |this, _| this.name.clone());
            name.read_with(self.cx, |name, _| name.value().to_string())
        }
    }

    #[gpui::test]
    fn clicking_a_profile_shows_it(cx: &mut TestAppContext) {
        let mut test = open(cx);
        assert_eq!((test.name(), test.number(Slider::Gamma)), ("Night".into(), "2.00".into()));
        test.click("profile-2");
        assert_eq!((test.name(), test.number(Slider::Gamma)), ("Day".into(), "1.30".into()));
        assert!(!test.model(Model::dirty), "showing a profile is not a change");
    }

    #[gpui::test]
    fn typing_a_name_renames_the_profile(cx: &mut TestAppContext) {
        let mut test = open(cx);
        test.click("name");
        test.cx.simulate_keystrokes("end");
        test.cx.simulate_input("s");
        assert_eq!(test.model(|model| model.draft().preset.name), "Nights");
        test.click("save");
        assert_eq!(test.model(|model| model.config().presets[0].name.clone()), "Nights");
    }

    #[gpui::test]
    fn a_typed_number_applies_at_once_and_clamps_when_left(cx: &mut TestAppContext) {
        let mut test = open(cx);
        let brightness = |model: &Model| model.draft().preset.adjustment.brightness.get();
        test.click("Brightness value");
        test.cx.simulate_keystrokes("end backspace backspace");
        test.cx.simulate_input("7");
        assert_eq!(test.model(brightness), 7);
        test.cx.simulate_input("50");
        assert_eq!(test.model(brightness), 75, "750 is out of range, so 75 stays");
        assert_eq!(test.number(Slider::Brightness), "750", "left alone while typing");
        test.click("Contrast value");
        assert_eq!(test.model(brightness), 100);
        assert_eq!(test.number(Slider::Brightness), "100");
    }

    #[gpui::test]
    fn sliders_follow_the_pointer_and_the_arrow_keys(cx: &mut TestAppContext) {
        let mut test = open(cx);
        test.click_at("Contrast", 0.999);
        assert_eq!(test.number(Slider::Contrast), "100");
        test.cx.simulate_keystrokes("left");
        test.cx.run_until_parked();
        assert_eq!(test.number(Slider::Contrast), "99");
        test.click_at("Gamma", 0.);
        test.cx.simulate_keystrokes("right");
        test.cx.run_until_parked();
        assert_eq!(test.number(Slider::Gamma), "0.31");
    }

    #[gpui::test]
    fn default_cannot_be_changed(cx: &mut TestAppContext) {
        let mut test = open(cx);
        test.click("profile-0");
        test.click_at("Contrast", 0.999);
        test.click("name");
        test.cx.simulate_input("x");
        test.click("reset");
        assert_eq!((test.name(), test.number(Slider::Contrast)), ("Default".into(), "50".into()));
    }

    #[gpui::test]
    fn normal_colours_show_only_while_compare_is_held(cx: &mut TestAppContext) {
        let mut test = open(cx);
        let at = test.cx.debug_bounds("compare").unwrap().center();
        test.cx.simulate_mouse_move(at, None, Modifiers::none());
        test.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        assert!(test.model(Model::comparing));
        test.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        assert!(!test.model(Model::comparing));
        test.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        let away = point(px(5.), px(300.));
        test.cx.simulate_mouse_move(away, MouseButton::Left, Modifiers::none());
        assert!(!test.model(Model::comparing), "the pointer left");
    }

    #[gpui::test]
    fn a_profile_is_added_from_the_keyboard(cx: &mut TestAppContext) {
        let mut test = open(cx);
        test.view.update_in(test.cx, |this, window, cx| this.change(window, cx, Model::open_add));
        test.cx.run_until_parked();
        test.cx.simulate_input("Raids");
        test.cx.simulate_keystrokes("enter");
        test.cx.run_until_parked();
        assert_eq!(test.name(), "Raids");
        assert!(test.model(|model| model.dialog().is_none() && model.config().presets.len() == 3));
    }

    #[gpui::test]
    fn escape_closes_a_dialog(cx: &mut TestAppContext) {
        let mut test = open(cx);
        test.view.update_in(test.cx, |this, window, cx| this.change(window, cx, Model::open_add));
        test.cx.run_until_parked();
        test.cx.simulate_keystrokes("escape");
        test.cx.run_until_parked();
        assert!(test.model(|model| model.dialog().is_none()));
    }

    #[gpui::test]
    fn closing_waits_for_an_answer_about_changes(cx: &mut TestAppContext) {
        let mut test = open(cx);
        test.click("reset");
        assert!(!test.cx.simulate_close());
        test.cx.run_until_parked();
        test.click("cancel");
        assert!(test.model(|model| model.dirty() && model.dialog().is_none()));
        assert!(!test.cx.simulate_close());
        test.cx.run_until_parked();
        let windows = |test: &mut Test| test.cx.cx.update(|cx| cx.windows().len());
        assert_eq!(windows(&mut test), 1);
        test.click("discard");
        assert_eq!(windows(&mut test), 0);
    }

    #[gpui::test]
    fn the_window_notices_when_a_preview_ends(cx: &mut TestAppContext) {
        let mut test = open(cx);
        test.view.update_in(test.cx, |this, window, cx| {
            this.change(window, cx, |model| model.set_live(true));
        });
        test.cx.run_until_parked();
        assert!(test.cx.debug_bounds("Keep").is_some());
        test.tray.skip(Duration::from_secs(15));
        test.cx.executor().advance_clock(POLL);
        test.cx.run_until_parked();
        assert!(!test.model(Model::live));
        assert!(test.cx.debug_bounds("Keep").is_none());
    }

    #[gpui::test]
    fn a_monitor_is_chosen_from_the_list(cx: &mut TestAppContext) {
        let mut test = open(cx);
        test.click("monitor");
        test.cx.simulate_keystrokes("down enter");
        test.cx.run_until_parked();
        let displays = test.model(|model| model.draft().preset.displays);
        assert_eq!(displays, DisplayTarget::One(gammatray_core::MockBackend::SECOND));
        assert!(test.model(Model::dirty));
    }

    #[gpui::test]
    fn a_profile_is_deleted_from_its_menu(cx: &mut TestAppContext) {
        let mut test = open(cx);
        let at = test.cx.debug_bounds("profile-2").unwrap().center();
        test.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        test.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        test.cx.run_until_parked();
        test.cx.simulate_keystrokes("down enter");
        test.cx.run_until_parked();
        assert_eq!(test.model(|model| model.dialog().cloned()), Some(Dialog::Delete("day".into())));
        test.click("delete");
        assert_eq!(test.model(|model| model.config().presets.len()), 1);
    }
}
