mod pixels;

use crate::shapes::{DOMRect, Mark, ScreenCapture, Tool};
use exact_data::storage::StorageRoots;
use exact_runner::exact_canvas::{images_in, Causes, Context2d, DrawError, Frame};
use pixels::Pixels;
use std::collections::HashMap;

pub const INK: &str = "ink";
pub const CROP: &str = "crop";
pub const SKETCH: &str = "sketch";

pub struct Layer {
    pub marks: Vec<Mark>,
    pub region: DOMRect,
    pub visible: DOMRect,
}

fn arrow_head_length(mark: &Mark) -> f64 {
    mark.stroke_width * 4.0 + 6.0
}

fn mark_bounds(mark: &Mark, region: &DOMRect) -> [f64; 4] {
    let mut left = mark.x0.min(mark.x1);
    let mut top = mark.y0.min(mark.y1);
    let mut right = mark.x0.max(mark.x1);
    let mut bottom = mark.y0.max(mark.y1);
    for p in &mark.path {
        left = left.min(p.x);
        top = top.min(p.y);
        right = right.max(p.x);
        bottom = bottom.max(p.y);
    }
    let margin = match mark.tool {
        Tool::Pixelate => 0.,
        Tool::Arrow => arrow_head_length(mark),
        _ => mark.stroke_width / 2. + 2.,
    };
    let left = (left - margin).max(region.x);
    let top = (top - margin).max(region.y);
    let right = (right + margin).min(region.x + region.width);
    let bottom = (bottom + margin).min(region.y + region.height);
    [left, top, right.max(left), bottom.max(top)]
}

#[derive(Debug, PartialEq)]
enum Change {
    Append(usize),
    Resize {
        first: usize,
        before: [f64; 4],
        after: [f64; 4],
    },
}

fn bounds(r: &DOMRect) -> [f64; 4] {
    [r.x, r.y, r.x + r.width, r.y + r.height]
}

impl Layer {
    fn erase(&self, mark: &Mark, visible: &DOMRect) -> Option<Change> {
        if matches!(mark.tool, Tool::Text | Tool::Move) {
            return None;
        }
        let before @ [x0, y0, x1, y1] = mark_bounds(mark, visible);
        let mut first = 0;
        for (index, prior) in self.marks.iter().enumerate() {
            if matches!(prior.tool, Tool::Text | Tool::Move) {
                return None;
            }
            let [left, top, right, bottom] = mark_bounds(prior, visible);
            if left >= x1 || top >= y1 || right <= x0 || bottom <= y0 {
                continue;
            }
            if prior.tool != Tool::Pixelate {
                return None;
            }
            first = index + 1;
        }
        Some(Change::Resize {
            first,
            before,
            after: [0.; 4],
        })
    }

    fn change(&self, old: &Self) -> Option<Change> {
        if self.region != old.region {
            return None;
        }
        if self.visible != old.visible && !old.marks.is_empty() && !self.marks.is_empty() {
            if self.visible == self.region && self.marks.iter().any(|m| m.tool != Tool::Pixelate) {
                return None;
            }
            return (self.marks == old.marks).then(|| Change::Resize {
                first: 0,
                before: bounds(&old.visible),
                after: bounds(&self.visible),
            });
        }
        if self.marks.starts_with(&old.marks) {
            return Some(Change::Append(old.marks.len()));
        }
        let (last, earlier) = old.marks.split_last()?;
        if self.marks == earlier {
            return self.erase(last, &old.visible);
        }
        let (next, prefix) = self.marks.split_last()?;
        if last.tool != Tool::Pixelate || next.tool != Tool::Pixelate || earlier != prefix {
            return None;
        }
        Some(Change::Resize {
            first: prefix.len(),
            before: mark_bounds(last, &self.visible),
            after: mark_bounds(next, &self.visible),
        })
    }
}

pub struct Screen {
    stills: Vec<ScreenCapture>,
    layers: HashMap<&'static str, Layer>,
    pixels: Pixels,
}

impl Screen {
    pub fn new(stills: Vec<ScreenCapture>, scale: f64) -> Self {
        Self {
            pixels: Pixels::new(&stills, scale),
            stills,
            layers: HashMap::new(),
        }
    }

    pub fn matches(&self, stills: &[ScreenCapture], scale: f64) -> bool {
        self.pixels.scale == scale && self.stills == stills
    }

    pub fn complete(&self, surface: &str) -> bool {
        self.layers.contains_key(surface)
    }

