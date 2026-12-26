use crate::shapes::{DOMRect, ScreenCapture};
use exact_data::storage::{open_read, StorageRoots};
use exact_runner::exact_canvas::{Context2d, DrawError};
use std::{
    fs::File,
    hash::{BuildHasher, RandomState},
    io, iter,
};

const CELL_POINTS: f64 = 12.0;
const REACH_CELLS: usize = 2;
const GRAIN_MAX_SHIFT: u64 = 16;
const PAINT_BATCH: usize = 1024;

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

#[derive(Default)]
struct Rows {
    read: usize,
    reader: Option<Box<png::Reader<io::BufReader<File>>>>,
}

impl Rows {
    fn read_until(
        &mut self,
        still: &ScreenCapture,
        roots: &StorageRoots,
        end: usize,
        mut add: impl FnMut(usize, &[u8]),
    ) -> io::Result<()> {
        let height = still.height as usize;
        let end = end.min(height);
        if end <= self.read {
            return Ok(());
        }
        let reader = if let Some(reader) = &mut self.reader {
            reader
        } else {
            let file = open_read(roots, &still.path)?;
            let reader = png::Decoder::new(io::BufReader::new(file)).read_info()?;
            if reader.info().size() != (still.width as u32, still.height as u32) {
                return Err(io::Error::other(format!(
                    "{} has unexpected capture dimensions",
                    still.path
                )));
            }
            if reader.output_color_type() != (png::ColorType::Rgba, png::BitDepth::Eight) {
                return Err(io::Error::other(format!(
                    "{} is not 8-bit RGBA",
                    still.path
                )));
            }
            if reader.info().interlaced || reader.info().animation_control.is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} is an interlaced or animated PNG", still.path),
                ));
            }
            self.reader.insert(Box::new(reader))
        };
        while self.read < end {
            let row = reader
                .next_row()?
                .ok_or_else(|| io::Error::other("missing capture row"))?;
            add(self.read, row.data());
            self.read += 1;
        }
        if self.read == height {
            reader.finish()?;
            self.reader = None;
        }
        Ok(())
    }
}

pub(super) struct Pixels {
    pub(super) scale: f64,
    rows: Vec<Rows>,
    grid: Grid,
}

struct Grid {
    cell_totals_by_row: Vec<CellTotal>,
    columns: usize,
    cell_pixels: usize,
    width_pixels: usize,
    height_pixels: usize,
    grain: RandomState,
}

impl Pixels {
    pub(super) fn new(stills: &[ScreenCapture], scale: f64) -> Pixels {
        let (mut width_pixels, mut height_pixels) = (0, 0);
        for still in stills {
            if let Some((x, y)) = pixel_origin(still, scale) {
                width_pixels = width_pixels.max(x + still.width as usize);
                height_pixels = height_pixels.max(y + still.height as usize);
            }
        }
        let cell_pixels = (CELL_POINTS * scale).round().max(1.0) as usize;
        let columns = width_pixels.div_ceil(cell_pixels);
        Pixels {
            rows: stills.iter().map(|_| Rows::default()).collect(),
            scale,
            grid: Grid {
                cell_totals_by_row: Vec::new(),
                columns,
                cell_pixels,
                width_pixels,
                height_pixels,
                grain: RandomState::new(),
            },
        }
    }

    fn load(
        &mut self,
        roots: &StorageRoots,
        stills: &[ScreenCapture],
        area: Area,
    ) -> io::Result<()> {
        let cell = self.grid.cell_pixels;
        let reach = REACH_CELLS * cell;
        let left = (area.left / cell * cell).saturating_sub(reach);
        let right = area.right.div_ceil(cell) * cell + reach;
        let top = (area.top / cell * cell).saturating_sub(reach);
        let bottom = area.bottom.div_ceil(cell) * cell + reach;
        for (still, rows) in stills.iter().zip(&mut self.rows) {
            let Some((x, y)) = pixel_origin(still, self.scale) else {
                continue;
            };
            let width = still.width as usize;
            if x >= right || x + width <= left || y >= bottom || y + still.height as usize <= top {
                continue;
            }
            rows.read_until(still, roots, bottom - y, |row, pixels| {
                self.grid.add_row((x, y + row), pixels)
            })?;
        }
        Ok(())
    }

