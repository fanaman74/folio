//! Lays out a Source as a PDF using genpdf.
//!
//! Markdown is parsed with pulldown-cmark into a small block tree, then each
//! block becomes a genpdf element. Text that fits the Windows-1252 character
//! set uses the PDF's built-in Helvetica and Courier (tiny files); anything
//! else embeds the bundled Liberation fonts so the characters still show.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context as _, Result};
use genpdf::elements::{self, Paragraph};
use genpdf::fonts::{FontData, FontFamily};
use genpdf::render::Area;
use genpdf::style::{Color, Style, StyledString};
use genpdf::{Alignment, Context, Element, Margins, Mm, Position, RenderResult, Size};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use crate::source::Source;

const SANS: [&[u8]; 4] = [
    include_bytes!("../fonts/LiberationSans-Regular.ttf"),
    include_bytes!("../fonts/LiberationSans-Bold.ttf"),
    include_bytes!("../fonts/LiberationSans-Italic.ttf"),
    include_bytes!("../fonts/LiberationSans-BoldItalic.ttf"),
];
const MONO: [&[u8]; 4] = [
    include_bytes!("../fonts/LiberationMono-Regular.ttf"),
    include_bytes!("../fonts/LiberationMono-Bold.ttf"),
    include_bytes!("../fonts/LiberationMono-Italic.ttf"),
    include_bytes!("../fonts/LiberationMono-BoldItalic.ttf"),
];

const MARGIN: f64 = 18.0;
const BODY_SIZE: u8 = 11;
const CODE_SIZE: u8 = 9;
const TEXT: Color = Color::Rgb(28, 28, 30);
const MUTED: Color = Color::Rgb(110, 110, 118);
const RULE: Color = Color::Rgb(200, 200, 206);
const LINK: Color = Color::Rgb(26, 86, 219);
const CODE_TEXT: Color = Color::Rgb(60, 60, 66);

// ---------------------------------------------------------------------------
// Block tree
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
struct Span {
    text: String,
    bold: bool,
    italic: bool,
    code: bool,
    link: bool,
}

enum Block {
    Heading(u8, Vec<Span>),
    Para(Vec<Span>),
    /// Lines of plain text shown exactly as written.
    Lines(Vec<String>),
    Code(String),
    List { start: Option<u64>, items: Vec<Vec<Block>> },
    Quote(Vec<Block>),
    Table(Vec<Vec<Vec<Span>>>),
    Image { path: Option<PathBuf>, alt: String },
    Rule,
}

enum Frame {
    Blocks(Vec<Block>),
    Quote(Vec<Block>),
    List { start: Option<u64>, items: Vec<Vec<Block>> },
    Item(Vec<Block>),
}

struct MdBuilder<'a> {
    base_dir: &'a Path,
    frames: Vec<Frame>,
    spans: Option<Vec<Span>>,
    heading: Option<u8>,
    bold: u32,
    italic: u32,
    link: u32,
    code: Option<String>,
    image: Option<(String, String)>,
    table: Option<Vec<Vec<Vec<Span>>>>,
}

impl<'a> MdBuilder<'a> {
    fn new(base_dir: &'a Path) -> Self {
        MdBuilder {
            base_dir,
            frames: vec![Frame::Blocks(Vec::new())],
            spans: None,
            heading: None,
            bold: 0,
            italic: 0,
            link: 0,
            code: None,
            image: None,
            table: None,
        }
    }

    fn push_block(&mut self, block: Block) {
        match self.frames.last_mut() {
            Some(Frame::Blocks(b)) | Some(Frame::Quote(b)) | Some(Frame::Item(b)) => b.push(block),
            Some(Frame::List { items, .. }) => items.push(vec![block]),
            None => {}
        }
    }

    /// Text in tight list items arrives without paragraph events; wrap it.
    fn flush_inline(&mut self) {
        if let Some(spans) = self.spans.take() {
            if spans.iter().any(|s| !s.text.trim().is_empty()) {
                self.push_block(Block::Para(spans));
            }
        }
    }