    pub fn draw(
        &mut self,
        ctx: &Context2d,
        frame: &Frame,
        layer: Layer,
        surface: &'static str,
        roots: &StorageRoots,
    ) -> Result<(), DrawError> {
        let sketch = surface == SKETCH;
        let change = self
            .layers
            .remove(surface)
            .filter(|_| frame.cause == Causes::ARGS)
            .and_then(|old| layer.change(&old));
        let region = &layer.region;
        if change.is_none() {
            ctx.clear_rect(0.0, 0.0, frame.width, frame.height);
        }
        if !sketch
            && !desktop(
                ctx,
                &self.stills,
                region,
                change.is_none().then_some(region),
            )?
        {
            return Ok(());
        }
        let draw = |screen: &mut Self, marks: &[Mark], clip: &DOMRect| {
            let needs_clip = |m: &Mark| clip != region && m.tool != Tool::Pixelate;
            marks
                .chunk_by(|a, b| needs_clip(a) == needs_clip(b))
                .try_for_each(|group| {
                    translated(ctx, region, || {
                        if needs_clip(&group[0]) {
                            ctx.begin_path();
                            ctx.rect(clip.x, clip.y, clip.width, clip.height);
                            ctx.clip();
                        }
                        paint(ctx, group, clip, frame.scale, |area| {
                            screen.pixels.paint(ctx, &screen.stills, area, roots)
                        })
                    })
                })
        };
        match change.unwrap_or(Change::Append(0)) {
            Change::Append(first) => draw(self, &layer.marks[first..], &layer.visible)?,
            Change::Resize {
                first,
                before,
                after,
            } => {
                for dirty in self.pixels.uncovered(before, after) {
                    ctx.clear_rect(
                        dirty.x - region.x,
                        dirty.y - region.y,
                        dirty.width,
                        dirty.height,
                    );
                    if !sketch && !desktop(ctx, &self.stills, region, Some(&dirty))? {
                        return Ok(());
                    }
                    draw(self, &layer.marks[..first], &dirty)?;
                }
                for dirty in self.pixels.uncovered(after, before) {
                    draw(self, &layer.marks[first..], &dirty)?;
                }
            }
        }
        if !sketch {
            self.layers.remove(SKETCH);
            if surface == INK && !layer.marks.is_empty() {
                self.layers.remove(CROP);
            }
        }
        self.layers.insert(surface, layer);
        Ok(())
    }
}

fn translated(
    ctx: &Context2d,
    region: &DOMRect,
    draw: impl FnOnce() -> Result<(), DrawError>,
) -> Result<(), DrawError> {
    ctx.save();
    let result = ctx
        .translate(-region.x, -region.y)
        .map_err(DrawError::from)
        .and_then(|()| draw());
    ctx.restore();
    result
}

pub fn desktop(
    ctx: &Context2d,
    stills: &[ScreenCapture],
    region: &DOMRect,
    redraw: Option<&DOMRect>,
) -> Result<bool, DrawError> {
    let (left, top) = (region.x, region.y);
    let area = redraw.unwrap_or(region);
    let env = ctx.env();
    let images = images_in(&env.images);
    let mut ready = true;
    ctx.set_image_smoothing_enabled(false);
    for still in stills {
        if let Some(rect) = &still.screen.client_rect {
            if rect.x >= area.x + area.width
                || rect.y >= area.y + area.height
                || rect.x + rect.width <= area.x
                || rect.y + rect.height <= area.y
            {
                continue;
            }
            if images.size(env.canvas, &still.path).is_none() {
                ready = false;
                continue;
            }
            if let Some(r) = redraw {
                let sx = still.width / rect.width;
                let sy = still.height / rect.height;
                ctx.draw_image_with_image_handle_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                    &still.path,
                    (r.x - rect.x) * sx,
                    (r.y - rect.y) * sy,
                    r.width * sx,
                    r.height * sy,
                    r.x - left,
                    r.y - top,
                    r.width,
                    r.height,
                )?;
            }
        }
    }
    Ok(ready)
}