    fn area(&self, [left, top, right, bottom]: [f64; 4]) -> Area {
        let pixel = |v: f64, limit| ((v * self.scale).round() as usize).min(limit);
        Area {
            left: pixel(left, self.grid.width_pixels),
            top: pixel(top, self.grid.height_pixels),
            right: pixel(right, self.grid.width_pixels),
            bottom: pixel(bottom, self.grid.height_pixels),
        }
    }
}

impl Grid {
    fn add_row(&mut self, (x, y): (usize, usize), pixels: &[u8]) {
        let cell = self.cell_pixels;
        let start = y / cell * self.columns;
        let end = start + self.columns;
        if end > self.cell_totals_by_row.len() {
            self.cell_totals_by_row.resize(end, CellTotal::default());
        }
        let totals = &mut self.cell_totals_by_row[start + x / cell..end];
        let pixels = pixels.as_chunks::<4>().0;
        let (head, rest) = pixels.split_at((cell - x % cell).min(pixels.len()));
        for (total, run) in totals
            .iter_mut()
            .zip(iter::once(head).chain(rest.chunks(cell)))
        {
            let mut rgb = [0; 3];
            for &[r, g, b, _] in run {
                rgb[0] += u32::from(r);
                rgb[1] += u32::from(g);
                rgb[2] += u32::from(b);
            }
            total.add(CellTotal {
                rgb,
                pixels: run.len() as u32,
            });
        }
    }
}

fn pixel_origin(still: &ScreenCapture, scale: f64) -> Option<(usize, usize)> {
    let pixel = |points: f64| (points * scale).round() as usize;
    let rect = still.screen.client_rect.as_ref()?;
    Some((pixel(rect.x), pixel(rect.y)))
}

#[derive(Clone, Copy)]
struct Area {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Area {
    fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    fn excluding(self, other: Area) -> impl Iterator<Item = Area> {
        let top = other.top.clamp(self.top, self.bottom);
        let bottom = other.bottom.clamp(self.top, self.bottom);
        let left = other.left.clamp(self.left, self.right);
        let right = other.right.clamp(self.left, self.right);
        [
            Area {
                bottom: top,
                ..self
            },
            Area {
                top: bottom,
                ..self
            },
            Area {
                top,
                bottom,
                right: left,
                ..self
            },
            Area {
                top,
                bottom,
                left: right,
                ..self
            },
        ]
        .into_iter()
        .filter(|a| !a.is_empty())
    }

    fn columns(self, n: usize) -> std::ops::Range<usize> {
        self.left / n..self.right.div_ceil(n)
    }

    fn rows(self, n: usize) -> std::ops::Range<usize> {
        self.top / n..self.bottom.div_ceil(n)
    }
}

impl Grid {
    fn color(&self, column: usize, row: usize) -> Option<[u8; 3]> {
        let columns = self.columns;
        let rows = self.cell_totals_by_row.len() / columns;
        let left = column.saturating_sub(REACH_CELLS);
        let right = (column + REACH_CELLS + 1).min(columns);
        let mut total = CellTotal::default();
        for y in row.saturating_sub(REACH_CELLS)..(row + REACH_CELLS + 1).min(rows) {
            for &value in &self.cell_totals_by_row[y * columns + left..y * columns + right] {
                total.add(value);
            }
        }
        if total.pixels == 0 {
            return None;
        }
        let grain = (self.grain.hash_one((column, row)) % (GRAIN_MAX_SHIFT + 1)) as u8;
        Some(total.rgb.map(|sum| {
            let average = (sum / total.pixels) as u8;
            if average > 127 {
                average - grain
            } else {
                average + grain
            }
        }))
    }

    fn visit(&self, area: Area, mut visit: impl FnMut(Area, [u8; 3])) {
        let cell = self.cell_pixels;
        for row in area.rows(cell) {
            for column in area.columns(cell) {
                if let Some(rgb) = self.color(column, row) {
                    visit(
                        Area {
                            left: (column * cell).max(area.left),
                            top: (row * cell).max(area.top),
                            right: ((column + 1) * cell).min(area.right),
                            bottom: ((row + 1) * cell).min(area.bottom),
                        },
                        rgb,
                    );
                }
            }
        }
    }
}

impl Pixels {
    pub(super) fn uncovered(
        &self,
        previous: [f64; 4],
        current: [f64; 4],
    ) -> impl Iterator<Item = DOMRect> + use<> {
        let scale = self.scale;
        self.area(previous)
            .excluding(self.area(current))
            .map(move |r| DOMRect {
                x: r.left as f64 / scale,
                y: r.top as f64 / scale,
                width: (r.right - r.left) as f64 / scale,
                height: (r.bottom - r.top) as f64 / scale,
            })
    }

