//! One line of text that ends in "…" when it does not fit, where iced's text would be cut in
//! the middle of a letter. The shortened line is measured once per text and width.

use std::borrow::Cow;

use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{self, Paragraph, paragraph};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{mouse, renderer};
use iced::alignment::Horizontal;
use iced::{Color, Element, Font, Length, Pixels, Rectangle, Size};

const ELLIPSIS: char = '\u{2026}';

/// A line of `content`, shortened with "…" to the width it gets.
pub fn line<'a>(content: impl Into<Cow<'a, str>>) -> Line<'a> {
    Line {
        content: content.into(),
        size: 14.0,
        color: None,
        font: None,
        width: Length::Shrink,
        align_x: Horizontal::Left,
    }
}

pub struct Line<'a> {
    content: Cow<'a, str>,
    size: f32,
    color: Option<Color>,
    font: Option<Font>,
    width: Length,
    align_x: Horizontal,
}

impl Line<'_> {
    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = size.into().0;
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn font(mut self, font: Font) -> Self {
        self.font = Some(font);
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn align_x(mut self, align: impl Into<Horizontal>) -> Self {
        self.align_x = align.into();
        self
    }
}

/// The line as last laid out: what it was shortened to, for which text and width.
struct State<P: Paragraph> {
    paragraph: paragraph::Plain<P>,
    measured: Option<(String, f32, f32)>,
    shown: String,
}

impl<P: Paragraph> Default for State<P> {
    fn default() -> Self {
        Self {
            paragraph: paragraph::Plain::default(),
            measured: None,
            shown: String::new(),
        }
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Line<'_>
where
    Renderer: text::Renderer<Font = Font>,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State<Renderer::Paragraph>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::<Renderer::Paragraph>::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State<Renderer::Paragraph>>();
        let font = self.font.unwrap_or_else(|| renderer.default_font());
        let room = limits.max().width;
        let text = |content| one_line(content, self.size, font);
        let same = state
            .measured
            .as_ref()
            .is_some_and(|(content, width, size)| {
                *content == *self.content && *width == room && *size == self.size
            });
        if !same {
            let measure = |content: &str| {
                Renderer::Paragraph::with_text(one_line(content, self.size, font)).min_bounds()
            };
            state.shown = fit(&self.content, room, |content| measure(content).width);
            state.measured = Some((self.content.to_string(), room, self.size));
        }
        let _ = state.paragraph.update(text(&state.shown));
        let size = state.paragraph.min_bounds();
        let width = match self.width {
            Length::Shrink => size.width.min(room),
            _ => room,
        };
        layout::Node::new(limits.resolve(self.width, Length::Shrink, Size::new(width, size.height)))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State<Renderer::Paragraph>>();
        let bounds = layout.bounds();
        let paragraph = state.paragraph.raw();
        let width = paragraph.min_bounds().width;
        let x = match self.align_x {
            Horizontal::Left => bounds.x,
            Horizontal::Center => bounds.center_x() - width / 2.0,
            Horizontal::Right => bounds.x + bounds.width - width,
        };
        renderer.with_layer(bounds, |renderer| {
            renderer.fill_paragraph(
                paragraph,
                iced::Point::new(x, bounds.y),
                self.color.unwrap_or(style.text_color),
                *viewport,
            );
        });
    }
}

impl<'a, Message, Theme, Renderer> From<Line<'a>> for Element<'a, Message, Theme, Renderer>
where
    Renderer: text::Renderer<Font = Font> + 'a,
{
    fn from(line: Line<'a>) -> Self {
        Element::new(line)
    }
}

/// `content` on one line of `size` in `font`, for measuring and drawing.
fn one_line(content: &str, size: f32, font: Font) -> text::Text<&str, Font> {
    text::Text {
        content,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: text::LineHeight::default(),
        font,
        align_x: text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    }
}

/// `content`, or its longest start that fits `room` with "…" after it, by the widths `measure`
/// gives.
fn fit(content: &str, room: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(content) <= room {
        return content.to_string();
    }
    let ends: Vec<usize> = content
        .char_indices()
        .map(|(at, _)| at)
        .skip(1)
        .chain([content.len()])
        .collect();
    let shortened = |count: usize| {
        let start = &content[..ends[count - 1]];
        format!("{}{ELLIPSIS}", start.trim_end())
    };
    // The most characters that still fit, found by halving.
    let (mut fits, mut too_many) = (0, ends.len());
    while too_many - fits > 1 {
        let middle = (fits + too_many) / 2;
        if measure(&shortened(middle)) <= room {
            fits = middle;
        } else {
            too_many = middle;
        }
    }
    if fits == 0 {
        ELLIPSIS.to_string()
    } else {
        shortened(fits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character 10 wide.
    fn width(content: &str) -> f32 {
        content.chars().count() as f32 * 10.0
    }

    #[test]
    fn a_line_that_fits_stays_whole() {
        assert_eq!(fit("Route 40", 80.0, width), "Route 40");
    }

    #[test]
    fn a_long_line_ends_in_an_ellipsis_within_its_room() {
        let shown = fit("Silence Suzuka (CV: Marika Kohno)", 100.0, width);
        assert_eq!(shown, "Silence S…");
        assert!(width(&shown) <= 100.0);
        assert_eq!(fit("最後の階段を上る日", 50.0, width), "最後の階…");
    }

    #[test]
    fn no_room_leaves_the_ellipsis_alone() {
        assert_eq!(fit("Luz de neón", 5.0, width), "…");
    }
}
