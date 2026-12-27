//! The colours of a factory, and the few its 3D is matched to.

use super::route::Traits;

pub type Rgb = [f32; 3];

pub fn hex(c: u32) -> Rgb {
    [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0)
}

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

pub const GROUND: u32 = 0x0b0d14;
pub const LINE: u32 = 0xf4f6fa;
pub const PLATE: u32 = 0x192335;
pub const BLUE: u32 = 0x0d6efd;
pub const STEEL: u32 = 0x526985;
pub const EDGE: u32 = 0xb0d7ff;
pub const GOLD: u32 = 0xffc700;

pub const SWATCHES: usize = 28;

/// The colours the pixels of the 3D take. `closing`: the mark is landing,
/// and needs its amber.
pub fn swatches(tr: &Traits, closing: bool) -> [Rgb; SWATCHES] {
    let [g, plate, blue, steel, white, edge, gold, sky] = [GROUND, PLATE, BLUE, STEEL, LINE, EDGE, GOLD, tr.sky].map(hex);
    let [hot, core, freight] = tr.colours.map(hex);
    let dim = |c: Rgb, k: f32| c.map(|v| v * k);
    [
        g,
        dim(g, 0.45),
        mix(g, plate, 0.6),
        plate,
        mix(plate, steel, 0.45),
        steel,
        mix(steel, white, 0.4),
        mix(steel, white, 0.72),
        white,
        mix(g, blue, 0.28),
        mix(g, blue, 0.6),
        blue,
        mix(blue, edge, 0.4),
        edge,
        mix(g, sky, 0.18),
        mix(g, sky, 0.42),
        mix(g, sky, 0.7),
        if closing { hex(0xe89600) } else { dim(gold, 0.32) },
        dim(gold, 0.64),
        gold,
        [1.0, 0.88, 0.4],
        mix(g, hot, 0.4),
        mix(g, hot, 0.75),
        hot,
        core,
        mix(g, freight, 0.6),
        freight,
        [1.0; 3],
    ]
}