    fn span(&mut self, text: &str, code: bool) {
        let span = Span {
            text: text.to_string(),
            bold: self.bold > 0 || self.heading.is_some(),
            italic: self.italic > 0,
            code,
            link: self.link > 0,
        };
        self.spans.get_or_insert_with(Vec::new).push(span);
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => {
                if let Some(code) = self.code.as_mut() {
                    code.push_str(&t);
                } else if let Some((_, alt)) = self.image.as_mut() {
                    alt.push_str(&t);
                } else {
                    self.span(&t, false);
                }
            }
            Event::Code(t) => self.span(&t, true),
            Event::InlineMath(t) | Event::DisplayMath(t) => self.span(&t, true),
            Event::SoftBreak => self.span(" ", false),
            Event::HardBreak => self.span("\n", false),
            Event::InlineHtml(h) => {
                if h.trim_start().to_ascii_lowercase().starts_with("<br") {
                    self.span("\n", false);
                }
            }
            Event::Rule => {
                self.flush_inline();
                self.push_block(Block::Rule);
            }
            Event::TaskListMarker(done) => self.span(if done { "[x] " } else { "[ ] " }, false),
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => {
                self.flush_inline();
                self.spans = Some(Vec::new());
            }
            Tag::Heading { level, .. } => {
                self.flush_inline();
                self.heading = Some(level as u8);
                self.spans = Some(Vec::new());
            }
            Tag::BlockQuote(_) => {
                self.flush_inline();
                self.frames.push(Frame::Quote(Vec::new()));
            }
            Tag::CodeBlock(_kind @ (CodeBlockKind::Fenced(_) | CodeBlockKind::Indented)) => {
                self.flush_inline();
                self.code = Some(String::new());
            }
            Tag::List(start) => {
                self.flush_inline();
                self.frames.push(Frame::List { start, items: Vec::new() });
            }
            Tag::Item => self.frames.push(Frame::Item(Vec::new())),
            Tag::Table(_) => {
                self.flush_inline();
                self.table = Some(Vec::new());
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(t) = self.table.as_mut() {
                    t.push(Vec::new());
                }
            }
            Tag::TableCell => self.spans = Some(Vec::new()),
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Link { .. } => self.link += 1,
            Tag::Image { dest_url, .. } => self.image = Some((dest_url.to_string(), String::new())),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.flush_inline(),
            TagEnd::Heading(_) => {
                let spans = self.spans.take().unwrap_or_default();
                let level = self.heading.take().unwrap_or(1);
                if spans.iter().any(|s| !s.text.trim().is_empty()) {
                    self.push_block(Block::Heading(level, spans));
                }
            }
            TagEnd::BlockQuote(_) => {
                self.flush_inline();
                if let Some(Frame::Quote(blocks)) = self.frames.pop() {
                    self.push_block(Block::Quote(blocks));
                }
            }
            TagEnd::CodeBlock => {
                if let Some(code) = self.code.take() {
                    self.push_block(Block::Code(code));
                }
            }
            TagEnd::List(_) => {
                self.flush_inline();
                if let Some(Frame::List { start, items }) = self.frames.pop() {
                    self.push_block(Block::List { start, items });
                }
            }
            TagEnd::Item => {
                self.flush_inline();
                if let Some(Frame::Item(blocks)) = self.frames.pop() {
                    if let Some(Frame::List { items, .. }) = self.frames.last_mut() {
                        items.push(blocks);
                    }
                }
            }
            TagEnd::TableCell => {
                let spans = self.spans.take().unwrap_or_default();
                if let Some(row) = self.table.as_mut().and_then(|t| t.last_mut()) {
                    row.push(spans);
                }
            }
            TagEnd::Table => {
                if let Some(rows) = self.table.take() {
                    self.push_block(Block::Table(rows));
                }
            }
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Link => self.link = self.link.saturating_sub(1),
            TagEnd::Image => {
                if let Some((url, alt)) = self.image.take() {
                    // Images sit between paragraphs in the PDF.
                    let in_paragraph = self.spans.is_some();
                    self.flush_inline();
                    let path = local_image(self.base_dir, &url);
                    self.push_block(Block::Image { path, alt });
                    if in_paragraph {
                        self.spans = Some(Vec::new());
                    }
                }
            }
            _ => {}
        }
    }

    fn finish(mut self) -> Vec<Block> {
        self.flush_inline();
        while self.frames.len() > 1 {
            match self.frames.pop() {
                Some(Frame::Quote(b)) => self.push_block(Block::Quote(b)),
                Some(Frame::Item(b)) => self.push_block(Block::Quote(b)),
                Some(Frame::List { start, items }) => self.push_block(Block::List { start, items }),
                _ => {}
            }
        }
        match self.frames.pop() {
            Some(Frame::Blocks(b)) => b,
            _ => Vec::new(),
        }
    }
}