    pub(super) fn paint(
        &mut self,
        ctx: &Context2d,
        stills: &[ScreenCapture],
        bounds: [f64; 4],
        roots: &StorageRoots,
    ) -> Result<(), DrawError> {
        let area = self.area(bounds);
        if !area.is_empty() {
            self.load(roots, stills, area).map_err(|e| e.to_string())?;
        }
        self.paint_cells(ctx, area);
        Ok(())
    }

    fn paint_cells(&self, ctx: &Context2d, area: Area) {
        if area.is_empty() {
            return;
        }
        let points = |v: usize| v as f64 / self.scale;
        let size = self.grid.cell_pixels;
        let count = area.columns(size).len() * area.rows(size).len();
        let mut cells = Vec::with_capacity(count.min(PAINT_BATCH));
        let draw = |cells: &mut Vec<([u8; 3], Area)>| {
            let sample = &cells[..cells.len().min(GRAIN_MAX_SHIFT as usize + 2)];
            if sample
                .iter()
                .enumerate()
                .any(|(i, (color, _))| sample[..i].iter().any(|(other, _)| color == other))
            {
                cells.sort_unstable_by_key(|&([r, g, b], _)| u32::from_le_bytes([r, g, b, 0]));
            }
            for group in cells.chunk_by(|a, b| a.0 == b.0) {
                let rgb = group[0].0;
                let mut style = *b"#000000";
                let hex = b"0123456789abcdef";
                for (pair, channel) in style[1..].as_chunks_mut::<2>().0.iter_mut().zip(rgb) {
                    pair[0] = hex[(channel >> 4) as usize];
                    pair[1] = hex[(channel & 15) as usize];
                }
                ctx.set_fill_style_str(str::from_utf8(&style).unwrap());
                for (_, cell) in group {
                    ctx.fill_rect(
                        points(cell.left),
                        points(cell.top),
                        points(cell.right - cell.left),
                        points(cell.bottom - cell.top),
                    );
                }
            }
            cells.clear();
        };
        self.grid.visit(area, |cell, rgb| {
            cells.push((rgb, cell));
            if cells.len() == cells.capacity() {
                draw(&mut cells);
            }
        });
        draw(&mut cells);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_runner::exact_canvas::list::{self, Op};

    #[derive(Debug, PartialEq)]
    struct PixelCell {
        x: usize,
        y: usize,
        width: usize,
        height: usize,
        rgb: [u8; 3],
    }

    fn pixel_cells(bounds: &[f64; 4], screen: &Pixels) -> Vec<PixelCell> {
        let mut cells = Vec::new();
        screen.grid.visit(screen.area(*bounds), |a, rgb| {
            cells.push(PixelCell {
                x: a.left,
                y: a.top,
                width: a.right - a.left,
                height: a.bottom - a.top,
                rgb,
            })
        });
        cells
    }

    fn area(x0: f64, y0: f64, x1: f64, y1: f64) -> [f64; 4] {
        [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]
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

    impl Grid {
        fn add_image(&mut self, (x, y): (usize, usize), width: usize, pixels: &[u8]) {
            for (row, line) in pixels.chunks_exact(width * 4).enumerate() {
                self.add_row((x, y + row), line);
            }
        }
    }

    fn screen(stills: &[(ScreenCapture, u8)], scale: f64) -> Pixels {
        let captures: Vec<_> = stills.iter().map(|(still, _)| still.clone()).collect();
        let mut screen = Pixels::new(&captures, scale);
        for (still, grey) in stills {
            let (width, height) = (still.width as usize, still.height as usize);
            let at = pixel_origin(still, scale).expect("placed");
            screen
                .grid
                .add_image(at, width, &vec![*grey; width * height * 4]);
        }
        screen
    }

    fn whole(pixels: &[u8], width: usize, height: usize, scale: f64) -> Pixels {
        let mut screen = Pixels::new(&[still(0.0, 0.0, width, height)], scale);
        screen.grid.add_image((0, 0), width, pixels);
        screen
    }

    #[test]
    fn pixelation_rejects_interlaced_and_animated_captures_before_the_first_row() {
        let dir = std::env::temp_dir();
        let roots = StorageRoots::new("", "", &dir);
        let name = format!("koma-format-{}.png", std::process::id());
        let path = dir.join(&name);
        let mut capture = still(0., 0., 1, 1);
        capture.path = format!("app:/tmp/{name}");
        for interlaced in [true, false] {
            let mut info = png::Info::with_size(1, 1);
            info.color_type = png::ColorType::Rgba;
            info.interlaced = interlaced;
            let mut encoder = png::Encoder::with_info(File::create(&path).unwrap(), info).unwrap();
            if !interlaced {
                encoder.set_animated(1, 0).unwrap();
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[0, 0, 0, 255]).unwrap();
            writer.finish().unwrap();

            let mut rows = Rows::default();
            let result = rows.read_until(&capture, &roots, 1, |_, _| {});
            std::fs::remove_file(&path).unwrap();
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
            assert_eq!(rows.read, 0);
        }
    }

    #[test]
    fn streamed_rows_preserve_colour_and_partial_cells_across_a_display_offset() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("koma-rows-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("rows.png");
        let pixels: Vec<_> = (0..19 * 203)
            .flat_map(|i| [i as u8, (i / 19) as u8, 240, 255])
            .collect();
        let mut encoder = png::Encoder::new(fs::File::create(&path).unwrap(), 19, 203);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixels).unwrap();
        writer.finish().unwrap();
        let (x, y) = (7, 11);
        let mut capture = still(x as f64, y as f64, 19, 203);
        capture.path = "app:/tmp/rows.png".into();
        let captures = [capture];
        let mut screen = Pixels::new(&captures, 1.0);
        let roots = StorageRoots::new("", "", &dir);
        let top = area(7.0, 11.0, 26.0, 34.0);
        let ctx = Context2d::new();
        screen.paint(&ctx, &captures, top, &roots).unwrap();
        assert_eq!(screen.rows[0].read, 60 - y);
        assert_eq!(screen.grid.cell_totals_by_row.len(), 5 * 3);
        let before = pixel_cells(&top, &screen);
        let mark = area(7.0, 11.0, 26.0, 214.0);
        let ctx = Context2d::new();
        screen.paint(&ctx, &captures, mark, &roots).unwrap();
        assert_eq!(screen.rows[0].read, 203);
        assert!(screen.rows[0].reader.is_none());
        assert_eq!(before, pixel_cells(&top, &screen));
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
        let mut expected = [CellTotal::default(); 18 * 3];
        for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
            let cell = (y + i / 19) / 12 * 3 + (x + i % 19) / 12;
            expected[cell].add(CellTotal {
                rgb: [pixel[0].into(), pixel[1].into(), pixel[2].into()],
                pixels: 1,
            });
        }
        assert_eq!(screen.grid.cell_totals_by_row, expected);

        let mut drawn = Vec::new();
        let mut rgb = [0; 3];
        for commands in ctx.take_lists() {
            for op in list::records(&commands).unwrap() {
                match op.op {
                    Op::FillColor => {
                        assert_eq!(op.at(3), 1.0);
                        rgb = [0, 1, 2].map(|i| op.at(i) as u8);
                    }
                    Op::FillRect => drawn.push(PixelCell {
                        x: op.at(0) as usize,
                        y: op.at(1) as usize,
                        width: op.at(2) as usize,
                        height: op.at(3) as usize,
                        rgb,
                    }),
                    _ => {}
                }
            }
        }
        drawn.sort_unstable_by_key(|cell| (cell.y, cell.x));
        assert_eq!(drawn, pixel_cells(&mark, &screen));
    }

