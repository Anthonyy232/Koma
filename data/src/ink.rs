//! The frozen desktop and the marks over it, drawn: the canvas shown and the picture copied
//! or saved both come from [`desktop`] and [`paint`]. [`Screen`] is what pixelation reads of the stills.

use crate::shapes::{Mark, Point, ScreenCapture, Tool};
use exact_data::storage::{open_read, StorageRoots};
use exact_runner::exact_canvas::Context2d;
use std::{
    hash::{BuildHasher, RandomState},
    io, iter,
};

/// The frozen desktop as pixelation reads it: each cell of one grid over the screen, summed once.
pub struct Screen {
    /// Per cell: red, green and blue sums, then the pixel count; rows of `columns`, top first.
    sums: Vec<[u32; 4]>,
    columns: usize,
    /// A cell's side, in pixels.
    cell: usize,
    width: usize,
    height: usize,
    /// Physical pixels per point.
    scale: f64,
    /// Per capture, so no two pixelate alike.
    grain: RandomState,
}

impl Screen {
    /// `scale` pixels to a point.
    pub fn read(stills: &[ScreenCapture], roots: &StorageRoots, scale: f64) -> io::Result<Screen> {
        let mut screen = Screen::new(stills, scale);
        for still in stills {
            let Some(at) = origin(still, scale) else {
                continue;
            };
            let file = open_read(roots, &still.path)?;
            let mut reader = png::Decoder::new(io::BufReader::new(file)).read_info()?;
            let mut pixels = vec![0; reader.output_buffer_size().unwrap_or_default()];
            let info = reader.next_frame(&mut pixels)?;
            if (info.color_type, info.bit_depth) != (png::ColorType::Rgba, png::BitDepth::Eight) {
                return Err(io::Error::other(format!(
                    "{} is not 8-bit RGBA",
                    still.path
                )));
            }
            screen.add(at, info.width as usize, &pixels);
        }
        Ok(screen)
    }

    /// Nothing summed yet, over the desktop the stills cover.
    fn new(stills: &[ScreenCapture], scale: f64) -> Screen {
        let far = |edge: fn(&ScreenCapture, (usize, usize)) -> usize| {
            stills
                .iter()
                .filter_map(|still| Some(edge(still, origin(still, scale)?)))
                .max()
                .unwrap_or(0)
        };
        let width = far(|still, (x, _)| x + still.width as usize);
        let height = far(|still, (_, y)| y + still.height as usize);
        let cell = (CELL * scale).round() as usize;
        let columns = width.div_ceil(cell);
        Screen {
            sums: vec![[0; 4]; columns * height.div_ceil(cell)],
            columns,
            cell,
            width,
            height,
            scale,
            grain: RandomState::new(),
        }
    }

    /// `pixels`: RGBA rows `width` across, top first, their top left at (`x`, `y`).
    fn add(&mut self, (x, y): (usize, usize), width: usize, pixels: &[u8]) {
        let (cell, columns) = (self.cell, self.columns);
        // Up to the edge of the cell `x` is in.
        let first = (cell - x % cell).min(width) * 4;
        for (row, line) in pixels.chunks_exact(width * 4).enumerate() {
            let sums = &mut self.sums[(y + row) / cell * columns + x / cell..];
            let (head, rest) = line.split_at(first);
            for (sum, run) in sums
                .iter_mut()
                .zip(iter::once(head).chain(rest.chunks(cell * 4)))
            {
                let run = run.as_chunks::<4>().0;
                for pixel in run {
                    for channel in 0..3 {
                        sum[channel] += u32::from(pixel[channel]);
                    }
                }
                sum[3] += run.len() as u32;
            }
        }
    }

    /// The pixel column `points` across the screen, kept on it.
    fn column(&self, points: f64) -> usize {
        self.pixel(points, self.width)
    }

    /// The pixel row `points` down the screen, kept on it.
    fn row(&self, points: f64) -> usize {
        self.pixel(points, self.height)
    }

    fn pixel(&self, points: f64, limit: usize) -> usize {
        (points * self.scale).round().clamp(0.0, limit as f64) as usize
    }
}

/// Where `still`'s top left is on the desktop, in pixels; none if [`desktop`] draws it nowhere.
fn origin(still: &ScreenCapture, scale: f64) -> Option<(usize, usize)> {
    let pixel = |points: f64| (points * scale).round() as usize;
    let rect = still.screen.client_rect.as_ref()?;
    Some((pixel(rect.x), pixel(rect.y)))
}

