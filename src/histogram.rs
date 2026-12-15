use std::sync::Arc;

use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Theme};

use crate::decoder::HistogramData;

pub struct HistogramWidget {
    pub data: Arc<HistogramData>,
    pub bg: Color,
}

impl<Message> canvas::Program<Message> for HistogramWidget {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());

        // Subtle background & quarter-stop vertical guide lines
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), self.bg);

        let guide_color = Color::from_rgba(1.0, 1.0, 1.0, 0.06);
        for q in 1..4 {
            let x = bounds.width * (q as f32 / 4.0);
            let line = Path::line(Point::new(x, 0.0), Point::new(x, bounds.height));
            frame.stroke(
                &line,
                Stroke::default().with_color(guide_color).with_width(1.0),
            );
        }

        // Draw translucent filled R, G, B, and Luma curves
        draw_channel(
            &mut frame,
            bounds,
            &self.data.r,
            Color::from_rgba(0.92, 0.32, 0.32, 0.34),
            Color::from_rgba(0.96, 0.40, 0.40, 0.65),
        );
        draw_channel(
            &mut frame,
            bounds,
            &self.data.g,
            Color::from_rgba(0.32, 0.84, 0.45, 0.30),
            Color::from_rgba(0.40, 0.90, 0.52, 0.60),
        );
        draw_channel(
            &mut frame,
            bounds,
            &self.data.b,
            Color::from_rgba(0.34, 0.58, 0.96, 0.34),
            Color::from_rgba(0.45, 0.68, 1.00, 0.65),
        );
        draw_channel(
            &mut frame,
            bounds,
            &self.data.luma,
            Color::from_rgba(0.92, 0.92, 0.96, 0.22),
            Color::from_rgba(0.95, 0.95, 0.98, 0.72),
        );

        vec![frame.into_geometry()]
    }
}

fn draw_channel(
    frame: &mut Frame,
    bounds: Rectangle,
    bins: &[f32; 256],
    fill: Color,
    stroke: Color,
) {
    let w = bounds.width.max(1.0);
    let h = bounds.height.max(1.0);
    let pad_top = 4.0;
    let usable_h = (h - pad_top).max(1.0);

    let area = Path::new(|b| {
        b.move_to(Point::new(0.0, h));
        for (i, &v) in bins.iter().enumerate() {
            let x = (i as f32 / 255.0) * w;
            // Mild gamma lift on height so low-density shadow/highlight tails stay legible
            let y = h - v.powf(0.85) * usable_h;
            b.line_to(Point::new(x, y));
        }
        b.line_to(Point::new(w, h));
        b.close();
    });

    let outline = Path::new(|b| {
        for (i, &v) in bins.iter().enumerate() {
            let x = (i as f32 / 255.0) * w;
            let y = h - v.powf(0.85) * usable_h;
            if i == 0 {
                b.move_to(Point::new(x, y));
            } else {
                b.line_to(Point::new(x, y));
            }
        }
    });

    frame.fill(&area, fill);
    frame.stroke(&outline, Stroke::default().with_color(stroke).with_width(1.0));
}
