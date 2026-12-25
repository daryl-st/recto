//! The few signs the app has, drawn for it with one thin line.

use std::borrow::Cow;

use gpui::{AssetSource, Hsla, IntoElement, Result, SharedString, prelude::*, px, svg};

pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: &'static [u8] = match path {
            "again" => include_bytes!("../icons/again.svg"),
            "back" => include_bytes!("../icons/back.svg"),
            "books" => include_bytes!("../icons/books.svg"),
            "circle" => include_bytes!("../icons/circle.svg"),
            "clock" => include_bytes!("../icons/clock.svg"),
            "contents" => include_bytes!("../icons/contents.svg"),
            "done" => include_bytes!("../icons/done.svg"),
            "folder" => include_bytes!("../icons/folder.svg"),
            "gear" => include_bytes!("../icons/gear.svg"),
            "half" => include_bytes!("../icons/half.svg"),
            "key" => include_bytes!("../icons/key.svg"),
            "note" => include_bytes!("../icons/note.svg"),
            "pages" => include_bytes!("../icons/pages.svg"),
            "play" => include_bytes!("../icons/play.svg"),
            "plus" => include_bytes!("../icons/plus.svg"),
            "down" => include_bytes!("../icons/down.svg"),
            "right" => include_bytes!("../icons/right.svg"),
            "close" => include_bytes!("../icons/close.svg"),
            "sidebar-right" => include_bytes!("../icons/sidebar-right.svg"),
            "scroll" => include_bytes!("../icons/scroll.svg"),
            "search" => include_bytes!("../icons/search.svg"),
            "sidebar" => include_bytes!("../icons/sidebar.svg"),
            "tag" => include_bytes!("../icons/tag.svg"),
            "type" => include_bytes!("../icons/type.svg"),
            _ => return Ok(None),
        };
        Ok(Some(Cow::Borrowed(bytes)))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// A sign as below, turned by some degrees.
pub fn turned(name: &'static str, size: f32, tone: Hsla, over: Hsla, group: impl Into<SharedString>, degrees: f32) -> impl IntoElement {
    svg().path(name).flex_none().size(px(size)).text_color(tone).group_hover(group, move |sign| sign.text_color(over))
        .with_transformation(gpui::Transformation::rotate(gpui::radians(degrees.to_radians())))
}

/// A sign that takes another tone while the pointer is over its `group`.
pub fn sign(name: &'static str, size: f32, tone: Hsla, over: Hsla, group: impl Into<SharedString>) -> impl IntoElement {
    svg().path(name).flex_none().size(px(size)).text_color(tone).group_hover(group, move |sign| sign.text_color(over))
}
