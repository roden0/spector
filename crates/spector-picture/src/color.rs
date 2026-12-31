//! Colours in the Oklab space, where distances match what people see.

use spector_core::Palette;

pub type Rgb = [u8; 3];

/// Lightness, green to red, and blue to yellow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

impl Lab {
    /// Hue counts more than lightness. Otherwise dull colours would all turn grey.
    pub fn distance(self, other: Lab) -> f32 {
        const HUE: f32 = 2.5;
        (self.l - other.l).powi(2) + HUE * ((self.a - other.a).powi(2) + (self.b - other.b).powi(2))
    }
}

impl From<Rgb> for Lab {
    fn from(color: Rgb) -> Self {
        let [r, g, b] = color.map(|channel| {
            let value = f32::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        Lab {
            l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        }
    }
}

const ANSI: [Rgb; 16] = [
    [0, 0, 0],
    [170, 0, 0],
    [0, 170, 0],
    [170, 85, 0],
    [0, 0, 170],
    [170, 0, 170],
    [0, 170, 170],
    [170, 170, 170],
    [85, 85, 85],
    [255, 85, 85],
    [85, 255, 85],
    [255, 255, 85],
    [85, 85, 255],
    [255, 85, 255],
    [85, 255, 255],
    [255, 255, 255],
];

/// The colours to draw `pixels` with.
pub fn colors(palette: Palette, pixels: &[Lab]) -> Vec<Rgb> {
    match palette {
        Palette::Ansi => ANSI.to_vec(),
        Palette::Spectrum => {
            let mut colors = combinations(&[0, 215]);
            colors.extend(combinations(&[0, 255]).into_iter().skip(1));
            colors
        }
        Palette::Cpc => most_used(&combinations(&[0, 128, 255]), pixels, 16),
    }
}

/// Every colour that has one of the levels in each channel. Black is the first.
fn combinations(levels: &[u8]) -> Vec<Rgb> {
    let mut colors = Vec::new();
    for &r in levels {
        for &g in levels {
            for &b in levels {
                colors.push([r, g, b]);
            }
        }
    }
    colors
}

fn most_used(colors: &[Rgb], pixels: &[Lab], count: usize) -> Vec<Rgb> {
    let labs: Vec<Lab> = colors.iter().map(|color| Lab::from(*color)).collect();
    let mut uses = vec![0_usize; colors.len()];
    for pixel in pixels {
        let nearest = (0..labs.len()).min_by(|&i, &j| {
            let distances = (pixel.distance(labs[i]), pixel.distance(labs[j]));
            distances.0.total_cmp(&distances.1)
        });
        if let Some(index) = nearest {
            uses[index] += 1;
        }
    }
    let mut order: Vec<usize> = (0..colors.len()).collect();
    order.sort_by_key(|&index| std::cmp::Reverse(uses[index]));
    order.into_iter().take(count).map(|i| colors[i]).collect()
}
