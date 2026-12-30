//! Dialogs over the window.

use gpui::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_base::{Dialog as BaseDialog, Radio, RadioGroup};

use crate::{
    controls::{Kind, TextField, button, focus_of, radio_mark, ring, text_field},
    icons::{self, icon},
    model::{AddForm, Dialog, Model},
    pages::heading,
    palette::palette,
    window::{SettingsWindow, small},
};

impl SettingsWindow {
    pub(crate) fn dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = palette(cx);
        let (label, content) = match self.model.dialog()?.clone() {
            Dialog::Add(form) => ("Add profile", self.add_form(form, window, cx)),
            Dialog::Delete(id) => {
                let preset = self.model.config().preset(&id);
                let name = preset.map_or(id.clone(), |preset| preset.name.clone());
                let delete = button(Kind::Primary, "delete", "Delete", window, cx)
                    .debug_selector(|| "delete".into())
                    .on_click(
                        cx.listener(|this, _, window, cx| this.change(window, cx, Model::delete)),
                    );
                let buttons = self.buttons(window, cx).child(delete);
                let title = format!("Delete {name}?");
                ("Delete profile", question(title, "You can't undo this.".into(), buttons, cx))
            }
            Dialog::Unsaved => {
                let text = format!("Not saved yet: {}.", self.model.unsaved().join(", "));
                let discard = button(Kind::Plain, "discard", "Don't save", window, cx)
                    .debug_selector(|| "discard".into())
                    .on_click(cx.listener(|this, _, window, cx| this.close(false, window, cx)));
                let save = button(Kind::Primary, "save-all", "Save", window, cx)
                    .debug_selector(|| "save-all".into())
                    .on_click(cx.listener(|this, _, window, cx| this.close(true, window, cx)));
                let buttons = self.buttons(window, cx).child(discard).child(save);
                ("Unsaved changes", question("Save your changes?".into(), text, buttons, cx))
            }
        };
        let popup = div()
            .occlude()
            .w(px(480.))
            .max_h(px(528.))
            .bg(p.panel)
            .border_1()
            .border_color(p.line)
            .rounded(px(8.))
            .p(px(23.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(content);
        let view = cx.entity().downgrade();
        Some(
            BaseDialog::new(cx)
                .focus_handle(self.dialog_focus.clone())
                .accessibility_label(label)
                // Enter only acts on the control that has focus.
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.change(window, cx, Model::close_dialog);
                    });
                    true
                })
                .close_on_backdrop_press(false)
                .backdrop(div().size_full().bg(p.scrim).occlude())
                .popup(popup)
                .into_any_element(),
        )
    }

    /// The row of buttons that ends a dialog, starting with Cancel.
    fn buttons(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        div().flex_none().flex().justify_end().gap(px(8.)).pt(px(8.)).child(
            button(Kind::Plain, "cancel", "Cancel", window, cx)
                .debug_selector(|| "cancel".into())
                .on_click(
                    cx.listener(|this, _, window, cx| this.change(window, cx, Model::close_dialog)),
                ),
        )
    }

    fn add_form(&self, form: AddForm, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let games = form
            .apps
            .iter()
            .enumerate()
            .map(|(index, app)| (Some(index), app.name.clone(), app.exe.clone(), icons::GAME));
        let none = (None, "No game, I'll switch by hand".into(), String::new(), icons::NO_GAME);
        let games: Vec<_> = games.chain([none]).collect();
        let options: Vec<_> = games
            .into_iter()
            .enumerate()
            .map(|(row, (index, name, exe, shape))| {
                let id = gpui::SharedString::from(format!("app-{row}"));
                let focus = focus_of(&id, window, cx);
                let focused = focus.is_focused(window) && window.last_input_was_keyboard();
                Radio::new(id)
                    .checked(form.picked == index)
                    .accessibility_label(name.clone())
                    .track_focus(&focus)
                    .on_change({
                        let view = cx.entity().downgrade();
                        move |_, _, window, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.change(window, cx, |model| {
                                    model.edit_add(|form| form.picked = index);
                                });
                            });
                        }
                    })
                    .relative()
                    .h(px(40.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(p.sel))
                    .child(radio_mark(form.picked == index, cx))
                    .child(icon(shape, 16., p.muted))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(small(exe, cx).flex_none())
                    .children(ring(focused, 6., cx).map(|ring| ring.inset_0().rounded(px(6.))))
            })
            .collect();
        let name = TextField {
            label: "Name".into(),
            disabled: false,
            invalid: false,
            large: false,
            right: false,
        };
        let browse = button(Kind::Plain, "browse", "Browse for an .exe", window, cx).on_click(
            cx.listener(|this, _, window, cx| {
                this.pick_file(window, cx, |model, path| model.browse(path));
            }),
        );
        let add = button(Kind::Primary, "add-profile", "Add profile", window, cx)
            .debug_selector(|| "add-profile".into())
            .disabled(form.name.trim().is_empty())
            .on_click(cx.listener(|this, _, window, cx| this.change(window, cx, Model::add)));
        let group = || div().flex_none().flex().flex_col().gap(px(8.));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(heading("Add profile").flex_none())
            .child(group().child("Name").child(text_field(&self.new_name, name, window, cx)))
            .child(
                group()
                    .flex_shrink_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex_none()
                            .h(px(24.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child("Game")
                            .child(small("Running now", cx)),
                    )
                    .child(
                        div()
                            .id("apps")
                            .flex_shrink_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .border_1()
                            .border_color(p.line)
                            .rounded(px(8.))
                            .bg(p.well)
                            .p(px(3.))
                            .child(RadioGroup::new("game").flex().flex_col().children(options)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(browse)
                            .children(form.problem.map(|text| div().text_color(p.err).child(text))),
                    ),
            )
            .child(group().child("Start from").child(self.start_from.render(
                "Start from",
                false,
                window,
                cx,
            )))
            .child(self.buttons(window, cx).child(add))
    }
}

fn question(title: String, text: String, buttons: Div, cx: &Context<SettingsWindow>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(heading(title))
        .child(div().line_height(px(24.)).text_color(palette(cx).muted).child(text))
        .child(buttons)
}
