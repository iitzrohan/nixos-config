use std::rc::Rc;

use cosmic::{
    Element, Renderer, Theme,
    iced::{Background, Border, Color, Length, Point, Rectangle, Size, mouse},
    theme,
    widget::{self, canvas, svg},
};

// Shared macOS Sequoia / Vorssaint accent palette across all Aurora applets
pub const COL_SAPPHIRE: Color = Color::from_rgb(0.541, 0.706, 0.973); // #8AB4F8
pub const COL_SKY: Color = Color::from_rgb(0.490, 0.827, 0.988); // #7DD3FC
pub const COL_EMERALD: Color = Color::from_rgb(0.431, 0.906, 0.718); // #6EE7B7
pub const COL_VIOLET: Color = Color::from_rgb(0.769, 0.710, 0.992); // #C4B5FD
pub const COL_AMBER: Color = Color::from_rgb(0.988, 0.827, 0.302); // #FCD34D
pub const COL_ORANGE: Color = Color::from_rgb(0.984, 0.573, 0.235); // #FB923C
pub const COL_CORAL: Color = Color::from_rgb(0.973, 0.443, 0.443); // #F87171
pub const COL_MUTED: Color = Color::from_rgb(0.631, 0.631, 0.667); // #A1A1AA

// Crisp 16x16 Retina vector metric & control glyphs (tinted dynamically via theme::Svg::Custom)
pub const ICON_CPU: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M5.5 1a.75.75 0 0 1 .75.75V3h1.5V1.75a.75.75 0 0 1 1.5 0V3h.75A2 2 0 0 1 12 5v.75h1.25a.75.75 0 0 1 0 1.5H12v1.5h1.25a.75.75 0 0 1 0 1.5H12V11a2 2 0 0 1-2 2h-.75v1.25a.75.75 0 0 1-1.5 0V13h-1.5v1.25a.75.75 0 0 1-1.5 0V13H4a2 2 0 0 1-2-2v-.75H.75a.75.75 0 0 1 0-1.5H2v-1.5H.75a.75.75 0 0 1 0-1.5H2V5a2 2 0 0 1 2-2h.75V1.75A.75.75 0 0 1 5.5 1ZM4 4.5a.5.5 0 0 0-.5.5v6a.5.5 0 0 0 .5.5h6a.5.5 0 0 0 .5-.5V5a.5.5 0 0 0-.5-.5H4Zm1.5 1.5h3a.5.5 0 0 1 .5.5v3a.5.5 0 0 1-.5.5h-3a.5.5 0 0 1-.5-.5v-3a.5.5 0 0 1 .5-.5Z"/></svg>"##;

pub const ICON_TEMP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M8 1a2.5 2.5 0 0 0-2.5 2.5v5.36a3.75 3.75 0 1 0 5 0V3.5A2.5 2.5 0 0 0 8 1ZM7 3.5a1 1 0 1 1 2 0v6.05l.28.2a2.25 2.25 0 1 1-2.56 0l.28-.2V3.5Zm1 6.75a1.25 1.25 0 1 0 0 2.5 1.25 1.25 0 0 0 0-2.5Z"/></svg>"##;

pub const ICON_POWER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M9.35 1.15a.6.6 0 0 1 .53.68L9 6.5h3.4a.6.6 0 0 1 .48.96l-5.6 7.4a.6.6 0 0 1-1.07-.46L7.05 9.5H3.6a.6.6 0 0 1-.48-.96l5.6-7.4a.6.6 0 0 1 .63-.24Z"/></svg>"##;

pub const ICON_RAM: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M2.5 3.5A1.5 1.5 0 0 0 1 5v5a1.5 1.5 0 0 0 1.5 1.5h.75V13a.75.75 0 0 0 1.5 0v-1.5h1.5V13a.75.75 0 0 0 1.5 0v-1.5h1.5V13a.75.75 0 0 0 1.5 0v-1.5h1.5V13a.75.75 0 0 0 1.5 0v-1.5h.75A1.5 1.5 0 0 0 15 10V5a1.5 1.5 0 0 0-1.5-1.5h-11ZM2.5 5h11v5h-11V5Zm1.75 1.25a.75.75 0 0 0-.75.75v1a.75.75 0 0 0 .75.75h1.5A.75.75 0 0 0 6.5 8V7a.75.75 0 0 0-.75-.75h-1.5Zm4 0a.75.75 0 0 0-.75.75v1a.75.75 0 0 0 .75.75h3.5a.75.75 0 0 0 .75-.75V7a.75.75 0 0 0-.75-.75h-3.5Z"/></svg>"##;

