//! Lyrics: parsing LRC files and drawing the panel on the right (and its larger version in the
//! immersive view). Fetching them lives in `lyrics_source.rs`.

use iced::gradient::Linear;

use crate::geometry::Scroll;
use crate::glide::Glide;
use iced::widget::{Column, button, column, container, mouse_area, scrollable, space, stack, text};
use iced::{Color, Degrees, Element, Fill, mouse};
use rust_i18n::t;
use serde::{Deserialize, Serialize};

use crate::{Message, theme};

pub const WIDTH: f32 = 300.0;

/// How far from the top of the panel the current line sits, as a share of its height.
const FOCUS: f32 = 0.18;
/// The height of the fade at the top and bottom of the panel.
const FADE_HEIGHT: f32 = 90.0;

/// One line of synced lyrics: when it starts (in milliseconds) and what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    pub start_ms: u32,
    pub text: String,
}

/// The lyrics of the song that is playing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lyrics {
    /// No song has played yet.
    Idle,
    /// Still looking for them.
    Loading,
    /// Lines with times, highlighted as the song plays.
    Synced(Vec<LyricLine>),
    /// Lines without times, shown as plain text.
    Plain(Vec<String>),
    /// The song has no words.
    Instrumental,
    /// Nothing was found.
    Missing,
    /// YouTube could not be asked (no connection, say): asking again may find them.
    Failed,
}

impl Lyrics {
    /// The words of each line, if there are lyrics.
    pub fn texts(&self) -> Option<Vec<&str>> {
        match self {
            Lyrics::Synced(lines) => Some(lines.iter().map(|line| line.text.as_str()).collect()),
            Lyrics::Plain(lines) => Some(lines.iter().map(String::as_str).collect()),
            Lyrics::Idle
            | Lyrics::Loading
            | Lyrics::Instrumental
            | Lyrics::Missing
            | Lyrics::Failed => None,
        }
    }

    /// The synced lines, if these lyrics have times.
    pub fn synced(&self) -> &[LyricLine] {
        match self {
            Lyrics::Synced(lines) => lines,
            _ => &[],
        }
    }
}

/// How big the lyrics are drawn.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub width: f32,
    pub current_size: f32,
    pub other_size: f32,
    /// About how tall a line is with the space around it, to turn a touchpad's pixels into
    /// lines.
    pub row_height: f32,
    /// The space above and below each line.
    pub line_gap: f32,
    /// Whether the panel fades into its background at the top and bottom.
    pub fade: bool,
}

/// The panel at the right of the window.
pub const PANEL: Style = Style {
    width: WIDTH,
    current_size: 26.0,
    other_size: 22.0,
    row_height: 88.0,
    line_gap: 20.0,
    fade: true,
};

/// The lyrics tab of the now playing page.
pub const PAGE: Style = Style {
    width: 420.0,
    current_size: 26.0,
    other_size: 22.0,
    row_height: 88.0,
    line_gap: 20.0,
    fade: false,
};

/// The large lyrics of the immersive view.
pub const IMMERSIVE: Style = Style {
    width: 620.0,
    current_size: 40.0,
    other_size: 32.0,
    row_height: 118.0,
    line_gap: 28.0,
    fade: false,
};

/// The glide that scrolls synced lyrics from line to line.
pub fn scroll_animation(line: f32) -> Glide {
    Glide::at_rest(line)
}

/// How many lines a turn of the wheel (or a swipe on a touchpad) moves synced lyrics drawn in
/// `style`: a notch is a line, pixels count by the line's height.
pub fn scrolled_lines(delta: Scroll, style: Style) -> f32 {
    match delta {
        Scroll::Lines(y) => -y,
        Scroll::Pixels(y) => -y / style.row_height,
    }
}

/// The index of the line being sung at `elapsed_ms`, or `None` before the first one.
pub fn current_line(lines: &[LyricLine], elapsed_ms: u32) -> Option<usize> {
    lines.iter().rposition(|line| line.start_ms <= elapsed_ms)
}

