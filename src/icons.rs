use std::time::{Duration, Instant};

use iced::mouse;
use iced::widget::canvas::{self, Action, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Sidebar,
    Grid,
    Import,
    CompareTwoUp,
    Loupe,
    FocusPeaking,
    Clipping,
    SplitWipe,
    BaselineCompare,
    Immersion,
    Fullscreen,
    Filmstrip,
    Inspector,
    Settings,
    FlagPick,
    FlagReject,
    EditedBadge,
}

struct VectorIcon {
    kind: IconKind,
    color: Color,
}

impl<Message> canvas::Program<Message> for VectorIcon {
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
        let s = bounds.width.min(bounds.height);
        // 18x18 pixel-aligned coordinate space (x.5 lands dead-center on single pixels)
        let p = |x: f32, y: f32| Point::new(x / 18.0 * s, y / 18.0 * s);
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(1.25)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        let rrect = |frame: &mut Frame, x: f32, y: f32, rw: f32, rh: f32, rad: f32, st: Stroke| {
            frame.stroke(
                &Path::rounded_rectangle(
                    p(x, y),
                    Size::new(rw / 18.0 * s, rh / 18.0 * s),
                    (rad / 18.0 * s).into(),
                ),
                st,
            );
        };

        match self.kind {
            IconKind::Sidebar => {
                rrect(&mut frame, 2.5, 3.5, 13.0, 11.0, 2.0, stroke);
                frame.stroke(&Path::line(p(6.5, 3.5), p(6.5, 14.5)), stroke);
            }
            IconKind::Grid => {
                rrect(&mut frame, 2.5, 2.5, 5.0, 5.0, 1.2, stroke);
                rrect(&mut frame, 10.5, 2.5, 5.0, 5.0, 1.2, stroke);
                rrect(&mut frame, 2.5, 10.5, 5.0, 5.0, 1.2, stroke);
                rrect(&mut frame, 10.5, 10.5, 5.0, 5.0, 1.2, stroke);
            }
            IconKind::Import => {
                frame.stroke(&Path::line(p(9.0, 2.5), p(9.0, 11.0)), stroke);
                let arrow = Path::new(|b| {
                    b.move_to(p(6.0, 8.2));
                    b.line_to(p(9.0, 11.2));
                    b.line_to(p(12.0, 8.2));
                });
                frame.stroke(&arrow, stroke);
                let tray = Path::new(|b| {
                    b.move_to(p(3.5, 11.5));
                    b.line_to(p(3.5, 14.5));
                    b.line_to(p(14.5, 14.5));
                    b.line_to(p(14.5, 11.5));
                });
                frame.stroke(&tray, stroke);
            }
            IconKind::CompareTwoUp => {
                rrect(&mut frame, 2.5, 3.5, 5.5, 11.0, 1.5, stroke);
                rrect(&mut frame, 10.0, 3.5, 5.5, 11.0, 1.5, stroke);
            }
            IconKind::Loupe => {
                frame.stroke(&Path::circle(p(7.8, 7.8), 4.8 / 18.0 * s), stroke);
                frame.stroke(&Path::line(p(11.4, 11.4), p(15.2, 15.2)), stroke);
            }
            IconKind::FocusPeaking => {
                let corners = [
                    (p(2.5, 6.0), p(2.5, 2.5), p(6.0, 2.5)),
                    (p(12.0, 2.5), p(15.5, 2.5), p(15.5, 6.0)),
                    (p(2.5, 12.0), p(2.5, 15.5), p(6.0, 15.5)),
                    (p(12.0, 15.5), p(15.5, 15.5), p(15.5, 12.0)),
                ];
                for (a, b, c) in corners {
                    let path = Path::new(|pb| {
                        pb.move_to(a);
                        pb.line_to(b);
                        pb.line_to(c);
                    });
                    frame.stroke(&path, stroke);
                }
                let diamond = Path::new(|pb| {
                    pb.move_to(p(9.0, 5.8));
                    pb.line_to(p(12.2, 9.0));
                    pb.line_to(p(9.0, 12.2));
                    pb.line_to(p(5.8, 9.0));
                    pb.close();
                });
                frame.stroke(&diamond, stroke);
            }
            IconKind::Clipping => {
                // Clean contrast half-moon circle
                frame.stroke(&Path::circle(p(9.0, 9.0), 6.0 / 18.0 * s), stroke);
                let half = Path::new(|pb| {
                    pb.move_to(p(9.0, 3.0));
                    pb.arc(canvas::path::Arc {
                        center: p(9.0, 9.0),
                        radius: 6.0 / 18.0 * s,
                        start_angle: iced::Radians(-std::f32::consts::FRAC_PI_2),
                        end_angle: iced::Radians(std::f32::consts::FRAC_PI_2),
                    });
                    pb.close();
                });
                frame.fill(&half, Color { a: 0.85, ..self.color });
            }
            IconKind::SplitWipe => {
                rrect(&mut frame, 2.5, 4.0, 13.0, 10.0, 1.8, stroke);
                frame.stroke(&Path::line(p(9.0, 2.0), p(9.0, 16.0)), stroke);
                frame.stroke(&Path::line(p(4.8, 9.0), p(6.8, 9.0)), stroke);
                frame.stroke(&Path::line(p(11.2, 9.0), p(13.2, 9.0)), stroke);
            }
            IconKind::BaselineCompare => {
                rrect(&mut frame, 2.5, 3.0, 8.5, 8.5, 1.6, stroke);
                let back = Path::new(|pb| {
                    pb.move_to(p(11.5, 6.5));
                    pb.line_to(p(15.5, 6.5));
                    pb.line_to(p(15.5, 15.0));
                    pb.line_to(p(7.0, 15.0));
                    pb.line_to(p(7.0, 11.8));
                });
                frame.stroke(&back, stroke);
            }
            IconKind::Immersion => {
                let corners = [
                    (p(2.5, 6.5), p(2.5, 2.5), p(6.5, 2.5)),
                    (p(11.5, 2.5), p(15.5, 2.5), p(15.5, 6.5)),
                    (p(2.5, 11.5), p(2.5, 15.5), p(6.5, 15.5)),
                    (p(11.5, 15.5), p(15.5, 15.5), p(15.5, 11.5)),
                ];
                for (a, b, c) in corners {
                    let path = Path::new(|pb| {
                        pb.move_to(a);
                        pb.line_to(b);
                        pb.line_to(c);
                    });
                    frame.stroke(&path, stroke);
                }
            }
            IconKind::Fullscreen => {
                // Outward diagonal arrows in opposing corners (classic fullscreen icon)
                let arrows = [
                    // Top-left arrow
                    (p(3.0, 7.0), p(3.0, 3.0), p(7.0, 3.0), p(7.2, 7.2)),
                    // Top-right arrow
                    (p(11.0, 3.0), p(15.0, 3.0), p(15.0, 7.0), p(10.8, 7.2)),
                    // Bottom-left arrow
                    (p(3.0, 11.0), p(3.0, 15.0), p(7.0, 15.0), p(7.2, 10.8)),
                    // Bottom-right arrow
                    (p(11.0, 15.0), p(15.0, 15.0), p(15.0, 11.0), p(10.8, 10.8)),
                ];
                for (a, corner, b, tail) in arrows {
                    let head = Path::new(|pb| {
                        pb.move_to(a);
                        pb.line_to(corner);
                        pb.line_to(b);
                    });
                    frame.stroke(&head, stroke);
                    frame.stroke(&Path::line(tail, corner), stroke);
                }
            }
            IconKind::Filmstrip => {
                rrect(&mut frame, 2.5, 3.5, 13.0, 11.0, 2.0, stroke);
                frame.stroke(&Path::line(p(2.5, 10.8), p(15.5, 10.8)), stroke);
                frame.stroke(&Path::line(p(6.8, 10.8), p(6.8, 14.5)), stroke);
                frame.stroke(&Path::line(p(11.2, 10.8), p(11.2, 14.5)), stroke);
            }
            IconKind::Inspector => {
                rrect(&mut frame, 2.5, 3.5, 13.0, 11.0, 2.0, stroke);
                frame.stroke(&Path::line(p(11.5, 3.5), p(11.5, 14.5)), stroke);
            }
            IconKind::Settings => {
                frame.stroke(&Path::line(p(2.5, 4.5), p(15.5, 4.5)), stroke);
                frame.stroke(&Path::line(p(2.5, 9.0), p(15.5, 9.0)), stroke);
                frame.stroke(&Path::line(p(2.5, 13.5), p(15.5, 13.5)), stroke);
                frame.fill(&Path::circle(p(6.2, 4.5), 1.7 / 18.0 * s), self.color);
                frame.fill(&Path::circle(p(11.8, 9.0), 1.7 / 18.0 * s), self.color);
                frame.fill(&Path::circle(p(7.5, 13.5), 1.7 / 18.0 * s), self.color);
            }
            IconKind::FlagPick => {
                // Classic Lightroom-style filled Pick flag
                frame.stroke(&Path::line(p(4.5, 2.5), p(4.5, 15.5)), stroke);
                let flag = Path::new(|pb| {
                    pb.move_to(p(4.5, 3.0));
                    pb.line_to(p(14.5, 3.0));
                    pb.line_to(p(12.2, 6.8));
                    pb.line_to(p(14.5, 10.5));
                    pb.line_to(p(4.5, 10.5));
                    pb.close();
                });
                frame.fill(&flag, self.color);
                frame.stroke(&flag, stroke);
            }
            IconKind::FlagReject => {
                // Classic Reject flag with crisp X mark inside
                frame.stroke(&Path::line(p(4.0, 2.5), p(4.0, 15.5)), stroke);
                let flag = Path::new(|pb| {
                    pb.move_to(p(4.0, 3.0));
                    pb.line_to(p(14.5, 3.0));
                    pb.line_to(p(14.5, 10.8));
                    pb.line_to(p(4.0, 10.8));
                    pb.close();
                });
                frame.fill(&flag, Color { a: 0.16, ..self.color });
                frame.stroke(&flag, stroke);
                // Crisp X inside the reject flag
                frame.stroke(&Path::line(p(7.3, 5.2), p(11.2, 8.6)), stroke);
                frame.stroke(&Path::line(p(11.2, 5.2), p(7.3, 8.6)), stroke);
            }
            IconKind::EditedBadge => {
                // Crisp +/- exposure/edit badge circle
                frame.stroke(&Path::circle(p(9.0, 9.0), 6.2 / 18.0 * s), stroke);
                frame.stroke(&Path::line(p(5.5, 12.5), p(12.5, 5.5)), stroke);
                frame.stroke(&Path::line(p(6.2, 7.2), p(8.6, 7.2)), stroke);
                frame.stroke(&Path::line(p(7.4, 6.0), p(7.4, 8.4)), stroke);
                frame.stroke(&Path::line(p(9.6, 11.4), p(12.0, 11.4)), stroke);
            }
        }

