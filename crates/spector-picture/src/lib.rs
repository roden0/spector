//! Turns photos into pictures made of characters, with the look of 8-bit computers.
//!
//! Each character is divided into dots, and all its dots share two colours of the palette.

mod color;
mod prepare;

use image::{DynamicImage, Rgb as Pixel, RgbImage};
use spector_core::{Blocks, Display};

use color::Lab;
pub use color::Rgb;

/// One character for each combination of filled dots: 1 is the top left one, 2 the top
/// right, 4 the bottom left and 8 the bottom right.
const SYMBOLS: [char; 16] = [
    ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
];

/// Order in which dots change colour as an area gets lighter.
const DITHER: [[f32; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];
/// Enough to soften the edges between tones. More fills plain areas with noise.
const DITHER_STRENGTH: f32 = 0.07;

/// Photos are duller than the palettes.
const SATURATION: f32 = 1.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub symbol: char,
    pub foreground: Rgb,
    pub background: Rgb,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub columns: u16,
    pub rows: u16,
    /// Row by row.
    pub cells: Vec<Cell>,
}

/// Converts `image` into the largest picture that fits, keeping its proportions.
pub fn convert(image: &DynamicImage, display: Display, columns: u16, rows: u16) -> Picture {
    let (columns, rows) = fit(image, columns, rows.min(display.rows));
    let across = match display.blocks {
        Blocks::Quadrants => 2,
        Blocks::Halves => 1,
    };
    let width = usize::from(columns) * across;
    // Averages the area of each dot, so that neighbours do not blur into each other.
    let small = image.thumbnail_exact(width as u32, u32::from(rows) * 2);
    let mut pixels: Vec<Lab> = small
        .to_rgba8()
        .pixels()
        .map(|pixel| {
            let [r, g, b, alpha] = pixel.0;
            // Transparent parts become black, like the screen.
            Lab::from([r, g, b].map(|c| (u16::from(c) * u16::from(alpha) / 255) as u8))
        })
        .collect();
    enhance(&mut pixels);
    if display.prepare {
        prepare::prepare(&mut pixels);
    }
    let colors = color::colors(display.palette, &pixels);
    let labs: Vec<Lab> = colors.iter().map(|color| Lab::from(*color)).collect();
    if display.dither {
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let threshold = DITHER[index / width % 4][index % width % 4];
            pixel.l += ((threshold + 0.5) / 16.0 - 0.5) * DITHER_STRENGTH;
        }
    }

    let mut cells = Vec::with_capacity(usize::from(columns) * usize::from(rows));
    for row in 0..usize::from(rows) {
        for column in 0..usize::from(columns) {
            let dot = |x: usize, y: usize| {
                pixels[(row * 2 + y) * width + column * across + x.min(across - 1)]
            };
            let dots = [dot(0, 0), dot(1, 0), dot(0, 1), dot(1, 1)];
            let (filled, foreground, background) = best_cell(dots, &labs);
            cells.push(Cell {
                symbol: SYMBOLS[filled],
                foreground: colors[foreground],
                background: colors[background],
            });
        }
    }
    Picture {
        columns,
        rows,
        cells,
    }
}

/// Columns and rows for the image. Characters are twice as high as they are wide.
fn fit(image: &DynamicImage, max_columns: u16, max_rows: u16) -> (u16, u16) {
    let (max_columns, max_rows) = (max_columns.max(1), max_rows.max(1));
    let proportion = 2.0 * image.width() as f32 / image.height().max(1) as f32;
    let columns = (f32::from(max_rows) * proportion).round() as u16;
    if columns <= max_columns {
        (columns.max(1), max_rows)
    } else {
        let rows = (f32::from(max_columns) / proportion).round() as u16;
        (max_columns, rows.clamp(1, max_rows))
    }
}

/// Stretches the contrast to use the whole palette, and makes colours stronger.
fn enhance(pixels: &mut [Lab]) {
    let mut levels: Vec<f32> = pixels.iter().map(|pixel| pixel.l).collect();
    levels.sort_by(f32::total_cmp);
    let margin = levels.len() / 100;
    let (dark, light) = (levels[margin], levels[levels.len() - 1 - margin]);
    // An image with a single tone, or almost, is meant to be like that.
    let stretch = if light - dark < 0.1 {
        1.0
    } else {
        (1.0 / (light - dark)).min(1.8)
    };
    let (middle, target) = if stretch > 1.0 {
        // Dark scenes stay dark: they are moved only as far as needed.
        let middle = f32::midpoint(dark, light);
        let reach = (light - dark) * stretch / 2.0;
        (middle, middle.clamp(reach.min(0.5), 1.0 - reach.min(0.5)))
    } else {
        (0.0, 0.0)
    };
    for pixel in pixels {
        pixel.l = (pixel.l - middle) * stretch + target;
        pixel.a *= SATURATION;
        pixel.b *= SATURATION;
    }
}

/// The two colours that best draw four dots, and which dots take the first one.
fn best_cell(dots: [Lab; 4], colors: &[Lab]) -> (usize, usize, usize) {
    let distances = dots.map(|dot| {
        let to_each = colors.iter().map(|color| dot.distance(*color));
        to_each.collect::<Vec<f32>>()
    });
    let mut best = (f32::INFINITY, (0, 0, 0));
    for foreground in 0..colors.len() {
        for background in 0..=foreground {
            let mut error = 0.0;
            let mut filled = 0;
            for (index, distance) in distances.iter().enumerate() {
                if distance[foreground] < distance[background] {
                    filled |= 1 << index;
                    error += distance[foreground];
                } else {
                    error += distance[background];
                }
            }
            if error < best.0 {
                best = (error, (filled, foreground, background));
            }
        }
    }
    best.1
}

