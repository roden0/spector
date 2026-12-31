//! Changes a photo so that it survives being drawn with a few strong colours.
//!
//! Without this, whatever is dark or dull ends up black or grey.

use crate::color::Lab;

/// Lightness that the middle tone of a dark image is raised to.
const MIDDLE: f32 = 0.5;
/// The most that dark tones are raised, as a power. Night scenes must still look dark.
const STRONGEST_LIFT: f32 = 0.45;

/// Strength given to dull colours, similar to the weakest ones of the palettes.
const COLOR_STRENGTH: f32 = 0.14;
/// How far dull colours move towards that strength, from 0 to 1.
const COLOR_PULL: f32 = 0.8;
/// Greys have less strength than the first value, and stay grey. From the second one on,
/// colours are moved in full.
const COLORED: (f32, f32) = (0.025, 0.06);

pub fn prepare(pixels: &mut [Lab]) {
    lighten(pixels);
    strengthen_colors(pixels);
}

fn lighten(pixels: &mut [Lab]) {
    let mut levels: Vec<f32> = pixels.iter().map(|pixel| pixel.l).collect();
    levels.sort_by(f32::total_cmp);
    let (Some(first), Some(last)) = (levels.first(), levels.last()) else {
        return;
    };
    // An image with a single tone, or almost, is meant to be like that.
    if last - first < 0.1 {
        return;
    }
    let middle = levels[levels.len() / 2].clamp(0.05, 0.95);
    let power = (MIDDLE.ln() / middle.ln()).clamp(STRONGEST_LIFT, 1.0);
    for pixel in pixels {
        pixel.l = pixel.l.clamp(0.0, 1.0).powf(power);
    }
}

fn strengthen_colors(pixels: &mut [Lab]) {
    for pixel in pixels {
        let strength = pixel.a.hypot(pixel.b);
        if strength <= COLORED.0 || strength >= COLOR_STRENGTH {
            continue;
        }
        let colored = ((strength - COLORED.0) / (COLORED.1 - COLORED.0)).min(1.0);
        let gain = 1.0 + (COLOR_STRENGTH / strength - 1.0) * COLOR_PULL * colored;
        pixel.a *= gain;
        pixel.b *= gain;
    }
}
