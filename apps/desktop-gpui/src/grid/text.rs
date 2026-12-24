//! Single-line cell text, painted without shaping when the font allows it.
//!
//! Shaping a line costs far more than painting it, and a fast scroll brings in
//! hundreds of new lines per frame. In a monospace font every ASCII character
//! has one glyph and one width, so [`GridText`] looks those up once and places
//! them by column. Other text, and proportional fonts, still go through GPUI's
//! shaper. Ligatures are not applied, so data such as `->` shows as typed.
use std::{borrow::Cow, ops::Range, rc::Rc};

use gpui::{
    font, point, px, App, Font, FontId, Global, GlyphId, Hsla, Pixels, Point, SharedString,
    TextRun, Window,
};

const ELLIPSIS: char = '…';
const LINE_BREAK: char = '⏎';

#[derive(Clone, Copy)]
struct Glyph {
    font: FontId,
    id: GlyphId,
}

pub(super) struct GridText {
    font: Font,
    size: Pixels,
    advance: f32,
    ascent: Pixels,
    descent: Pixels,
    ascii: [Option<Glyph>; 128],
    ellipsis: Option<Glyph>,
    line_break: Option<Glyph>,
}

/// Where a line goes and how it is cut and aligned.
#[derive(Clone, Copy)]
pub(super) struct LineBox {
    pub origin: Point<Pixels>,
    pub width: f32,
    pub height: Pixels,
    pub align: Align,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Align {
    Left,
    Center,
    Right,
}

/// The tables in use: one per font and size, so the grid and its gutter.
#[derive(Default)]
struct Tables(Vec<Rc<GridText>>);

impl Global for Tables {}

impl GridText {
    pub fn get(size: Pixels, window: &Window, cx: &mut App) -> Rc<Self> {
        let family = crate::theme::mono_font();
        let tables = &mut cx.default_global::<Tables>().0;
        if let Some(table) = tables
            .iter()
            .find(|table| table.size == size && table.font.family == family.as_str())
        {
            return Rc::clone(table);
        }
        let table = Rc::new(Self::build(font(family), size, window));
        // A font or size change leaves tables that nothing uses any more.
        if tables.len() >= 4 {
            tables.clear();
        }
        tables.push(Rc::clone(&table));
        table
    }

    fn build(font: Font, size: Pixels, window: &Window) -> Self {
        let shape = |character: char| {
            let run = plain_run(character.len_utf8(), &font, Hsla::default());
            window
                .text_system()
                .shape_line(character.to_string().into(), size, &[run], None)
        };
        let reference = shape('0');
        let advance = f32::from(reference.width);
        let glyph = |character: char| {
            let line = shape(character);
            let same_width = (f32::from(line.width) - advance).abs() < 0.01;
            match line.runs.as_slice() {
                [run] if same_width && run.glyphs.len() == 1 && !run.glyphs[0].is_emoji => {
                    Some(Glyph {
                        font: run.font_id,
                        id: run.glyphs[0].id,
                    })
                }
                _ => None,
            }
        };
        let ascii = std::array::from_fn(|code| {
            let character = code as u8 as char;
            character.is_ascii_graphic().then(|| glyph(character))?
        });
        let (ellipsis, line_break) = (glyph(ELLIPSIS), glyph(LINE_BREAK));
        Self {
            advance,
            ascent: reference.ascent,
            descent: reference.descent,
            ascii,
            ellipsis,
            line_break,
            font,
            size,
        }
    }

    pub fn advance(&self) -> f32 {
        self.advance
    }

