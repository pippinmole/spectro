//! Outlines from `design/Window.dc.html`.

use gpui::{Hsla, Styled, Svg, px, svg};

macro_rules! icon {
    ($size:literal, $width:literal, $shapes:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 "##,
            $size,
            " ",
            $size,
            r##"" fill="none" stroke="#000" stroke-linecap="round" stroke-linejoin="round" stroke-width=""##,
            $width,
            r##"">"##,
            $shapes,
            "</svg>"
        )
    };
}

pub const APP: &str = icon!(
    16,
    1.5,
    r##"<circle cx="8" cy="8" r="6.25"/><path d="M8 1.75a6.25 6.25 0 0 1 0 12.5z" fill="#000" stroke="none"/>"##
);
pub const TICK: &str = icon!(16, 2, r#"<path d="M3 8.5l3.5 3.5L13 4.5"/>"#);
pub const PLUS: &str = icon!(16, 1.5, r#"<path d="M8 3v10M3 8h10"/>"#);
pub const CHEVRON: &str = icon!(16, 1.5, r#"<path d="M4 6l4 4 4-4"/>"#);
pub const WARNING: &str = icon!(16, 1.5, r#"<path d="M8 2.5L14 13H2zM8 6.5v3M8 11.25v.01"/>"#);
pub const PAUSE: &str = icon!(16, 1.5, r#"<path d="M5.5 3.5v9M10.5 3.5v9"/>"#);
pub const GAME: &str = icon!(
    16,
    1.25,
    r#"<path d="M4.5 4h7a3.5 3.5 0 0 1 3.4 4.2l-.6 3a1.8 1.8 0 0 1-3.2.7L10 10.5H6l-1.1 1.4a1.8 1.8 0 0 1-3.2-.7l-.6-3A3.5 3.5 0 0 1 4.5 4zM5.5 6v2.5M4.25 7.25h2.5M10.5 7.25h.01"/>"#
);
pub const NO_GAME: &str =
    icon!(16, 1.25, r#"<path d="M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12zM3.8 3.8l8.4 8.4"/>"#);
pub const GEAR: &str = icon!(
    24,
    2,
    r#"<path d="M12.2 2h-.4a2 2 0 0 0-2 2v.2a2 2 0 0 1-1 1.7l-.4.3a2 2 0 0 1-2 0l-.2-.1a2 2 0 0 0-2.7.7l-.2.4a2 2 0 0 0 .7 2.7l.2.1a2 2 0 0 1 1 1.7v.5a2 2 0 0 1-1 1.8l-.2.1a2 2 0 0 0-.7 2.7l.2.4a2 2 0 0 0 2.7.7l.2-.1a2 2 0 0 1 2 0l.4.3a2 2 0 0 1 1 1.7v.2a2 2 0 0 0 2 2h.4a2 2 0 0 0 2-2v-.2a2 2 0 0 1 1-1.7l.4-.3a2 2 0 0 1 2 0l.2.1a2 2 0 0 0 2.7-.7l.2-.4a2 2 0 0 0-.7-2.7l-.2-.1a2 2 0 0 1-1-1.8v-.5a2 2 0 0 1 1-1.7l.2-.1a2 2 0 0 0 .7-2.7l-.2-.4a2 2 0 0 0-2.7-.7l-.2.1a2 2 0 0 1-2 0l-.4-.3a2 2 0 0 1-1-1.7V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#
);
pub const BIG_WARNING: &str = icon!(32, 2, r#"<path d="M16 5L28 26H4zM16 13v6M16 22.5v.01"/>"#);
pub const BIG_SLIDERS: &str = icon!(
    32,
    2,
    r#"<path d="M4 8h13M25 8h3M4 16h3M15 16h13M4 24h13M25 24h3M21 4.5v7M11 12.5v7M21 20.5v7"/>"#
);
pub const MINIMISE: &str = icon!(10, 1, r#"<path d="M0 5.5h10"/>"#);
pub const MAXIMISE: &str = icon!(10, 1, r#"<path d="M.5.5h9v9h-9z"/>"#);
pub const RESTORE: &str = icon!(10, 1, r#"<path d="M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2"/>"#);
pub const CLOSE: &str = icon!(10, 1, r#"<path d="M0 0l10 10M10 0L0 10"/>"#);

pub fn icon(shape: &'static str, size: f32, color: Hsla) -> Svg {
    svg().data(shape.as_bytes()).size(px(size)).flex_none().text_color(color)
}