/// Onto a canvas whose top left is (`left`, `top`) of the desktop, in points.
pub fn desktop(ctx: &Context2d, stills: &[ScreenCapture], left: f64, top: f64) {
    // Pixel for pixel: nothing to smooth.
    ctx.set_image_smoothing_enabled(false);
    for still in stills {
        if let Some(rect) = &still.screen.client_rect {
            let _ = ctx.draw_image_with_image_handle_and_dw_and_dh(
                &still.path,
                rect.x - left,
                rect.y - top,
                rect.width,
                rect.height,
            );
        }
    }
}

/// `marks` in desktop points, onto a canvas whose top left is (`left`, `top`), `scale` pixels to a point.
/// `screen`: what pixelated marks hide.
pub fn paint(
    ctx: &Context2d,
    marks: &[Mark],
    left: f64,
    top: f64,
    scale: f64,
    screen: Option<&Screen>,
) {
    ctx.save();
    let _ = ctx.translate(-left, -top);
    ctx.set_line_cap("round");
    ctx.set_line_join("round");
    for mark in marks {
        ctx.set_stroke_style_str(&mark.color);
        ctx.set_fill_style_str(&mark.color);
        ctx.set_line_width(mark.size);
        let (x0, y0, x1, y1) = (mark.x0, mark.y0, mark.x1, mark.y1);
        ctx.begin_path();
        match mark.tool {
            // No mark: it drags the selection.
            Tool::Move => {}
            Tool::Pen => {
                pen(ctx, &mark.path);
                ctx.stroke();
            }
            Tool::Line => {
                ctx.move_to(x0, y0);
                ctx.line_to(x1, y1);
                ctx.stroke();
            }
            Tool::Arrow => arrow(ctx, mark),
            Tool::Rect => {
                ctx.rect(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
                ctx.stroke();
            }
            Tool::Ellipse => {
                let (rx, ry) = ((x1 - x0).abs() / 2.0, (y1 - y0).abs() / 2.0);
                let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let _ = ctx.ellipse(cx, cy, rx, ry, 0.0, 0.0, std::f64::consts::TAU);
                ctx.stroke();
            }
            Tool::Text => {
                ctx.set_font(&format!("600 {}px system-ui", mark.size));
                // Where the field in `app.contract` shows it: ascent to descent centred on the em
                // below `y0`, the baseline down to a whole pixel. No text: the font's own metrics,
                // not a fallback's.
                let font = ctx.measure_text("").expect("measuring does not fail");
                let descent = font.font_bounding_box_descent;
                let baseline = y0 + (mark.size + font.font_bounding_box_ascent - descent) / 2.0;
                let _ = ctx.fill_text(&mark.text, x0, (baseline * scale).floor() / scale);
            }
            Tool::Pixelate => pixelate(ctx, mark, screen.expect("a pixelated mark has its screen")),
        }
    }
    ctx.restore();
}

/// Through `points`, curving between segment midpoints.
/// Never empty: a pen mark starts at its press.
fn pen(ctx: &Context2d, points: &[Point]) {
    let (first, last) = (&points[0], &points[points.len() - 1]);
    ctx.move_to(first.x, first.y);
    // A dot, for a press that never moved.
    ctx.line_to(first.x, first.y);
    for pair in points.windows(2).skip(1) {
        let (a, b) = (&pair[0], &pair[1]);
        ctx.quadratic_curve_to(a.x, a.y, (a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    }
    ctx.line_to(last.x, last.y);
}

fn arrow(ctx: &Context2d, mark: &Mark) {
    let (x0, y0, x1, y1) = (mark.x0, mark.y0, mark.x1, mark.y1);
    let length = (x1 - x0).hypot(y1 - y0);
    if length == 0.0 {
        return;
    }
    let (ux, uy) = ((x1 - x0) / length, (y1 - y0) / length);
    let head = (mark.size * 4.0 + 6.0).min(length);
    let half = head * 0.42;
    // Shaft stops inside the head so its round cap can't blunt the tip.
    let (bx, by) = (x1 - ux * head, y1 - uy * head);
    ctx.begin_path();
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

/// Pixelation cell side, in points.
const CELL: f64 = 12.0;
/// Cells past its own that a cell averages, each way.
const REACH: usize = 2;
/// Most a grain moves a channel, of 255.
const GRAIN: u64 = 16;

/// One flat square of a pixelated area, in pixels.
struct Cell {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    rgb: [u32; 3],
}

fn pixelate(ctx: &Context2d, mark: &Mark, screen: &Screen) {
    let points = |pixels: usize| pixels as f64 / screen.scale;
    for cell in cells(mark, screen) {
        let [red, green, blue] = cell.rgb;
        ctx.set_fill_style_str(&format!("#{red:02x}{green:02x}{blue:02x}"));
        ctx.fill_rect(
            points(cell.x),
            points(cell.y),
            points(cell.width),
            points(cell.height),
        );
    }
}

/// Irreversible: plain pixelation falls to pixelating guesses until one matches, so a cell
/// averages an area far wider than a letter, plus a grain no one can reproduce.
fn cells(mark: &Mark, screen: &Screen) -> Vec<Cell> {
    let (left, right) = (
        screen.column(mark.x0.min(mark.x1)),
        screen.column(mark.x0.max(mark.x1)),
    );
    let (top, bottom) = (
        screen.row(mark.y0.min(mark.y1)),
        screen.row(mark.y0.max(mark.y1)),
    );
    if left == right || top == bottom {
        return Vec::new();
    }
    // One grid over the screen, so cells hold still as the area is dragged.
    let (cell, columns) = (screen.cell, screen.columns);
    let rows = screen.sums.len() / columns;
    let mut cells = Vec::new();
    for row in top / cell..=(bottom - 1) / cell {
        for column in left / cell..=(right - 1) / cell {
            let mut total = [0u32; 4];
            for near_row in row.saturating_sub(REACH)..(row + REACH + 1).min(rows) {
                for near in column.saturating_sub(REACH)..(column + REACH + 1).min(columns) {
                    let sum = screen.sums[near_row * columns + near];
                    total.iter_mut().zip(sum).for_each(|(t, s)| *t += s);
                }
            }
            // Only gaps between displays around: the canvas shows nothing here either.
            if total[3] == 0 {
                continue;
            }
            let grain = (screen.grain.hash_one((column, row)) % (GRAIN + 1)) as u32;
            let rgb = [0, 1, 2].map(|channel| {
                let average = total[channel] / total[3];
                // Towards mid-grey, so black and white don't clip the grain.
                if average > 127 {
                    average - grain
                } else {
                    average + grain
                }
            });
            let (x, y) = ((column * cell).max(left), (row * cell).max(top));
            cells.push(Cell {
                x,
                y,
                width: ((column + 1) * cell).min(right) - x,
                height: ((row + 1) * cell).min(bottom) - y,
                rgb,
            });
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::DOMRect;
    use exact_runner::exact_canvas::list::{self, Op};

    fn area(x0: f64, y0: f64, x1: f64, y1: f64) -> Mark {
        Mark {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }
    }

    /// `width` by `height` pixels, its top left at (`x`, `y`) in points.
    fn still(x: f64, y: f64, width: usize, height: usize) -> ScreenCapture {
        let mut still = ScreenCapture {
            width: width as f64,
            height: height as f64,
            ..Default::default()
        };
        still.screen.client_rect = Some(DOMRect {
            x,
            y,
            ..Default::default()
        });
        still
    }

    /// Each still filled with its one grey, summed as [`Screen::read`] sums it.
    fn screen(stills: &[(ScreenCapture, u8)], scale: f64) -> Screen {
        let captures: Vec<_> = stills.iter().map(|(still, _)| still.clone()).collect();
        let mut screen = Screen::new(&captures, scale);
        for (still, grey) in stills {
            let (width, height) = (still.width as usize, still.height as usize);
            let at = origin(still, scale).expect("placed");
            screen.add(at, width, &vec![*grey; width * height * 4]);
        }
        screen
    }

    fn whole(pixels: &[u8], width: usize, height: usize, scale: f64) -> Screen {
        let mut screen = Screen::new(&[still(0.0, 0.0, width, height)], scale);
        screen.add((0, 0), width, pixels);
        screen
    }

    #[test]
    fn text_lands_where_the_field_centres_it_on_a_whole_pixel() {
        let text = Mark {
            tool: Tool::Text,
            size: 20.0,
            // 101 px.
            y0: 80.8,
            text: "Hi".into(),
            ..Default::default()
        };
        let ctx = Context2d::new();
        paint(&ctx, &[text], 0.0, 0.0, 1.25, None);
        let lists = ctx.take_lists();
        let records = list::records(&lists[0]).unwrap();
        let drawn = records.iter().find(|r| r.op == Op::FillText).unwrap();
        // With no host the ascent is the size and the descent a fifth of it: 101 + 22.5 px.
        assert_eq!(drawn.at(1) * 1.25, 123.0);
    }

    #[test]
    fn a_cell_is_coloured_by_what_is_far_around_it_not_by_itself() {
        // Black but for one white cell, which its own average would leave white.
        let mut pixels = vec![0u8; 120 * 120 * 4];
        for y in 60..72 {
            pixels[(y * 120 + 60) * 4..(y * 120 + 72) * 4].fill(255);
        }
        let screen = whole(&pixels, 120, 120, 1.0);
        let cells = cells(&area(60.0, 60.0, 72.0, 72.0), &screen);
        assert_eq!(cells.len(), 1);
        assert!(cells[0].rgb.iter().all(|&c| c < 64), "{:?}", cells[0].rgb);
    }

    #[test]
    fn a_cell_at_the_edge_averages_only_the_pixels_there_are() {
        // 20 px square: the second column and row of 12 px cells are 8 wide.
        let screen = whole(&[255; 20 * 20 * 4], 20, 20, 1.0);
        let cells = cells(&area(12.0, 12.0, 20.0, 20.0), &screen);
        assert_eq!(cells.len(), 1);
        assert!(
            cells[0].rgb.iter().all(|&c| c >= 255 - GRAIN as u32),
            "{:?}",
            cells[0].rgb
        );
    }

    #[test]
    fn stills_land_on_their_own_pixels_and_share_the_cell_at_their_seam() {
        // 15 px cells. The right still starts at 15.625 px: rounded to 16, just past the left's.
        let screen = screen(
            &[
                (still(0.0, 0.0, 16, 15), 0),
                (still(12.5, 0.0, 15, 15), 255),
            ],
            1.25,
        );
        let white = |columns: u32| columns * 15 * 255;
        assert_eq!(
            screen.sums,
            [
                [0, 0, 0, 15 * 15],
                [white(14), white(14), white(14), 15 * 15],
                [white(1), white(1), white(1), 15],
            ]
        );
    }

    #[test]
    fn a_still_with_no_place_on_the_desktop_is_left_out() {
        let nowhere = ScreenCapture {
            width: 100.0,
            height: 100.0,
            ..Default::default()
        };
        let screen = Screen::new(&[nowhere, still(0.0, 0.0, 12, 12)], 1.0);
        assert_eq!((screen.width, screen.height), (12, 12));
    }

    #[test]
    fn gaps_between_displays_count_for_nothing() {
        // Two black displays, corner to corner; the area spans the gaps beside them.
        let screen = screen(
            &[
                (still(0.0, 0.0, 60, 60), 0),
                (still(120.0, 120.0, 60, 60), 0),
            ],
            1.0,
        );
        let cells = cells(&area(0.0, 0.0, 180.0, 180.0), &screen);
        assert!(cells.iter().any(|c| (c.x, c.y) == (0, 0)));
        assert!(cells.iter().any(|c| (c.x, c.y) == (168, 168)));
        // None where no display is near, and none paler for one that is.
        assert!(!cells.iter().any(|c| (c.x, c.y) == (168, 0)));
        assert!(cells
            .iter()
            .all(|c| c.rgb.iter().all(|&channel| channel <= GRAIN as u32)));
    }

    #[test]
    fn cells_cover_the_area_and_nothing_past_it_at_a_fractional_scale() {
        let pixels = vec![0u8; 200 * 200 * 4];
        let screen = whole(&pixels, 200, 200, 1.25);
        // 38..88 by 13..63 in pixels, dragged from the right.
        let cells = cells(&area(70.4, 10.4, 30.4, 50.4), &screen);
        assert!(cells
            .iter()
            .all(|c| c.x >= 38 && c.x + c.width <= 88 && c.y >= 13 && c.y + c.height <= 63));
        assert_eq!(
            cells.iter().map(|c| c.width * c.height).sum::<usize>(),
            50 * 50
        );
    }
}
