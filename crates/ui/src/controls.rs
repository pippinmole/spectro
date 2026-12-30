//! The design's controls, on the unstyled ones in `gpui-base`.

use gpui::{
    App, BoxShadow, Context, Div, Entity, FocusHandle, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px, relative,
};
use gpui_base::{
    Button, Switch,
    input::InputState,
    slider::{Slider, SliderIndicator, SliderState, SliderThumb, SliderTrack},
};
use gpui_component::{
    Icon,
    input::Input,
    searchable_list::SearchableListItem,
    select::{Select, SelectState},
};

use crate::{
    icons::{self, icon},
    palette::{clear, palette},
};

/// A focus handle that lasts as long as the control with this ID is shown.
pub fn focus_of(id: &SharedString, window: &mut Window, cx: &mut App) -> FocusHandle {
    let key = SharedString::from(format!("{id}-focus"));
    window.use_keyed_state(key, cx, |_, cx| cx.focus_handle()).read(cx).clone()
}

/// The outline of a control that has keyboard focus.
pub fn ring(shown: bool, radius: f32, cx: &App) -> Option<Div> {
    let ring = div().absolute().inset(px(-4.)).border_2().rounded(px(radius + 4.));
    shown.then(|| ring.border_color(palette(cx).accent))
}

fn key_focus(focus: &FocusHandle, window: &Window) -> bool {
    focus.is_focused(window) && window.last_input_was_keyboard()
}

fn inset_line(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), color).spread_radius(px(1.)).inset()]
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Plain,
    Ghost,
    Link,
}

