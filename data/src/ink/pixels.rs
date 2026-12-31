use crate::shapes::{Mark, Point};
use std::hash::{BuildHasher, RandomState};
use std::sync::LazyLock;
use tiny_skia::{Pixmap, PremultipliedColorU8};

const CELL_POINTS: f64 = 12.0;
const REACH_CELLS: usize = 2;
const GRAIN_MAX_SHIFT: u64 = 16;

#[derive(Clone, Copy, Default)]
struct CellTotal {
    rgb: [u64; 3],
    pixels: u64,
}

pub(super) struct Pixels {
    totals: Vec<CellTotal>,
    columns: usize,
    cell: usize,
    offset_x: usize,
    offset_y: usize,
}

impl Pixels {
    pub(super) fn new(image: &Pixmap, region: &Point, scale: f64) -> Self {
        let cell = (CELL_POINTS * scale).round().max(1.0) as usize;
        let offset = |v: f64| ((v * scale).round() as i64).rem_euclid(cell as i64) as usize;
        let (offset_x, offset_y) = (offset(region.x), offset(region.y));
        let width = image.width() as usize;
        let columns = (width + offset_x).div_ceil(cell);
        let rows = (image.height() as usize + offset_y).div_ceil(cell);
        let mut totals = vec![CellTotal::default(); columns * rows];
        for (y, line) in image
            .data()
            .as_chunks::<4>()
            .0
            .chunks_exact(width)
            .enumerate()
        {
            let start = (y + offset_y) / cell * columns;
            let (first, rest) = line.split_at((cell - offset_x).min(width));
            for (total, run) in totals[start..]
                .iter_mut()
                .zip(std::iter::once(first).chain(rest.chunks(cell)))
            {
                let mut rgb = [0u64; 3];
                for &[r, g, b, alpha] in run {
                    if alpha == 0 {
                        continue;
                    }
                    total.pixels += 1;
                    rgb[0] += u64::from(r);
                    rgb[1] += u64::from(g);
                    rgb[2] += u64::from(b);
                }
                for (sum, value) in total.rgb.iter_mut().zip(rgb) {
                    *sum += value;
                }
            }
        }
        Self {
            totals,
            columns,
            cell,
            offset_x,
            offset_y,
        }
    }

    fn color(&self, column: usize, row: usize) -> PremultipliedColorU8 {
        let columns = self.columns;
        let rows = self.totals.len() / columns;
        let left = column.saturating_sub(REACH_CELLS);
        let right = (column + REACH_CELLS + 1).min(columns);
        let mut total = CellTotal::default();
        for y in row.saturating_sub(REACH_CELLS)..(row + REACH_CELLS + 1).min(rows) {
            for value in &self.totals[y * columns + left..y * columns + right] {
                for (sum, channel) in total.rgb.iter_mut().zip(value.rgb) {
                    *sum += channel;
                }
                total.pixels += value.pixels;
            }
        }
        if total.pixels == 0 {
            return PremultipliedColorU8::TRANSPARENT;
        }
        static GRAIN: LazyLock<RandomState> = LazyLock::new(RandomState::new);
        let grain = (GRAIN.hash_one((column, row)) % (GRAIN_MAX_SHIFT + 1)) as u8;
        let [r, g, b] = total.rgb.map(|sum| {
            let average = (sum / total.pixels) as u8;
            if average > 127 {
                average - grain
            } else {
                average + grain
            }
        });
        PremultipliedColorU8::from_rgba(r, g, b, 255).unwrap()
    }

    pub(super) fn paint(&self, image: &mut Pixmap, mark: &Mark, region: &Point, scale: f64) {
        let width = image.width() as usize;
        let height = image.height() as usize;
        let x = |v: f64| (((v - region.x) * scale).round() as usize).min(width) + self.offset_x;
        let y = |v: f64| (((v - region.y) * scale).round() as usize).min(height) + self.offset_y;
        let (left, right) = (x(mark.x0.min(mark.x1)), x(mark.x0.max(mark.x1)));
        let (top, bottom) = (y(mark.y0.min(mark.y1)), y(mark.y0.max(mark.y1)));
        let cell = self.cell;
        let pixels = image.pixels_mut();
        for row in top / cell..bottom.div_ceil(cell) {
            let y0 = top.max(row * cell) - self.offset_y;
            let y1 = bottom.min((row + 1) * cell) - self.offset_y;
            for column in left / cell..right.div_ceil(cell) {
                let x0 = left.max(column * cell) - self.offset_x;
                let x1 = right.min((column + 1) * cell) - self.offset_x;
                let color = self.color(column, row);
                for y in y0..y1 {
                    pixels[y * width + x0..y * width + x1].fill(color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::Tool;
    use tiny_skia::Color;

    fn redact(image: &mut Pixmap, bounds: [f64; 4], scale: f64) {
        let [x0, y0, x1, y1] = bounds;
        let mark = Mark {
            tool: Tool::Pixelate,
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        };
        let region = Point { x: 0., y: 0. };
        crate::ink::Ink::default()
            .paint(image, &[mark], &region, scale)
            .unwrap();
    }

    #[test]
    fn a_bright_cell_is_averaged_with_its_surroundings() {
        let mut image = Pixmap::new(120, 120).unwrap();
        image.fill(Color::BLACK);
        for y in 60..72 {
            image.data_mut()[(y * 120 + 60) * 4..(y * 120 + 72) * 4].fill(255);
        }
        redact(&mut image, [60., 60., 72., 72.], 1.);
        assert!((10..=26).contains(&image.pixel(60, 60).unwrap().red()));
    }

    #[test]
    fn gaps_between_displays_do_not_darken_nearby_cells() {
        let mut image = Pixmap::new(120, 12).unwrap();
        image.data_mut()[..48].fill(255);
        redact(&mut image, [0., 0., 120., 12.], 1.);
        assert!(image.pixel(0, 0).unwrap().red() >= 239);
        assert_eq!(image.pixel(119, 0).unwrap().alpha(), 0);
    }

    #[test]
    fn partial_edge_cells_are_weighted_by_their_pixel_count() {
        let mut image = Pixmap::new(20, 20).unwrap();
        image.fill(Color::BLACK);
        image.data_mut()[12 * 20 * 4..].fill(255);
        redact(&mut image, [12., 12., 20., 20.], 1.);
        assert!((102..=118).contains(&image.pixel(19, 19).unwrap().red()));
    }

    #[test]
    fn reversed_fractional_bounds_cover_only_the_selected_pixels() {
        let mut image = Pixmap::new(200, 200).unwrap();
        image.fill(Color::BLACK);
        for (i, p) in image
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            if i % 2 == 0 {
                p.fill(255);
            }
        }
        let before = image.clone();
        redact(&mut image, [70.4, 10.4, 30.4, 50.4], 1.25);
        for (i, pixel) in image.pixels().iter().enumerate() {
            let inside = (38..88).contains(&(i % 200)) && (13..63).contains(&(i / 200));
            assert_eq!(*pixel != before.pixels()[i], inside);
        }
    }
}