fn local_image(base_dir: &Path, url: &str) -> Option<PathBuf> {
    if url.contains("://") || url.starts_with("data:") {
        return None;
    }
    let decoded = url.replace("%20", " ");
    let path = if Path::new(&decoded).is_absolute() {
        PathBuf::from(&decoded)
    } else {
        base_dir.join(&decoded)
    };
    path.is_file().then_some(path)
}

fn parse_markdown(md: &str, base_dir: &Path) -> Vec<Block> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut builder = MdBuilder::new(base_dir);
    for event in Parser::new_ext(md, options) {
        builder.event(event);
    }
    builder.finish()
}

// ---------------------------------------------------------------------------
// Text measuring (genpdf drops words wider than the line, so long words such
// as URLs are split before layout)
// ---------------------------------------------------------------------------

struct Metrics {
    fonts: Vec<rusttype::Font<'static>>, // regular, bold, italic, bold italic, mono
}

impl Metrics {
    fn new() -> Self {
        let fonts = [SANS[0], SANS[1], SANS[2], SANS[3], MONO[0]]
            .iter()
            .map(|b| rusttype::Font::try_from_bytes(b).expect("bundled font"))
            .collect();
        Metrics { fonts }
    }

    fn font(&self, span: &Span) -> &rusttype::Font<'static> {
        if span.code {
            return &self.fonts[4];
        }
        &self.fonts[(span.bold as usize) | ((span.italic as usize) << 1)]
    }

    /// Width of `s` in millimetres at `size` points, measured the way genpdf
    /// measures it (advance widths scaled to the glyph height).
    fn width(&self, font: &rusttype::Font<'static>, s: &str, size: f64) -> f64 {
        let units = font.units_per_em() as f32;
        let v = font.v_metrics_unscaled();
        let scale = rusttype::Scale::uniform((v.ascent - v.descent) / units);
        let em: f32 = s
            .chars()
            .map(|c| font.glyph(c).scaled(scale).h_metrics().advance_width)
            .sum();
        em as f64 * size * 0.352_778
    }

    /// Splits words that would not fit on one line of `width` mm.
    fn fit(&self, span: &Span, size: f64, width: f64) -> String {
        let font = self.font(span);
        let limit = width * 0.9;
        let mut out = String::with_capacity(span.text.len());
        for (i, word) in span.text.split(' ').enumerate() {
            if i > 0 {
                out.push(' ');
            }
            if self.width(font, word, size) <= limit {
                out.push_str(word);
                continue;
            }
            let mut piece = String::new();
            for c in word.chars() {
                piece.push(c);
                if self.width(font, &piece, size) > limit {
                    piece.pop();
                    out.push_str(&piece);
                    out.push(' ');
                    piece.clear();
                    piece.push(c);
                }
            }
            out.push_str(&piece);
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Custom elements
// ---------------------------------------------------------------------------

/// A thin horizontal line.
struct HRule;

impl Element for HRule {
    fn render(&mut self, _: &Context, area: Area<'_>, _: Style) -> Result<RenderResult, genpdf::error::Error> {
        let height = Mm::from(7.0);
        let mut result = RenderResult::default();
        if area.size().height < height {
            result.has_more = true;
            return Ok(result);
        }
        let width = area.size().width;
        area.draw_line(
            vec![Position::new(0, 3.5), Position::new(width, 3.5)],
            Style::new().with_color(RULE),
        );
        result.size = Size::new(width, height);
        Ok(result)
    }
}

/// Draws a vertical bar to the left of its content (quotes and code).
struct LeftBar<E: Element> {
    inner: E,
    color: Color,
}

impl<E: Element> Element for LeftBar<E> {
    fn render(&mut self, ctx: &Context, area: Area<'_>, style: Style) -> Result<RenderResult, genpdf::error::Error> {
        let bar = area.clone();
        let mut inner_area = area;
        inner_area.add_margins(Margins::trbl(0, 0, 0, 5));
        let mut result = self.inner.render(ctx, inner_area, style)?;
        let h = result.size.height;
        if h > Mm::from(0.0) {
            for x in [0.5, 0.8, 1.1] {
                bar.draw_line(
                    vec![Position::new(x, 0), Position::new(x, h)],
                    Style::new().with_color(self.color),
                );
            }
        }
        result.size.width += Mm::from(5.0);
        Ok(result)
    }
}

/// genpdf draws images even when they run past the bottom of the page.
/// This wrapper moves the image to the next page when it doesn't fit.
struct PageImage {
    image: elements::Image,
    height: Mm,
}

impl Element for PageImage {
    fn render(&mut self, ctx: &Context, area: Area<'_>, style: Style) -> Result<RenderResult, genpdf::error::Error> {
        if area.size().height < self.height {
            return Ok(RenderResult { size: Size::new(0, 0), has_more: true });
        }
        self.image.render(ctx, area, style)
    }
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

struct Layout {
    metrics: Metrics,
    mono: Option<FontFamily<genpdf::fonts::Font>>,
    /// Tallest picture that fits on a page, in mm.
    max_image_h: f64,
}

impl Layout {
    fn style(&self, span: &Span, size: u8) -> Style {
        let mut style = Style::new().with_font_size(size).with_color(TEXT);
        if span.bold {
            style = style.bold();
        }
        if span.italic {
            style = style.italic();
        }
        if span.link {
            style = style.with_color(LINK);
        }
        if span.code {
            if let Some(mono) = self.mono {
                style = style.with_font_family(mono).with_color(CODE_TEXT);
            }
        }
        style
    }

    /// Turns spans into one or more paragraphs (one per hard line break).
    fn paragraphs(&self, spans: &[Span], size: u8, width: f64, extra: Option<Style>) -> elements::LinearLayout {
        let mut layout = elements::LinearLayout::vertical();
        let mut current = Paragraph::default();
        let mut empty = true;
        for span in spans {
            let mut parts = span.text.split('\n').peekable();
            while let Some(part) = parts.next() {
                if !part.is_empty() {
                    let piece = Span { text: part.to_string(), ..span.clone() };
                    let mut style = self.style(&piece, size);
                    if let Some(extra) = extra {
                        style.merge(extra);
                    }
                    let text = self.metrics.fit(&piece, size as f64, width);
                    current.push(StyledString::new(text, style));
                    empty = false;
                }
                if parts.peek().is_some() {
                    if empty {
                        current.push(StyledString::new(" ", Style::new().with_font_size(size)));
                    }
                    layout.push(std::mem::take(&mut current));
                    empty = true;
                }
            }
        }
        if !empty {
            layout.push(current);
        }
        layout
    }

    fn blocks(&self, blocks: &[Block], width: f64, tight: bool, out: &mut elements::LinearLayout) {
        let gap = if tight { 1.0 } else { 3.0 };
        for (i, block) in blocks.iter().enumerate() {
            match block {
                Block::Heading(level, spans) => {
                    let size = match level {
                        1 => 20,
                        2 => 16,
                        3 => 13,
                        _ => 11,
                    };
                    let top = if i == 0 { 0.0 } else { 4.0 };
                    let p = self.paragraphs(spans, size, width, None);
                    out.push(elements::PaddedElement::new(p, Margins::trbl(top, 0, 2.5, 0)));
                    if *level == 1 {
                        out.push(HRule);
                    }
                }
                Block::Para(spans) => {
                    let p = self.paragraphs(spans, BODY_SIZE, width, None);
                    out.push(elements::PaddedElement::new(p, Margins::trbl(0, 0, gap, 0)));
                }
                Block::Lines(lines) => {
                    let mut layout = elements::LinearLayout::vertical();
                    for line in lines {
                        let text = if line.trim().is_empty() { " ".to_string() } else { line.clone() };
                        let span = Span { text, ..Span::default() };
                        layout.push(self.paragraphs(&[span], BODY_SIZE, width, None));
                    }
                    out.push(layout);
                }
                Block::Code(code) => {
                    let inner = width - 5.0;
                    let mut layout = elements::LinearLayout::vertical();
                    for line in wrap_code(code, inner, CODE_SIZE) {
                        let span = Span { text: line, code: true, ..Span::default() };
                        let style = self.style(&span, CODE_SIZE);
                        layout.push(Paragraph::new(StyledString::new(span.text, style)));
                    }
                    out.push(elements::PaddedElement::new(
                        LeftBar { inner: layout, color: RULE },
                        Margins::trbl(0.5, 0, gap + 1.0, 0),
                    ));
                }
                Block::List { start, items } => {
                    let inner = width - 10.0;
                    let pad = Margins::trbl(0, 0, gap, 0);
                    match start {
                        Some(n) => {
                            let mut list = elements::OrderedList::with_start(*n as usize);
                            for item in items {
                                let mut layout = elements::LinearLayout::vertical();
                                self.blocks(item, inner, true, &mut layout);
                                list.push(layout);
                            }
                            out.push(elements::PaddedElement::new(list, pad));
                        }
                        None => {
                            let mut list = elements::UnorderedList::with_bullet("\u{2022}");
                            for item in items {
                                let mut layout = elements::LinearLayout::vertical();
                                self.blocks(item, inner, true, &mut layout);
                                list.push(layout);
                            }
                            out.push(elements::PaddedElement::new(list, pad));
                        }
                    }
                }
                Block::Quote(inner_blocks) => {
                    let mut layout = elements::LinearLayout::vertical();
                    self.blocks(inner_blocks, width - 5.0, true, &mut layout);
                    let styled = elements::StyledElement::new(layout, Style::new().with_color(MUTED).italic());
                    out.push(elements::PaddedElement::new(
                        LeftBar { inner: styled, color: RULE },
                        Margins::trbl(0, 0, gap, 0),
                    ));
                }
                Block::Table(rows) => {
                    if let Some(table) = self.table(rows, width) {
                        out.push(elements::PaddedElement::new(table, Margins::trbl(0, 0, gap + 1.0, 0)));
                    }
                }
                Block::Image { path, alt } => {
                    match path.as_ref().and_then(|p| image_element(p, width, self.max_image_h).ok()) {
                        Some(img) => out.push(elements::PaddedElement::new(img, Margins::trbl(1, 0, gap, 0))),
                        None => {
                            let label = if alt.is_empty() { "image".to_string() } else { alt.clone() };
                            let span = Span { text: format!("[{label}]"), italic: true, ..Span::default() };
                            let p = self.paragraphs(&[span], BODY_SIZE, width, Some(Style::new().with_color(MUTED)));
                            out.push(elements::PaddedElement::new(p, Margins::trbl(0, 0, gap, 0)));
                        }
                    }
                }
                Block::Rule => out.push(HRule),
            }
        }
    }

    fn table(&self, rows: &[Vec<Vec<Span>>], width: f64) -> Option<elements::TableLayout> {
        let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
        if cols == 0 {
            return None;
        }
        let size: u8 = match cols {
            0..=4 => 10,
            5..=7 => 9,
            8..=12 => 8,
            _ => 7,
        };
        // Column widths follow the length of their content, within limits.
        let weights: Vec<usize> = (0..cols)
            .map(|c| {
                let longest = rows
                    .iter()
                    .filter_map(|r| r.get(c))
                    .map(|spans| spans.iter().map(|s| s.text.chars().count()).sum::<usize>())
                    .max()
                    .unwrap_or(1);
                longest.clamp(4, 40)
            })
            .collect();
        let total: usize = weights.iter().sum();
        let mut table = elements::TableLayout::new(weights.clone());
        table.set_cell_decorator(elements::FrameCellDecorator::new(true, true, false));
        for (r, row) in rows.iter().enumerate() {
            let mut cells: Vec<Box<dyn Element>> = Vec::with_capacity(cols);
            for c in 0..cols {
                let cell_width = width * weights[c] as f64 / total as f64 - 2.5;
                let mut spans: Vec<Span> = row.get(c).cloned().unwrap_or_default();
                // Very long cells would not fit on a page; keep the start.
                let mut budget = 600usize;
                for s in spans.iter_mut() {
                    let n = s.text.chars().count();
                    if n > budget {
                        s.text = s.text.chars().take(budget).collect::<String>() + "…";
                        budget = 0;
                    } else {
                        budget -= n;
                    }
                    if r == 0 {
                        s.bold = true;
                    }
                }
                spans.retain(|s| !s.text.is_empty());
                if spans.is_empty() {
                    spans.push(Span { text: " ".into(), ..Span::default() });
                }
                let p = self.paragraphs(&spans, size, cell_width.max(4.0), None);
                cells.push(Box::new(elements::PaddedElement::new(p, Margins::trbl(1, 1.2, 1, 1.2))));
            }
            table.push_row(cells).ok()?;
        }
        Some(table)
    }
}

/// Hard-wraps code to the width available and keeps indentation by using
/// spaces as written.
fn wrap_code(code: &str, width_mm: f64, size: u8) -> Vec<String> {
    // Liberation Mono / Courier advance is 0.6 em.
    let char_mm = 0.6 * size as f64 * 0.352_778;
    let per_line = ((width_mm / char_mm).floor() as usize).max(10);
    let mut out = Vec::new();
    for line in code.trim_end_matches('\n').split('\n') {
        let line = line.trim_end_matches('\r').replace('\t', "    ");
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            out.push(" ".to_string());
            continue;
        }
        for chunk in chars.chunks(per_line) {
            out.push(chunk.iter().map(|&c| if c == ' ' { ' ' } else { c }).collect());
        }
    }
    out
}

/// Loads a picture, flattens transparency onto white, scales very large
/// pictures down, and sizes it to fit `max_w` x `max_h` millimetres.
fn image_element(path: &Path, max_w: f64, max_h: f64) -> Result<PageImage> {
    let img = image::open(path).with_context(|| format!("Could not read the picture {}", path.display()))?;
    use image::GenericImageView;
    let img = if img.width().max(img.height()) > 2400 {
        img.thumbnail(2400, 2400)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as f32 / 255.0;
        let mix = |c: u8| (c as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        rgb.put_pixel(x, y, image::Rgb([mix(p[0]), mix(p[1]), mix(p[2])]));
    }
    let (w, h) = (rgb.width() as f64, rgb.height() as f64);
    // Natural size at 96 dpi, shrunk to fit the page if needed.
    let natural_w = w * 25.4 / 96.0;
    let natural_h = h * 25.4 / 96.0;
    let scale = (max_w / natural_w).min(max_h / natural_h).min(1.0);
    let dpi = 96.0 / scale;
    let image = elements::Image::from_dynamic_image(image::DynamicImage::ImageRgb8(rgb))
        .map_err(|e| anyhow!("{e}"))?
        .with_alignment(Alignment::Center)
        .with_dpi(dpi);
    // Height on the page, plus a little room for rounding.
    let height = Mm::from(natural_h * scale + 0.5);
    Ok(PageImage { image, height })
}

// ---------------------------------------------------------------------------
// Fonts and document
// ---------------------------------------------------------------------------

fn family(data: [&[u8]; 4], builtin: Option<genpdf::fonts::Builtin>) -> Result<FontFamily<FontData>> {
    let load = |bytes: &[u8], style: printpdf::BuiltinFont| {
        FontData::new(bytes.to_vec(), builtin.map(|_| style)).map_err(|e| anyhow!("{e}"))
    };
    use printpdf::BuiltinFont as B;
    let mono = builtin == Some(genpdf::fonts::Builtin::Courier);
    let names = if mono {
        [B::Courier, B::CourierBold, B::CourierOblique, B::CourierBoldOblique]
    } else {
        [B::Helvetica, B::HelveticaBold, B::HelveticaOblique, B::HelveticaBoldOblique]
    };
    Ok(FontFamily {
        regular: load(data[0], names[0])?,
        bold: load(data[1], names[1])?,
        italic: load(data[2], names[2])?,
        bold_italic: load(data[3], names[3])?,
    })
}

/// True when every character can be written with the PDF built-in fonts.
fn fits_builtin(blocks: &[Block]) -> bool {
    let mut ok = true;
    visit_text(blocks, &mut |s| {
        if ok {
            let (_, _, unmappable) = encoding_rs::WINDOWS_1252.encode(s);
            ok = !unmappable && !s.chars().any(|c| ('\u{80}'..='\u{9f}').contains(&c));
        }
    });
    ok
}

fn uses_code(blocks: &[Block]) -> bool {
    blocks.iter().any(|b| match b {
        Block::Code(_) => true,
        Block::Heading(_, s) | Block::Para(s) => s.iter().any(|s| s.code),
        Block::List { items, .. } => items.iter().any(|i| uses_code(i)),
        Block::Quote(b) => uses_code(b),
        Block::Table(rows) => rows.iter().flatten().flatten().any(|s| s.code),
        _ => false,
    })
}

fn visit_text(blocks: &[Block], f: &mut dyn FnMut(&str)) {
    for b in blocks {
        match b {
            Block::Heading(_, s) | Block::Para(s) => s.iter().for_each(|s| f(&s.text)),
            Block::Lines(l) => l.iter().for_each(|s| f(s)),
            Block::Code(c) => f(c),
            Block::List { items, .. } => items.iter().for_each(|i| visit_text(i, f)),
            Block::Quote(b) => visit_text(b, f),
            Block::Table(rows) => rows.iter().flatten().flatten().for_each(|s| f(&s.text)),
            Block::Image { alt, .. } => f(alt),
            Block::Rule => {}
        }
    }
}

fn max_table_cols(blocks: &[Block]) -> usize {
    blocks
        .iter()
        .map(|b| match b {
            Block::Table(rows) => rows.iter().map(|r| r.len()).max().unwrap_or(0),
            Block::List { items, .. } => items.iter().map(|i| max_table_cols(i)).max().unwrap_or(0),
            Block::Quote(b) => max_table_cols(b),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

/// Removes control characters that fonts cannot draw.
fn clean(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\t' => Some(' '),
            // lopdf's Windows-1252 table has no entry for the no-break space.
            '\u{a0}' | '\u{2007}' | '\u{202f}' => Some(' '),
            '\n' => Some('\n'),
            c if c.is_control() => None,
            '\u{200b}' | '\u{feff}' | '\u{ad}' => None,
            c => Some(c),
        })
        .collect()
}

pub fn render(source: &Source, title: &str, base_dir: &Path, out: &Path) -> Result<()> {
    let blocks = match source {
        Source::Markdown(md) => parse_markdown(&clean(md), base_dir),
        Source::Plain(text) => vec![Block::Lines(clean(text).lines().map(str::to_string).collect())],
        Source::Code { text, .. } => vec![Block::Code(clean(text))],
        Source::Image(path) => {
            // A picture gets a page of its own, as large as fits.
            vec![Block::Image { path: Some(path.clone()), alt: String::new() }]
        }
    };

    let builtin = fits_builtin(&blocks);
    match write(&blocks, title, out, builtin) {
        // If a character slipped past the check, embed the fonts and retry.
        Err(e) if builtin => {
            if std::env::var_os("FOLIO_DEBUG").is_some() {
                eprintln!("built-in fonts failed, embedding fonts instead: {e:#}");
            }
            write(&blocks, title, out, false)
        }
        other => other,
    }
}

fn write(blocks: &[Block], title: &str, out: &Path, builtin: bool) -> Result<()> {
    use genpdf::fonts::Builtin;
    let sans = family(SANS, builtin.then_some(Builtin::Helvetica))?;
    let mut doc = genpdf::Document::new(sans);
    let mono = if uses_code(blocks) {
        Some(doc.add_font_family(family(MONO, builtin.then_some(Builtin::Courier))?))
    } else {
        None
    };

    let landscape = max_table_cols(blocks) > 7;
    let (page_w, page_h) = if landscape { (297.0, 210.0) } else { (210.0, 297.0) };
    doc.set_paper_size(Size::new(page_w, page_h));
    doc.set_title(title);
    doc.set_minimal_conformance();
    doc.set_line_spacing(1.3);
    doc.set_font_size(BODY_SIZE);

    let mut decorator = genpdf::SimplePageDecorator::new();
    decorator.set_margins(Margins::trbl(MARGIN - 6.0, MARGIN, MARGIN, MARGIN));
    decorator.set_header(|page| {
        let mut p = Paragraph::new(StyledString::new(
            format!("{page}"),
            Style::new().with_font_size(8).with_color(MUTED),
        ));
        p.set_alignment(Alignment::Right);
        elements::PaddedElement::new(p, Margins::trbl(0, 0, 3, 0))
    });
    doc.set_page_decorator(decorator);

    let width = page_w - 2.0 * MARGIN;
    // Page height minus margins, the page number line and a safety gap.
    let max_image_h = page_h - (MARGIN - 6.0) - MARGIN - 16.0;
    let layout = Layout { metrics: Metrics::new(), mono, max_image_h };
    let mut body = elements::LinearLayout::vertical();

    if let [Block::Image { path: Some(path), .. }] = blocks {
        let img = image_element(path, width, max_image_h)?;
        body.push(img);
    } else {
        layout.blocks(blocks, width, false, &mut body);
    }
    doc.push(body);
    doc.render_to_file(out).map_err(|e| anyhow!("Could not write the PDF: {e}"))?;
    compress(out);
    Ok(())
}

/// genpdf leaves page text and fonts uncompressed; compressing them makes
/// files several times smaller. If this fails, the uncompressed file stays.
fn compress(path: &Path) {
    if let Ok(mut doc) = lopdf::Document::load(path) {
        doc.compress();
        let tmp = path.with_extension("pdf.tmp");
        if doc.save(&tmp).is_ok() {
            if std::fs::rename(&tmp, path).is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }
}
