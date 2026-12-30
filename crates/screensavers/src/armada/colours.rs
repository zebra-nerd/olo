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

/// The most there can be: a number of the table has six bits for each.
pub const SWATCHES: usize = 64;

/// Steps to each side of the table of nearest colours.
const STEPS: usize = 32;

/// The colours the pixels of the 3D take. `closing`: the mark is landing,
/// and needs its amber. `rich`: the steps between them too.
pub fn swatches(tr: &Traits, closing: bool, rich: bool) -> Vec<Rgb> {
    let [g, plate, blue, steel, white, edge, gold, sky] = [GROUND, PLATE, BLUE, STEEL, LINE, EDGE, GOLD, tr.sky].map(hex);
    let [hot, core, freight] = tr.colours.map(hex);
    let dim = |c: Rgb, k: f32| c.map(|v| v * k);
    let mut all = vec![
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
    ];
    if rich {
        let ice = mix(steel, edge, 0.5);
        all.extend([
            mix(g, plate, 0.3),
            mix(plate, steel, 0.22),
            mix(plate, steel, 0.72),
            mix(steel, white, 0.2),
            mix(steel, white, 0.56),
            mix(steel, white, 0.86),
            mix(g, blue, 0.14),
            mix(g, blue, 0.43),
            mix(g, blue, 0.8),
            mix(blue, edge, 0.2),
            mix(blue, edge, 0.68),
            mix(plate, blue, 0.3),
            mix(steel, blue, 0.4),
            ice,
            dim(ice, 0.6),
            mix(g, sky, 0.09),
            mix(g, sky, 0.29),
            mix(g, sky, 0.55),
            mix(g, sky, 0.85),
            dim(gold, 0.16),
            dim(gold, 0.48),
            mix(g, hot, 0.2),
            mix(g, hot, 0.57),
            mix(hot, core, 0.5),
            mix(steel, hot, 0.35),
            mix(g, freight, 0.3),
            mix(g, freight, 0.8),
            mix(freight, white, 0.3),
        ]);
    }
    all
}

/// Which swatch is nearest to each of 32 × 32 × 32 colours, sixteen to a
/// row: four to a number, six bits each, so it stays a whole number that
/// a float holds. Looking one up costs the same however many there are.
pub fn nearest(swatches: &[Rgb]) -> Vec<[f32; 4]> {
    let of = |i: usize| -> u32 {
        let c = [i % STEPS, i / STEPS % STEPS, i / STEPS / STEPS].map(|v| (v as f32 + 0.5) / STEPS as f32);
        let far = |s: &Rgb| (1.2 * (c[0] - s[0])).powi(2) + (1.6 * (c[1] - s[1])).powi(2) + (c[2] - s[2]).powi(2);
        (0..swatches.len().min(SWATCHES)).min_by(|a, b| far(&swatches[*a]).total_cmp(&far(&swatches[*b]))).unwrap_or(0) as u32
    };
    (0..STEPS.pow(3) / 16).map(|row| std::array::from_fn(|n| (0..4).fold(0, |v, i| v | of(row * 16 + n * 4 + i) << (6 * i)) as f32)).collect()
}
