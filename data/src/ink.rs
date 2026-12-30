mod pixels;

use crate::shapes::{Mark, Point, Tool};
use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use pixels::Pixels;
use std::cell::RefCell;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

#[derive(Default)]
pub struct Ink {
    pixels: Option<Pixels>,
}

impl Ink {
    pub fn paint(
        &mut self,
        image: &mut Pixmap,
        marks: &[Mark],
        region: &Point,
        scale: f64,
    ) -> Result<(), String> {
        if self.pixels.is_none() && marks.iter().any(|m| matches!(m.tool, Tool::Pixelate)) {
            self.pixels = Some(Pixels::new(image, region, scale));
        }
        let x = |v: f64| ((v - region.x) * scale) as f32;
        let y = |v: f64| ((v - region.y) * scale) as f32;
        for mark in marks {
            match mark.tool {
                Tool::Move => continue,
                Tool::Pixelate => {
                    self.pixels
                        .as_ref()
                        .unwrap()
                        .paint(image, mark, region, scale);
                    continue;
                }
                _ => {}
            }
            let rgb = mark
                .color
                .strip_prefix('#')
                .filter(|s| s.len() == 6)
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                .ok_or_else(|| format!("Invalid ink color {}", mark.color))?;
            let [_, r, g, b] = rgb.to_be_bytes();
            let (x0, y0, x1, y1) = (x(mark.x0), y(mark.y0), x(mark.x1), y(mark.y1));
            if matches!(mark.tool, Tool::Text) {
                text(image, mark, x0, y0, scale, Color::rgb(r, g, b))?;
                continue;
            }
            let mut paint = Paint::default();
            paint.set_color_rgba8(r, g, b, 255);
            let stroke = Stroke {
                width: (mark.stroke_width * scale) as f32,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            let mut path = PathBuilder::new();
            match mark.tool {
                Tool::Pen | Tool::Line => {
                    path.move_to(x0, y0);
                    if matches!(mark.tool, Tool::Pen) {
                        for pair in mark.path.windows(2) {
                            let (a, b) = (&pair[0], &pair[1]);
                            path.quad_to(
                                x(a.x),
                                y(a.y),
                                x((a.x + b.x) / 2.0),
                                y((a.y + b.y) / 2.0),
                            );
                        }
                    }
                    path.line_to(x1, y1);
                }
                Tool::Rect | Tool::Ellipse => {
                    if let Some(rect) =
                        Rect::from_ltrb(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
                    {
                        if matches!(mark.tool, Tool::Rect) {
                            path.push_rect(rect);
                        } else {
                            path.push_oval(rect);
                        }
                    } else {
                        path.move_to(x0, y0);
                        path.line_to(x1, y1);
                    }
                }
                Tool::Arrow => {
                    let length = (x1 - x0).hypot(y1 - y0);
                    if length == 0.0 {
                        continue;
                    }
                    let (ux, uy) = ((x1 - x0) / length, (y1 - y0) / length);
                    let head = (stroke.width * 4.0 + 6.0 * scale as f32).min(length);
                    let half = head * 0.42;
                    let (bx, by) = (x1 - ux * head, y1 - uy * head);
                    path.move_to(x0, y0);
                    path.line_to(bx + ux * head * 0.2, by + uy * head * 0.2);
                    let mut tip = PathBuilder::new();
                    tip.move_to(x1, y1);
                    tip.line_to(bx - uy * half, by + ux * half);
                    tip.line_to(bx + uy * half, by - ux * half);
                    tip.close();
                    if let Some(tip) = tip.finish() {
                        image.fill_path(
                            &tip,
                            &paint,
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                }
                Tool::Text | Tool::Pixelate | Tool::Move => unreachable!(),
            }
            if let Some(path) = path.finish() {
                image.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        Ok(())
    }
}

thread_local! {
    static FONTS: RefCell<(FontSystem, SwashCache)> =
        RefCell::new((FontSystem::new(), SwashCache::new()));
}

fn text(
    image: &mut Pixmap,
    mark: &Mark,
    x: f32,
    y: f32,
    scale: f64,
    color: Color,
) -> Result<(), String> {
    let size = (mark.font_size * scale) as f32;
    if !size.is_finite() || size <= 0.0 {
        return Err("Invalid ink font size".into());
    }
    FONTS.with_borrow_mut(|(fonts, cache)| {
        let mut buffer = Buffer::new(fonts, Metrics::new(size, size));
        let attrs = Attrs::new()
            .family(Family::Name("Segoe UI"))
            .weight(Weight(600));
        buffer.set_text(&mark.text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(fonts, false);
        let width = image.width() as i32;
        let height = image.height() as i32;
        let data = image.data_mut().as_chunks_mut::<4>().0;
        for run in buffer.layout_runs() {
            let baseline = (y - size / 2.0 + run.line_y).floor();
            for glyph in run.glyphs {
                let glyph = glyph.physical((x, baseline), 1.0);
                cache.with_pixels(fonts, glyph.cache_key, color, |dx, dy, ink| {
                    let (px, py) = (glyph.x + dx, glyph.y + dy);
                    if !(0..width).contains(&px) || !(0..height).contains(&py) {
                        return;
                    }
                    let pixel = &mut data[py as usize * width as usize + px as usize];
                    let a = u32::from(ink.a());
                    for (dst, src) in pixel.iter_mut().zip([ink.r(), ink.g(), ink.b()]) {
                        *dst =
                            ((u32::from(src) * a + u32::from(*dst) * (255 - a) + 127) / 255) as u8;
                    }
                });
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(tool: Tool, x0: f64, y0: f64, x1: f64, y1: f64) -> Mark {
        Mark {
            tool,
            x0,
            y0,
            x1,
            y1,
            color: "#ff0000".into(),
            stroke_width: 4.0,
            ..Default::default()
        }
    }

    fn render(marks: &[Mark], scale: f64) -> Pixmap {
        let mut image = Pixmap::new(120, 120).unwrap();
        image.fill(tiny_skia::Color::BLACK);
        let region = Point { x: -10.0, y: 10.0 };
        Ink::default()
            .paint(&mut image, marks, &region, scale)
            .unwrap();
        image
    }

    #[test]
    fn stroke_width_and_position_scale_from_the_crop_origin() {
        let image = render(&[mark(Tool::Line, 0., 20., 30., 20.)], 2.);
        let red: Vec<_> = (0..120)
            .filter(|&y| image.pixel(40, y).unwrap().red() > 0)
            .collect();
        assert_eq!(red, (16..24).collect::<Vec<_>>());
    }

    #[test]
    fn pen_curves_from_the_press_through_moves_to_the_tip() {
        let mut pen = mark(Tool::Pen, 0., 30., 20., 50.);
        pen.path = vec![Point { x: 20., y: 30. }, Point { x: 20., y: 50. }];
        let image = render(&[pen], 1.);
        for (x, y) in [(10, 20), (25, 22), (30, 40)] {
            assert_eq!(image.pixel(x, y).unwrap().red(), 255);
        }
        assert_eq!(image.pixel(30, 20).unwrap().red(), 0);
    }

    #[test]
    fn text_is_centered_and_snaps_to_a_whole_pixel_baseline() {
        let mut label = mark(Tool::Text, 0., 50., 0., 50.);
        label.text = "Hi".into();
        label.font_size = 20.;
        let image = render(std::slice::from_ref(&label), 1.25);
        let rows: Vec<_> = image
            .pixels()
            .as_chunks::<120>()
            .0
            .iter()
            .enumerate()
            .filter_map(|(y, line)| line.iter().any(|p| p.red() > 0).then_some(y))
            .collect();
        let middle = (rows[0] + rows.last().unwrap()) / 2;
        assert!(middle.abs_diff(50) <= 5);
        label.y0 += 0.8;
        let next = render(&[label], 1.25);
        assert_eq!(&image.pixels()[..119 * 120], &next.pixels()[120..]);
    }

    #[test]
    fn redaction_samples_the_original_and_respects_edit_order() {
        let mut under = mark(Tool::Line, -10., 70., 110., 70.);
        under.stroke_width = 120.;
        let blur = mark(Tool::Pixelate, 10., 30., 90., 110.);
        let over = mark(Tool::Line, 0., 70., 100., 70.);
        let image = render(&[under, blur, over], 1.);
        assert_eq!(image.pixel(10, 40).unwrap().red(), 255);
        assert!(image.pixel(60, 40).unwrap().red() <= 16);
        assert_eq!(image.pixel(60, 60).unwrap().red(), 255);
    }
}