/// A button with no content yet.
pub fn bare_button(
    kind: Kind,
    id: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Button {
    let id = id.into();
    let p = palette(cx);
    let focus = focus_of(&id, window, cx);
    let (rest, hover, press) = match kind {
        Kind::Primary => (p.accent, p.accent_h, p.accent_p),
        Kind::Plain => (p.ctl, p.ctl_h, p.ctl_p),
        Kind::Ghost | Kind::Link => (clear(), p.sel, p.sel),
    };
    Button::new(id)
        .track_focus(&focus)
        .relative()
        .flex_none()
        .rounded(px(6.))
        .bg(rest)
        .line_height(px(16.))
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(|style| style.bg(hover))
        .active(|style| style.bg(press))
        .styles(|styles| {
            styles.disabled(|style| {
                style.bg(clear()).text_color(p.dis).shadow(inset_line(p.line)).cursor_default()
            })
        })
        .when(kind == Kind::Primary, |this| {
            this.text_color(p.ink).font_weight(FontWeight::SEMIBOLD)
        })
        .children(ring(key_focus(&focus, window), 6., cx))
}

pub fn button(
    kind: Kind,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Button {
    let button = bare_button(kind, id, window, cx).child(label.into());
    match kind {
        Kind::Primary => button.h(px(32.)).px(px(24.)),
        Kind::Plain | Kind::Ghost => button.h(px(32.)).px(px(16.)),
        Kind::Link => button.h(px(24.)).px(px(8.)).font_weight(FontWeight::MEDIUM).underline(),
    }
}

pub fn switch(
    id: &'static str,
    label: &'static str,
    on: bool,
    disabled: bool,
    window: &mut Window,
    cx: &mut App,
    change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Switch {
    let p = palette(cx);
    let focus = focus_of(&id.into(), window, cx);
    let (track, knob) = match (disabled, on) {
        (true, _) => (clear(), p.dis),
        (false, true) => (p.accent, p.ink),
        (false, false) => (p.edge, gpui::white()),
    };
    Switch::new(id)
        .checked(on)
        .disabled(disabled)
        .accessibility_label(label)
        .track_focus(&focus)
        .on_change(move |on, _, window, cx| change(on, window, cx))
        .relative()
        .flex_none()
        .w(px(40.))
        .h(px(24.))
        .rounded(px(12.))
        .bg(track)
        .when(disabled, |this| this.shadow(inset_line(p.dis)))
        .when(!disabled, |this| this.cursor_pointer())
        .child(
            div()
                .absolute()
                .top(px(4.))
                .left(px(if on { 20. } else { 4. }))
                .size(px(16.))
                .rounded(px(8.))
                .bg(knob),
        )
        .children(ring(key_focus(&focus, window), 12., cx))
}

/// The circle of a radio button. The row around it is the control.
pub fn radio_mark(on: bool, cx: &App) -> Div {
    let p = palette(cx);
    let mark = div().flex_none().size(px(16.)).rounded(px(8.)).bg(p.well);
    match on {
        true => mark.border(px(5.)).border_color(p.accent),
        false => mark.border_2().border_color(p.edge),
    }
}

/// The box around a text field or a select.
fn field(disabled: bool, invalid: bool, focused: bool, cx: &App) -> Div {
    let p = palette(cx);
    let border = match (disabled, invalid) {
        (true, _) => p.line,
        (_, true) => p.err,
        _ => p.edge,
    };
    div()
        .relative()
        .flex()
        .items_center()
        .min_w_0()
        .h(px(32.))
        .rounded(px(6.))
        .border_1()
        .border_color(border)
        .bg(p.well)
        .when(invalid, |this| this.shadow(inset_line(p.err)))
        .when(!disabled && !invalid, |this| this.hover(|style| style.border_color(p.muted)))
        .children(ring(focused, 5., cx).map(|ring| ring.inset(px(-5.))))
}

pub struct TextField {
    pub label: SharedString,
    pub disabled: bool,
    pub invalid: bool,
    /// For the profile's name.
    pub large: bool,
    /// For numbers.
    pub right: bool,
}

pub fn text_field(
    state: &Entity<InputState>,
    look: TextField,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = palette(cx);
    // Like a browser, a text field shows its outline however it got focus.
    let focused = gpui::Focusable::focus_handle(state.read(cx), cx).is_focused(window);
    let frame = field(look.disabled, look.invalid, focused, cx)
        .when(look.large, |this| this.h(px(40.)))
        .text_size(px(if look.large { 20. } else { 14. }))
        .line_height(px(if look.large { 24. } else { 16. }))
        .when(look.large, |this| this.font_weight(FontWeight::SEMIBOLD))
        .when(look.right, |this| this.text_right());
    if look.disabled {
        let text = state.read(cx).value();
        return frame.child(fixed_text(look.label, text, Role::TextInput, cx));
    }
    let input = Input::new(state)
        .appearance(false)
        .aria_label(look.label)
        .h(px(if look.large { 38. } else { 30. }))
        .px(px(7.))
        .py_0()
        .text_size(px(if look.large { 20. } else { 14. }))
        .line_height(px(if look.large { 24. } else { 16. }))
        .text_color(p.text)
        .when(look.large, |this| this.font_weight(FontWeight::SEMIBOLD))
        .when(look.right, |this| this.text_right());
    frame.child(input)
}

/// The text of a disabled field. The components halve the opacity of theirs,
/// which makes it too faint to read.
fn fixed_text(label: SharedString, text: SharedString, role: Role, cx: &App) -> impl IntoElement {
    div()
        .id(label.clone())
        .role(role)
        .aria_label(format!("{label}, {text}, not available"))
        .flex_1()
        .min_w_0()
        .px(px(7.))
        .truncate()
        .text_color(palette(cx).dis)
        .child(text)
}

/// An option of a select.
#[derive(Clone, PartialEq)]
pub struct Item<V> {
    pub title: SharedString,
    pub value: V,
}

impl<V: Clone + PartialEq> SearchableListItem for Item<V> {
    type Value = V;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &V {
        &self.value
    }
}

/// A select, with the options it was last given.
pub struct Choices<V: Clone + PartialEq + 'static> {
    pub state: Entity<SelectState<Vec<Item<V>>>>,
    items: Vec<Item<V>>,
}

impl<V: Clone + PartialEq + 'static> Choices<V> {
    pub fn new<T>(window: &mut Window, cx: &mut Context<T>) -> Self {
        use gpui::AppContext as _;
        Self { state: cx.new(|cx| SelectState::new(vec![], None, window, cx)), items: vec![] }
    }

    pub fn set<T>(
        &mut self,
        items: impl IntoIterator<Item = (String, V)>,
        value: &V,
        window: &mut Window,
        cx: &mut Context<T>,
    ) {
        let items: Vec<_> =
            items.into_iter().map(|(title, value)| Item { title: title.into(), value }).collect();
        let changed = items != self.items;
        self.state.update(cx, |state, cx| {
            if changed {
                state.set_items(items.clone(), window, cx);
            }
            if changed || state.selected_value() != Some(value) {
                state.set_selected_value(value, window, cx);
            }
        });
        self.items = items;
    }

    pub fn render(
        &self,
        label: &'static str,
        disabled: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let p = palette(cx);
        if disabled {
            let value = self.state.read(cx).selected_value();
            let item = self.items.iter().find(|item| Some(&item.value) == value);
            let text = item.map(|item| item.title.clone()).unwrap_or_default();
            return field(true, false, false, cx)
                .child(fixed_text(label.into(), text, Role::ComboBox, cx))
                .child(icon(icons::CHEVRON, 12., p.dis).mr(px(7.)));
        }
        let focus = gpui::Focusable::focus_handle(self.state.read(cx), cx);
        field(false, false, key_focus(&focus, window), cx).child(
            Select::new(&self.state)
                .appearance(false)
                .accessibility_label(label)
                .icon(Icon::default().data(icons::CHEVRON.as_bytes()))
                .size_full()
                .h(px(30.))
                .px(px(7.))
                .text_size(px(14.))
                .line_height(px(16.))
                .text_color(p.text),
        )
    }
}

/// A slider. `normal` is where the mark for its normal value goes, from 0 to 1.
pub fn slider(
    state: &Entity<SliderState>,
    label: &'static str,
    normal: f32,
    disabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let mut p = palette(cx);
    if disabled {
        // Half opacity, without the parts showing through each other.
        for color in [&mut p.accent, &mut p.edge, &mut p.thumb, &mut p.muted] {
            *color = p.panel.blend(color.opacity(0.5));
        }
    }
    let focus = focus_of(&label.into(), window, cx);
    let (at, range) = {
        let state = state.read(cx);
        (state.value().end() - state.min_value(), state.max_value() - state.min_value())
    };
    let filled = at / range;
    let bar = || div().absolute().top(px(8.)).h(px(8.));
    Slider::new(state)
        .track_focus(&focus)
        .accessibility_label(label)
        .disabled(disabled)
        .relative()
        .flex_1()
        .h(px(24.))
        .child(
            SliderTrack::new(state)
                .disabled(disabled)
                .relative()
                .size_full()
                .child(bar().left_0().right_0().rounded(px(4.)).bg(p.edge))
                .child(bar().left_0().w(px(8.)).rounded(px(4.)).bg(p.accent))
                .child(
                    // The middle of the thumb stops 4 px from either end.
                    SliderIndicator::new(state)
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(4.))
                        .right(px(4.))
                        .child(bar().left_0().w(relative(filled)).bg(p.accent))
                        .child(
                            div()
                                .absolute()
                                .top(px(24.))
                                .left(relative(normal))
                                .w(px(1.))
                                .h(px(4.))
                                .bg(p.muted),
                        )
                        .child(
                            SliderThumb::new(state)
                                .disabled(disabled)
                                .absolute()
                                .top_0()
                                .left(relative(filled))
                                .ml(px(-6.))
                                .w(px(12.))
                                .h(px(24.))
                                .rounded(px(6.))
                                .border_2()
                                .border_color(p.panel)
                                .bg(p.thumb),
                        ),
                ),
        )
        .children(ring(key_focus(&focus, window), 6., cx))
}
