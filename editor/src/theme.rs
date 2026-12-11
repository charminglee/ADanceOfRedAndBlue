use std::borrow::Cow;

use gpui::{
    AssetSource, BorderStyle, Bounds, Hsla, PathBuilder, Pixels, Result, SharedString, Styled, Svg,
    Window, px, quad, rgb, svg, transparent_black,
};

pub const WINDOW: u32 = 0x0d0d0d;
pub const CANVAS: u32 = 0x080808;
pub const CARD: u32 = 0x171717;
pub const BORDER: u32 = 0x272626;
pub const DIVIDER: u32 = 0x353434;
pub const HOVER: u32 = 0x212121;
pub const PRESSED: u32 = 0x454545;
pub const TEXT: u32 = 0xcccccc;
pub const MUTED: u32 = 0x9f9f9f;
pub const VALUE: u32 = 0xe0dfdf;
pub const BRIGHT: u32 = 0xeeeeed;
pub const WHITE: u32 = 0xffffff;
pub const BLUE: u32 = 0x186add;
pub const BLUE_HOVER: u32 = 0x3678ee;
pub const BLUE_TRACK: u32 = 0x5a81ff;
pub const BLUE_TEXT: u32 = 0xadbbff;
pub const GREEN: u32 = 0x00da7e;
pub const ERROR: u32 = 0xff8289;
pub const CLOSE: u32 = 0xc42b1c;
pub const ORB_RED: u32 = 0xff3b4d;
pub const ORB_BLUE: u32 = 0x3dadff;
pub const UI_SCALE: f32 = 1.2;
pub const RADIUS: f32 = scaled(6.0);

pub const fn scaled(value: f32) -> f32 {
    value * UI_SCALE
}

pub fn ui(value: f32) -> Pixels {
    px(scaled(value))
}

pub const FONT: &str = "Segoe UI";
pub const MONO: &str = "Consolas";

pub fn tone(color: u32, alpha: f32) -> Hsla {
    let mut color: Hsla = rgb(color).into();
    color.a = alpha;
    color
}

pub fn rect(window: &mut Window, bounds: Bounds<Pixels>, radius: f32, color: Hsla) {
    window.paint_quad(quad(
        bounds,
        px(radius),
        color,
        px(0.0),
        transparent_black(),
        BorderStyle::default(),
    ));
}

pub fn path(window: &mut Window, builder: PathBuilder, color: Hsla) {
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg()
        .path(name)
        .size(ui(size))
        .flex_shrink_0()
        .text_color(rgb(color))
}

pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, name: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let (outlined, body) = match name {
            "play" => (
                false,
                r#"<path d="M4.2 2.8a.75.75 0 0 1 1.13-.65l8.1 4.9a.75.75 0 0 1 0 1.29l-8.1 4.9A.75.75 0 0 1 4.2 12.6V2.8Z"/>"#,
            ),
            "pause" => (
                false,
                r#"<rect x="3.5" y="2.5" width="3.2" height="11" rx=".8"/><rect x="9.3" y="2.5" width="3.2" height="11" rx=".8"/>"#,
            ),
            "restart" => (
                false,
                r#"<rect x="3" y="2.5" width="2.1" height="11" rx=".7"/><path d="M13 3.2a.75.75 0 0 0-1.15-.63l-6.3 4.8a.75.75 0 0 0 0 1.26l6.3 4.8A.75.75 0 0 0 13 12.8V3.2Z"/>"#,
            ),
            "end" => (
                false,
                r#"<rect x="10.9" y="2.5" width="2.1" height="11" rx=".7"/><path d="M3 3.2a.75.75 0 0 1 1.15-.63l6.3 4.8a.75.75 0 0 1 0 1.26l-6.3 4.8A.75.75 0 0 1 3 12.8V3.2Z"/>"#,
            ),
            "file-plus" => (
                true,
                r#"<path d="M4 2.2h5.2L12.8 5.8v7a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V3.2a1 1 0 0 1 1-1Z"/><path d="M9 2.2V6h3.8"/><path d="M8 7.6v4M6 9.6h4"/>"#,
            ),
            "folder-open" => (
                true,
                r#"<path d="M2.2 12.5V4.2a1 1 0 0 1 1-1h3l1.4 1.6h4.6a1 1 0 0 1 1 1v1.4"/><path d="M2.2 12.5 3.6 7.4a.8.8 0 0 1 .77-.6h9.2a.7.7 0 0 1 .68.87l-1.2 4.83a1 1 0 0 1-.97.76H3a.8.8 0 0 1-.8-.76Z"/>"#,
            ),
            "undo" => (
                true,
                r#"<path d="M5.6 3.2 2.8 6l2.8 2.8"/><path d="M3.2 6h6.3a3.3 3.3 0 1 1 0 6.6H6.2"/>"#,
            ),
            "redo" => (
                true,
                r#"<path d="M10.4 3.2 13.2 6l-2.8 2.8"/><path d="M12.8 6H6.5a3.3 3.3 0 1 0 0 6.6h3.3"/>"#,
            ),
            "refresh" => (
                true,
                r#"<path d="M13.2 8a5.2 5.2 0 1 1-1.3-3.4L13.5 6.2"/><path d="M13.5 2.8v3.4h-3.4"/>"#,
            ),
            "hash" => (
                true,
                r#"<path d="M6.4 2.5 4.8 13.5M11.2 2.5 9.6 13.5M2.6 6h10.8M2.2 10H13"/>"#,
            ),
            "gauge" => (
                true,
                r#"<path d="M3 12.1a5.8 5.8 0 1 1 10 0"/><path d="M8 10.2 10.8 6.8"/><circle cx="8" cy="10.4" r="1" fill="white" stroke="none"/>"#,
            ),
            "camera" => (
                true,
                r#"<rect x="2" y="4.2" width="8.6" height="7.6" rx="1.4"/><path d="m10.6 7 3.4-2v6l-3.4-2Z"/>"#,
            ),
            "chart-tiles" => (
                true,
                r#"<path d="M3 3h5v5h5v5H3Z"/><path d="M3 8h5v5"/>"#,
            ),
            "chart-json" => (
                true,
                r#"<path d="M6.2 2.8c-1.1 0-1.6.6-1.6 1.6v2.1c0 .8-.5 1.5-1.4 1.5.9 0 1.4.7 1.4 1.5v2.1c0 1 .5 1.6 1.6 1.6M9.8 2.8c1.1 0 1.6.6 1.6 1.6v2.1c0 .8.5 1.5 1.4 1.5-.9 0-1.4.7-1.4 1.5v2.1c0 1-.5 1.6-1.6 1.6"/>"#,
            ),
            "shader-code" => (
                false,
                r#"<polygon points="1.8,1.8 5.4,1.8 5.0,5.2 1.8,5.2" fill-opacity="0.78"/><polygon points="6.4,1.8 9.6,1.8 9.2,5.2 6.0,5.2" fill-opacity="0.50"/><polygon points="10.6,1.8 14.2,1.8 14.2,5.2 10.2,5.2" fill-opacity="0.92"/><polygon points="1.8,6.3 4.8,6.3 5.2,9.7 1.8,9.7" fill-opacity="1.0"/><polygon points="5.8,6.3 9.4,6.3 9.9,9.7 6.2,9.7" fill-opacity="0.68"/><polygon points="10.4,6.3 14.2,6.3 14.2,9.7 10.9,9.7" fill-opacity="0.52"/><polygon points="1.8,10.8 5.4,10.8 5.6,14.2 1.8,14.2" fill-opacity="0.82"/><polygon points="6.4,10.8 9.8,10.8 9.4,14.2 6.6,14.2" fill-opacity="0.96"/><polygon points="10.8,10.8 14.2,10.8 14.2,14.2 10.4,14.2" fill-opacity="0.64"/>"#,
            ),
            "volume" => (
                true,
                r#"<path d="M2.5 6.2h2.4l3.3-2.9v9.4L4.9 9.8H2.5a.7.7 0 0 1-.7-.7V6.9a.7.7 0 0 1 .7-.7Z"/><path d="M10.7 5.8a3.2 3.2 0 0 1 0 4.4M12.6 4a5.7 5.7 0 0 1 0 8"/>"#,
            ),
            "volume-mute" => (
                true,
                r#"<path d="M2.5 6.2h2.4l3.3-2.9v9.4L4.9 9.8H2.5a.7.7 0 0 1-.7-.7V6.9a.7.7 0 0 1 .7-.7Z"/><path d="m10.7 6 3.5 4m0-4-3.5 4"/>"#,
            ),
            "gamepad" => (
                true,
                r#"<rect x="2" y="4.5" width="12" height="7" rx="3.2"/><path d="M5.5 6.8v2.4M4.3 8h2.4"/><circle cx="10.6" cy="7.3" r=".6" fill="white" stroke="none"/><circle cx="11.8" cy="8.7" r=".6" fill="white" stroke="none"/>"#,
            ),
            "save" => (
                true,
                r#"<path d="M3 2.5h8.2L13.5 4.8v8.7a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1v-10a1 1 0 0 1 1-1ZM5.2 2.5V6h5V2.5M5.2 14.5v-4.2h5.6v4.2"/>"#,
            ),
            "save-as" => (
                true,
                r#"<path d="M13 7.5V4.8L10.7 2.5H3a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h4.2M4.8 2.5V5.8h4.8V2.5M4.8 14.5v-3.8h2.2"/><path d="M9.6 14.2 14 9.8a1.1 1.1 0 0 0-1.56-1.56L8 12.64V14.2h1.6Z"/>"#,
            ),
            "check" => (true, r#"<path d="m2.5 8 3.6 3.6 7.4-7.2"/>"#),
            "music" => (
                true,
                r#"<path d="M6 12.2V4.2l7-1.4v7.8"/><circle cx="4.5" cy="12.2" r="1.6"/><circle cx="11.5" cy="10.6" r="1.6"/>"#,
            ),
            "edit" => (
                true,
                r#"<path d="M11.4 2.6a1.4 1.4 0 0 1 2 2L6 12l-3 .8.8-3 7.6-7.2Z"/>"#,
            ),
            "copy" => (
                true,
                r#"<rect x="5.5" y="5.5" width="7.5" height="7.5" rx="1.2"/><path d="M3 10.5V3.8A1.3 1.3 0 0 1 4.3 2.5H11"/>"#,
            ),
            "clipboard" => (
                true,
                r#"<rect x="3.5" y="3.5" width="9" height="10.5" rx="1.2"/><path d="M6 2.5h4a.8.8 0 0 1 .8.8v1.2H5.2V3.3a.8.8 0 0 1 .8-.8Z"/>"#,
            ),
            "bookmark" => (
                false,
                r#"<path d="M4 2h8a1 1 0 0 1 1 1v11l-5-3-5 3V3a1 1 0 0 1 1-1Z"/>"#,
            ),
            "trash" => (
                true,
                r#"<path d="M2.8 4.4h10.4M6 4.4V3a.8.8 0 0 1 .8-.8h2.4a.8.8 0 0 1 .8.8v1.4M4.4 4.4l.6 8.6a1 1 0 0 0 1 .9h4a1 1 0 0 0 1-.9l.6-8.6"/>"#,
            ),
            "build" => (
                true,
                r#"<path d="M9.62 4.58a.6 .6 0 0 0 0 .84l.96 .96a.6 .6 0 0 0 .84 0l2.26-2.26a3.6 3.6 0 0 1-4.76 4.76l-4.15 4.15a1.28 1.28 0 0 1-1.8-1.8l4.15-4.15a3.6 3.6 0 0 1 4.76-4.76l-2.26 2.26Z"/>"#,
            ),
            "image" => (
                true,
                r#"<rect x="2.2" y="2.8" width="11.6" height="10.4" rx="1.4"/><circle cx="5.6" cy="6" r="1"/><path d="m2.8 11.4 3.4-3.2 2.4 2.2 2-1.8 2.8 2.8"/>"#,
            ),
            "chevron-down" => (true, r#"<path d="m4.2 6.2 3.8 3.8 3.8-3.8"/>"#),
            "chevron-right" => (true, r#"<path d="m6.2 4.2 3.8 3.8-3.8 3.8"/>"#),
            "arrow-right" => (true, r#"<path d="M2.5 8h10.8m-4-4 4 4-4 4"/>"#),
            "event-checkpoint" => (false, r#"<polygon points="8,1.8 14.2,8 8,14.2 1.8,8"/>"#),
            "plus" => (true, r#"<path d="M8 3v10M3 8h10"/>"#),
            "minimize" => (true, r#"<path d="M2 8h12"/>"#),
            "maximize" => (
                true,
                r#"<rect x="2" y="2" width="12" height="12" rx=".7"/>"#,
            ),
            "restore" => (
                true,
                r#"<rect x="2" y="5" width="9" height="9" rx=".5"/><path d="M5 5V2h9v9h-3"/>"#,
            ),
            "close" => (true, r#"<path d="m2.6 2.6 10.8 10.8m0-10.8L2.6 13.4"/>"#),
            _ => return Ok(None),
        };
        let style = if outlined {
            r#"fill="none" stroke="white" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round""#
        } else {
            r#"fill="white""#
        };
        Ok(Some(Cow::Owned(
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" {style}>{body}</svg>"#)
                .into_bytes(),
        )))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