    /// Paints `text`, cut with an ellipsis when it does not fit. Bytes outside
    /// every span use `color`; spans are in order and do not overlap. Returns
    /// the left edge and width painted.
    pub fn paint(
        &self,
        text: &str,
        line: LineBox,
        color: Hsla,
        spans: &[(Range<usize>, Hsla)],
        window: &mut Window,
        cx: &mut App,
    ) -> (Pixels, f32) {
        if self.advance <= 0. || line.width <= 0. {
            return (line.origin.x, 0.);
        }
        let columns = (line.width / self.advance + 0.01) as usize;
        // One character past the edge decides whether the text is cut. Longer
        // values are never read beyond it.
        let limit = text
            .char_indices()
            .nth(columns + 1)
            .map_or(text.len(), |(index, _)| index);
        let visible = one_line(&text[..limit]);
        let count = visible.chars().count();
        let cut = count > columns || limit < text.len();
        let shown = if cut {
            columns.saturating_sub(1)
        } else {
            count
        };
        let known = visible
            .chars()
            .take(shown)
            .all(|character| self.knows(character))
            && (!cut || self.ellipsis.is_some());
        if !known {
            return self.paint_shaped(&visible, limit < text.len(), line, color, spans, window, cx);
        }

        let width = (shown + usize::from(cut)) as f32 * self.advance;
        let left = line.origin.x + px(line.align.offset(line.width, width));
        let baseline =
            line.origin.y + (line.height - self.ascent - self.descent) / 2. + self.ascent;
        let mut spans = spans.iter().peekable();
        for (column, (index, character)) in visible.char_indices().take(shown).enumerate() {
            while spans.next_if(|(range, _)| range.end <= index).is_some() {}
            let color = match spans.peek() {
                Some((range, span)) if range.start <= index => *span,
                _ => color,
            };
            if let Some(glyph) = self.glyph(character) {
                let origin = point(left + px(column as f32 * self.advance), baseline);
                let _ = window.paint_glyph(origin, glyph.font, glyph.id, self.size, color);
            }
        }
        if let Some(glyph) = self.ellipsis.filter(|_| cut) {
            let origin = point(left + px(shown as f32 * self.advance), baseline);
            let _ = window.paint_glyph(origin, glyph.font, glyph.id, self.size, color);
        }
        (left, width)
    }

    fn glyph(&self, character: char) -> Option<Glyph> {
        match character {
            LINE_BREAK => self.line_break,
            ELLIPSIS => self.ellipsis,
            _ => self.ascii.get(character as usize).copied().flatten(),
        }
    }

    /// Whether `character` can be painted here. Blanks need no glyph.
    fn knows(&self, character: char) -> bool {
        matches!(character, ' ' | '\t') || self.glyph(character).is_some()
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_shaped(
        &self,
        text: &str,
        more: bool,
        line: LineBox,
        color: Hsla,
        spans: &[(Range<usize>, Hsla)],
        window: &mut Window,
        cx: &mut App,
    ) -> (Pixels, f32) {
        let runs = |length: usize| {
            let mut runs = Vec::with_capacity(spans.len() * 2 + 1);
            let mut at = 0;
            for (range, span) in spans {
                let (start, end) = (range.start.min(length), range.end.min(length));
                if start > at {
                    runs.push(plain_run(start - at, &self.font, color));
                }
                if end > start {
                    runs.push(plain_run(end - start, &self.font, *span));
                }
                at = at.max(end);
            }
            if length > at {
                runs.push(plain_run(length - at, &self.font, color));
            }
            runs
        };
        let shape = |text: SharedString, runs: &[TextRun], window: &Window| {
            window.text_system().shape_line(text, self.size, runs, None)
        };
        let mut shaped = shape(text.to_owned().into(), &runs(text.len()), window);
        if more || f32::from(shaped.width) > line.width {
            let room = px((line.width - self.advance).max(0.));
            let end = shaped.index_for_x(room).unwrap_or(text.len());
            let mut cut_runs = runs(end);
            cut_runs.push(plain_run(ELLIPSIS.len_utf8(), &self.font, color));
            let cut = format!("{}{ELLIPSIS}", &text[..end]);
            shaped = shape(cut.into(), &cut_runs, window);
        }
        let width = f32::from(shaped.width);
        let left = line.origin.x + px(line.align.offset(line.width, width));
        let _ = shaped.paint(point(left, line.origin.y), line.height, window, cx);
        (left, width)
    }
}

impl Align {
    fn offset(self, room: f32, width: f32) -> f32 {
        match self {
            Self::Left => 0.,
            Self::Center => ((room - width) / 2.).max(0.),
            Self::Right => (room - width).max(0.),
        }
    }
}

fn plain_run(len: usize, font: &Font, color: Hsla) -> TextRun {
    TextRun {
        len,
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// Shows line breaks as `⏎` so a value stays on its row.
fn one_line(text: &str) -> Cow<'_, str> {
    if !text.contains(['\n', '\r']) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(text.replace("\r\n", "⏎").replace(['\n', '\r'], "⏎"))
}

#[cfg(test)]
mod tests {
    use super::one_line;

    #[test]
    fn line_breaks_keep_cells_on_one_line() {
        assert_eq!(one_line("plain"), "plain");
        assert_eq!(one_line("a\nb\nc"), "a⏎b⏎c");
        assert_eq!(one_line("a\r\nb\rc"), "a⏎b⏎c");
    }
}