fn paint(
    ctx: &Context2d,
    marks: &[Mark],
    region: &DOMRect,
    scale: f64,
    mut pixelate: impl FnMut([f64; 4]) -> Result<(), DrawError>,
) -> Result<(), DrawError> {
    ctx.set_line_cap("round");
    ctx.set_line_join("round");
    for mark in marks {
        let (x0, y0, x1, y1) = (mark.x0, mark.y0, mark.x1, mark.y1);
        if !matches!(mark.tool, Tool::Text | Tool::Pixelate | Tool::Move) {
            ctx.set_stroke_style_str(&mark.color);
            ctx.set_line_width(mark.stroke_width);
            ctx.begin_path();
        }
        match mark.tool {
            Tool::Move => {}
            Tool::Pen => {
                pen(ctx, mark);
                ctx.stroke();
            }
            Tool::Line => {
                ctx.move_to(x0, y0);
                ctx.line_to(x1, y1);
                ctx.stroke();
            }
            Tool::Arrow => {
                ctx.set_fill_style_str(&mark.color);
                arrow(ctx, mark);
            }
            Tool::Rect => {
                ctx.rect(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
                ctx.stroke();
            }
            Tool::Ellipse => {
                let (rx, ry) = ((x1 - x0).abs() / 2.0, (y1 - y0).abs() / 2.0);
                let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                ctx.ellipse(cx, cy, rx, ry, 0.0, 0.0, std::f64::consts::TAU)?;
                ctx.stroke();
            }
            Tool::Text => {
                ctx.set_fill_style_str(&mark.color);
                ctx.set_font(&format!("600 {}px system-ui", mark.font_size));
                let font = ctx.measure_text(&mark.text)?;
                let descent = font.font_bounding_box_descent;
                let baseline =
                    y0 + (mark.font_size + font.font_bounding_box_ascent - descent) / 2.0;
                ctx.fill_text(&mark.text, x0, (baseline * scale).floor() / scale)?;
            }
            Tool::Pixelate => pixelate(mark_bounds(mark, region))?,
        }
    }
    Ok(())
}

fn pen(ctx: &Context2d, mark: &Mark) {
    ctx.move_to(mark.x0, mark.y0);
    ctx.line_to(mark.x0, mark.y0);
    for pair in mark.path.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        ctx.quadratic_curve_to(a.x, a.y, (a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    }
    ctx.line_to(mark.x1, mark.y1);
}

fn arrow(ctx: &Context2d, mark: &Mark) {
    let (x0, y0, x1, y1) = (mark.x0, mark.y0, mark.x1, mark.y1);
    let length = (x1 - x0).hypot(y1 - y0);
    if length == 0.0 {
        return;
    }
    let (ux, uy) = ((x1 - x0) / length, (y1 - y0) / length);
    let head = arrow_head_length(mark).min(length);
    let half = head * 0.42;
    let (bx, by) = (x1 - ux * head, y1 - uy * head);
    ctx.move_to(x0, y0);
    ctx.line_to(bx + ux * head * 0.2, by + uy * head * 0.2);
    ctx.stroke();
    ctx.begin_path();
    ctx.move_to(x1, y1);
    ctx.line_to(bx - uy * half, by + ux * half);
    ctx.line_to(bx + uy * half, by - ux * half);
    ctx.close_path();
    ctx.fill();
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_runner::exact_canvas::list::{self, Op};

    fn mark(x0: f64, y0: f64, x1: f64, y1: f64) -> Mark {
        Mark {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }
    }

    fn painted(mark: &Mark, scale: f64) -> Context2d {
        let ctx = Context2d::new();
        paint(
            &ctx,
            std::slice::from_ref(mark),
            &DOMRect::default(),
            scale,
            |_| panic!("unexpected pixelation"),
        )
        .unwrap();
        ctx
    }

    #[test]
    fn extending_or_trimming_a_redaction_reuses_the_overlap() {
        let layer = |end| Layer {
            marks: vec![Mark {
                tool: Tool::Pixelate,
                ..mark(30., 20., end, 70.)
            }],
            visible: DOMRect {
                width: 200.,
                height: 100.,
                ..Default::default()
            },
            region: DOMRect {
                width: 200.,
                height: 100.,
                ..Default::default()
            },
        };
        let before = layer(120.);
        assert_eq!(layer(120.).change(&before), Some(Change::Append(1)));
        for end in [121., 119., 30., 10.] {
            let next = layer(end);
            assert_eq!(
                next.change(&before),
                Some(Change::Resize {
                    first: 0,
                    before: [30., 20., 120., 70.],
                    after: [end.min(30.), 20., end.max(30.), 70.],
                })
            );
        }
        let lined = |end| {
            let mut group = layer(end);
            group.marks.insert(
                0,
                Mark {
                    tool: Tool::Line,
                    ..mark(30., 22., 150., 69.)
                },
            );
            group
        };
        let mut moved = lined(119.);
        assert!(matches!(
            moved.change(&lined(120.)),
            Some(Change::Resize { first: 1, .. })
        ));
        moved.visible.x = 25.;
        moved.visible.width -= 25.;
        assert!(matches!(
            moved.change(&lined(119.)),
            Some(Change::Resize { first: 0, .. })
        ));
        assert_eq!(moved.change(&lined(120.)), None);
    }

    #[test]
    fn undo_over_redactions_restores_only_the_area_under_the_stroke() {
        let region = DOMRect {
            width: 1000.,
            height: 600.,
            ..Default::default()
        };
        let mask = Mark {
            tool: Tool::Pixelate,
            ..mark(30., 40., 970., 540.)
        };
        let layer = |marks| Layer {
            marks,
            visible: region.clone(),
            region: region.clone(),
        };
        let plain = layer(vec![mask.clone()]);
        let mut clipped = layer(vec![mask.clone()]);
        clipped.visible.width = 800.;
        assert_eq!(
            layer(vec![]).change(&clipped),
            Some(Change::Resize {
                first: 0,
                before: [30., 40., 800., 540.],
                after: [0.; 4]
            })
        );
        let pen = Mark {
            tool: Tool::Pen,
            stroke_width: 6.,
            path: vec![crate::shapes::Point { x: 60., y: 420. }],
            ..mark(100., 80., 400., 210.)
        };
        let marked = layer(vec![mask.clone(), pen.clone()]);
        assert_eq!(
            plain.change(&marked),
            Some(Change::Resize {
                first: 1,
                before: [55., 75., 405., 425.],
                after: [0.; 4]
            })
        );
        assert_eq!(marked.change(&plain), Some(Change::Append(1)));
        let caption = Mark {
            tool: Tool::Text,
            ..mark(100., 80., 100., 80.)
        };
        assert_eq!(
            plain.change(&layer(vec![mask.clone(), caption.clone()])),
            None
        );
        let undo_pen = |prior: Mark| {
            let remaining = layer(vec![mask.clone(), prior.clone()]);
            remaining.change(&layer(vec![mask.clone(), prior, pen.clone()]))
        };
        let line = Mark {
            tool: Tool::Line,
            stroke_width: 8.,
            ..mark(650., 420., 850., 510.)
        };
        assert_eq!(undo_pen(line.clone()), plain.change(&marked));
        assert_eq!(undo_pen(Mark { x0: 410., ..line }), None);
        assert_eq!(undo_pen(caption), None);
        assert_eq!(undo_pen(pen.clone()), None);
        assert_eq!(
            layer(vec![]).change(&layer(vec![pen])),
            Some(Change::Resize {
                first: 0,
                before: [55., 75., 405., 425.],
                after: [0.; 4]
            })
        );
    }

    #[test]
    fn only_new_marks_are_drawn_over_an_unchanged_crop() {
        let mut still = ScreenCapture {
            path: "app:/tmp/still.png".into(),
            width: 300.,
            height: 200.,
            ..Default::default()
        };
        still.screen.client_rect = Some(DOMRect {
            width: 300.,
            height: 200.,
            ..Default::default()
        });
        let mut offscreen = still.clone();
        offscreen.path = "app:/tmp/other.png".into();
        offscreen.screen.client_rect.as_mut().unwrap().x = 300.;
        let mut screen = Screen::new(vec![still, offscreen], 1.);
        let ctx = Context2d::new();
        let images = images_in(&ctx.env().images);
        let roots = StorageRoots::new("", "", "");
        let line = |x| Mark {
            tool: Tool::Line,
            color: "#123456".into(),
            stroke_width: 4.,
            ..mark(x, 20., 80., 50.)
        };
        let mut draw = |cause, left, marks| {
            let frame = Frame {
                width: 100.,
                height: 100.,
                scale: 1.,
                cause,
                ..Frame::default()
            };
            let layer = Layer {
                marks,
                visible: DOMRect {
                    x: left,
                    y: 0.,
                    width: 100.,
                    height: 100.,
                },
                region: DOMRect {
                    x: left,
                    y: 0.,
                    width: 100.,
                    height: 100.,
                },
            };
            screen.draw(&ctx, &frame, layer, INK, &roots).unwrap();
            let ops: Vec<_> = ctx
                .take_lists()
                .iter()
                .flat_map(|list| list::records(list).unwrap().into_iter().map(|r| r.op))
                .collect();
            (screen.complete(INK), ops)
        };
        assert!(!draw(Causes::MOUNT, 0., vec![line(1.)]).0);
        assert_eq!(images.take_requests(), ["app:/tmp/still.png"]);
        images.answer("app:/tmp/still.png", Ok((300, 200)), &[]);
        let (ready, first) = draw(Causes::IMAGE, 0., vec![line(1.)]);
        assert!(ready && first.contains(&Op::DrawImage));
        let (ready, next) = draw(Causes::ARGS, 0., vec![line(1.), line(2.)]);
        assert!(ready);
        assert!(!next.contains(&Op::DrawImage) && !next.contains(&Op::ClearRect));
        assert_eq!(next.iter().filter(|op| **op == Op::Stroke).count(), 1);
        for (cause, x, marks) in [
            (Causes::ARGS, 0., vec![line(1.)]),
            (Causes::ARGS, 0., vec![line(2.)]),
            (Causes::ARGS, 5., vec![line(2.)]),
            (Causes::SIZE, 5., vec![line(2.)]),
        ] {
            let (ready, ops) = draw(cause, x, marks);
            assert!(ready && ops.contains(&Op::ClearRect) && ops.contains(&Op::DrawImage));
        }
        let desktop_area = DOMRect {
            width: 600.,
            height: 200.,
            ..Default::default()
        };
        let mut dirty = DOMRect {
            x: 280.,
            width: 20.,
            height: 50.,
            ..Default::default()
        };
        assert!(desktop(&ctx, &screen.stills, &desktop_area, Some(&dirty)).unwrap());
        assert!(images.take_requests().is_empty());
        dirty.width += 1.;
        assert!(!desktop(&ctx, &screen.stills, &desktop_area, Some(&dirty)).unwrap());
        assert_eq!(images.take_requests(), ["app:/tmp/other.png"]);
    }

    #[test]
    fn text_lands_where_the_field_centres_it_on_a_whole_pixel() {
        let text = Mark {
            tool: Tool::Text,
            font_size: 20.0,
            y0: 80.8,
            text: "Hi".into(),
            ..Default::default()
        };
        let ctx = painted(&text, 1.25);
        let lists = ctx.take_lists();
        let records = list::records(&lists[0]).unwrap();
        let drawn = records.iter().find(|r| r.op == Op::FillText).unwrap();
        let metrics = ctx.measure_text(&text.text).unwrap();
        let baseline = drawn.at(1);
        let top = baseline - metrics.font_bounding_box_ascent;
        let bottom = baseline + metrics.font_bounding_box_descent;
        let field_center = text.y0 + text.font_size / 2.0;
        assert_eq!((baseline * 1.25).fract(), 0.0);
        assert!((0.0..1.0).contains(&((field_center - (top + bottom) / 2.0) * 1.25)));
    }

    #[test]
    fn a_pen_starts_at_the_press_and_curves_through_moves_to_the_tip() {
        use crate::shapes::Point;
        let pen = Mark {
            tool: Tool::Pen,
            path: vec![Point { x: 30.0, y: 20.0 }, Point { x: 30.0, y: 40.0 }],
            ..mark(10.0, 20.0, 30.0, 40.0)
        };
        let ctx = painted(&pen, 1.0);
        let lists = ctx.take_lists();
        let records = list::records(&lists[0]).unwrap();
        let last = |op| {
            records
                .iter()
                .rev()
                .find(|r| r.op == op)
                .unwrap()
                .operands()
                .collect::<Vec<_>>()
        };
        assert_eq!(last(Op::MoveTo), [10.0, 20.0]);
        assert_eq!(last(Op::QuadTo), [30.0, 20.0, 30.0, 30.0]);
        assert_eq!(last(Op::LineTo), [30.0, 40.0]);
    }

    #[test]
    fn a_stroke_is_drawn_at_its_stroke_width() {
        let line = Mark {
            tool: Tool::Line,
            stroke_width: 8.0,
            x1: 10.0,
            ..Default::default()
        };
        let ctx = painted(&line, 1.0);
        let lists = ctx.take_lists();
        let records = list::records(&lists[0]).unwrap();
        let width = records.iter().find(|r| r.op == Op::LineWidth).unwrap();
        assert_eq!(width.at(0), 8.0);
    }
}
