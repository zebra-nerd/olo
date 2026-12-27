//! Everything a factory is made of, from its number alone: its plots and
//! machines, its belts and what they carry, its agents. The order of the
//! random draws is part of it: the same number gives the same factory.

use super::{
    ARMY, TILT,
    colours::{nearest, swatches},
    cull::Travellers,
    route::{Step, Traits},
    signs::{self, Heights, Site},
};
use std::{cell::Cell, f64::consts::PI, sync::Arc};

/// Half the plan's side.
pub const WORLD: f64 = 160.0;
/// Things are kept by tile of the plan, so a frame can leave out what the
/// camera doesn't see.
pub const TILE: f64 = 20.0;
pub const ACROSS: usize = 16;

pub struct Random(Cell<u32>);

impl Random {
    pub fn new(seed: u32) -> Random {
        Random(Cell::new(seed))
    }

    /// Uniform in [0, 1).
    pub fn next(&self) -> f64 {
        let a = self.0.get().wrapping_add(0x6d2b_79f5);
        self.0.set(a);
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f64 / 4_294_967_296.0
    }

    pub fn pick<T: Copy>(&self, of: &[T]) -> T {
        of[(self.next() * of.len() as f64) as usize]
    }

    pub fn sign(&self) -> f64 {
        if self.next() < 0.5 { -1.0 } else { 1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Spire,
    Gear,
    Assembler,
    Furnace,
    Tanks,
    Press,
    Crates,
    Tower,
    Hall,
    Yard,
}

/// A plot, what stands on it and when it was built.
#[derive(Clone, Default)]
struct Plot {
    cx: f64,
    cz: f64,
    side: f64,
    /// From the middle of the plan.
    far: f64,
    /// The cuts it came from, outermost first.
    up: Vec<usize>,
    x: f64,
    z: f64,
    hx: f64,
    hz: f64,
    height: f64,
    fill: f64,
    fill_for: f64,
    rise: f64,
    rise_for: f64,
    /// The highest it may reach, under the camera's way.
    cap: f64,
    kind: Option<Kind>,
}

struct Cut {
    cx: f64,
    cz: f64,
    side: f64,
    fill: f64,
}

#[derive(Clone, Copy)]
struct Gear {
    x: f64,
    y: f64,
    z: f64,
    r: f64,
    n: f64,
    turn: f64,
    speed: f64,
    thick: f64,
    /// Lies flat (0) or stands with its axle along z (1) or x (2),
    /// negative facing back.
    axle: f64,
    hole: f64,
    teeth: bool,
    flat: bool,
}

const GEAR: Gear = Gear { x: 0.0, y: 0.0, z: 0.0, r: 1.0, n: 12.0, turn: 0.0, speed: 0.0, thick: 0.24, axle: 0.0, hole: 0.18, teeth: true, flat: false };

/// Instances of one kind among the kept rows, by tile, the largest first
/// in each.
#[derive(Default)]
pub struct Layer {
    /// The row the first starts at.
    pub base: u32,
    /// The size of each.
    pub sizes: Vec<f32>,
    /// Each tile's first instance and how many it has.
    pub tiles: Vec<(u32, u32)>,
}

/// What a tile holds may reach over its edges, and so high.
#[derive(Clone, Copy, Default)]
pub struct Tile {
    pub over: f64,
    pub high: f64,
}

pub struct World {
    pub traits: Traits,
    /// Every instance, as the shader reads them; none of it changes.
    pub kept: Arc<[[f32; 4]]>,
    pub tiles: Vec<Tile>,
    pub boxes: Layer,
    pub belts: Layer,
    pub cargo: Layer,
    pub drums: Layer,
    pub cards: Layer,
    pub arms: Layer,
    pub locals: Layer,
    pub bays: Layer,
    /// The first rows of the furnace nearest to each box and to each bay.
    pub warm: [u32; 2],
    /// First row and how many.
    pub wheels: (u32, u32),
    pub crowd: (u32, u32),
    pub lights: (u32, u32),
    pub puffs: (u32, u32),
    /// The screens with the time.
    pub signs: (u32, u32),
    #[cfg(test)]
    placed: (Vec<signs::Sign>, Heights),
    /// Those that go farther than their tile: with a fixed way, then the
    /// walkers.
    pub travellers: (u32, u32),
    #[cfg_attr(not(test), allow(dead_code))]
    pub flights: usize,
    /// Structure-of-arrays copy of `travellers` for SIMD frustum culling.
    pub cull: Travellers,
    /// The nearest of the palette's colours to any colour, for the show
    /// and for the mark at its end.
    pub nearest: [u32; 2],
}

/// As JavaScript rounds: a half goes up.
fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

fn hill(x: f64, z: f64, [cx, cz, r]: [f64; 3]) -> f64 {
    (-((x - cx).powi(2) + (z - cz).powi(2)) / (r * r)).exp()
}

/// The seconds a wave from the middle takes to get this far.
fn reach(d: f64) -> f64 {
    16.06 + (1.0 + d / 10.0).log2() * 1.32
}

struct Works {
    rnd: Random,
    boxes: Vec<[f64; 16]>,
    drums: Vec<[f64; 16]>,
    small: Vec<[f64; 16]>,
    big: Vec<[f64; 16]>,
    /// x, top, z, radius, and its machine's height, rise and fill.
    chimneys: Vec<[f64; 8]>,
    lights: Vec<[f64; 6]>,
}

/// A box's paint: painted, a furnace's glow, hazard stripes, steel.
const PAINT: f64 = 0.0;
const GLOW: f64 = 1.0;
const HAZARD: f64 = 2.0;
const STEEL: f64 = 3.0;

impl Works {
    fn next(&self) -> f64 {
        self.rnd.next()
    }

    #[allow(clippy::too_many_arguments)]
    fn part(&mut self, l: &Plot, x: f64, z: f64, hx: f64, hz: f64, y0: f64, y1: f64, paint: f64) {
        let seed = self.next();
        self.part_with(l, x, z, hx, hz, y0, y1, paint, [0.0; 2], false, seed);
    }

    /// `moves`: how far it goes up and down, and how often.
    #[allow(clippy::too_many_arguments)]
    fn part_with(&mut self, l: &Plot, x: f64, z: f64, hx: f64, hz: f64, y0: f64, y1: f64, paint: f64, moves: [f64; 2], slab: bool, seed: f64) {
        let last = self.next();
        self.boxes.push([x, z, hx, hz, y0, y1, if slab { -1.0 } else { l.height }, seed, l.fill, l.fill_for, l.rise, l.rise_for, paint, moves[0], moves[1], last]);
    }

    fn gear(&mut self, l: &Plot, g: Gear) -> Gear {
        let seed = self.next();
        self.gear_seeded(l, g, seed)
    }

    fn gear_seeded(&mut self, l: &Plot, g: Gear, seed: f64) -> Gear {
        let row =
            [g.x, g.y, g.z, g.r, g.n, g.turn, g.speed, g.thick, g.axle, if g.teeth { 2.0 * g.r / g.n } else { 0.0 }, g.hole, seed, if g.flat { -1.0 } else { l.height }, l.rise, l.rise_for, l.fill];
        match (g.teeth, g.n > 12.0) {
            (false, _) => &mut self.drums,
            (true, true) => &mut self.big,
            (true, false) => &mut self.small,
        }
        .push(row);
        g
    }

    /// A gear of `n` teeth that meshes with `g`, on its side at `angle`:
    /// the same size of tooth, the opposite turn, a tooth always opposite
    /// a gap.
    fn mesh(&mut self, l: &Plot, g: Gear, angle: f64, n: f64) -> Gear {
        let k = Works::meshed(g, angle, n);
        // The seed it is given, then the one a gear draws and leaves.
        let seed = self.next();
        self.next();
        self.gear_seeded(l, k, seed)
    }

    fn meshed(g: Gear, angle: f64, n: f64) -> Gear {
        let r = g.r * n / g.n;
        let d = g.r + r;
        let (u, v) = (angle.cos() * d, angle.sin() * d);
        let axle = g.axle.abs();
        Gear {
            x: g.x + if axle == 2.0 { 0.0 } else { u },
            y: g.y + if axle != 0.0 { v } else { 0.0 },
            z: g.z
                + if axle == 2.0 {
                    u
                } else if axle == 1.0 {
                    0.0
                } else {
                    v
                },
            r,
            n,
            turn: angle + PI + g.n / n * (angle - g.turn),
            speed: -g.speed * g.n / n,
            ..g
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pipe(&mut self, l: &Plot, x: f64, y: f64, z: f64, r: f64, thick: f64, seed: Option<f64>) {
        let seed = seed.unwrap_or_else(|| self.next());
        self.next();
        self.gear_seeded(l, Gear { x, y, z, r, thick, hole: 0.0, teeth: false, ..GEAR }, seed);
    }

    fn posts(&mut self, l: &Plot, kx: f64, kz: f64, w: f64, y0: f64, y1: f64) {
        for a in [-1.0, 1.0] {
            for b in [-1.0, 1.0] {
                self.part(l, l.x + a * l.hx * kx, l.z + b * l.hz * kz, w, w, y0, y1, STEEL);
            }
        }
    }

    fn chimney(&mut self, l: &Plot, x: f64, z: f64, r: f64) {
        self.pipe(l, x, 0.2, z, r, l.height - 0.2, None);
        self.pipe(l, x, l.height * 0.86, z, r * 1.25, l.height * 0.06, None);
        self.chimneys.push([x, l.height, z, r, l.height, l.rise, l.rise_for, l.fill]);
    }

    fn light(&mut self, l: &Plot, x: f64, y: f64, z: f64, r: f64) {
        let seed = self.next();
        self.lights.push([x, y, z, r, l.fill + 1.0, seed]);
    }

    /// One big gear driving two small ones.
    fn train(&mut self, l: &Plot, r: f64, y: f64, turn: f64, speed: f64) {
        let q = turn * PI / 2.0;
        let (s, c) = q.sin_cos();
        let p = -0.3 * r;
        let turn = self.next();
        let g = self.gear(l, Gear { x: l.x + c * p - s * p, y, z: l.z + s * p + c * p, r: 0.56 * r, n: 16.0, turn, speed, thick: 0.3, hole: 0.14, ..GEAR });
        self.mesh(l, g, q, 8.0);
        self.mesh(l, g, q + PI / 2.0, 8.0);
    }

    fn make(&mut self, l: &mut Plot, kind: Kind, r: f64, near: f64, rings: &[[f64; 4]]) {
        match kind {
            Kind::Spire => self.spire(l, rings),
            Kind::Gear => {
                let n = if l.side > 4.0 { 3 } else { 1 + usize::from(self.next() < 0.5) };
                l.height = 0.75 + n as f64 * 0.75;
                self.part(l, l.x, l.z, l.hx * 0.86, l.hz * 0.86, 0.2, 0.45, STEEL);
                for i in 0..n {
                    self.train(l, r * 0.84, 0.47 + i as f64 * 0.75, i as f64, 1.1 - 0.2 * i as f64);
                }
                self.posts(l, 0.82, 0.82, 0.07, 0.2, l.height);
            }
            Kind::Assembler => {
                let t = 0.9 + r * 0.45 + near * 1.6 * self.next();
                l.height = t + 0.5;
                self.part(l, l.x, l.z, l.hx * 0.78, l.hz * 0.78, 0.2, t, PAINT);
                self.part(l, l.x, l.z, l.hx * 0.6, l.hz * 0.6, t, t + 0.14, STEEL);
                self.posts(l, 0.8, 0.8, 0.09 * r.min(1.0), 0.2, t * 0.8);
                let turn = self.next();
                let g = self.gear(l, Gear { x: l.x - r * 0.14, y: t + 0.16, z: l.z - r * 0.14, r: r * 0.4, turn, speed: 1.3, ..GEAR });
                if r > 0.9 {
                    self.mesh(l, g, PI / 4.0, 6.0);
                }
                if r > 1.0 && self.next() < 0.7 {
                    let s = self.rnd.pick(&[1.0, -1.0]);
                    let q = self.gear(l, Gear { x: l.x - r * 0.2, y: 0.2 + t * 0.5, z: l.z + s * l.hz * 0.79, r: (0.36 * r).min(t * 0.36), speed: 0.9, thick: 0.14, axle: s, ..GEAR });
                    self.mesh(l, q, 0.0, 8.0);
                }
            }
            Kind::Furnace => {
                let t = 0.8 + r * 0.4;
                l.height = t + 1.6 + self.next() * 2.0 + near * 4.0;
                let seed = self.next() * 0.4;
                self.part_with(l, l.x, l.z, l.hx * 0.78, l.hz * 0.78, 0.2, t, PAINT, [0.0; 2], false, seed);
                self.part(l, l.x + r * 0.16, l.z + r * 0.12, r * 0.34, r * 0.34, 0.2, t + 0.03, GLOW);
                for s in [-1.0, 1.0] {
                    self.part(l, l.x + r * 0.1, l.z + s * l.hz * 0.79, r * 0.3, 0.05, 0.32, 0.32 + t * 0.45, GLOW);
                    self.light(l, l.x + r * 0.1, 0.32 + t * 0.25, l.z + s * l.hz * 0.95, r * 1.5);
                }
                self.light(l, l.x + r * 0.16, t + 0.3, l.z + r * 0.12, r * 1.7);
                self.chimney(l, l.x - l.hx * 0.52, l.z - l.hz * 0.52, r * 0.17);
            }
            Kind::Tanks => {
                l.height = 1.3 + self.next() * 1.6 + near * 3.0;
                let n = if l.side > 4.0 { 2 } else { 1 };
                let (q, w) = (l.hx / n as f64, l.hz / n as f64);
                for i in 0..n {
                    for j in 0..n {
                        let (x, z) = (l.x - l.hx + q * (2 * i + 1) as f64, l.z - l.hz + w * (2 * j + 1) as f64);
                        let k = q.min(w) * 0.74;
                        let s = self.next();
                        self.pipe(l, x, 0.2, z, k, l.height - 0.5, Some(s));
                        self.pipe(l, x, l.height - 0.3, z, k * 0.55, 0.18, Some(s));
                        self.pipe(l, x, l.height - 0.12, z, k * 0.16, 0.12, None);
                    }
                }
                self.part(l, l.x, l.z, l.hx * 0.95, 0.06, 0.3, 0.45, STEEL);
                self.part(l, l.x, l.z, 0.06, l.hz * 0.95, 0.5, 0.62, STEEL);
            }
            Kind::Press => {
                l.height = (1.5 + r * 0.9).min(l.cap.max(2.4));
                let (h, w) = (l.height, r * 0.5);
                self.part(l, l.x, l.z, l.hx * 0.8, l.hz * 0.8, 0.2, 0.55, PAINT);
                for s in [-1.0, 1.0] {
                    self.part(l, l.x + s * r * 0.66, l.z, r * 0.1, r * 0.3, 0.55, h - 0.3, STEEL);
                }
                self.part(l, l.x, l.z, r * 0.8, r * 0.36, h - 0.3, h, PAINT);
                self.part(l, l.x, l.z, w, r * 0.3, 0.56, 0.8, GLOW);
                let seed = self.next();
                self.part_with(l, l.x, l.z, w, r * 0.32, 0.85, h - 0.85, HAZARD, [0.45, 1.1], false, seed);
                self.part(l, l.x, l.z, r * 0.12, r * 0.12, h - 0.9, h - 0.3, STEEL);
            }
            Kind::Crates => {
                let n = round(r / 0.45).max(2.0) as usize;
                let (q, w) = (l.hx * 0.86 / n as f64, l.hz * 0.86 / n as f64);
                l.height = 2.2;
                for i in 0..n {
                    for j in 0..n {
                        if self.next() < 0.18 {
                            continue;
                        }
                        let k = 1 + (self.next().powi(2) * 4.0) as usize;
                        for y in 0..k {
                            let paint = if self.next() < 0.08 { HAZARD } else { PAINT };
                            let y = y as f64 * 0.5;
                            self.part(l, l.x - l.hx * 0.86 + q * (2 * i + 1) as f64, l.z - l.hz * 0.86 + w * (2 * j + 1) as f64, q * 0.9, w * 0.9, 0.2 + y, 0.66 + y, paint);
                        }
                    }
                }
            }
            Kind::Tower => self.tower(l, r, near),
            Kind::Hall => {
                let t = 1.6 + self.next();
                l.height = t + 3.0 + self.next() * 2.0 + near * 5.0;
                let seed = self.next() * 0.5;
                self.part_with(l, l.x, l.z, l.hx * 0.8, l.hz * 0.8, 0.2, t, PAINT, [0.0; 2], false, seed);
                for i in [-1.0, 0.0, 1.0] {
                    let x = l.x + i * l.hx * 0.5;
                    self.part(l, x, l.z + l.hz * 0.12, l.hx * 0.15, l.hz * 0.5, 0.2, t + 0.03, GLOW);
                    self.light(l, x, t + 0.4, l.z + l.hz * 0.12, r * 0.9);
                    for s in [-1.0, 1.0] {
                        self.part(l, x, l.z + s * l.hz * 0.81, l.hx * 0.14, 0.05, 0.35, 1.1, GLOW);
                    }
                    self.chimney(l, x, l.z - l.hz * 0.6, 0.3);
                }
            }
            Kind::Yard => {
                l.height = 2.6;
                let r = l.hx.min(l.hz);
                self.part(l, l.x, l.z, l.hx * 0.9, l.hz * 0.9, 0.2, 0.4, STEEL);
                let gear = Gear { x: l.x - r * 0.24, y: 0.45, z: l.z - r * 0.24, r: r * 0.62, n: 24.0, speed: 0.35, thick: 0.8, hole: 0.12, ..GEAR };
                let first = self.next();
                let g = self.gear_seeded(l, gear, first);
                for a in [0.0, PI / 4.0, PI / 2.0] {
                    let seed = self.next();
                    self.next();
                    let k = self.gear_seeded(l, Works::meshed(g, a, 10.0), seed);
                    // Keeps the colour of the one below.
                    self.next();
                    self.gear_seeded(l, Gear { y: 1.3, r: k.r * 0.5, n: 8.0, thick: 0.5, ..k }, seed);
                }
                self.next();
                self.gear_seeded(l, Gear { y: 1.3, r: r * 0.3, n: 16.0, thick: 0.5, ..g }, first);
            }
        }
        l.kind = Some(kind);
    }

    /// One colossal tower: it tapers, and flat ring gears turn round it.
    fn spire(&mut self, l: &mut Plot, rings: &[[f64; 4]]) {
        let (f, n) = (3.1, 17);
        l.height = n as f64 * f + 7.0;
        l.rise = TILT + 1.2;
        l.rise_for = 4.4;
        for i in 0..n {
            let y = 0.2 + i as f64 * f;
            let h = 5.4 * (1.0 - 0.034 * i as f64);
            self.part(l, l.x, l.z, h, h, y, y + 0.35, if i % 4 == 3 { HAZARD } else { STEEL });
            self.part(l, l.x, l.z, h * 0.82, h * 0.82, y + 0.35, y + f, if i % 5 == 2 { GLOW } else { PAINT });
            for a in [-1.0, 1.0] {
                for b in [-1.0, 1.0] {
                    self.part(l, l.x + a * h * 0.86, l.z + b * h * 0.86, 0.32, 0.32, y + 0.35, y + f, STEEL);
                    if self.next() < 0.6 {
                        let along = 0.1 + 0.5 * self.next();
                        self.part(l, l.x + a * h * 0.9, l.z + b * h * along, 0.5, 0.7, y + 0.4, y + 1.6, PAINT);
                    }
                }
            }
        }
        for axle in [1.0, -1.0, 2.0, -2.0_f64] {
            let sg = axle.signum() * 4.9;
            let along_x = axle.abs() == 2.0;
            let turn = self.next();
            let mut g = self.gear(l, Gear { x: l.x + if along_x { sg } else { 0.0 }, y: 3.0, z: l.z + if along_x { 0.0 } else { sg }, r: 1.75, turn, speed: 0.6, thick: 0.3, axle, ..GEAR });
            for _ in 1..9 {
                g = self.mesh(l, g, PI / 2.0, 12.0);
            }
        }
        self.part(l, l.x, l.z, 0.5, 0.5, n as f64 * f, l.height, STEEL);
        self.part(l, l.x, l.z, 0.16, 0.16, l.height - 3.0, l.height, GLOW);
        for (i, &[x, y, z, r]) in rings.iter().enumerate() {
            self.next();
            self.gear_seeded(l, Gear { x, y, z, r, n: 28.0, speed: if i % 2 == 1 { -0.2 } else { 0.2 }, thick: 1.1, hole: 0.725, ..GEAR }, 0.62);
        }
        for i in 0..4 {
            self.light(l, l.x + if i & 1 == 1 { 7.0 } else { -7.0 }, 1.5, l.z + if i & 2 == 2 { 7.0 } else { -7.0 }, 5.0);
        }
    }

    fn tower(&mut self, l: &mut Plot, r: f64, near: f64) {
        let f = 1.9 + r * 0.35;
        let most = ((l.cap - 1.1) / f).trunc();
        let wanted = round((2.0 + near * 9.0 * self.next().powf(0.8)) * if l.side > 4.0 { 1.15 } else { 1.0 });
        let n = most.min(wanted).max(2.0) as usize;
        l.height = 0.3 + n as f64 * f + 0.8;
        let k = |i: usize| 1.0 - 0.035 * i as f64;
        let sides: Vec<f64> = [1.0, -1.0, 2.0, -2.0].into_iter().filter(|_| self.next() < 0.62).collect();
        for i in 0..n {
            let (y, s) = (0.2 + i as f64 * f, k(i));
            self.part(l, l.x, l.z, l.hx * 0.9 * s, l.hz * 0.9 * s, y, y + 0.2, if i % 4 == 3 { HAZARD } else { STEEL });
            let hx = l.hx * (0.42 + 0.22 * self.next()) * s;
            let hz = l.hz * (0.42 + 0.22 * self.next()) * s;
            let paint = if self.next() < 0.12 { GLOW } else { PAINT };
            self.part(l, l.x, l.z, hx, hz, y + 0.2, y + f, paint);
            if l.side > 4.0 && self.next() < 0.8 {
                let a = self.rnd.pick(&[-1.0, 1.0]);
                let b = self.rnd.pick(&[-1.0, 1.0]);
                self.part(l, l.x + a * l.hx * 0.62, l.z + b * l.hz * 0.62, r * 0.18, r * 0.18, y + 0.2, y + 0.2 + f * 0.6, PAINT);
            }
        }
        let lean = 0.84 * (1.0 - 0.02 * n as f64);
        self.posts(l, lean, lean, 0.07 + 0.02 * r, 0.2, l.height - 0.7);
        for axle in sides {
            // A chain of gears climbing the wall.
            let (sg, reach) = (axle.signum(), f / 2.0);
            let x = l.x + if axle.abs() == 2.0 { sg * l.hx * 0.84 } else { (self.next() - 0.5) * r * 0.4 };
            let z = l.z + if axle.abs() == 1.0 { sg * l.hz * 0.84 } else { (self.next() - 0.5) * r * 0.4 };
            let turn = self.next();
            let mut g = self.gear(l, Gear { x, y: 0.4 + reach, z, r: reach, turn, speed: 0.7, thick: 0.16, axle, ..GEAR });
            for _ in 1..n - 1 {
                g = self.mesh(l, g, PI / 2.0, 12.0);
            }
        }
        if self.next() < 0.35 {
            self.chimney(l, l.x + l.hx * 0.5, l.z - l.hz * 0.5, 0.14 * r.min(2.0));
        } else {
            self.gear(l, Gear { x: l.x, y: l.height - 0.7, z: l.z, r: r * 0.5, speed: 0.8, thick: 0.3, ..GEAR });
        }
    }

    fn hub(&mut self, x: f64, z: f64, h: f64, t: f64) {
        let l = Plot { height: 1.0, fill: t, fill_for: 0.4, rise: 99.0, rise_for: 1.0, ..Plot::default() };
        for (h, top, paint) in [(h, 0.62, STEEL), (h * 0.8, 0.7, PAINT)] {
            let seed = self.next();
            self.part_with(&l, x, z, h, h, 0.0, top, paint, [0.0; 2], true, seed);
        }
        let speed = self.rnd.pick(&[1.0, -1.0]);
        self.gear(&l, Gear { x, y: 0.72, z, r: h * 0.62, n: 10.0, speed, thick: 0.16, flat: true, ..GEAR });
    }
}

/// The plan is cut in four again and again, more often near the middle.
struct Cutter<'a> {
    rnd: &'a Random,
    traits: &'a Traits,
    leaves: Vec<Plot>,
    cuts: Vec<Cut>,
}

impl Cutter<'_> {
    fn split(&mut self, x: f64, z: f64, side: f64, up: &[usize]) {
        let (cx, cz) = (x + side / 2.0, z + side / 2.0);
        let far = cx.hypot(cz);
        let d = far / WORLD;
        let inner = cx.abs() < 32.0 && cz.abs() < 32.0;
        let core = cx.abs() < 8.0 && cz.abs() < 8.0;
        let tr = self.traits;
        let g = if inner { 0.0 } else { tr.grain };
        let p = match side as u32 {
            16 => (if inner { 1.0 } else { 0.93 - 0.35 * d }) + g * 0.5,
            8 => (if core { 1.0 } else { 0.86 - 0.45 * d }) + g,
            4 => (if core { 0.0 } else { 0.3 - 0.2 * d }) + g * 0.6,
            _ => 0.0,
        };
        // Along the camera's avenue the machines stay small: a big one is a
        // blank wall up close.
        let lane = !tr.classic() && cz > -92.0 && cz < 60.0 && (side == 16.0 && (cx - 16.0).abs() < 12.0 || side == 8.0 && (cx - 16.0).abs() < 6.0);
        let draw = self.rnd.next();
        let p = match lane {
            true if side == 16.0 => 1.0,
            true if tr.canyon() => 0.12,
            true => 0.9,
            false => p,
        };
        if !tr.is_spire(side, cx, cz) && draw < p {
            let up = [up, &[self.cuts.len()]].concat();
            self.cuts.push(Cut { cx, cz, side, fill: 99.0 });
            let h = side / 2.0;
            for (x, z) in [(x, z), (x + h, z), (x, z + h), (x + h, z + h)] {
                self.split(x, z, h, &up);
            }
        } else {
            self.leaves.push(Plot { cx, cz, side, far, up: up.to_vec(), ..Plot::default() });
        }
    }
}

/// What a belt carries on one side: which ware, and the gaps between.
struct Lane {
    side: f64,
    ware: f64,
    gaps: [f64; 20],
}

#[derive(Default)]
struct Roads {
    belts: Vec<[f64; 12]>,
    /// Its belt, how far along it, its side and which ware.
    cargo: Vec<[f64; 4]>,
}

impl Roads {
    fn load(rnd: &Random, load: f64) -> Vec<Lane> {
        let sides: Vec<f64> = [-1.0, 1.0].into_iter().filter(|_| rnd.next() < load * 1.35).collect();
        sides
            .into_iter()
            .map(|side| {
                let ware = (rnd.next() * 4.0).floor();
                Lane { side, ware, gaps: std::array::from_fn(|_| if rnd.next() < 0.8 { rnd.next() * 0.25 } else { -1.0 }) }
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn belt(&mut self, rnd: &Random, ends: [f64; 4], y: f64, half: f64, t: f64, speed: f64, load: &[Lane]) {
        let [mut x0, mut z0, mut x1, mut z1] = ends;
        if rnd.next() < 0.5 && y < 1.0 {
            (x0, z0, x1, z1) = (x1, z1, x0, z0);
        }
        let len = (x1 - x0).hypot(z1 - z0);
        let lasts = len / 13.0;
        let mix = |k: usize| load.get(k).map_or(0.0, |l| l.side * (l.ware + 1.0));
        self.belts.push([x0, z0, x1, z1, y, half, t, lasts, speed, rnd.next(), mix(0), mix(1)]);
        for l in load {
            let n = (len / 0.8).floor();
            for (i, gap) in l.gaps.iter().enumerate().take(n as usize) {
                if *gap >= 0.0 {
                    self.cargo.push([(self.belts.len() - 1) as f64, (i as f64 + gap) * len / n, l.side, l.ware]);
                }
            }
        }
    }
}

/// The camera's way is known before anything is built: nothing near it may
/// reach it.
fn ceiling(l: &Plot, tr: &Traits, path: &[Step]) -> f64 {
    let mut c: f64 = 999.0;
    let [px, pz] = tr.pool;
    if tr.wheel() && (l.z - pz).abs() < l.hz + 3.0 && (l.x - px).abs() < l.hx + 25.0 {
        return 3.0;
    }
    for s in path {
        let m = if tr.canyon() && s.t > 34.6 && s.t < 45.4 { 1.0 } else { 4.0 };
        if (s.eye[0] - l.x).abs() < l.hx + m && (s.eye[2] - l.z).abs() < l.hz + m {
            c = c.min(s.lowest - 2.5);
        }
        if tr.wheel() && s.t > 33.0 && s.t < 46.0 {
            // Nothing tall between the lens and the wheel.
            let (dx, dz) = (px - s.eye[0], pz - s.eye[2]);
            let u = (((l.x - s.eye[0]) * dx + (l.z - s.eye[2]) * dz) / (dx * dx + dz * dz)).clamp(0.0, 1.0);
            if (l.x - s.eye[0] - dx * u).hypot(l.z - s.eye[2] - dz * u) < l.hx + 9.0 {
                c = c.min(8.0);
            }
        }
    }
    c
}

/// Collects the kept rows, and how far each tile's things reach.
struct Keep {
    rows: Vec<[f32; 4]>,
    tiles: Vec<Tile>,
}

/// Where an instance stands: x, z, half its size across and its top.
type Extent = [f64; 4];

impl Keep {
    /// The rows of `all`, by tile; and which of them each was.
    fn layer<const N: usize>(&mut self, all: &[[f64; N]], extent: impl Fn(&[f64; N]) -> Extent, size: impl Fn(&[f64; N]) -> f64) -> (Layer, Vec<u32>) {
        let edge = |v: f64| (((v + WORLD) / TILE).floor().max(0.0) as usize).min(ACROSS - 1);
        let mut by: Vec<Vec<(f64, u32)>> = vec![Vec::new(); ACROSS * ACROSS];
        for (i, row) in all.iter().enumerate() {
            let [x, z, half, top] = extent(row);
            let (i_x, i_z) = (edge(x), edge(z));
            let middle = |i: usize| TILE * (i as f64 + 0.5) - WORLD;
            let tile = &mut self.tiles[i_x + ACROSS * i_z];
            tile.over = tile.over.max((x - middle(i_x)).abs().max((z - middle(i_z)).abs()) + half - TILE / 2.0);
            tile.high = tile.high.max(top);
            by[i_x + ACROSS * i_z].push((size(row), i as u32));
        }
        let mut out = Layer { base: self.rows.len() as u32, ..Layer::default() };
        let mut order = Vec::with_capacity(all.len());
        for mut tile in by {
            tile.sort_by(|a, b| b.0.total_cmp(&a.0));
            out.tiles.push((order.len() as u32, tile.len() as u32));
            for (size, i) in tile {
                out.sizes.push(size as f32);
                order.push(i);
                self.rows.extend(rows(&all[i as usize]));
            }
        }
        (out, order)
    }

    fn all<const N: usize>(&mut self, all: &[[f64; N]]) -> (u32, u32) {
        let first = self.rows.len() as u32;
        self.rows.extend(all.iter().flat_map(|r| rows(r)));
        (first, all.len() as u32)
    }
}

/// The light that falls the most on something `half` as wide as this, and its
/// radius; none if they are all far.
fn warmest(lights: &[[f64; 6]], [x, y, z]: [f64; 3], half: f64) -> [f32; 4] {
    let mut best = (0.02, [0.0; 4]);
    for l in lights {
        let d = ((l[0] - x).hypot(l[2] - z) - half).max(0.0).hypot((l[1] - y) * 0.5);
        let k = l[3] * l[3] / (l[3] * l[3] + d * d);
        if d < 7.0 * l[3] + 1.0 && k > best.0 {
            best = (k, [l[0] as f32, l[1] as f32, l[2] as f32, l[3] as f32]);
        }
    }
    best.1
}

/// A row of numbers as four-float rows (the last filled up with zeros).
fn rows(row: &[f64]) -> impl Iterator<Item = [f32; 4]> + '_ {
    row.chunks(4).map(|c| std::array::from_fn(|i| c.get(i).map_or(0.0, |v| *v as f32)))
}

/// Where a rare flight goes: carriers on a slow line across the sky, placed
/// where the camera will see them, out of its way and clear of the towers.
fn flight(rnd: &Random, giant: bool, path: &[Step], high: &[&Plot]) -> Option<([f64; 4], f64, f64, f64)> {
    let mut best: Option<(f64, [f64; 4], f64, f64, f64)> = None;
    for _ in 0..900 {
        let a = rnd.next() * std::f64::consts::TAU;
        let l = 230.0;
        let cx = (rnd.next() - 0.5) * 90.0;
        let cz = (rnd.next() - 0.5) * 90.0;
        let y = if giant { 17.0 + rnd.next() * 23.0 } else { 14.0 + rnd.next() * 24.0 };
        let speed = 0.9 / (4.0 + l * 0.5);
        let (s, c) = a.sin_cos();
        let w = [cx - c * l / 2.0, cz - s * l / 2.0, cx + c * l / 2.0, cz + s * l / 2.0];
        let phase = rnd.next() * 0.095;
        let at = |t: f64| {
            let u = (t * speed + phase).fract() * 2.0;
            (u <= 1.0).then_some(u * u * (3.0 - 2.0 * u))
        };
        let (mut good, mut min) = (0.0, 999.0_f64);
        for p in path {
            let Some(u) = at(p.t) else {
                good = -99.0;
                break;
            };
            let v = [w[0] + (w[2] - w[0]) * u - p.eye[0], y - p.eye[1], w[1] + (w[3] - w[1]) * u - p.eye[2]];
            let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            let facing = (v[0] * p.look[0] + v[1] * p.look[1] + v[2] * p.look[2]) / d;
            min = min.min(d);
            // Whole in the wide shots; out of the way while the camera
            // follows the courier.
            if p.t > 36.5 && p.t < 45.5 {
                if giant && d < 95.0 && facing > 0.8 {
                    good -= 0.5;
                }
            } else if d < 95.0 && facing > if giant { 0.955 } else { 0.93 } {
                good += 1.0 - d / 140.0;
            }
        }
        if good <= 0.0 || min < if giant { 20.0 } else { 13.0 } {
            continue;
        }
        let mut t = 28.8;
        while t < 51.6 {
            let Some(u) = at(t) else { break };
            let (x, z) = (w[0] + (w[2] - w[0]) * u, w[1] + (w[3] - w[1]) * u);
            for l in high {
                let (dx, dz) = (l.x - x, l.z - z);
                let (along, side) = (dx * c + dz * s, (dz * c - dx * s).abs());
                let (over, wide, ahead, behind) = if giant { (5.0, 6.0, 6.0, -6.0) } else { (1.0, 15.0, 2.0, -19.0) };
                if l.height > y - over && side < wide + l.hx && along < ahead + l.hx && along > behind - l.hx {
                    good -= if giant { 3.0 } else { 0.5 };
                }
            }
            t += 0.9;
        }
        if best.is_none_or(|b| good > b.0) {
            best = Some((good, w, y, phase, a));
        }
    }
    best.filter(|b| b.0 > 2.0).map(|(_, w, y, phase, a)| (w, y, phase, a))
}

impl World {
    /// How well the time is read along the way (`signs::legible`).
    #[cfg(test)]
    pub fn legible(&self, path: &[Step]) -> Vec<f64> {
        signs::legible(&self.placed.0, &self.placed.1, path)
    }

    pub fn new(mut tr: Traits, path: &[Step], rich: bool) -> World {
        let rnd = Random::new(if tr.classic() { 20_261_227 } else { tr.seed });
        let mut cutter = Cutter { rnd: &rnd, traits: &tr, leaves: Vec::new(), cuts: Vec::new() };
        for i in 0..20 {
            for j in 0..20 {
                cutter.split(-WORLD + 16.0 * i as f64, -WORLD + 16.0 * j as f64, 16.0, &[]);
            }
        }
        let Cutter { mut leaves, mut cuts, .. } = cutter;

        // Every 16 there is an avenue: belts in the middle, agents on both
        // sides. One in a few is wide. Belts also run where a square of 16
        // or of 8 was cut in four.
        let every = tr.every;
        let wide = |v: f64| (round(v / 16.0 - 1.0) as i64).rem_euclid(every) == 0;
        let on = |v: f64, n: f64| (v / n - round(v / n)).abs() < 1e-6;
        let gap = |v: f64| {
            if on(v, 16.0) {
                if wide(v) { 2.5 } else { 1.2 }
            } else if on(v, 8.0) {
                0.66
            } else if on(v, 4.0) {
                0.52
            } else {
                0.14
            }
        };
        for l in &mut leaves {
            let h = l.side / 2.0;
            let (x0, x1) = (l.cx - h + gap(l.cx - h), l.cx + h - gap(l.cx + h));
            let (z0, z1) = (l.cz - h + gap(l.cz - h), l.cz + h - gap(l.cz + h));
            (l.hx, l.hz, l.x, l.z) = ((x1 - x0) / 2.0, (z1 - z0) / 2.0, (x0 + x1) / 2.0, (z0 + z1) / 2.0);
        }
        // The first division to reach a bay fills it.
        let built = |l: &Plot| l.hx > 0.3 && l.hz > 0.3;
        for l in leaves.iter_mut().filter(|l| built(l)) {
            l.fill = reach(l.far) + rnd.next() * 0.43;
            l.fill_for = 0.48;
            for &c in &l.up {
                cuts[c].fill = cuts[c].fill.min(l.fill);
            }
        }

        let mut w = Works { rnd, boxes: Vec::new(), drums: Vec::new(), small: Vec::new(), big: Vec::new(), chimneys: Vec::new(), lights: Vec::new() };
        for l in leaves.iter_mut().filter(|l| built(l)) {
            let mut near = tr.hills.iter().fold(0.0, |a, &[x, z, r, k]| a + hill(l.x, l.z, [x, z, r]) * k) * tr.tall;
            if tr.canyon() && (l.x - 16.0).abs() < 22.0 && l.z > -80.0 && l.z < 62.0 {
                near += 0.75;
            }
            let near = near.min(1.45);
            let r = l.hx.min(l.hz);
            let q = w.next();
            l.rise = TILT + 0.38 + l.far * 0.018 + w.next().powi(2) * 1.6;
            l.rise_for = 2.15 + w.next() * 2.8;
            // Keep a shaft clear above the travelling camera and a sightline
            // to the flywheels.
            l.cap = if tr.classic() { 999.0 } else { ceiling(l, &tr, path) };
            let street = if tr.classic() { l.z < 55.0 && l.z > -68.0 } else { tr.gates() && l.z < 60.0 && l.z > -92.0 };
            let avenue = (l.x - 16.0).abs() < 6.0 && street || l.cap < 9.0;
            let mut zone = (60.0, None);
            for &(x, z, kind) in &tr.zones {
                let d = (l.x - x).hypot(l.z - z);
                if d < zone.0 {
                    zone = (d, Some(kind));
                }
            }
            let liked = |of: &[Kind]| -> Vec<Kind> { of.iter().copied().chain(of.iter().filter_map(|_| zone.1)).collect() };
            use Kind::*;
            let kind = if tr.is_spire(l.side, l.cx, l.cz) {
                Spire
            } else if avenue && r > 0.58 {
                w.rnd.pick(&[Gear, Press, Assembler])
            } else if r < 0.62 {
                w.rnd.pick(&[Tanks, Crates, Assembler])
            } else if l.side == 16.0 {
                Yard
            } else if r > 0.8 && q < near * 0.75 {
                Tower
            } else if l.side == 8.0 {
                w.rnd.pick(&liked(&[Gear, Gear, Tanks, Hall, Hall, Assembler]))
            } else if l.side == 4.0 {
                w.rnd.pick(&liked(&[Gear, Gear, Assembler, Assembler, Furnace, Furnace, Tanks, Press, Crates]))
            } else {
                w.rnd.pick(&[Gear, Assembler, Press, Crates, Tanks])
            };
            let near = if !avenue && (kind == Tower || l.cap > 16.0) { near } else { 0.0 };
            w.make(l, kind, r, near, &tr.rings);
            let paint = if w.next() < 0.22 { HAZARD } else { PAINT };
            let seed = w.next();
            w.part_with(l, l.x, l.z, l.hx, l.hz, 0.0, 0.2, paint, [0.0; 2], true, seed);
        }
        let plots: Vec<&Plot> = leaves.iter().filter(|l| built(l)).collect();

        let mut roads = Roads::default();
        let steps = |to: i32| (0..to).map(|i| -WORLD + 16.0 * i as f64);
        for v in steps(20).skip(1) {
            for u in steps(20) {
                let t = reach(v.hypot(u + 8.0)) + 0.16 + w.next() * 0.35;
                let lanes: &[f64] = if wide(v) { &[-0.62, 0.62] } else { &[0.0] };
                for o in lanes {
                    for ends in [[v + o, u, v + o, u + 16.0], [u, v + o, u + 16.0, v + o]] {
                        let load = Roads::load(&w.rnd, 0.75);
                        roads.belt(&w.rnd, ends, 0.14, 0.36, t, 2.1, &load);
                    }
                }
                if u > -WORLD {
                    w.hub(v, u, if wide(v) || wide(u) { 1.15 } else { 0.6 }, t + 0.5);
                }
            }
        }
        for c in cuts.iter().filter(|c| c.side != 4.0) {
            let h = c.side / 2.0 - 0.35;
            let half = if c.side == 16.0 { 0.3 } else { 0.24 };
            let t = c.fill + 0.8 + w.next() * 0.5;
            for (ends, late) in [([c.cx, c.cz - h, c.cx, c.cz + h], 0.0), ([c.cx - h, c.cz, c.cx + h, c.cz], 0.2)] {
                let load = Roads::load(&w.rnd, 0.6);
                roads.belt(&w.rnd, ends, 0.14, half, t + late, 1.5, &load);
            }
            w.hub(c.cx, c.cz, half * 1.6, t + 0.6);
        }
        // The upper floors.
        for _ in 0..if tr.canyon() { 230 } else { 130 } {
            let y = w.rnd.pick(&[3.6, 3.6, 5.6, 5.6, 8.4, 12.0]);
            let n = 2 + (w.next() * 5.0) as usize;
            let v = round((w.next() - 0.5) * 14.0) * 16.0 + w.rnd.pick(&[-5.0, 5.0, 8.0, 8.0, 3.0]);
            let u = round((w.next() - 0.5) * 15.0) * 16.0 - n as f64 * 8.0;
            let t = 28.5 + w.next() * 13.0;
            let along_z = w.next() < 0.5;
            let end = u + n as f64 * 16.0;
            let l = Plot { height: y - 0.2, fill: t - 1.0, fill_for: 0.4, rise: t - 1.0, rise_for: 1.6, ..Plot::default() };
            let over = if tr.classic() { v > -70.0 && v < 65.0 } else { tr.gates() && v > -94.0 && v < 68.0 };
            if if along_z { (v - 16.0).abs() < 6.0 } else { over && u < 24.0 && end > 8.0 } {
                continue;
            }
            if tr.spire() || tr.wheel() {
                let (wide, d) = if tr.spire() { (14.0, 14.0) } else { (26.0, 4.0) };
                let [x, z] = tr.pool;
                if if along_z { (v - x).abs() < wide && z > u - d && z < end + d } else { (v - z).abs() < d && x > u - wide && x < end + wide } {
                    continue;
                }
            }
            // Out of the camera's way.
            let near = |s: &Step| {
                let [x, h, z] = s.eye;
                let (across, on) = if along_z { (x, z) } else { (z, x) };
                (h - y).abs() < 4.0 && (across - v).abs() < 4.0 && on > u - 4.0 && on < end + 4.0
            };
            if !tr.classic() && path.iter().any(near) {
                continue;
            }
            let load = Roads::load(&w.rnd, 0.9);
            for k in 0..n {
                let (a, s) = (u + k as f64 * 16.0, t + k as f64 * 16.0 / 13.0);
                let ends = if along_z { [v, a, v, a + 16.0] } else { [a, v, a + 16.0, v] };
                roads.belt(&w.rnd, ends, y, 0.42, s, 2.4, &load);
            }
            let mut k = u + 4.0;
            while k < end {
                for s in [-0.42, 0.42] {
                    let (x, z) = if along_z { (v + s, k) } else { (k, v + s) };
                    w.part(&l, x, z, 0.07, 0.07, 0.0, y - 0.2, STEEL);
                }
                k += 8.0;
            }
        }
        // Arms between a machine and its belt.
        let mut arms: Vec<[f64; 8]> = Vec::new();
        for l in plots.iter().filter(|l| l.side >= 4.0 && l.side <= 8.0) {
            for (ax, s) in [(false, 1.0), (false, -1.0), (true, 1.0), (true, -1.0)] {
                if w.next() > 0.5 {
                    continue;
                }
                let (h, mid, c, other) = if ax { (l.hz, l.z, l.cz, l.hx) } else { (l.hx, l.x, l.cx, l.hz) };
                let edge = mid + s * (h - 0.1);
                let v = c + s * l.side / 2.0;
                let to = if on(v, 16.0) && wide(v) { v - s * 0.62 } else { v };
                let along = (w.next() - 0.5) * 1.1 * other;
                let turn = match (ax, s > 0.0) {
                    (true, true) => PI / 2.0,
                    (true, false) => -PI / 2.0,
                    (false, true) => 0.0,
                    (false, false) => PI,
                };
                let (x, z) = if ax { (l.x + along, edge) } else { (edge, l.z + along) };
                arms.push([x, z, (to - edge).abs(), turn, l.fill + 1.5 + w.next(), 0.28 + w.next() * 0.2, w.next(), (w.next() * 4.0).floor()]);
            }
        }
        // Rings an avenue runs through, each driven by a small gear.
        if !tr.spire() {
            for &[x, y, z, r] in &tr.rings {
                let l = Plot { height: 15.0, fill: 26.1, fill_for: 1.0, rise: 26.8 + z.abs() * 0.018, rise_for: 3.4, ..Plot::default() };
                let back = if tr.back { -1.0 } else { 1.0 };
                let speed = if r > 12.0 { 0.12 } else { 0.22 } * if z % 64.0 != 0.0 { 1.0 } else { -1.0 };
                let g = Gear { x, y, z: z - 0.8 * back, r, n: 28.0, speed, thick: 1.6, axle: back, hole: 0.725, ..GEAR };
                w.next();
                w.gear_seeded(&l, g, 0.62);
                w.next();
                w.next();
                let k = w.gear_seeded(&l, Gear { hole: 0.2, ..Works::meshed(g, 0.42, 9.0) }, 0.3);
                w.part(&l, k.x, z - 0.1, 0.35, 0.35, 0.0, k.y + 0.2, STEEL);
            }
        }

        // Agents. 0 builds a plot and stays with it, 1 walks an avenue, 2
        // goes back and forth, 3 flies.
        let mut agents: Vec<[f64; 16]> = Vec::new();
        for l in &plots {
            if w.next() < 0.36 {
                continue;
            }
            agents.push([l.x, l.z, l.x + 0.7 * l.hx, l.z - 0.8 * l.hz, 22.0 + w.next() * 1.4, 23.55, 999.0, 0.55, 0.0, l.hx, l.hz, w.next(), l.height, l.rise, l.rise_for, l.fill]);
        }
        for c in &cuts {
            if c.side == 4.0 || c.side == 8.0 && w.next() > 0.4 {
                continue;
            }
            for _ in 0..if c.side == 16.0 { 4 } else { 1 } {
                let h = c.side / 2.0 - 1.4;
                let o = w.rnd.pick(&[-1.0, 1.0]) * if c.side == 16.0 { 0.5 } else { 0.42 };
                let t = c.fill + 1.5 + w.next() * 2.0;
                let ends = if w.next() < 0.5 { [c.cx + o, c.cz - h, c.cx + o, c.cz + h] } else { [c.cx - h, c.cz + o, c.cx + h, c.cz + o] };
                agents.push([ends[0], ends[1], ends[2], ends[3], t, 1.3 + w.next(), 999.0, 0.42, 2.0, 0.0, 0.0, w.next(), 0.0, 0.0, 1.0, 0.0]);
            }
        }
        let local = agents.len();
        let high: Vec<&Plot> = plots.iter().copied().filter(|l| l.height > 4.0).collect();
        let mut k = 0;
        for _ in 0..60_000 {
            if k == 1100 {
                break;
            }
            let (a, b) = (w.rnd.pick(&high), w.rnd.pick(&plots));
            let d = (a.x - b.x).hypot(a.z - b.z);
            if !(8.0..=46.0).contains(&d) {
                continue;
            }
            k += 1;
            agents.push([a.x, a.z, b.x, b.z, 30.0 + w.next() * 12.0, a.height + 0.6, 999.0, 0.5, 3.0, b.height + 0.6, 2.0 + d * 0.12, w.next(), 0.0, 0.0, 1.0, 0.0]);
        }
        if let Some(giant) = tr.flight() {
            if let Some(([x0, z0, x1, z1], y, phase, a)) = flight(&w.rnd, giant, path, &high) {
                let one = |x: f64, z: f64, y: f64, size: f64| [x0 + x, z0 + z, x1 + x, z1 + z, 28.5, y, 51.6, size, 3.0, y, 0.0, phase, 0.0, 0.0, 1.0, 0.0];
                if giant {
                    agents.push(one(0.0, 0.0, y, 9.0));
                } else {
                    let (s, c) = a.sin_cos();
                    for i in -10..=10_i32 {
                        let (b, e) = (i.abs() as f64 * 1.6, i as f64 * 1.3);
                        agents.push(one(-c * b - s * e, -s * b + c * e, y + (i & 1) as f64 * 0.4, 1.15));
                    }
                }
            } else {
                tr.no_event();
            }
        }
        let fixed = agents.len();
        struct Squad {
            v: f64,
            along_x: bool,
            dir: f64,
            u: f64,
            wide: bool,
            run: bool,
            key: f64,
        }
        let mut squads = Vec::new();
        for v in steps(20).skip(1) {
            for along_x in [false, true] {
                for dir in [1.0, -1.0] {
                    let wide = wide(v);
                    let step = if wide { 9.0 } else { 11.0 };
                    let mut u = -WORLD;
                    while u < WORLD - step {
                        squads.push(Squad { v, along_x, dir, u: u + w.next() * 4.0, wide, run: w.next() < 0.45, key: w.next() + if wide { -0.5 } else { 0.0 } + v.abs() / 300.0 });
                        u += step;
                    }
                }
            }
        }
        squads.sort_by(|a, b| a.key.total_cmp(&b.key));
        for q in &squads {
            let all = [1.3, 1.72, 2.12];
            let lanes = match (q.wide, q.run) {
                (true, true) => vec![w.rnd.pick(&all)],
                (true, false) => all.to_vec(),
                _ => vec![0.82],
            };
            let ranks = if q.run {
                1 + (w.next() * 3.0) as usize
            } else if q.wide {
                7
            } else {
                4
            };
            let speed = if q.run { 2.4 + w.next() * 1.2 } else { 1.5 };
            let t = (reach(q.v.hypot(q.u).min(WORLD - 9.0)) + 0.8 + w.next() * 2.0).max(14.5);
            for i in 0..ranks {
                for lane in &lanes {
                    let a = -WORLD * q.dir;
                    let ahead = WORLD + q.u * q.dir + i as f64 * if q.run { 1.3 } else { 0.62 };
                    let across = q.v + lane * q.dir * if q.along_x { 1.0 } else { -1.0 };
                    let ends = if q.along_x { [a, across, -a, across] } else { [across, a, across, -a] };
                    agents.push([ends[0], ends[1], ends[2], ends[3], t, speed, 999.0, 0.42, 1.0, ahead, 0.0, w.next(), 0.0, 0.0, 1.0, 0.0]);
                }
            }
        }

        let mut puffs: Vec<[f64; 10]> = Vec::new();
        for &[x, y, z, r, height, rise, rise_for, fill] in &w.chimneys {
            for i in 0..4 {
                puffs.push([x, y, z, r, height, rise, rise_for, fill, i as f64 / 4.0 + w.rnd.next() * 0.09, w.rnd.next()]);
            }
        }
        // One folding lid per machine. These are the same bays seen in plan,
        // under the hardware in perspective, then shut again for the final
        // aerial view.
        let mut bays: Vec<[f64; 12]> = Vec::new();
        for l in &plots {
            let code = match l.kind {
                Some(Kind::Gear | Kind::Tower | Kind::Yard) => 0.0,
                Some(Kind::Hall | Kind::Assembler) => 1.0,
                Some(Kind::Tanks) => 2.0,
                _ => 3.0,
            };
            bays.push([l.cx, l.cz, l.side * 0.5, l.fill, l.x, l.z, l.hx, l.hz, code, w.next(), w.next(), l.height]);
        }
        let crowd = crowd(&w.rnd);
        // Road margins leave some cells too narrow to house a machine. Their
        // covers slide out of the kerb with the other shutters.
        for l in leaves.iter().filter(|l| l.kind.is_none()) {
            bays.push([l.cx, l.cz, l.side * 0.5, 52.63, l.cx, l.cz, 0.001, 0.001, 1.0, 0.5, 0.5, 0.0]);
        }

        // The walkers there is no room for were drawn all the same, so the
        // rest of the factory is as it is.
        agents.truncate(fixed + ARMY);
        let mut keep = Keep { rows: Vec::new(), tiles: vec![Tile::default(); ACROSS * ACROSS] };
        // (Wares go first: they are the only ones that say where another is.)
        let half = |b: &[f64; 12]| ((b[0] - b[2]).abs() + (b[1] - b[3]).abs()) / 2.0;
        let on_belt = |b: &[f64; 12]| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0, half(b), b[4] + 0.4];
        let gear = |g: &[f64; 16]| [g[0], g[2], g[3] + g[9], if g[8] == 0.0 { g[1] + g[7] } else { g[1] + g[3] + g[9] }.max(g[12])];
        let gear_size = |g: &[f64; 16]| 2.0 * g[3];
        let (belts, order) = keep.layer(&roads.belts, on_belt, |_| 1.0);
        let mut place = vec![0; order.len()];
        for (now, was) in order.iter().enumerate() {
            place[*was as usize] = now as u32;
        }
        let (cargo, _) = {
            let belts = &roads.belts;
            for c in &mut roads.cargo {
                c[0] = f64::from(place[c[0] as usize]);
            }
            let sorted: Vec<&[f64; 12]> = order.iter().map(|i| &belts[*i as usize]).collect();
            keep.layer(&roads.cargo, |c| on_belt(sorted[c[0] as usize]), |_| 1.0)
        };
        // The screens draw nothing at random: the factory is as it was.
        let sites: Vec<Site> = plots.iter().map(|l| Site { x: l.x, z: l.z, hx: l.hx, hz: l.hz, height: l.height, rise: l.rise, rise_for: l.rise_for, spire: l.kind == Some(Kind::Spire) }).collect();
        let mut heights = Heights::new();
        for l in &plots {
            heights.raise(l.x, l.z, l.hx, l.hz, l.height);
        }
        for b in roads.belts.iter().filter(|b| b[4] > 1.0) {
            heights.raise((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0, (b[0] - b[2]).abs() / 2.0 + b[5], (b[1] - b[3]).abs() / 2.0 + b[5], b[4] + 0.6);
        }
        // (Out of the way of what crosses the sky.)
        let placed = signs::place(&sites, &heights, path, if tr.flight().is_some() { 12.0 } else { 26.0 }, if tr.canyon() { 8 } else { 5 });
        let mut screens: Vec<[f64; 8]> = Vec::new();
        for s in &placed {
            let l = &sites[s.site];
            let (height, rise, rise_for) = if s.legs { (s.y1, l.rise, l.rise_for.min(3.0)) } else { (l.height, l.rise, l.rise_for) };
            let mut part = |x: f64, z: f64, hx: f64, hz: f64, y0: f64, y1: f64, seed: f64| w.boxes.push([x, z, hx, hz, y0, y1, height, seed, l.rise, 0.4, rise, rise_for, STEEL, 0.0, 0.0, 0.5]);
            part(s.x, s.z, s.hx, s.hz, s.y0, s.y1, 0.0);
            if s.legs {
                let (a, b) = ((s.hx * 0.72).min(l.hx * 0.8), (s.hz * 0.72).min(l.hz * 0.8));
                for (i, j) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                    part(s.x + i * a, s.z + j * b, 0.2, 0.2, 0.2, s.y0, 0.6);
                }
            }
            screens.push([s.x, s.z, s.hx, s.hz, s.y0, s.y1, rise + rise_for, 0.0]);
        }
        // Ground slabs are already drawn as the continuous plan.
        w.boxes.retain(|b| b[6] >= 0.0 || b[5] > 0.4);
        let (wheels, middling): (Vec<_>, Vec<_>) = w.big.iter().copied().partition(|g| g[10] > 0.7);
        let cards = [w.small, middling].concat();
        let by_box = |b: &[f64; 16]| [b[0], b[1], b[2].max(b[3]), b[5].max(b[6]) + b[13]];
        let (boxes, order) = keep.layer(&w.boxes, by_box, |b| 2.0 * b[2].min(b[3]) * if b[6] > 10.0 { 2.0 } else { 1.0 });
        // (A glowing box lights the others, not itself.)
        let of_boxes: Vec<_> = order.iter().map(|i| &w.boxes[*i as usize]).map(|b| warmest(&w.lights, [b[0], (b[4] + b[5]) / 2.0, b[1]], b[2].max(b[3]))).collect();
        let (lids, order) = keep.layer(&bays, |b| [b[0], b[1], b[2], 1.4], |_| 1.0);
        let of_bays: Vec<_> = order.iter().map(|i| &bays[*i as usize]).map(|b| warmest(&w.lights, [b[0], 0.0, b[1]], b[2])).collect();
        let warm = [of_boxes, of_bays].map(|rows| {
            let first = keep.rows.len() as u32;
            keep.rows.extend(rows);
            first
        });
        World {
            warm,
            belts,
            cargo,
            boxes,
            drums: keep.layer(&w.drums, gear, gear_size).0,
            cards: keep.layer(&cards, gear, gear_size).0,
            arms: keep.layer(&arms, |a| [a[0], a[1], a[2] + 0.5, 2.0], |_| 1.0).0,
            locals: keep
                .layer(
                    &agents[..local],
                    |a| {
                        if a[8] > 1.0 {
                            [(a[0] + a[2]) / 2.0, (a[1] + a[3]) / 2.0, ((a[0] - a[2]).abs() + (a[1] - a[3]).abs()) / 2.0 + 0.6, 1.5]
                        } else {
                            [a[2], a[3], 2.0 * a[9].max(a[10]) + 0.6, a[12] + 1.5]
                        }
                    },
                    |_| 1.0,
                )
                .0,
            bays: lids,
            wheels: keep.all(&wheels),
            crowd: keep.all(&crowd),
            lights: keep.all(&w.lights),
            puffs: keep.all(&puffs),
            signs: keep.all(&screens),
            #[cfg(test)]
            placed: (placed, heights),
            travellers: keep.all(&agents[local..]),
            flights: fixed - local,
            cull: Travellers::new(&agents[local..], fixed - local),
            nearest: [false, true].map(|closing| {
                let first = keep.rows.len() as u32;
                keep.rows.extend(nearest(&swatches(&tr, closing, rich)));
                first
            }),
            tiles: keep.tiles,
            kept: keep.rows.into(),
            traits: tr,
        }
    }
}

/// The only gold in the mark is a crowd. Each agent has its place on a
/// square lattice, in olo-mark.svg's own rotated coordinates, with one more
/// row at the silhouette so its edge is covered.
fn crowd(rnd: &Random) -> Vec<[f64; 8]> {
    let pitch = 0.68;
    let inside = |u: f64, v: f64, a: f64, b: f64| (u / a).hypot(v / b);
    let (s, c) = 40.2_f64.to_radians().sin_cos();
    let (hs, hc) = 5.3_f64.to_radians().sin_cos();
    let mut out = Vec::new();
    for i in -80..=80_i32 {
        for j in -80..=80_i32 {
            let (x, y) = (i as f64 * pitch, j as f64 * pitch);
            let (u, v) = ((c * x - s * y) / 1.87 + 29.7, (s * x + c * y) / 1.87 + 32.7);
            if inside(u - 29.7, v - 32.7, 31.4, 24.2) > 1.03 {
                continue;
            }
            let hole = |x: f64, y: f64| inside(x * hc - y * hs, x * hs + y * hc, 15.16, 8.57);
            if inside(u - 30.4, v - 27.85, 29.2, 19.2) < 0.97 && hole(u - 30.53, v - 28.11) > 1.06 {
                continue;
            }
            let seed = rnd.next();
            let side = rnd.sign();
            let avenue = round((x - 74.0) / 16.0) * 16.0 + side * 1.5;
            // A fan of streams feeds the two rims from opposite ends.
            let from = if j % 2 != 0 { 1.0 } else { -1.0 } * (62.0 + rnd.next() * 90.0);
            out.push([avenue, from, x - 74.0, y, seed, y.atan2(x), pitch, rnd.next()]);
        }
    }
    out
}