pub const ICON_FAN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M8 6.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Zm-.6-5.3C5.3 1.5 4.2 3.4 5.2 5.2c.4.7 1.1 1 1.7 1.1.3-.3.7-.5 1.1-.5 1.8-.3 3-2 2.4-3.6C9.9 1.2 8.7.9 7.4 1.2Zm7.4 6.2c-.3-2.1-2.2-3.2-4-2.2-.7.4-1 1.1-1.1 1.7.3.3.5.7.5 1.1.3 1.8 2 3 3.6 2.4 1-.5 1.3-1.7 1-3Zm-6.2 7.4c2.1-.3 3.2-2.2 2.2-4-.4-.7-1.1-1-1.7-1.1-.3.3-.7.5-1.1.5-1.8.3-3 2-2.4 3.6.5 1 1.7 1.3 3 1Zm-7.4-6.2c.3 2.1 2.2 3.2 4 2.2.7-.4 1-1.1 1.1-1.7-.3-.3-.5-.7-.5-1.1-.3-1.8-2-3-3.6-2.4-1 .5-1.3 1.7-1 3Z"/></svg>"##;

pub const ICON_DISK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M3 2.5A1.5 1.5 0 0 1 4.5 1h7A1.5 1.5 0 0 1 13 2.5v11a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 3 13.5v-11Zm1.5 0v11h7v-11h-7ZM8 4.25a2.75 2.75 0 1 0 0 5.5 2.75 2.75 0 0 0 0-5.5ZM8 6a1 1 0 1 0 0 2 1 1 0 0 0 0-2Zm-2 5.25a.75.75 0 0 1 .75-.75h2.5a.75.75 0 0 1 0 1.5h-2.5a.75.75 0 0 1-.75-.75Z"/></svg>"##;

pub const ICON_SUN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M8 1a.75.75 0 0 1 .75.75v1.5a.75.75 0 0 1-1.5 0v-1.5A.75.75 0 0 1 8 1Zm0 11a.75.75 0 0 1 .75.75v1.5a.75.75 0 0 1-1.5 0v-1.5A.75.75 0 0 1 8 12ZM1 8a.75.75 0 0 1 .75-.75h1.5a.75.75 0 0 1 0 1.5h-1.5A.75.75 0 0 1 1 8Zm11 0a.75.75 0 0 1 .75-.75h1.5a.75.75 0 0 1 0 1.5h-1.5A.75.75 0 0 1 12 8ZM3.05 3.05a.75.75 0 0 1 1.06 0l1.06 1.06a.75.75 0 1 1-1.06 1.06L3.05 4.11a.75.75 0 0 1 0-1.06Zm7.78 7.78a.75.75 0 0 1 1.06 0l1.06 1.06a.75.75 0 0 1-1.06 1.06l-1.06-1.06a.75.75 0 0 1 0-1.06Zm2.12-7.78a.75.75 0 0 1 0 1.06l-1.06 1.06a.75.75 0 1 1-1.06-1.06l1.06-1.06a.75.75 0 0 1 1.06 0Zm-7.78 7.78a.75.75 0 0 1 0 1.06l-1.06 1.06a.75.75 0 1 1-1.06-1.06l1.06-1.06a.75.75 0 0 1 1.06 0ZM8 4.75a3.25 3.25 0 1 0 0 6.5 3.25 3.25 0 0 0 0-6.5Z"/></svg>"##;

pub const ICON_TRUETONE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13ZM8 3a5 5 0 0 1 0 10V3Z"/></svg>"##;

pub const ICON_NIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M6.8 1.6a.65.65 0 0 1 .48.87A5.25 5.25 0 0 0 13.53 8.7a.65.65 0 0 1 .87.48A6.5 6.5 0 1 1 6.8 1.6Z"/></svg>"##;

