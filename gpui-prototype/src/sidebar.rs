//! The sidebar: the search box, the three foldable sections and the account at the bottom, as
//! `src/sidebar.rs` draws them.

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, IntoElement, ParentElement, SharedString,
    Stateful, Styled, div, prelude::*, px, svg,
};

use crate::assets;
use crate::shell::{Encore, Nav, Section};
use crate::theme;

const MUSIC: [(Nav, &str, &str); 3] = [
    (Nav::Home, "Home", "home"),
    (Nav::Explore, "Explore", "explore"),
    (Nav::Mixes, "Radio & mixes", "radio"),
];

const LIBRARY: [(Nav, &str, &str); 7] = [
    (Nav::History, "History", "history"),
    (Nav::Songs, "Songs", "songs"),
    (Nav::Albums, "Albums", "albums"),
    (Nav::Artists, "Artists", "artists"),
    (Nav::Subscriptions, "Subscriptions", "subscriptions"),
    (Nav::Podcasts, "Podcasts", "podcasts"),
    (Nav::Downloads, "Downloads", "download"),
];

const PLAYLIST_ACTIONS: [(Nav, &str, &str); 2] = [
    (Nav::NewPlaylist, "New playlist", "plus"),
    (Nav::Liked, "Liked music", "like"),
];

pub fn view(encore: &Encore, cx: &mut Context<Encore>) -> AnyElement {
    let mut content = div()
        .id("sidebar-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(2.0))
        .overflow_y_scroll()
        .child(search_box());

    for (section, title, entries) in [
        (Section::Music, "YouTube Music", &MUSIC[..]),
        (Section::Library, "Library", &LIBRARY[..]),
        (Section::Playlists, "Playlists", &PLAYLIST_ACTIONS[..]),
    ] {
        content = content.child(section_header(encore, section, title, cx));
        if !encore.is_open(section) {
            continue;
        }
        let mut list = div().flex().flex_col().gap(px(1.0));
        for &(item, label, icon) in entries {
            list = list.child(nav_button(encore, item, label, icon_glyph(icon), cx));
        }
        if section == Section::Playlists {
            for (index, playlist) in encore.sample.playlists.iter().enumerate() {
                let swatch = div().size(px(18.0)).rounded(px(4.0)).bg(playlist.color);
                list = list.child(nav_button(
                    encore,
                    Nav::Playlist(index),
                    &playlist.name,
                    swatch.into_any_element(),
                    cx,
                ));
            }
        }
        content = content.child(list);
    }

    let account = svg()
        .path(assets::icon("artists"))
        .size(px(18.0))
        .text_color(theme::text_secondary())
        .into_any_element();
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .w(px(theme::SIDEBAR_WIDTH))
        .h_full()
        .px(px(10.0))
        .py(px(12.0))
        .bg(theme::sidebar())
        .child(content)
        .child(nav_button(encore, Nav::Account, "Sign in", account, cx))
        .into_any_element()
}

/// The search field. The prototype shows it but does not search.
fn search_box() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(theme::line())
        .bg(theme::tint(0.05))
        .child(
            div()
                .flex_1()
                .text_size(px(14.0))
                .text_color(theme::text_dim())
                .child("Search"),
        )
        .child(
            svg()
                .path(assets::icon("search"))
                .size(px(18.0))
                .text_color(theme::text_dim()),
        )
}

/// A section's title, which folds and unfolds it.
fn section_header(
    encore: &Encore,
    section: Section,
    title: &str,
    cx: &mut Context<Encore>,
) -> Stateful<Div> {
    let chevron = if encore.is_open(section) {
        "chevron-down"
    } else {
        "chevron-right"
    };
    div()
        .id(ElementId::Name(SharedString::from(format!(
            "section-{title}"
        ))))
        .flex()
        .items_center()
        .px(px(8.0))
        .py(px(10.0))
        .rounded(px(7.0))
        .hover(|style| style.bg(theme::tint(0.06)))
        .on_click(cx.listener(move |encore, _, _, cx| {
            encore.toggle(section);
            cx.notify();
        }))
        .child(
            div()
                .flex_1()
                .text_size(px(11.0))
                .text_color(theme::text_secondary())
                .child(title.to_uppercase()),
        )
        .child(
            svg()
                .path(assets::icon(chevron))
                .size(px(18.0))
                .text_color(theme::text_secondary()),
        )
}

fn icon_glyph(name: &str) -> AnyElement {
    svg()
        .path(assets::icon(name))
        .size(px(18.0))
        .text_color(theme::accent())
        .into_any_element()
}

/// One entry: a glyph and a label, highlighted while selected.
fn nav_button(
    encore: &Encore,
    item: Nav,
    label: &str,
    glyph: AnyElement,
    cx: &mut Context<Encore>,
) -> Stateful<Div> {
    let selected = encore.selected == item;
    div()
        .id(ElementId::Name(SharedString::from(format!("nav-{item:?}"))))
        .flex()
        .items_center()
        .gap(px(11.0))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(7.0))
        .when(selected, |row| row.bg(theme::tint(0.10)))
        .when(!selected, |row| {
            row.hover(|style| style.bg(theme::tint(0.06)))
        })
        .on_click(cx.listener(move |encore, _, _, cx| {
            encore.selected = item;
            cx.notify();
        }))
        .child(glyph)
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::NORMAL)
                .child(label.to_string()),
        )
}
