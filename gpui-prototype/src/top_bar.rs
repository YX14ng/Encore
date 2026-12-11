//! The bar above the center column: back, forward and the sidebar toggle on the left, the
//! settings, together, lyrics and queue buttons on the right (`src/top_bar.rs`).

use gpui::{
    AnyElement, ClickEvent, Context, Div, ElementId, IntoElement, ParentElement, Stateful, Styled,
    Window, div, prelude::*, px, svg,
};

use crate::assets;
use crate::shell::Encore;
use crate::theme;

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut gpui::App)>;

pub fn view(encore: &Encore, cx: &mut Context<Encore>) -> AnyElement {
    let toggle_sidebar: OnClick = Box::new(cx.listener(|encore, _, _, cx| {
        encore.show_sidebar = !encore.show_sidebar;
        cx.notify();
    }));
    let toggle_lyrics: OnClick = Box::new(cx.listener(|encore, _, _, cx| {
        encore.show_lyrics = !encore.show_lyrics;
        cx.notify();
    }));
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(14.0))
        .py(px(10.0))
        .child(tool("chevron-left", false, None))
        .child(tool("chevron-right", false, None))
        .child(tool("sidebar", encore.show_sidebar, Some(toggle_sidebar)))
        .child(div().flex_1())
        .child(tool("settings", false, None))
        .child(tool("together", false, None))
        .child(tool("lyrics", encore.show_lyrics, Some(toggle_lyrics)))
        .child(tool("queue", false, None))
        .into_any_element()
}

/// A small square button with an icon, highlighted while `active`.
fn tool(icon: &'static str, active: bool, on_click: Option<OnClick>) -> Stateful<Div> {
    let color = if active {
        theme::text()
    } else {
        theme::text_secondary()
    };
    let button = div()
        .id(ElementId::Name(format!("tool-{icon}").into()))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(7.0))
        .when(active, |button| button.bg(theme::tint(0.10)))
        .when(!active, |button| {
            button.hover(|style| style.bg(theme::tint(0.06)))
        })
        .child(
            svg()
                .path(assets::icon(icon))
                .size(px(18.0))
                .text_color(color),
        );
    match on_click {
        Some(on_click) => button.on_click(on_click),
        None => button,
    }
}