pub const ICON_REFRESH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M8 2.25A5.75 5.75 0 1 0 13.6 9.3a.75.75 0 1 1 1.46.34A7.25 7.25 0 1 1 8 0.75c1.82 0 3.48.67 4.75 1.78V1.5a.75.75 0 0 1 1.5 0v3.25a.75.75 0 0 1-.75.75H10.25a.75.75 0 0 1 0-1.5h1.56A5.73 5.73 0 0 0 8 2.25Z"/></svg>"##;

pub const ICON_BATTERY: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M2.5 4A1.5 1.5 0 0 0 1 5.5v5A1.5 1.5 0 0 0 2.5 12h9a1.5 1.5 0 0 0 1.5-1.5V9.75h.75a.75.75 0 0 0 .75-.75V7a.75.75 0 0 0-.75-.75H13V5.5A1.5 1.5 0 0 0 11.5 4h-9Zm0 1.5h9v5h-9v-5ZM3.75 6.5h5.5v3h-5.5v-3Z"/></svg>"##;

pub const ICON_LID: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M3 3a1.5 1.5 0 0 0-1.5 1.5v6A1.5 1.5 0 0 0 3 12h10a1.5 1.5 0 0 0 1.5-1.5v-6A1.5 1.5 0 0 0 13 3H3Zm0 1.5h10v6H3v-6ZM.75 13a.75.75 0 0 0 0 1.5h14.5a.75.75 0 0 0 0-1.5H.75Z"/></svg>"##;

pub const ICON_MESH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="3.5" cy="3.5" r="1.6" fill="#fff"/><circle cx="8" cy="3.5" r="1.6" fill="#fff" opacity=".45"/><circle cx="12.5" cy="3.5" r="1.6" fill="#fff"/><circle cx="3.5" cy="8" r="1.6" fill="#fff" opacity=".45"/><circle cx="8" cy="8" r="1.6" fill="#fff"/><circle cx="12.5" cy="8" r="1.6" fill="#fff" opacity=".45"/><circle cx="3.5" cy="12.5" r="1.6" fill="#fff"/><circle cx="8" cy="12.5" r="1.6" fill="#fff" opacity=".45"/><circle cx="12.5" cy="12.5" r="1.6" fill="#fff"/></svg>"##;

pub const ICON_CAST: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M2.5 2.5A1.5 1.5 0 0 0 1 4v6.5A1.5 1.5 0 0 0 2.5 12h2.2l1-1.5H2.5V4h11v6.5h-3.2l1 1.5h2.2a1.5 1.5 0 0 0 1.5-1.5V4a1.5 1.5 0 0 0-1.5-1.5h-11ZM8 9.2 4.8 14h6.4L8 9.2Z"/></svg>"##;

pub const ICON_CURSOR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M3.2 1.6a.65.65 0 0 1 .95-.12l8.9 7.5a.65.65 0 0 1-.33 1.14l-3.66.52-1.88 3.24a.65.65 0 0 1-1.2-.2L3.2 1.6Z"/></svg>"##;

pub const ICON_REMOTE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M2.5 2A1.5 1.5 0 0 0 1 3.5v7A1.5 1.5 0 0 0 2.5 12h4.75v1.5h-2a.75.75 0 0 0 0 1.5h5.5a.75.75 0 0 0 0-1.5h-2V12h4.75A1.5 1.5 0 0 0 15 10.5v-7A1.5 1.5 0 0 0 13.5 2h-11Zm0 1.5h11v7h-11v-7Zm4.2 1.7a.65.65 0 0 0-.92.92L6.66 7l-.88.88a.65.65 0 0 0 .92.92l1.34-1.34a.65.65 0 0 0 0-.92L6.7 5.2Zm2.6 0a.65.65 0 0 1 .92.92L9.34 7l.88.88a.65.65 0 0 1-.92.92L7.96 7.46a.65.65 0 0 1 0-.92L9.3 5.2Z"/></svg>"##;