        vec![frame.into_geometry()]
    }
}

pub fn toolbar_icon<'a, Message: 'a>(kind: IconKind, color: Color, size: f32) -> Element<'a, Message> {
    iced::widget::canvas(VectorIcon { kind, color })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

#[derive(Debug, Clone, Copy)]
pub enum ToneCurveEvent {
    SetPoint(usize, f32), // 0 = Shadows, 1 = Midtones, 2 = Highlights
    Reset,
}

#[derive(Debug, Default)]
struct ToneCurveState {
    dragging: Option<usize>,
    hovered: Option<usize>,
    last_click: Option<Instant>,
}

struct ToneCurveGraph {
    shadows: f32,
    midtones: f32,
    highlights: f32,
    accent: Color,
    grid_color: Color,
    bg_color: Color,
}

impl ToneCurveGraph {
    const PAD: f32 = 8.0;
    const CONTROL_X: [f32; 3] = [0.25, 0.50, 0.75];

    fn eval(&self, x: f32) -> f32 {
        let v = x.clamp(0.0, 1.0);
        let w_s = ((v * 2.0).clamp(0.0, 1.0) * std::f32::consts::PI).sin();
        let w_m = (v * std::f32::consts::PI).sin();
        let w_h = (((v - 0.5) * 2.0).clamp(0.0, 1.0) * std::f32::consts::PI).sin();
        (v + self.shadows * 0.35 * w_s + self.midtones * 0.35 * w_m + self.highlights * 0.35 * w_h)
            .clamp(0.0, 1.0)
    }