/// The lyrics in `style`: synced ones scrolled so the line at `scroll` (a line index, animated
/// between whole numbers) sits near the top, plain ones as a scrollable text, or a note. The
/// wheel scrolls synced lyrics by hand, and clicking a line jumps to where it starts.
/// `romanized` has a line in the Latin alphabet for each line and `translated` its translation,
/// both shown under it.
pub fn view<'a>(
    lyrics: &'a Lyrics,
    romanized: Option<&'a [String]>,
    translated: Option<&'a [String]>,
    current: Option<usize>,
    scroll: f32,
    style: Style,
) -> Element<'a, Message> {
    let line_count = match lyrics {
        Lyrics::Synced(lines) => lines.len(),
        Lyrics::Plain(lines) => lines.len(),
        _ => 0,
    };
    // A line under each line, or nothing if they do not match the lyrics.
    let fits = |under: Option<&'a [String]>| under.filter(|under| under.len() == line_count);
    let (romanized, translated) = (fits(romanized), fits(translated));
    let pick = |under: Option<&'a [String]>, index: usize| {
        under
            .and_then(|under| under.get(index))
            .filter(|line| !line.is_empty())
    };
    let under = move |index: usize| pick(romanized, index);
    let translation = move |index: usize| pick(translated, index);
    let content: Element<'_, Message> = match lyrics {
        Lyrics::Synced(lines) if !lines.is_empty() => {
            // Each line as tall as its words: a long line wraps, a romanized one adds a row.
            let rows = lines.iter().enumerate().map(move |(index, line)| {
                let is_current = Some(index) == current;
                let words = column![lyric(&line.text, is_current, style)]
                    .push(under(index).map(|line| romanization(line, is_current, style)))
                    .push(translation(index).map(|line| romanization(line, is_current, style)))
                    .spacing(4);
                button(container(words).padding([0, 10]))
                    .on_press(Message::LyricLine(index))
                    .width(Fill)
                    .padding([style.line_gap, 0.0])
                    .style(|_, status| button::Style {
                        // A line under the pointer shows it can be clicked.
                        background: matches!(status, button::Status::Hovered)
                            .then(|| theme::tint(0.05).into()),
                        border: iced::border::rounded(10),
                        ..button::Style::default()
                    })
                    .into()
            });
            let list = Column::with_children(rows)
                .width(style.width)
                .padding([0, 16]);
            mouse_area(crate::lyrics_focus::LyricsFocus::new(list, scroll, FOCUS))
                .on_scroll(move |delta| {
                    Message::LyricsScrolled(scrolled_lines(delta.into(), style))
                })
                .interaction(mouse::Interaction::Pointer)
                .into()
        }
        Lyrics::Plain(lines) => {
            let rows = lines.iter().enumerate().map(|(index, line)| {
                column![
                    text(line)
                        .size(style.other_size * 0.8)
                        .color(theme::text_primary().scale_alpha(0.85))
                ]
                .push(under(index).map(|line| {
                    text(line)
                        .size(style.other_size * 0.55)
                        .color(theme::text_secondary())
                }))
                .push(translation(index).map(|line| {
                    text(line)
                        .size(style.other_size * 0.55)
                        .color(theme::text_secondary())
                }))
                .spacing(2)
                .into()
            });
            scrollable(
                Column::with_children(rows)
                    .spacing(10)
                    .padding([48, 26])
                    .width(style.width),
            )
            .height(Fill)
            .into()
        }
        Lyrics::Idle => placeholder(t!("lyrics.nothing_playing")),
        Lyrics::Loading => placeholder(t!("lyrics.looking")),
        Lyrics::Instrumental => placeholder(t!("lyrics.instrumental")),
        Lyrics::Missing | Lyrics::Synced(_) => placeholder(t!("lyrics.missing")),
        Lyrics::Failed => container(crate::failed::view(
            t!("lyrics.failed"),
            Some(Message::RetryLyrics),
        ))
        .padding([48, 26])
        .into(),
    };

    let fade_into = style.fade.then(theme::lyrics_bg);
    let layered: Element<'_, Message> = match fade_into {
        Some(color) => stack![
            content,
            column![
                fade(Degrees(0.0), color),
                space::vertical(),
                fade(Degrees(180.0), color)
            ]
        ]
        .into(),
        None => content,
    };

    let panel = container(layered)
        .width(style.width)
        .height(Fill)
        .clip(true);
    match fade_into {
        Some(color) => panel.style(move |_| theme::panel(color)).into(),
        None => panel.into(),
    }
}

/// A band that goes from `color` to transparent, pointing at `direction`.
fn fade(direction: Degrees, color: Color) -> Element<'static, Message> {
    container(space())
        .width(Fill)
        .height(FADE_HEIGHT)
        .style(move |_| {
            let gradient = Linear::new(direction)
                .add_stop(0.0, color.scale_alpha(0.0))
                .add_stop(1.0, color);
            container::background(gradient)
        })
        .into()
}

fn lyric(line: &str, is_current: bool, style: Style) -> Element<'_, Message> {
    let color = if is_current {
        theme::text_primary()
    } else {
        theme::text_primary().scale_alpha(0.3)
    };
    // Every line in bold, the others dimmed, like Cider. Semibold is avoided: the system's
    // Chinese and Japanese fonts have no such weight, and the fallback spaces the glyphs apart.
    let font = theme::BOLD;

    text(line)
        .size(if is_current {
            style.current_size
        } else {
            style.other_size
        })
        .color(color)
        .font(font)
        .into()
}

/// A line's romanization or translation, small under it.
fn romanization(line: &str, is_current: bool, style: Style) -> Element<'_, Message> {
    let color = if is_current {
        theme::text_primary().scale_alpha(0.75)
    } else {
        theme::text_primary().scale_alpha(0.22)
    };
    text(line).size(style.other_size * 0.6).color(color).into()
}

/// What the panel says when there are no lines to show.
fn placeholder<'a>(message: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    container(theme::note(message)).padding([48, 26]).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start_ms: u32) -> LyricLine {
        LyricLine {
            start_ms,
            text: String::from("la"),
        }
    }

    #[test]
    fn finds_the_current_line() {
        let lines = [line(70_000), line(76_000), line(83_000)];
        assert_eq!(current_line(&lines, 69_999), None);
        assert_eq!(current_line(&lines, 70_000), Some(0));
        assert_eq!(current_line(&lines, 75_999), Some(0));
        assert_eq!(current_line(&lines, 76_000), Some(1));
        assert_eq!(current_line(&lines, 999_000), Some(2));
    }

    #[test]
    fn no_lines_means_no_current_line() {
        assert_eq!(current_line(&[], 50_000), None);
    }
}