pub const ICON_CLIPBOARD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M5.5 1.5A1.5 1.5 0 0 1 7 0h2a1.5 1.5 0 0 1 1.5 1.5H12A1.5 1.5 0 0 1 13.5 3v11A1.5 1.5 0 0 1 12 15.5H4A1.5 1.5 0 0 1 2.5 14V3A1.5 1.5 0 0 1 4 1.5h1.5ZM6.5 2h3v1h-3V2ZM4 3v11h8V3h-1.5v.75a.75.75 0 0 1-.75.75h-3.5a.75.75 0 0 1-.75-.75V3H4Zm1.5 4a.75.75 0 0 1 .75-.75h3.5a.75.75 0 0 1 0 1.5h-3.5A.75.75 0 0 1 5.5 7Zm0 3a.75.75 0 0 1 .75-.75h3.5a.75.75 0 0 1 0 1.5h-3.5A.75.75 0 0 1 5.5 10Z"/></svg>"##;

pub const ICON_PIN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M9.8 1.5a.75.75 0 0 1 1.06 0l3.64 3.64a.75.75 0 0 1-.16 1.18l-2.6 1.55-.64 2.56a.75.75 0 0 1-1.26.35L7.6 8.54l-4.3 4.3a.75.75 0 1 1-1.06-1.06l4.3-4.3L4.3 5.24a.75.75 0 0 1 .35-1.26l2.56-.64 1.55-2.6a.75.75 0 0 1 1.04-.24Z"/></svg>"##;

pub const ICON_CLOSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M4.22 4.22a.75.75 0 0 1 1.06 0L8 6.94l2.72-2.72a.75.75 0 1 1 1.06 1.06L9.06 8l2.72 2.72a.75.75 0 1 1-1.06 1.06L8 9.06l-2.72 2.72a.75.75 0 0 1-1.06-1.06L6.94 8 4.22 5.28a.75.75 0 0 1 0-1.06Z"/></svg>"##;

pub fn tinted_icon<'a, M: 'a>(bytes: &'static [u8], size: f32, color: Color) -> Element<'a, M> {
    widget::svg(svg::Handle::from_memory(bytes))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .class(theme::Svg::Custom(Rc::new(move |_| svg::Style {
            color: Some(color),
        })))
        .into()
}

/// Theme- and density-aware frosted glass section card matching COSMIC's native theme system
/// across Dark/Light modes and Compact/Standard/Spacious densities.
pub fn frosted_card<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    widget::container(content)
        .padding([7, 10])
        .width(Length::Fill)
        .class(theme::Container::Custom(Box::new(|t| {
            let c = t.cosmic();
            let mut bg = Color::from(c.background(t.transparent).component.base);
            bg.a = if c.is_dark { 0.32 } else { 0.48 };
            let mut border_col = Color::from(c.background(t.transparent).divider);
            border_col.a = if c.is_dark { 0.30 } else { 0.22 };
            widget::container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    radius: c.corner_radii.radius_s.into(),
                    width: 1.0,
                    color: border_col,
                },
                ..Default::default()
            }
        })))
        .into()
}

/// GPU-rendered smooth area line chart for both the top-bar mini sparkline and popover telemetry cards.
#[derive(Debug, Clone)]
pub struct AreaChart {
    pub samples: Vec<f32>,
    pub max_val: f32,
    pub color: Color,
    pub show_grid: bool,
    pub stroke_width: f32,
}

impl AreaChart {
    pub fn mini(samples: Vec<f32>, max_val: f32, color: Color) -> Self {
        Self {
            samples,
            max_val,
            color,
            show_grid: false,
            stroke_width: 1.5,
        }
    }

    pub fn card(samples: Vec<f32>, max_val: f32, color: Color) -> Self {
        Self {
            samples,
            max_val,
            color,
            show_grid: true,
            stroke_width: 1.75,
        }
    }
}

impl<M> canvas::Program<M, Theme, Renderer> for AreaChart {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 2.0 || h <= 2.0 {
            return vec![frame.into_geometry()];
        }

