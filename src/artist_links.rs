//! The line under the song playing ("Artist, Artist · Album") with each artist's name a link:
//! clicking it opens the artist's page, like YouTube Music's player.

use crate::effect::Effect;
use iced::Color;
use iced::widget::text::{Rich, Span, Wrapping};
use iced::widget::{rich_text, span};

use crate::song::Song;
use crate::youtube::{self, SongPlace};
use crate::{App, Message};

use youtube::ARTIST_SEPARATOR as SEPARATOR;

/// `song`'s artists and album, each artist a link to their page.
pub fn byline(song: &Song, size: f32, color: Color) -> Rich<'_, String, Message> {
    rich_text(spans(
        youtube::artist_list(&song.artist, &song.artists),
        &song.album,
    ))
    .size(size)
    .color(color)
    .wrapping(Wrapping::None)
    .on_link_click(Message::GoToArtist)
}

fn spans<'a>(artists: Vec<&'a str>, album: &'a str) -> Vec<Span<'a, String>> {
    let mut spans = Vec::new();
    for (index, name) in artists.into_iter().enumerate() {
        if index > 0 {
            spans.push(span(SEPARATOR));
        }
        spans.push(span(name).link(name.to_string()));
    }
    if !album.is_empty() {
        if !spans.is_empty() {
            spans.push(span(" \u{b7} "));
        }
        spans.push(span(album));
    }
    spans
}

impl App {
    /// An artist's name was clicked under the song playing: their page opens in the main view,
    /// leaving the now playing page and the immersive view.
    pub(crate) fn go_to_artist(&mut self, name: String) -> Effect {
        let Some(client) = self.online.client() else {
            return Effect::none();
        };
        let Some(track) = self.online.playing_track() else {
            return Effect::none();
        };
        let find = Effect::perform(
            youtube::place_of_song(client, track.id.clone(), SongPlace::Artist(Some(name))),
            Message::SongPlaceFound,
        );
        let leave_page = if self.page.is_some() {
            self.close_page()
        } else {
            Effect::none()
        };
        let leave_immersive = if self.immersive {
            self.set_immersive(false)
        } else {
            Effect::none()
        };
        Effect::batch([leave_page, leave_immersive, find])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(spans: &[Span<'_, String>]) -> Vec<(String, Option<String>)> {
        spans
            .iter()
            .map(|span| (span.text.to_string(), span.link.clone()))
            .collect()
    }

    #[test]
    fn each_artist_is_a_link_and_the_album_is_not() {
        let list = |joined| youtube::artist_list(joined, &[]);
        let two = spans(list("Ado, Vaundy"), "Kyougen");
        assert_eq!(
            shown(&two),
            [
                ("Ado".to_string(), Some("Ado".to_string())),
                (", ".to_string(), None),
                ("Vaundy".to_string(), Some("Vaundy".to_string())),
                (" \u{b7} ".to_string(), None),
                ("Kyougen".to_string(), None),
            ]
        );
        assert_eq!(
            shown(&spans(list(""), "Album")),
            [("Album".to_string(), None)]
        );
        assert_eq!(
            shown(&spans(list("cattpur"), "")),
            [("cattpur".to_string(), Some("cattpur".to_string()))]
        );
    }

    #[test]
    fn a_name_with_a_comma_stays_one_link() {
        let artists = ["Tyler, The Creator".to_string(), "Kali Uchis".to_string()];
        let joined = artists.join(SEPARATOR);
        let line = spans(youtube::artist_list(&joined, &artists), "");
        assert_eq!(
            shown(&line),
            [
                (
                    "Tyler, The Creator".to_string(),
                    Some("Tyler, The Creator".to_string())
                ),
                (", ".to_string(), None),
                ("Kali Uchis".to_string(), Some("Kali Uchis".to_string())),
            ]
        );
    }
}