    #[test]
    fn changed_strips_cover_every_unshared_pixel_exactly_once() {
        let mut areas = Vec::new();
        for top in 0..=4 {
            for bottom in top..=4 {
                for left in 0..=4 {
                    for right in left..=4 {
                        areas.push(Area {
                            left,
                            top,
                            right,
                            bottom,
                        });
                    }
                }
            }
        }
        let contains =
            |a: Area, x, y| (a.left..a.right).contains(&x) && (a.top..a.bottom).contains(&y);
        for &a in &areas {
            for &b in &areas {
                let mut visits = [[0u8; 4]; 4];
                for r in a.excluding(b) {
                    for row in &mut visits[r.top..r.bottom] {
                        for count in &mut row[r.left..r.right] {
                            *count += 1;
                        }
                    }
                }
                for (y, row) in visits.iter().enumerate() {
                    for (x, &count) in row.iter().enumerate() {
                        assert_eq!(count, u8::from(contains(a, x, y) && !contains(b, x, y)));
                    }
                }
            }
        }
    }

    #[test]
    fn clipped_redactions_between_strokes_use_whole_pixel_fills() {
        use crate::ink::{Layer, Screen, SKETCH};
        use crate::shapes::{Mark, Tool};
        use exact_runner::exact_canvas::{Causes, Frame};

        let mut screen = Screen::new(vec![still(0., 0., 48, 24)], 1.);
        screen.pixels.grid.add_image((0, 0), 48, &[80; 48 * 24 * 4]);
        screen.pixels.rows[0].read = 24;
        let frame = Frame {
            cause: Causes::MOUNT,
            width: 48.,
            height: 24.,
            scale: 1.,
            ..Frame::default()
        };
        let mark = |tool| Mark {
            tool,
            color: "#123456".into(),
            stroke_width: 2.,
            x1: 48.,
            y1: 24.,
            ..Mark::default()
        };
        let layer = Layer {
            marks: vec![mark(Tool::Line), mark(Tool::Pixelate), mark(Tool::Line)],
            visible: DOMRect {
                x: 14.,
                y: 4.,
                width: 8.,
                height: 6.,
            },
            region: DOMRect {
                width: 48.,
                height: 24.,
                ..DOMRect::default()
            },
        };
        let ctx = Context2d::new();
        screen
            .draw(&ctx, &frame, layer, SKETCH, &StorageRoots::new("", "", ""))
            .unwrap();
        let mut clipped = false;
        let mut drawn = vec![];
        for list in ctx.take_lists() {
            for record in list::records(&list).unwrap() {
                match record.op {
                    Op::Clip => clipped = true,
                    Op::Restore => clipped = false,
                    Op::FillRect => {
                        assert_eq!(record.operands().collect::<Vec<_>>(), [14., 4., 8., 6.]);
                        drawn.push((record.op, clipped));
                    }
                    Op::Stroke => drawn.push((record.op, clipped)),
                    _ => {}
                }
            }
        }
        assert_eq!(
            drawn,
            [
                (Op::Stroke, true),
                (Op::FillRect, false),
                (Op::Stroke, true)
            ]
        );
    }