        // Subtle chart surface & hairline guides for popover cards
        if self.show_grid {
            let bg = canvas::Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), 6.0.into());
            frame.fill(&bg, Color::from_rgba(1.0, 1.0, 1.0, 0.035));

            let guide = Color::from_rgba(1.0, 1.0, 1.0, 0.065);
            for frac in [0.25_f32, 0.5, 0.75] {
                let y = h * frac;
                let line = canvas::Path::line(Point::new(4.0, y), Point::new(w - 4.0, y));
                frame.stroke(&line, canvas::Stroke::default().with_color(guide).with_width(1.0));
            }
        } else {
            // Subtle baseline for top-bar mini sparkline
            let base = canvas::Path::line(Point::new(0.0, h - 1.0), Point::new(w, h - 1.0));
            frame.stroke(
                &base,
                canvas::Stroke::default()
                    .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.10))
                    .with_width(1.0),
            );
        }

        if self.samples.is_empty() {
            return vec![frame.into_geometry()];
        }

        let pad_x = if self.show_grid { 4.0 } else { 1.0 };
        let pad_y = if self.show_grid { 4.0 } else { 2.0 };
        let inner_w = (w - pad_x * 2.0).max(1.0);
        let inner_h = (h - pad_y * 2.0).max(1.0);
        let scale = self.max_val.max(1.0);
        let n = self.samples.len();

        let points: Vec<Point> = if n == 1 {
            let y = h - pad_y - (self.samples[0] / scale).clamp(0.0, 1.0) * inner_h;
            vec![Point::new(pad_x, y), Point::new(w - pad_x, y)]
        } else {
            self.samples
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    let x = pad_x + (i as f32 / (n - 1) as f32) * inner_w;
                    let norm = (v / scale).clamp(0.0, 1.0);
                    // Keep a subtle 1px floor visibility when >0
                    let y = h - pad_y - norm * inner_h;
                    Point::new(x, y)
                })
                .collect()
        };

        // Translucent area fill underneath the curve
        let mut area = canvas::path::Builder::new();
        let bottom_y = h - pad_y + 1.0;
        area.move_to(Point::new(points[0].x, bottom_y));
        for pt in &points {
            area.line_to(*pt);
        }
        area.line_to(Point::new(points[points.len() - 1].x, bottom_y));
        area.close();

        let fill_color = Color {
            a: if self.show_grid { 0.22 } else { 0.26 },
            ..self.color
        };
        frame.fill(&area.build(), fill_color);

        // Crisp foreground stroke line
        let mut line = canvas::path::Builder::new();
        line.move_to(points[0]);
        for pt in &points[1..] {
            line.line_to(*pt);
        }
        frame.stroke(
            &line.build(),
            canvas::Stroke::default()
                .with_color(self.color)
                .with_width(self.stroke_width)
                .with_line_cap(canvas::LineCap::Round)
                .with_line_join(canvas::LineJoin::Round),
        );

        // Soft glowing live tip dot on popover cards
        if self.show_grid
            && let Some(&last) = points.last()
        {
            let halo = canvas::Path::circle(last, 4.0);
            frame.fill(&halo, Color { a: 0.28, ..self.color });
            let dot = canvas::Path::circle(last, 2.2);
            frame.fill(&dot, self.color);
        }

        vec![frame.into_geometry()]
    }
}

/// Crisp GPU-rendered rounded fill bar (used for top-bar RAM micro-bar & popover storage bar).
#[derive(Debug, Clone, Copy)]
pub struct FillBar {
    pub fraction: f32,
    pub color: Color,
}

impl<M> canvas::Program<M, Theme, Renderer> for FillBar {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 2.0 || h <= 1.0 {
            return vec![frame.into_geometry()];
        }

        let r = (h / 2.0).min(4.0);
        let track = canvas::Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into());
        frame.fill(&track, Color::from_rgba(1.0, 1.0, 1.0, 0.14));

        let fill_w = (w * self.fraction.clamp(0.0, 1.0)).max(if self.fraction > 0.01 { h } else { 0.0 });
        if fill_w > 0.5 {
            let fill = canvas::Path::rounded_rectangle(Point::ORIGIN, Size::new(fill_w, h), r.into());
            frame.fill(&fill, self.color);
        }

        vec![frame.into_geometry()]
    }
}

pub fn area_chart<'a, M: 'a>(chart: AreaChart, width: Length, height: f32) -> Element<'a, M> {
    canvas::Canvas::new(chart)
        .width(width)
        .height(Length::Fixed(height))
        .into()
}

pub fn fill_bar<'a, M: 'a>(fraction: f32, color: Color, width: Length, height: f32) -> Element<'a, M> {
    canvas::Canvas::new(FillBar { fraction, color })
        .width(width)
        .height(Length::Fixed(height))
        .into()
}
