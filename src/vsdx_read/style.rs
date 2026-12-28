// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Style sheets, colors and the transform of a shape.

use super::*;

#[derive(Clone, Default)]
pub(super) struct StyleSheet {
    pub(super) cells: HashMap<String, Cell>,
    pub(super) sections: Vec<Sec>,
    pub(super) parents: [Option<u32>; 3],
}

pub(super) const PALETTE: [u32; 24] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000, 0x008000, 0x000080, 0x808000, 0x800080, 0x008080,
    0xC0C0C0, 0xE6E6E6, 0xCDCDCD, 0xB3B3B3, 0x9A9A9A, 0x808080, 0x666666, 0x4D4D4D, 0x333333, 0x1A1A1A,
];

pub(super) fn parse_color(v: &str) -> Option<Color32> {
    let v = v.trim();
    if let Some(h) = v.strip_prefix('#') {
        let n = u32::from_str_radix(h.get(..6)?, 16).ok()?;
        return Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
    }
    let i: usize = v.parse().ok()?;
    PALETTE.get(i).map(|n| Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, *n as u8))
}

/// 2-D affine transform: x' = a x + c y + e, y' = b x + d y + f.
#[derive(Clone, Copy)]
pub(super) struct Aff {
    pub(super) a: f32,
    pub(super) b: f32,
    pub(super) c: f32,
    pub(super) d: f32,
    pub(super) e: f32,
    pub(super) f: f32,
}

impl Aff {
    pub(super) const ID: Aff = Aff { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    pub(super) fn then(self, o: Aff) -> Aff {
        // Apply self first, then o.
        Aff {
            a: o.a * self.a + o.c * self.b,
            b: o.b * self.a + o.d * self.b,
            c: o.a * self.c + o.c * self.d,
            d: o.b * self.c + o.d * self.d,
            e: o.a * self.e + o.c * self.f + o.e,
            f: o.b * self.e + o.d * self.f + o.f,
        }
    }
    pub(super) fn apply(&self, p: Pos2) -> Pos2 {
        pos2(self.a * p.x + self.c * p.y + self.e, self.b * p.x + self.d * p.y + self.f)
    }
}

/// A shape together with the master shape it inherits from.
pub(super) struct View<'a> {
    pub(super) r: &'a Raw,
    pub(super) m: Option<&'a Raw>,
    pub(super) master_id: Option<u32>,
}