    #[test]
    fn only_nearby_displays_and_changed_strips_are_touched() {
        use crate::ink::{Layer, Screen};
        use crate::shapes::{Mark, Tool};
        use exact_runner::exact_canvas::{Causes, Frame};

        let mut screen = Screen::new(
            vec![still(0., 0., 1200, 600), still(1200., 0., 1200, 600)],
            1.0,
        );
        screen
            .pixels
            .grid
            .add_image((0, 0), 1200, &vec![120; 1200 * 600 * 4]);
        screen.pixels.rows[0].read = 600;
        let ctx = Context2d::new();
        let roots = StorageRoots::new("", "", "");
        let region = DOMRect {
            width: 1200.,
            height: 600.,
            ..Default::default()
        };
        let frame = Frame {
            cause: Causes::ARGS,
            width: region.width,
            height: region.height,
            scale: 1.,
            ..Default::default()
        };
        let mut draw = |right, bottom| {
            let redaction = Mark {
                tool: Tool::Pixelate,
                x1: right,
                y1: bottom,
                ..Default::default()
            };
            let layer = Layer {
                marks: vec![redaction],
                region: region.clone(),
                visible: region.clone(),
            };
            screen.draw(&ctx, &frame, layer, "sketch", &roots).unwrap();
            let lists = ctx.take_lists();
            let (mut fills, mut clears, mut colors) = (0usize, 0, 0);
            for list in &lists {
                for record in list::records(list).unwrap() {
                    match record.op {
                        Op::FillColor => colors += 1,
                        Op::FillRect => fills += 1,
                        Op::ClearRect => clears += 1,
                        _ => {}
                    }
                }
            }
            let batches = fills.div_ceil(PAINT_BATCH);
            assert!(colors <= batches * (GRAIN_MAX_SHIFT as usize + 1));
            (fills, clears)
        };
        assert_eq!(draw(1152., 600.), (4800, 1));
        assert_eq!(draw(1152., 600.), (0, 0));
        assert_eq!(draw(1153., 600.), (50, 0));
        assert_eq!(draw(1152., 600.), (0, 1));
        assert_eq!(screen.pixels.rows[1].read, 0);
        assert!(!screen.complete("ink"));
    }

