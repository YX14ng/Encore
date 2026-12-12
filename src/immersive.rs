//! The immersive view: the whole window (full screen) for the song that is playing, with a big
//! cover over the blurred background and large lyrics beside it, like Cider's.

use iced::widget::{button, column, container, image, responsive, row, space, stack, text};
use iced::{Center, Color, ContentFit, Element, Fill, Size, border};

use rust_i18n::t;

use crate::song::Song;
use crate::{Message, theme};

/// The size of the cover when there is room, and the width of the column it is in.
const COVER_SIZE: f32 = 380.0;
/// Smaller than this the cover is left out: the title and the buttons matter more.
const COVER_MIN: f32 = 120.0;
/// The room the title (two lines at most), the artists and Exit take under the cover.
const TEXT_ROOM: f32 = 180.0;
/// The title's largest size.
const TITLE_MAX: f32 = 30.0;

/// The immersive view around the large `lyrics` and the `player` bar. With a `video`, the music
/// video takes the place of the cover and the lyrics; `bars` (the visualizer) go above the
/// player.
pub fn view<'a>(
    song: &'a Song,
    backdrop: Option<&'a crate::picture::Picture>,
    zoom: f32,
    lyrics: Element<'a, Message>,
    video: Option<Element<'a, Message>>,
    bars: Option<Element<'a, Message>>,
    player: Element<'a, Message>,
) -> Element<'a, Message> {
    if let Some(video) = video {
        let caption = row![
            column![
                text(&song.title).size(22).font(theme::BOLD),
                crate::artist_links::byline(song, 15.0, theme::text_secondary()),
            ]
            .spacing(4),
            space::horizontal(),
            exit_button(),
        ]
        .align_y(Center);
        let stage = column![container(video).height(Fill).width(Fill), caption]
            .spacing(16)
            .padding([24, 48]);
        let backdrop = container(space())
            .width(Fill)
            .height(Fill)
            .style(|_| container::background(Color::BLACK));
        return stack![backdrop, column![stage, player]].into();
    }

    let background: Element<'a, Message> = match backdrop {
        Some(handle) => image(handle.clone())
            .width(Fill)
            .height(Fill)
            .content_fit(ContentFit::Cover)
            .scale(zoom)
            .into(),
        None => container(space())
            .width(Fill)
            .height(Fill)
            .style(|_| theme::panel(theme::hero()))
            .into(),
    };
    // Darkens the blurred cover so the text stays readable over bright artwork.
    let shade = container(space())
        .width(Fill)
        .height(Fill)
        .style(|_| container::background(Color::from_rgba8(0, 0, 0, 0.45)));

    // The cover gets what the window's height leaves, so the text under it stays in sight.
    let details = responsive(move |room: Size| details(song, cover_size(room.height)))
        .width(COVER_SIZE)
        .height(Fill);

    let stage = row![space::horizontal(), details, lyrics, space::horizontal()]
        .spacing(64)
        .align_y(Center)
        .height(Fill)
        .padding([40, 48]);

    let bars = bars.map(|bars| container(bars).padding([0, 48]));
    stack![background, shade, column![stage].push(bars).push(player)].into()
}

/// The cover's size when the column under it has `height` to fill; `None` when there is no
/// room for it.
fn cover_size(height: f32) -> Option<f32> {
    let size = (height - TEXT_ROOM).min(COVER_SIZE);
    (size >= COVER_MIN).then_some(size)
}

/// The cover (`cover` big, if any), the title, the artists and Exit, centered in their column.
fn details(song: &Song, cover: Option<f32>) -> Element<'_, Message> {
    let cover = cover.map(|size| -> Element<'_, Message> {
        match &song.cover {
            Some(handle) => image(handle.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Cover)
                .border_radius(14)
                .into(),
            None => container(space())
                .width(size)
                .height(size)
                .style(|_| theme::panel(theme::hero()).border(border::rounded(14)))
                .into(),
        }
    });
    let title_size = crate::collection::title_size(&song.title, COVER_SIZE).min(TITLE_MAX);
    let details = column![]
        .push(cover)
        .push(text(&song.title).size(title_size).font(theme::BOLD))
        .push(crate::artist_links::byline(
            song,
            17.0,
            theme::text_secondary(),
        ))
        .push(exit_button())
        .spacing(14)
        .width(COVER_SIZE);
    container(details).center_y(Fill).into()
}

/// Leaves the immersive view.
fn exit_button<'a>() -> Element<'a, Message> {
    button(
        text(t!("immersive.exit"))
            .size(13)
            .color(theme::text_secondary()),
    )
    .on_press(Message::ToggleImmersive)
    .padding([6, 14])
    .style(|_, status| {
        let mut style = theme::flat_button(status, false);
        style.border = border::rounded(16).color(theme::line()).width(1);
        style
    })
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cover_shrinks_to_leave_the_text_in_sight_and_goes_when_tiny() {
        assert_eq!(cover_size(1000.0), Some(COVER_SIZE));
        // 1280×720 with the visualizer: about 450 for the column.
        assert_eq!(cover_size(450.0), Some(450.0 - TEXT_ROOM));
        assert_eq!(cover_size(TEXT_ROOM + COVER_MIN - 1.0), None);
    }
}