impl Picture {
    pub fn cell(&self, column: u16, row: u16) -> Cell {
        self.cells[usize::from(row) * usize::from(self.columns) + usize::from(column)]
    }

    /// Draws the picture as an image, with the proportions it has in a terminal.
    pub fn to_image(&self) -> RgbImage {
        const WIDTH: u32 = 8;
        const HEIGHT: u32 = 16;
        let size = (
            u32::from(self.columns) * WIDTH,
            u32::from(self.rows) * HEIGHT,
        );
        RgbImage::from_fn(size.0, size.1, |x, y| {
            let cell = self.cell((x / WIDTH) as u16, (y / HEIGHT) as u16);
            let right = u32::from(x % WIDTH >= WIDTH / 2);
            let bottom = u32::from(y % HEIGHT >= HEIGHT / 2);
            let filled = SYMBOLS.iter().position(|symbol| *symbol == cell.symbol);
            let is_filled = filled.unwrap_or(0) >> (right + 2 * bottom) & 1 == 1;
            Pixel(if is_filled {
                cell.foreground
            } else {
                cell.background
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use spector_core::Palette;

    use super::*;

    fn gradient(width: u32, height: u32) -> DynamicImage {
        DynamicImage::from(RgbImage::from_fn(width, height, |x, y| {
            Pixel([(x * 255 / width) as u8, (y * 255 / height) as u8, 120])
        }))
    }

    fn colors_of(picture: &Picture) -> BTreeSet<Rgb> {
        let cells = picture.cells.iter();
        cells.flat_map(|c| [c.foreground, c.background]).collect()
    }

    #[test]
    fn keeps_the_proportions_within_the_space() {
        let display = Display::default();
        let size = |image: &DynamicImage, columns, rows| {
            let picture = convert(image, display, columns, rows);
            assert_eq!(
                picture.cells.len(),
                usize::from(picture.columns) * usize::from(picture.rows)
            );
            (picture.columns, picture.rows)
        };
        assert_eq!(size(&gradient(400, 200), 100, 10), (40, 10));
        assert_eq!(size(&gradient(400, 200), 20, 10), (20, 5));
        assert_eq!(size(&gradient(400, 200), 200, 100), (88, 22));
        assert_eq!(size(&gradient(1, 500), 80, 10), (1, 10));
        assert_eq!(size(&gradient(500, 1), 80, 10), (80, 1));
        assert_eq!(size(&gradient(10, 10), 0, 0), (1, 1));
    }

    #[test]
    fn every_palette_has_at_most_16_colors() {
        for palette in [Palette::Ansi, Palette::Spectrum, Palette::Cpc] {
            for blocks in [Blocks::Quadrants, Blocks::Halves] {
                let display = Display {
                    palette,
                    blocks,
                    ..Display::default()
                };
                let picture = convert(&gradient(320, 200), display, 80, 16);
                let count = colors_of(&picture).len();
                assert!((4..=16).contains(&count), "{palette:?}: {count} colours");
            }
        }
    }

    #[test]
    fn plain_colors_stay_plain() {
        for color in [[0, 0, 0], [255, 255, 255], [170, 0, 0]] {
            let image = DynamicImage::from(RgbImage::from_pixel(64, 64, Pixel(color)));
            let display = Display {
                dither: false,
                ..Display::default()
            };
            let drawn = convert(&image, display, 20, 10).to_image();
            assert!(drawn.pixels().all(|pixel| pixel.0 == color), "{color:?}");
        }
    }

    #[test]
    fn dark_and_dull_colors_survive_when_prepared() {
        // A dark brown wall with a lamp, under a black ceiling.
        let image = DynamicImage::from(RgbImage::from_fn(160, 80, |x, y| {
            Pixel(match (x, y) {
                (_, 0..10) => [5, 5, 5],
                (0..20, 10..30) => [250, 240, 200],
                _ => [80, 45, 30],
            })
        }));
        let wall_is_grey = |prepare| {
            let display = Display {
                prepare,
                ..Display::default()
            };
            let picture = convert(&image, display, 80, 20);
            let wall = picture.cell(picture.columns / 2, 14);
            [wall.foreground, wall.background]
                .iter()
                .all(|[r, g, b]| r == g && g == b)
        };
        assert!(wall_is_grey(false));
        assert!(!wall_is_grey(true));
    }

    #[test]
    fn dots_are_drawn_where_they_belong() {
        let image = DynamicImage::from(RgbImage::from_fn(64, 64, |x, y| {
            Pixel(if x < 32 && y < 32 { [255; 3] } else { [0; 3] })
        }));
        let display = Display {
            dither: false,
            ..Display::default()
        };
        let drawn = convert(&image, display, 2, 1).to_image();
        assert_eq!(drawn.get_pixel(0, 0).0, [255; 3]);
        assert_eq!(drawn.get_pixel(15, 0).0, [0; 3]);
        assert_eq!(drawn.get_pixel(0, 15).0, [0; 3]);
    }
}