    #[test]
    #[ignore = "release benchmark"]
    fn capture_workloads() {
        use crate::ink::bounds;
        use std::{fs, hint::black_box, time::Instant};

        fn median(mut run: impl FnMut()) -> std::time::Duration {
            run();
            let mut times = [std::time::Duration::ZERO; 9];
            for time in &mut times {
                let start = Instant::now();
                run();
                *time = start.elapsed();
            }
            times.sort();
            times[4]
        }

        let dir = std::env::temp_dir().join(format!("koma-bench-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let roots = StorageRoots::new("", "", &dir);
        let file = dir.join("screen.png");
        let hero = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../.github/readme/hero-dark.png"
        );
        let mut reader = png::Decoder::new(io::BufReader::new(fs::File::open(hero).unwrap()))
            .read_info()
            .unwrap();
        let mut source = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut source).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        for (width, height) in [(1920, 1080), (3840, 2160)] {
            let mut pixels = vec![0; width * height * 4];
            for (line, original) in pixels
                .chunks_exact_mut(width * 4)
                .zip(source.chunks_exact(info.line_size).cycle())
            {
                for tile in line.chunks_mut(original.len()) {
                    tile.copy_from_slice(&original[..tile.len()]);
                }
            }
            let encode = || {
                let mut bytes = Vec::new();
                let mut encoder = png::Encoder::new(&mut bytes, width as u32, height as u32);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_compression(png::Compression::Fast);
                encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
                let mut writer = encoder.write_header().unwrap();
                writer.write_image_data(&pixels).unwrap();
                writer.finish().unwrap();
                bytes
            };
            let bytes = encode();
            fs::write(&file, &bytes).unwrap();
            let copy = dir.join("save.png");
            let picture = dir.join("picture.png");
            let reencoded = median(|| {
                fs::write(&picture, encode()).unwrap();
                fs::copy(&picture, &copy).unwrap();
            });
            let direct = median(|| {
                fs::copy(&file, &copy).unwrap();
            });
            assert_eq!(fs::read(&picture).unwrap(), fs::read(&copy).unwrap());
            eprintln!("{width}x{height} save proxy reencoded={reencoded:?} direct={direct:?}");
            fs::remove_file(copy).unwrap();
            fs::remove_file(picture).unwrap();
            let mut capture = still(0.0, 0.0, width, height);
            capture.path = "app:/tmp/screen.png".into();
            let captures = [capture];
            let full = area(0.0, 0.0, width as f64, height as f64);
            let small = area(35.0, 43.0, 355.0, 115.0);
            let read = |bounds| {
                let mut screen = Pixels::new(&captures, 1.0);
                screen.load(&roots, &captures, screen.area(bounds)).unwrap();
                screen
            };
            let mut screen = read(full);
            let mut redraw = |bounds| {
                let ctx = Context2d::new();
                median(|| {
                    screen.paint(&ctx, &captures, bounds, &roots).unwrap();
                    black_box(ctx.take_lists());
                })
            };
            eprintln!("{width}x{height} PNG={} encode={:?} read={:?} small_read={:?} small={:?} full={:?}",
                bytes.len(),median(||{black_box(encode());}),median(||{black_box(read(full));}),median(||{black_box(read(small));}),redraw(small),redraw(full));
            let ctx = Context2d::new();
            let mut strip = full;
            strip[2] -= 10.0;
            screen.paint(&ctx, &captures, strip, &roots).unwrap();
            black_box(ctx.take_lists());
            let extend = median(|| {
                let previous = strip;
                strip[2] += 1.0;
                for dirty in screen.uncovered(strip, previous) {
                    screen
                        .paint(&ctx, &captures, bounds(&dirty), &roots)
                        .unwrap();
                }
                black_box(ctx.take_lists());
            });
            assert_eq!(strip, full);
            eprintln!("{width}x{height} extend_pixelation_by_one_column={extend:?}");
        }
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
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
                .all(|&c| c >= 255 - GRAIN_MAX_SHIFT as u8),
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
            screen.grid.cell_totals_by_row,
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
        let screen = Pixels::new(&[nowhere, still(0.0, 0.0, 12, 12)], 1.0);
        assert_eq!(
            (screen.grid.width_pixels, screen.grid.height_pixels),
            (12, 12)
        );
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
