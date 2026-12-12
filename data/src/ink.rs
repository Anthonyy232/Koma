use crate::shapes::{Mark, ScreenCapture, Tool};
use exact_data::storage::{open_read, StorageRoots};
use exact_runner::exact_canvas::{Context2d, DrawError};
use std::{
    hash::{BuildHasher, RandomState},
    io, iter,
};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct CellTotal {
    rgb: [u32; 3],
    pixels: u32,
}

impl CellTotal {
    fn add(&mut self, other: CellTotal) {
        self.rgb
            .iter_mut()
            .zip(other.rgb)
            .for_each(|(t, s)| *t += s);
        self.pixels += other.pixels;
    }
}

pub struct Screen {
    stills: Vec<ScreenCapture>,
    cell_totals_by_row: Vec<CellTotal>,
    columns: usize,
    cell_pixels: usize,
    width_pixels: usize,
    height_pixels: usize,
    scale: f64,
    grain: RandomState,
}

impl Screen {
    pub fn matches(&self, stills: &[ScreenCapture], scale: f64) -> bool {
        self.scale == scale && self.stills == stills
    }

    pub fn read(stills: &[ScreenCapture], roots: &StorageRoots, scale: f64) -> io::Result<Screen> {
        let mut screen = Screen::new(stills, scale);
        for still in stills {
            let Some(at) = pixel_origin(still, scale) else {
                continue;
            };
            let file = open_read(roots, &still.path)?;
            let mut reader = png::Decoder::new(io::BufReader::new(file)).read_info()?;
            if reader.info().size() != (still.width as u32, still.height as u32) {
                return Err(io::Error::other(format!(
                    "{} has unexpected capture dimensions",
                    still.path
                )));
            }
            let size = reader
                .output_buffer_size()
                .ok_or_else(|| io::Error::other("capture is too large"))?;
            let mut pixels = vec![0; size];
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

    fn new(stills: &[ScreenCapture], scale: f64) -> Screen {
        let far = |edge: fn(&ScreenCapture, (usize, usize)) -> usize| {
            stills
                .iter()
                .filter_map(|still| Some(edge(still, pixel_origin(still, scale)?)))
                .max()
                .unwrap_or(0)
        };
        let width_pixels = far(|still, (x, _)| x + still.width as usize);
        let height_pixels = far(|still, (_, y)| y + still.height as usize);
        let cell_pixels = (CELL_POINTS * scale).round() as usize;
        let columns = width_pixels.div_ceil(cell_pixels);
        Screen {
            stills: stills.to_vec(),
            cell_totals_by_row: vec![
                CellTotal::default();
                columns * height_pixels.div_ceil(cell_pixels)
            ],
            columns,
            cell_pixels,
            width_pixels,
            height_pixels,
            scale,
            grain: RandomState::new(),
        }
    }

    fn add(&mut self, (x, y): (usize, usize), width: usize, pixels: &[u8]) {
        let (cell, columns) = (self.cell_pixels, self.columns);
        let first = (cell - x % cell).min(width) * 4;
        for (row, line) in pixels.chunks_exact(width * 4).enumerate() {
            let totals = &mut self.cell_totals_by_row[(y + row) / cell * columns + x / cell..];
            let (head, rest) = line.split_at(first);
            for (total, run) in totals
                .iter_mut()
                .zip(iter::once(head).chain(rest.chunks(cell * 4)))
            {
                let run = run.as_chunks::<4>().0;
                for pixel in run {
                    for channel in 0..3 {
                        total.rgb[channel] += u32::from(pixel[channel]);
                    }
                }
                total.pixels += run.len() as u32;
            }
        }
    }

    fn column(&self, points: f64) -> usize {
        self.pixel(points, self.width_pixels)
    }

    fn row(&self, points: f64) -> usize {
        self.pixel(points, self.height_pixels)
    }

    fn pixel(&self, points: f64, limit: usize) -> usize {
        (points * self.scale).round().clamp(0.0, limit as f64) as usize
    }
}

fn pixel_origin(still: &ScreenCapture, scale: f64) -> Option<(usize, usize)> {
    let pixel = |points: f64| (points * scale).round() as usize;
    let rect = still.screen.client_rect.as_ref()?;
    Some((pixel(rect.x), pixel(rect.y)))
}

pub fn desktop(
    ctx: &Context2d,
    stills: &[ScreenCapture],
    left: f64,
    top: f64,
) -> Result<(), DrawError> {
    ctx.set_image_smoothing_enabled(false);
    for still in stills {
        if let Some(rect) = &still.screen.client_rect {
            ctx.draw_image_with_image_handle_and_dw_and_dh(
                &still.path,
                rect.x - left,
                rect.y - top,
                rect.width,
                rect.height,
            )?;
        }
    }
    Ok(())
}

pub fn paint(
    ctx: &Context2d,
    marks: &[Mark],
    left: f64,
    top: f64,
    scale: f64,
    mut pixelate: impl FnMut(&Mark) -> Result<(), DrawError>,
) -> Result<(), DrawError> {
    ctx.translate(-left, -top)?;
    ctx.set_line_cap("round");
    ctx.set_line_join("round");
    for mark in marks {
        ctx.set_stroke_style_str(&mark.color);
        ctx.set_fill_style_str(&mark.color);
        ctx.set_line_width(mark.stroke_width);
        let (x0, y0, x1, y1) = (mark.x0, mark.y0, mark.x1, mark.y1);
        ctx.begin_path();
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
            Tool::Arrow => arrow(ctx, mark),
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
                ctx.set_font(&format!("600 {}px system-ui", mark.font_size));
                let font = ctx.measure_text(&mark.text)?;
                let descent = font.font_bounding_box_descent;
                let baseline =
                    y0 + (mark.font_size + font.font_bounding_box_ascent - descent) / 2.0;
                ctx.fill_text(&mark.text, x0, (baseline * scale).floor() / scale)?;
            }
            Tool::Pixelate => pixelate(mark)?,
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
    let head = (mark.stroke_width * 4.0 + 6.0).min(length);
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

const CELL_POINTS: f64 = 12.0;
const REACH_CELLS: usize = 2;
const GRAIN_MAX_SHIFT: u64 = 16;

struct PixelCell {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    rgb: [u32; 3],
}

pub fn pixelate(ctx: &Context2d, mark: &Mark, screen: &Screen) {
    let points = |pixels: usize| pixels as f64 / screen.scale;
    for cell in pixel_cells(mark, screen) {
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

fn pixel_cells(mark: &Mark, screen: &Screen) -> Vec<PixelCell> {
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
    let (cell, columns) = (screen.cell_pixels, screen.columns);
    let rows = screen.cell_totals_by_row.len() / columns;
    let mut cells = Vec::new();
    for row in top / cell..=(bottom - 1) / cell {
        for column in left / cell..=(right - 1) / cell {
            let mut total = CellTotal::default();
            for near_row in row.saturating_sub(REACH_CELLS)..(row + REACH_CELLS + 1).min(rows) {
                for near in
                    column.saturating_sub(REACH_CELLS)..(column + REACH_CELLS + 1).min(columns)
                {
                    total.add(screen.cell_totals_by_row[near_row * columns + near]);
                }
            }
            if total.pixels == 0 {
                continue;
            }
            let grain = (screen.grain.hash_one((column, row)) % (GRAIN_MAX_SHIFT + 1)) as u32;
            let rgb = total.rgb.map(|sum| {
                let average = sum / total.pixels;
                if average > 127 {
                    average - grain
                } else {
                    average + grain
                }
            });
            let (x, y) = ((column * cell).max(left), (row * cell).max(top));
            cells.push(PixelCell {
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

    fn screen(stills: &[(ScreenCapture, u8)], scale: f64) -> Screen {
        let captures: Vec<_> = stills.iter().map(|(still, _)| still.clone()).collect();
        let mut screen = Screen::new(&captures, scale);
        for (still, grey) in stills {
            let (width, height) = (still.width as usize, still.height as usize);
            let at = pixel_origin(still, scale).expect("placed");
            screen.add(at, width, &vec![*grey; width * height * 4]);
        }
        screen
    }

    fn whole(pixels: &[u8], width: usize, height: usize, scale: f64) -> Screen {
        let mut screen = Screen::new(&[still(0.0, 0.0, width, height)], scale);
        screen.add((0, 0), width, pixels);
        screen
    }

    fn painted(mark: &Mark, scale: f64) -> Context2d {
        let ctx = Context2d::new();
        paint(&ctx, std::slice::from_ref(mark), 0.0, 0.0, scale, |_| {
            panic!("unexpected pixelation")
        })
        .unwrap();
        ctx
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
            ..area(10.0, 20.0, 30.0, 40.0)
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

    #[test]
    fn a_cell_is_coloured_by_what_is_far_around_it_not_by_itself() {
        let mut pixels = vec![0u8; 120 * 120 * 4];
        for y in 60..72 {
            pixels[(y * 120 + 60) * 4..(y * 120 + 72) * 4].fill(255);
        }
        let screen = whole(&pixels, 120, 120, 1.0);
        let cells = pixel_cells(&area(60.0, 60.0, 72.0, 72.0), &screen);
        assert_eq!(cells.len(), 1);
        assert!(cells[0].rgb.iter().all(|&c| c < 64), "{:?}", cells[0].rgb);
    }

    #[test]
    fn a_cell_at_the_edge_averages_only_the_pixels_there_are() {
        let screen = whole(&[255; 20 * 20 * 4], 20, 20, 1.0);
        let cells = pixel_cells(&area(12.0, 12.0, 20.0, 20.0), &screen);
        assert_eq!(cells.len(), 1);
        assert!(
            cells[0]
                .rgb
                .iter()
                .all(|&c| c >= 255 - GRAIN_MAX_SHIFT as u32),
            "{:?}",
            cells[0].rgb
        );
    }

    #[test]
    fn stills_land_on_their_own_pixels_and_share_the_cell_at_their_seam() {
        let screen = screen(
            &[
                (still(0.0, 0.0, 16, 15), 0),
                (still(12.5, 0.0, 15, 15), 255),
            ],
            1.25,
        );
        let total = |white_columns: u32, pixels: u32| CellTotal {
            rgb: [white_columns * 15 * 255; 3],
            pixels,
        };
        assert_eq!(
            screen.cell_totals_by_row,
            [total(0, 15 * 15), total(14, 15 * 15), total(1, 15)]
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
        assert_eq!((screen.width_pixels, screen.height_pixels), (12, 12));
    }

    #[test]
    fn gaps_between_displays_count_for_nothing() {
        let screen = screen(
            &[
                (still(0.0, 0.0, 60, 60), 0),
                (still(120.0, 120.0, 60, 60), 0),
            ],
            1.0,
        );
        let cells = pixel_cells(&area(0.0, 0.0, 180.0, 180.0), &screen);
        assert!(cells.iter().any(|c| (c.x, c.y) == (0, 0)));
        assert!(!cells.iter().any(|c| (c.x, c.y) == (168, 0)));
    }

    #[test]
    fn cells_cover_the_area_and_nothing_past_it_at_a_fractional_scale() {
        let pixels = vec![0u8; 200 * 200 * 4];
        let screen = whole(&pixels, 200, 200, 1.25);
        let cells = pixel_cells(&area(70.4, 10.4, 30.4, 50.4), &screen);
        assert!(cells
            .iter()
            .all(|c| c.x >= 38 && c.x + c.width <= 88 && c.y >= 13 && c.y + c.height <= 63));
        assert_eq!(
            cells.iter().map(|c| c.width * c.height).sum::<usize>(),
            50 * 50
        );
    }
}
