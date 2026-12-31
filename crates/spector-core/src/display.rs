//! Settings for converting pictures, in `config/display.json` or in a scene.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display {
    pub palette: Palette,
    pub blocks: Blocks,
    /// Greatest height of the picture in lines of text.
    pub rows: u16,
    /// Mixes dots of two colours to suggest the ones the palette lacks.
    pub dither: bool,
    /// Lightens dark photos and moves dull colours towards those of the palette.
    pub prepare: bool,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            palette: Palette::Ansi,
            blocks: Blocks::Quadrants,
            rows: 22,
            dither: true,
            prepare: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Palette {
    /// The 16 colours of text terminals.
    Ansi,
    /// The 15 colours of the ZX Spectrum.
    Spectrum,
    /// The 16 that suit each picture best, of the 27 of the Amstrad CPC.
    Cpc,
}

/// How many dots each character is divided into. Each character has two colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Blocks {
    /// 2 wide and 2 high.
    Quadrants,
    /// 1 wide and 2 high, which makes square dots.
    Halves,
}

/// Settings that replace others only where they are written.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayChanges {
    palette: Option<Palette>,
    blocks: Option<Blocks>,
    rows: Option<u16>,
    dither: Option<bool>,
    prepare: Option<bool>,
}

impl Display {
    #[must_use]
    pub fn with(self, changes: &DisplayChanges) -> Display {
        Display {
            palette: changes.palette.unwrap_or(self.palette),
            blocks: changes.blocks.unwrap_or(self.blocks),
            rows: changes.rows.unwrap_or(self.rows),
            dither: changes.dither.unwrap_or(self.dither),
            prepare: changes.prepare.unwrap_or(self.prepare),
        }
    }
}
