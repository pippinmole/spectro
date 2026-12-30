//! What the main panel shows.

use gpui::{
    AnyElement, Bounds, ClipboardItem, Context, Div, FontWeight, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, MouseButton, ParentElement as _, PathBuilder,
    PathPromptOptions, Pixels, StatefulInteractiveElement as _, Styled as _, Window, canvas, div,
    fill, point, prelude::FluentBuilder as _, px, relative, rgb, size,
};

use gammatray_core::Adjustment;

use crate::{
    controls::{Kind, TextField, button, slider, switch, text_field},
    icons::{self, icon},
    model::{Action, Model, Page, curve, dark_tones},
    palette::palette,
    window::{SettingsWindow, small},
};

const REPOSITORY: &str = "https://github.com/pippinmole/gammatray";
const DRIVERS: &str = "https://www.nvidia.com/drivers";

impl SettingsWindow {
    pub(crate) fn act(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::CopyDetails => {
                cx.write_to_clipboard(ClipboardItem::new_string(self.model.details()));
            }
            Action::Report => cx.open_url(&format!("{REPOSITORY}/issues")),
            _ => self.change(window, cx, |model| model.act(action)),
        }
    }

    fn panel(&self, id: &'static str, cx: &Context<Self>) -> gpui::Stateful<Div> {
        div()
            .id(id)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .bg(palette(cx).panel)
            .rounded_tl(px(8.))
            .px(px(24.))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
    }

    pub(crate) fn editor(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let editable = self.model.editable();
        let dirty = self.model.dirty();
        let name = TextField {
            label: "Profile name".into(),
            disabled: !editable,
            invalid: self.model.draft().preset.name.trim().is_empty(),
            large: true,
            right: false,
        };
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                text_field(&self.name, name, window, cx)
                    .debug_selector(|| "name".into())
                    .flex_grow_0()
                    .flex_shrink_1()
                    .flex_basis(px(232.)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(px(8.))
                    .text_color(p.muted)
                    .whitespace_nowrap()
                    .when(dirty, |this| this.child("Unsaved changes")),
            )
            .child(
                button(Kind::Plain, "reset", "Reset", window, cx)
                    .debug_selector(|| "reset".into())
                    .disabled(!editable)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.change(window, cx, Model::reset)),
                    ),
            )
            .child(
                button(Kind::Plain, "save", "Save", window, cx)
                    .debug_selector(|| "save".into())
                    .disabled(!self.model.can_save())
                    .on_click(
                        cx.listener(|this, _, window, cx| this.change(window, cx, Model::save)),
                    ),
            )
            .child(
                button(Kind::Primary, "apply", "Apply", window, cx)
                    .debug_selector(|| "apply".into())
                    .disabled(!self.model.can_apply())
                    .on_click(
                        cx.listener(|this, _, window, cx| this.change(window, cx, Model::apply)),
                    ),
            );
        self.panel("editor", cx)
            .child(header)
            .children(self.banner(window, cx))
            .child(self.preview(window, cx))
            .child(self.slider_grid(window, cx))
            .child(self.game_and_monitor(window, cx))
            .into_any_element()
    }

    fn banner(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let p = palette(cx);
        let banner = self.model.banner()?;
        let (tone, line, shape) = match banner.is_error {
            true => (p.err, p.err, icons::WARNING),
            false => (p.text, p.line, icons::PAUSE),
        };
        let last = banner.actions.len().saturating_sub(1);
        let actions: Vec<_> = banner
            .actions
            .into_iter()
            .enumerate()
            .map(|(index, (label, action))| {
                let kind = match action {
                    _ if index == last => Kind::Plain,
                    Action::Report => Kind::Link,
                    _ => Kind::Ghost,
                };
                button(kind, label, label, window, cx)
                    .debug_selector(move || label.into())
                    .on_click(cx.listener(move |this, _, window, cx| this.act(action, window, cx)))
            })
            .collect();
        Some(
            div()
                .flex_none()
                .min_h(px(48.))
                .bg(p.well)
                .border_1()
                .border_color(line)
                .rounded(px(8.))
                .py(px(7.))
                .pr(px(8.))
                .pl(px(16.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(icon(shape, 16., tone))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pl(px(4.))
                        .flex()
                        .flex_wrap()
                        .gap_x(px(4.))
                        .child(div().font_weight(FontWeight::MEDIUM).child(banner.title))
                        .child(div().child(banner.text)),
                )
                .children(actions),
        )
    }

    fn preview(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let shown = self.model.shown();
        let comparing = self.model.comparing();
        let name = self.model.draft().preset.name;
        let label = match comparing {
            true => "Showing normal colours".to_string(),
            false => format!("Dark tones, with {name}"),
        };
        let left = div()
            .flex_1()
            .max_w(px(232.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(4.))
                    .bg(p.panel)
                    .child(graph(&shown, cx).size_full()),
            )
            .child(small("Dark", cx).flex().justify_between().child("Bright"));
        let view = cx.entity().downgrade();
        let live = switch(
            "live",
            "Live preview",
            self.model.live(),
            false,
            window,
            cx,
            move |on, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.change(window, cx, |model| model.set_live(on));
                });
            },
        );
        let hold = |on: bool| {
            move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                if this.model.comparing() != on {
                    this.change(window, cx, |model| model.compare(on));
                }
            }
        };
        let compare = button(Kind::Plain, "compare", "Hold to compare", window, cx)
            .debug_selector(|| "compare".into())
            .track_focus(&self.compare_focus)
            .children(crate::controls::ring(
                self.compare_focus.is_focused(window) && window.last_input_was_keyboard(),
                6.,
                cx,
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| hold(true)(this, window, cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| hold(false)(this, window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| hold(false)(this, window, cx)),
            )
            .on_hover(cx.listener(move |this, hovered, window, cx| {
                if !hovered {
                    hold(false)(this, window, cx);
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if matches!(&*event.keystroke.key, "space" | "enter") {
                    hold(true)(this, window, cx);
                }
            }))
            .on_key_up(cx.listener(move |this, _, window, cx| hold(false)(this, window, cx)));
        let right = div()
            .flex_grow(1.6)
            .flex_shrink_1()
            .flex_basis(px(0.))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(small("Dark tones, normal", cx))
            .child(strip(&Adjustment::DEFAULT))
            .child(small(label, cx).truncate())
            .child(strip(&shown))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .pt(px(8.))
                    .child(
                        div().flex().items_center().gap(px(8.)).child(live).child("Live preview"),
                    )
                    .child(compare),
            );
        div()
            .flex_grow_1()
            .flex_shrink_0()
            .flex_basis(px(184.))
            .bg(p.well)
            .border_1()
            .border_color(p.line)
            .rounded(px(8.))
            .p(px(15.))
            .flex()
            .gap(px(24.))
            .child(left)
            .child(right)
    }

    fn slider_grid(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let disabled = !self.model.editable();
        let cells = self.sliders.clone().map(|(kind, state, number)| {
            let (min, max, _) = kind.range();
            let normal = (kind.get(&Adjustment::DEFAULT) - min) / (max - min);
            let look = TextField {
                label: format!("{} value", kind.label()).into(),
                disabled,
                invalid: false,
                large: false,
                right: true,
            };
            let number = text_field(&number, look, window, cx)
                .debug_selector(move || format!("{} value", kind.label()))
                .flex_none()
                .w(px(64.));
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().font_weight(FontWeight::MEDIUM).child(kind.label()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            div()
                                .debug_selector(move || kind.label().into())
                                .flex_1()
                                .flex()
                                .child(slider(
                                    &state,
                                    kind.label(),
                                    normal as f32,
                                    disabled,
                                    window,
                                    cx,
                                )),
                        )
                        .child(number),
                )
        });
        div().flex_none().grid().grid_cols(2).gap_x(px(32.)).gap_y(px(8.)).children(cells)
    }

    fn game_and_monitor(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let disabled = !self.model.editable();
        let draft = self.model.draft();
        let view = cx.entity().downgrade();
        let auto = switch(
            "auto",
            "Use automatically for this game",
            draft.auto,
            draft.preset.game.is_none(),
            window,
            cx,
            move |on, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.change(window, cx, |model| model.set_auto(on));
                });
            },
        );
        let column = || div().flex_1().min_w_0().flex().flex_col().gap(px(8.));
        let label = || div().h(px(24.)).flex().items_center().gap(px(8.)).whitespace_nowrap();
        div()
            .flex_none()
            .flex()
            .items_start()
            .gap(px(32.))
            .border_t_1()
            .border_color(palette(cx).line)
            .pt(px(16.))
            .child(
                column()
                    .child(
                        label()
                            .child(div().flex_1().child("Game"))
                            .child("Use automatically")
                            .child(auto),
                    )
                    .child(
                        self.game
                            .render("Game", disabled, window, cx)
                            .debug_selector(|| "game".into()),
                    ),
            )
            .child(
                column().child(label().child("Monitor")).child(
                    self.monitor
                        .render("Monitor", disabled, window, cx)
                        .debug_selector(|| "monitor".into()),
                ),
            )
    }

    pub(crate) fn note(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let no_card = self.model.page() == Page::NoCard;
        let (shape, tone, title, text) = match no_card {
            true => (
                icons::BIG_WARNING,
                p.warn,
                "No NVIDIA card or driver found",
                "Gammatray needs an NVIDIA card with its driver installed. On a laptop, your \
                 screen may be running on the other graphics chip. Your profiles are safe.",
            ),
            false => (
                icons::BIG_SLIDERS,
                p.muted,
                "Add your first profile",
                "A profile saves how bright and colourful your screen looks. Make one for each \
                 game or map, then switch from the tray or let it happen when the game starts.",
            ),
        };
        let buttons = div().flex().gap(px(8.)).pt(px(8.));
        let buttons = match no_card {
            true => buttons
                .child(
                    button(Kind::Primary, "check-again", "Check again", window, cx)
                        .debug_selector(|| "check-again".into())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.change(window, cx, Model::recheck);
                        })),
                )
                .child(
                    button(Kind::Plain, "driver", "Get the driver", window, cx)
                        .on_click(|_, _, cx| cx.open_url(DRIVERS)),
                ),
            false => buttons.child(
                button(Kind::Primary, "add-first", "Add profile", window, cx).on_click(
                    cx.listener(|this, _, window, cx| this.change(window, cx, Model::open_add)),
                ),
            ),
        };
        self.panel("note", cx)
            .p(px(24.))
            .items_center()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(400.))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(16.))
                    .child(icon(shape, 32., tone))
                    .child(heading(title))
                    .child(div().w_full().line_height(px(24.)).text_color(p.muted).child(text))
                    .child(buttons),
            )
            .into_any_element()
    }

    pub(crate) fn settings(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let settings = self.model.config().settings.clone();
        type Set = fn(&mut Model, bool);
        let toggles: [(&str, &str, &str, bool, Set); 3] = [
            (
                "boot",
                "Start with Windows",
                "Opens in the tray, without a window",
                self.model.starts_with_windows(),
                Model::set_starts_with_windows,
            ),
            (
                "automatic",
                "Automatic switching",
                "Turns a profile on when its game gets focus",
                settings.automatic,
                Model::set_automatic,
            ),
            (
                "restore",
                "Restore colours when the game loses focus",
                "Goes back to Default",
                settings.restore_on_focus_loss,
                Model::set_restore,
            ),
        ];
        let row = |label: &'static str, help: Option<String>| {
            div()
                .min_h(px(56.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_t_1()
                .border_color(p.line)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pr(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(label)
                        .children(help.map(|help| small(help, cx))),
                )
        };
        let toggle_rows = toggles
            .map(|(id, label, help, on, set)| (id, label, row(label, Some(help.into())), on, set));
        let theme = row("Theme", None);
        let note = self.model.file_note();
        let file = row(
            "Profiles file",
            Some(note.unwrap_or("Back up your profiles or move them to another PC").into()),
        );
        let version = env!("CARGO_PKG_VERSION");
        let about = row(
            "About Gammatray",
            Some(format!("Version {version}. Free and open source, GPL-3.0")),
        );
        let toggle_rows = toggle_rows.map(|(id, label, row, on, set)| {
            let view = cx.entity().downgrade();
            row.child(switch(id, label, on, false, window, cx, move |on, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.change(window, cx, |model| set(model, on));
                });
            }))
        });
        let theme = theme.child(self.theme.render("Theme", false, window, cx).w(px(176.)));
        let file = file
            .child(
                button(Kind::Plain, "import", "Import", window, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.import(window, cx))),
            )
            .child(
                button(Kind::Plain, "export", "Export", window, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.export(window, cx))),
            );
        let about = about.child(
            button(Kind::Plain, "source", "Source code", window, cx)
                .on_click(|_, _, cx| cx.open_url(REPOSITORY)),
        );
        self.panel("settings-page", cx)
            .child(heading("Settings").flex_none().h(px(40.)).line_height(px(40.)))
            .children(self.banner(window, cx).filter(|_| self.model.failed()))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .children(toggle_rows)
                    .child(theme)
                    .child(file)
                    .child(about),
            )
            .into_any_element()
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_file(window, cx, |model, path| model.import(path));
    }

    /// Asks for one file, then hands it to the model.
    pub(crate) fn pick_file(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Model, &std::path::Path) + 'static,
    ) {
        let options =
            PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let answer = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(path) = paths.first()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.change(window, cx, |model| done(model, path));
                });
            }
        })
        .detach();
    }

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = std::env::home_dir().unwrap_or_default();
        let answer = cx.prompt_for_new_path(&folder, Some("gammatray-profiles.toml"));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = answer.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.change(window, cx, |model| model.export(&path));
                });
            }
        })
        .detach();
    }

    pub(crate) fn intro(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let parts = [
            (
                "It only changes display settings",
                "Gammatray sets brightness, contrast, gamma and digital vibrance on your NVIDIA \
                 card. It doesn't change your game or its files.",
            ),
            (
                "Every game has its own rules",
                "Some games may not allow display tools. Check the rules of each game before you \
                 play online.",
            ),
            (
                "You can always go back",
                "Right-click the tray icon and choose Default to get your normal colours back.",
            ),
        ];
        let parts = parts.map(|(title, text)| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .line_height(px(24.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_color(p.muted).child(text))
        });
        self.panel("intro", cx)
            .rounded_tl_none()
            .p(px(24.))
            .items_center()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(480.))
                    .flex()
                    .flex_col()
                    .gap(px(32.))
                    .child(heading("Before you start").text_size(px(24.)).line_height(px(32.)))
                    .child(div().flex().flex_col().gap(px(24.)).children(parts))
                    .child(
                        div().flex().child(
                            button(Kind::Primary, "got-it", "Got it", window, cx)
                                .debug_selector(|| "got-it".into())
                                .h(px(40.))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.change(window, cx, Model::finish_intro);
                                })),
                        ),
                    ),
            )
            .into_any_element()
    }
}