    fn nearest_point(&self, pos: Point, bounds: Rectangle) -> usize {
        let gw = (bounds.width - Self::PAD * 2.0).max(1.0);
        let nx = ((pos.x - Self::PAD) / gw).clamp(0.0, 1.0);
        if nx < 0.375 {
            0
        } else if nx < 0.625 {
            1
        } else {
            2
        }
    }

    fn solve_point_value(&self, idx: usize, pos: Point, bounds: Rectangle) -> f32 {
        let gh = (bounds.height - Self::PAD * 2.0).max(1.0);
        let target_y = (1.0 - (pos.y - Self::PAD) / gh).clamp(0.0, 1.0);
        let x = Self::CONTROL_X[idx];
        // Account for midtones contribution at x=0.25 / 0.75 (sin(pi/4) = 0.7071)
        let other = match idx {
            0 => self.midtones * 0.35 * (0.25 * std::f32::consts::PI).sin(),
            2 => self.midtones * 0.35 * (0.75 * std::f32::consts::PI).sin(),
            _ => 0.0,
        };
        ((target_y - x - other) / 0.35).clamp(-0.5, 0.5)
    }
}

impl canvas::Program<ToneCurveEvent> for ToneCurveGraph {
    type State = ToneCurveState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<ToneCurveEvent>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let pos = cursor.position_in(bounds)?;
                let now = Instant::now();
                if let Some(prev) = state.last_click {
                    if now.duration_since(prev) < Duration::from_millis(320) {
                        state.last_click = None;
                        state.dragging = None;
                        return Some(Action::publish(ToneCurveEvent::Reset).and_capture());
                    }
                }
                state.last_click = Some(now);
                let idx = self.nearest_point(pos, bounds);
                state.dragging = Some(idx);
                let val = self.solve_point_value(idx, pos, bounds);
                Some(Action::publish(ToneCurveEvent::SetPoint(idx, val)).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging.is_some() {
                    state.dragging = None;
                    return Some(Action::capture());
                }
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(idx) = state.dragging {
                    if let Some(pos) = cursor.position_in(bounds) {
                        let val = self.solve_point_value(idx, pos, bounds);
                        return Some(
                            Action::publish(ToneCurveEvent::SetPoint(idx, val)).and_capture(),
                        );
                    } else if let Some(abs_pos) = cursor.position() {
                        let local = Point::new(abs_pos.x - bounds.x, abs_pos.y - bounds.y);
                        let val = self.solve_point_value(idx, local, bounds);
                        return Some(
                            Action::publish(ToneCurveEvent::SetPoint(idx, val)).and_capture(),
                        );
                    }
                } else if let Some(pos) = cursor.position_in(bounds) {
                    let idx = self.nearest_point(pos, bounds);
                    if state.hovered != Some(idx) {
                        state.hovered = Some(idx);
                        return Some(Action::request_redraw());
                    }
                } else if state.hovered.is_some() {
                    state.hovered = None;
                    return Some(Action::request_redraw());
                }
                None
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if state.hovered.is_some() {
                    state.hovered = None;
                    return Some(Action::request_redraw());
                }
                None
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let pad = Self::PAD;
        let gw = (w - pad * 2.0).max(1.0);
        let gh = (h - pad * 2.0).max(1.0);

        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 5.0.into()),
            self.bg_color,
        );

        let pt = |x: f32, y: f32| Point::new(pad + x * gw, pad + (1.0 - y) * gh);

        // Subtle 4x4 grid
        let grid_stroke = Stroke::default()
            .with_color(self.grid_color)
            .with_width(1.0);
        for i in 1..4 {
            let t = i as f32 * 0.25;
            frame.stroke(&Path::line(pt(t, 0.0), pt(t, 1.0)), grid_stroke);
            frame.stroke(&Path::line(pt(0.0, t), pt(1.0, t)), grid_stroke);
        }

        // Identity diagonal reference
        let diag_stroke = Stroke::default()
            .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.14))
            .with_width(1.0);
        frame.stroke(&Path::line(pt(0.0, 0.0), pt(1.0, 1.0)), diag_stroke);

        // Smooth tone curve polyline
        let curve = Path::new(|pb| {
            pb.move_to(pt(0.0, self.eval(0.0)));
            for step in 1..=48 {
                let x = step as f32 / 48.0;
                pb.line_to(pt(x, self.eval(x)));
            }
        });
        frame.stroke(
            &curve,
            Stroke::default()
                .with_color(self.accent)
                .with_width(1.8)
                .with_line_cap(LineCap::Round)
                .with_line_join(LineJoin::Round),
        );

        // 3 interactive control-point dots (25%, 50%, 75%) with hover/drag halo
        for (idx, x) in Self::CONTROL_X.iter().copied().enumerate() {
            let c = pt(x, self.eval(x));
            let active = state.dragging == Some(idx) || state.hovered == Some(idx);
            if active {
                frame.fill(&Path::circle(c, 7.0), Color { a: 0.24, ..self.accent });
            }
            frame.fill(&Path::circle(c, if active { 4.2 } else { 3.2 }), self.accent);
        }

        vec![frame.into_geometry()]
    }
}

pub fn tone_curve_widget<'a, Message: 'a>(
    shadows: f32,
    midtones: f32,
    highlights: f32,
    accent: Color,
    grid_color: Color,
    bg_color: Color,
    map: impl Fn(ToneCurveEvent) -> Message + 'a,
) -> Element<'a, Message> {
    let el: Element<'a, ToneCurveEvent> = iced::widget::canvas(ToneCurveGraph {
        shadows,
        midtones,
        highlights,
        accent,
        grid_color,
        bg_color,
    })
    .width(Length::Fill)
    .height(Length::Fixed(116.0))
    .into();
    el.map(map)
}
