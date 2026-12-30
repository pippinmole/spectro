//! The colours in `design/SPEC.md`, for both themes.

use gpui::{App, Global, Hsla, hsla, px, rgb, rgba};
use gpui_component::{Theme, ThemeMode};

pub const FONT: &str = "IBM Plex Sans";

#[derive(Clone, Copy)]
pub struct Palette {
    pub chrome: Hsla,
    pub side: Hsla,
    pub panel: Hsla,
    pub well: Hsla,
    pub line: Hsla,
    pub edge: Hsla,
    pub ctl: Hsla,
    pub ctl_h: Hsla,
    pub ctl_p: Hsla,
    pub sel: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub dis: Hsla,
    pub grid: Hsla,
    pub accent: Hsla,
    pub accent_h: Hsla,
    pub accent_p: Hsla,
    pub ink: Hsla,
    pub thumb: Hsla,
    pub warn: Hsla,
    pub err: Hsla,
    pub scrim: Hsla,
}

impl Global for Palette {}

pub fn palette(cx: &App) -> Palette {
    *cx.global()
}

pub fn clear() -> Hsla {
    hsla(0., 0., 0., 0.)
}

impl Palette {
    fn dark() -> Self {
        let c = |hex| rgb(hex).into();
        Self {
            chrome: c(0x141517),
            side: c(0x17181a),
            panel: c(0x1c1d20),
            well: c(0x141517),
            line: c(0x303338),
            edge: c(0x6f747d),
            ctl: c(0x2e3136),
            ctl_h: c(0x3a3e44),
            ctl_p: c(0x25282c),
            sel: c(0x2c2f34),
            text: c(0xeceded),
            muted: c(0xa9adb4),
            dis: c(0x8b9098),
            grid: c(0x2b2e33),
            accent: c(0x82aeef),
            accent_h: c(0x9bbff3),
            accent_p: c(0x6d9ce2),
            ink: c(0x14161a),
            thumb: c(0xeceded),
            warn: c(0xe0b060),
            err: c(0xf0908a),
            scrim: rgba(0x08090aa3).into(),
        }
    }

    fn light() -> Self {
        let c = |hex| rgb(hex).into();
        Self {
            chrome: c(0xebecee),
            side: c(0xebecee),
            panel: c(0xf8f8f9),
            well: c(0xffffff),
            line: c(0xd3d5da),
            edge: c(0x7d828b),
            ctl: c(0xe0e2e5),
            ctl_h: c(0xd2d5d9),
            ctl_p: c(0xc6c9ce),
            sel: c(0xdcdee2),
            text: c(0x1b1c1f),
            muted: c(0x555a63),
            dis: c(0x6b7079),
            grid: c(0xe3e5e8),
            accent: c(0x2b62b5),
            accent_h: c(0x24549c),
            accent_p: c(0x1d4684),
            ink: c(0xffffff),
            thumb: c(0x2b2d31),
            warn: c(0x855600),
            err: c(0xb3261e),
            scrim: rgba(0x282a2e7a).into(),
        }
    }
}

/// Switches this app's colours and those of `gpui-component`.
pub fn set_dark(dark: bool, cx: &mut App) {
    let p = if dark { Palette::dark() } else { Palette::light() };
    cx.set_global(p);
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |theme| {
        theme.font_family = FONT.into();
        theme.radius = px(6.);
        theme.radius_lg = px(8.);
        theme.shadow = false;
        // The controls draw the design's ring instead.
        theme.focus_ring = false;
        theme.background = p.panel;
        theme.foreground = p.text;
        theme.border = p.line;
        theme.input = p.edge;
        theme.ring = p.accent;
        theme.caret = p.text;
        theme.selection = p.accent.opacity(0.35);
        theme.muted_foreground = p.muted;
        theme.popover = p.well;
        theme.popover_foreground = p.text;
        theme.accent = p.sel;
        theme.accent_foreground = p.text;
        theme.list_hover = p.sel;
        theme.list_active = p.sel;
        theme.list_active_border = p.sel;
        theme.primary = p.accent;
        theme.primary_foreground = p.ink;
        theme.scrollbar_thumb = p.edge;
        theme.scrollbar_thumb_hover = p.muted;
        theme.scrollbar = clear();
    });
}