pub(crate) fn heading(text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_size(px(20.))
        .line_height(px(24.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

/// Ten dark greys, as the display would show them.
fn strip(adjustment: &Adjustment) -> Div {
    let last = dark_tones(adjustment).len() - 1;
    div().flex_1().min_h_0().flex().children(dark_tones(adjustment).into_iter().enumerate().map(
        |(index, level)| {
            let level = (level * 255.).round() as u32;
            div()
                .flex_1()
                .bg(rgb(level << 16 | level << 8 | level))
                .when(index == 0, |this| this.rounded_l(px(4.)))
                .when(index == last, |this| this.rounded_r(px(4.)))
        },
    ))
}

/// Output against input, over a neutral diagonal.
fn graph(adjustment: &Adjustment, cx: &Context<SettingsWindow>) -> gpui::Canvas<()> {
    let p = palette(cx);
    let levels = curve(adjustment, 73);
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window, _| {
            let at = |x: f32, y: f32| {
                let size = bounds.size;
                bounds.origin + point(size.width * x, size.height * (1. - y))
            };
            for quarter in [0.25, 0.5, 0.75] {
                let across = size(bounds.size.width, px(1.));
                let down = size(px(1.), bounds.size.height);
                window.paint_quad(fill(Bounds::new(at(0., quarter), across), p.grid));
                window.paint_quad(fill(Bounds::new(at(quarter, 1.), down), p.grid));
            }
            let mut neutral = PathBuilder::stroke(px(1.)).dash_array(&[px(4.), px(4.)]);
            neutral.move_to(at(0., 0.));
            neutral.line_to(at(1., 1.));
            let mut line = PathBuilder::stroke(px(2.));
            for (index, level) in levels.iter().enumerate() {
                // Keeps the whole line inside at both ends.
                let to = at(index as f32 / 72., (1. + level * 190.) / 192.);
                if index == 0 { line.move_to(to) } else { line.line_to(to) }
            }
            for (path, color) in [(neutral, p.dis), (line, p.accent)] {
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .h(relative(1.))
}
