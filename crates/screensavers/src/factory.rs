//! A line breaks in two, folds into a square, and the square wakes up as
//! an agent. It divides until there is an army, the army draws a plan, and
//! the plan stands up as a factory in pixel art. At the end its roofs and
//! its people make the Olo mark, and all of it folds back into one square.
//!
//! A minute to a factory. Each has a number that decides its streets and
//! machines, its colours, the way the camera takes through it and what may
//! happen there; the next one is made on a thread while this one shows.

mod colours;
mod opening;
mod plan;
mod route;

use crate::{Clock, Color32, Frame, Info, Module, Opt, Rect, Rng, ShadeBlend, ShadeDraw, get_text, pos2, vec2};
use colours::{Rgb, hex};
use plan::{ACROSS, Layer, TILE, WORLD, World};
use route::{Camera, Event, Journey, Route, Traits, smooth};
use std::sync::mpsc::{Receiver, channel};

pub const FACTORY: Info = Info {
    name: "Factory",
    about: "Factory",
    options: &[Opt::Text { key: "number", label: "Factory number", default: "" }],
    uses_desktop: false,
    make: |o, seed| Box::new(Factory::new(get_text(o, "number", "").trim().parse().ok(), seed)),
};

const TICKS: usize = 60 * 60;
/// When the plan stands up.
const TILT: f64 = 26.0;
/// The most agents walking the avenues.
const ARMY: usize = 9000;
/// The first rows of the shader's data, before the instances.
const HEADER: usize = 62;
/// Where the instances of each kind start is written from this row on.
const BASES: usize = 54;

/// A minute's show. What needs no plan can start before it is made.
struct Show {
    traits: Traits,
    route: Route,
    world: Option<World>,
    coming: Receiver<World>,
}

impl Show {
    fn new(number: u32) -> Show {
        let traits = Traits::new(number);
        let (send, coming) = channel();
        let of = traits.clone();
        // Without a thread the show goes on without its machines.
        let _ = std::thread::Builder::new().name("factory".into()).spawn(move || {
            let path = route::fly_through(&of);
            let _ = send.send(World::new(of, &path));
        });
        Show { route: Route::new(&traits), traits, world: None, coming }
    }
}

struct Factory {
    clock: Clock,
    tick: usize,
    rng: Rng,
    /// The number asked for, which stays.
    fixed: Option<u32>,
    show: Show,
    next: Option<Show>,
    /// The journey before this one.
    last: Option<Journey>,
    data: Vec<[f32; 4]>,
    draws: Vec<ShadeDraw>,
    ink: Vec<opening::Ink>,
}

/// A tile in view, and the pixels a unit takes at its nearest point.
struct Seen {
    tile: usize,
    scale: f64,
}

/// The kinds of instance, in the order the shader looks up their rows.
#[derive(Clone, Copy)]
enum Of {
    Box,
    Ring,
    Drum,
    Card,
    Belt,
    BeltFar,
    BeltFlat,
    Ware,
    Arm,
    Agent,
    Shadow,
    Glow,
    Courier,
    Light,
    Smoke,
    Ink,
    Bay,
    Crowd,
}

/// The parts of the courier: middle and half its size, its paint (yellow,
/// ink, metal, eye, engine) and the wing it moves with.
fn courier_parts() -> Vec<[f32; 4]> {
    let mut parts = vec![[0.0, 0.0, 0.0, 0.50, 0.50, 0.4, 0.0, 0.0], [0.0, 0.035, 0.402, 0.365, 0.234, 0.018, 1.0, 0.0], [0.0, -0.43, 0.0, 0.44, 0.115, 0.32, 2.0, 0.0]];
    for s in [-1.0, 1.0] {
        parts.extend([
            [s * 0.157, 0.035, 0.424, 0.055, 0.089, 0.006, 3.0, 0.0],
            [s * 0.47, -0.1, 0.0, 0.084, 0.085, 0.22, 2.0, s],
            [s * 0.73, -0.08, 0.0, 0.20, 0.065, 0.30, 0.0, s],
            [s * 0.87, -0.046, 0.0, 0.065, 0.083, 0.31, 2.0, s],
            [s * 0.87, -0.142, 0.0, 0.052, 0.026, 0.29, 4.0, s],
            [s * 0.31, -0.55, 0.0, 0.083, 0.073, 0.19, 2.0, 0.0],
            [s * 0.31, -0.629, 0.0, 0.075, 0.016, 0.18, 4.0, 0.0],
        ]);
    }
    parts.iter().flat_map(|p: &[f32; 8]| [[p[0], p[1], p[2], p[3]], [p[4], p[5], p[6], p[7]]]).collect()
}

/// The device pixels to the side of one of the 3D's: about 225 to 290 of
/// them from top to bottom, whatever the screen. The change happens while
/// everything is dark, in two steps.
fn chunk(t: f64, w: u32, h: u32) -> u32 {
    if !(TILT..54.95).contains(&t) {
        return 1;
    }
    let whole = (w.min(h) as f64 / 256.0).round().max(1.0) as u32;
    if t < 26.45 && whole > 2 { whole.div_ceil(2) } else { whole }
}

/// The power dips once, holds, then fails. Slow ramps and no strobing:
/// flashing lights can hurt people. It comes back street by street.
fn blackout(t: f64, event: Event) -> f64 {
    if event != Event::Blackout || !(45.5..=51.4).contains(&t) {
        return 0.0;
    }
    (0.5 * smooth(t, 45.5, 45.75) * (1.0 - smooth(t, 45.85, 46.1))).max(smooth(t, 46.25, 46.65))
}

/// The tiles in view, the nearest first: what they hide costs nothing.
fn tiles_seen(c: &Camera, height: f64) -> Vec<Seen> {
    let mut seen = Vec::new();
    let near = |v: f64, lo: f64, hi: f64| (lo - v).max(0.0).max(v - hi);
    for tile in 0..ACROSS * ACROSS {
        let x = TILE * (tile % ACROSS) as f64 - WORLD;
        let z = TILE * (tile / ACROSS) as f64 - WORLD;
        let ([x0, x1], [z0, z1]) = ([x - 4.0, x + TILE + 4.0], [z - 4.0, z + TILE + 4.0]);
        let mut out = [0; 5];
        for i in 0..8 {
            let [x, y, w] = c.place([if i & 1 == 0 { x0 } else { x1 }, if i & 2 == 0 { 0.0 } else { 34.0 }, if i & 4 == 0 { z0 } else { z1 }]);
            for (n, is) in out.iter_mut().zip([x < -w, x > w, y < -w, y > w, w < c.near]) {
                *n += u32::from(is);
            }
        }
        if out.contains(&8) {
            continue;
        }
        let [ex, ey, ez] = c.eye;
        let (dx, dy, dz) = (near(ex, x0, x1), (ey - 5.0).max(0.0), near(ez, z0, z1));
        let d = if c.deep == 0.0 { c.far } else { (dx * dx + dy * dy + dz * dz).sqrt().max(1.0) };
        // Farther than the last visible haze, all is sunk in blue.
        if c.deep > 0.92 && d > c.far + 165.0 {
            continue;
        }
        seen.push(Seen { tile, scale: c.focal * height / 2.0 / d });
    }
    seen.sort_by(|a, b| b.scale.total_cmp(&a.scale));
    seen
}

impl Factory {
    fn new(fixed: Option<u32>, seed: u64) -> Factory {
        let mut rng = Rng::new(seed);
        let number = fixed.unwrap_or_else(|| (rng.next_u64() >> 32) as u32);
        Factory { clock: Clock::new(), tick: 0, rng, fixed, show: Show::new(number), next: None, last: None, data: Vec::new(), draws: Vec::new(), ink: Vec::new() }
    }

    /// A number whose factory is none of the last two journeys, in another
    /// colour and with another event.
    fn another(&mut self) -> u32 {
        let was = &self.show.traits;
        let mut number = 1;
        for _ in 0..200 {
            number = ((self.rng.next_u64() >> 32) as u32).max(1);
            let new = Traits::new(number);
            if new.journey != was.journey && Some(new.journey) != self.last && new.colours != was.colours && (new.event != was.event || new.event == Event::None) {
                break;
            }
        }
        number
    }

    fn advance(&mut self, dt: f32) {
        self.tick += self.clock.steps(dt);
        if self.tick >= TICKS {
            self.tick %= TICKS;
            if let Some(next) = self.next.take() {
                self.last = Some(self.show.traits.journey);
                self.show = next;
            }
        }
        if self.show.world.is_none()
            && let Ok(world) = self.show.coming.try_recv()
        {
            self.show.world = Some(world);
        }
        if self.fixed.is_none() && self.next.is_none() && self.show.world.is_some() {
            let number = self.another();
            self.next = Some(Show::new(number));
        }
    }

    /// The instances of `layer` in the tiles seen at a scale in `within`
    /// that are at least `least` pixels. Their first row and how many.
    fn tiles(&mut self, layer: fn(&World) -> &Layer, seen: &[Seen], within: std::ops::Range<f64>, least: f64) -> (usize, u32) {
        let first = self.data.len();
        let Some(world) = &self.show.world else { return (first, 0) };
        let layer = layer(world);
        for s in seen.iter().filter(|s| within.contains(&s.scale)) {
            let (from, count) = layer.tiles[s.tile];
            let sizes = &layer.sizes[from as usize..(from + count) as usize];
            let n = if least > 0.0 { sizes.partition_point(|v| *v as f64 * s.scale >= least) } else { sizes.len() };
            let start = from as usize * layer.rows;
            self.data.extend_from_slice(&layer.data[start..start + n * layer.rows]);
        }
        (first, ((self.data.len() - first) / layer.rows) as u32)
    }

    fn all(&mut self, of: fn(&World) -> &[[f32; 4]], rows: usize) -> (usize, u32) {
        let first = self.data.len();
        if let Some(world) = &self.show.world {
            self.data.extend_from_slice(of(world));
        }
        (first, ((self.data.len() - first) / rows) as u32)
    }

    /// Those who travel are looked up one by one: a body for the near ones,
    /// a dot for the rest.
    fn travellers(&mut self, t: f64, c: &Camera, height: f64, body: f64) -> u32 {
        let Some(world) = &self.show.world else { return 0 };
        let big = if world.traits.event == Event::Giant { 18.0 } else { 1.0 };
        if height / (2.0 * c.half) * big <= 0.7 * body {
            return 0;
        }
        let mut n = 0;
        for a in world.agents[world.local * 4..].chunks_exact(4).take(world.fixed - world.local + ARMY) {
            let [a0, a1, a2, _] = [0, 1, 2, 3].map(|i| a[i].map(f64::from));
            if t < a1[0] || t >= a1[2] {
                continue;
            }
            let (at, size) = ([a0[0], a0[1]], a1[3]);
            let to = |u: f64| [at[0] + (a0[2] - at[0]) * u, at[1] + (a0[3] - at[1]) * u];
            let (p, y) = if a2[0] > 2.0 {
                let long = (a0[0] - a0[2]).hypot(a0[1] - a0[3]);
                let u = (t * 0.9 / (4.0 + long * 0.5) + a2[3]).fract() * 2.0;
                let u = if u > 1.0 { 2.0 - u } else { u };
                let u = u * u * (3.0 - 2.0 * u);
                (to(u), a1[1] + (a2[1] - a1[1]) * u + a2[2] * 4.0 * u * (1.0 - u))
            } else {
                let long = (a0[0] - a0[2]).abs() + (a0[1] - a0[3]).abs();
                (to(((a2[1] + t * a1[1]) / long).fract()), 0.0)
            };
            let [x, y, w] = c.place([p[0], y, p[1]]);
            if w < c.near || size * c.focal * height / 2.0 / w < body * 0.95 {
                continue;
            }
            let edge = w + (1.2 + 2.0 * size) * c.focal;
            if x.abs() > edge || y.abs() > edge {
                continue;
            }
            self.data.extend_from_slice(a);
            n += 1;
            if n == 3000 {
                break;
            }
        }
        n
    }

    fn put(&mut self, of: Of, vertex: &'static str, fragment: &'static str, vertices: u32, (first, count): (usize, u32), blend: ShadeBlend) {
        if count > 0 {
            self.data[BASES + of as usize / 4][of as usize % 4] = first as f32;
            self.draws.push(ShadeDraw { vertex, fragment, count: count * vertices, blend });
        }
    }

    fn sky(&mut self) {
        self.draws.push(ShadeDraw { vertex: "vs_sky", fragment: "fs_sky", count: 3, blend: ShadeBlend::Opaque });
    }

    /// Everything the shader needs for this moment on a picture of `w` by
    /// `h` device pixels. Returns the size of its own pixels.
    fn frame(&mut self, w: u32, h: u32) -> u32 {
        use ShadeBlend::{Additive, Alpha, Opaque};
        let t = self.tick as f64 / 60.0;
        let pixel = chunk(t, w, h);
        let (w, h) = (w.div_ceil(pixel), h.div_ceil(pixel));
        let art = (TILT..54.95).contains(&t);
        // What is worth drawing at a size on a finer picture still is.
        let q = match (art, pixel) {
            (false, _) => 1.0,
            (true, 1) => 0.325,
            _ => 1.3 / pixel as f64,
        };
        let body = if t < 26.6 { 1e5 } else { 12.0 * q };
        let aspect = w as f64 / h as f64;
        let height = h as f64;
        let c = Camera::new(&self.show.route, t, aspect);
        self.header(t, &c, [w as f64, height], art, body);
        let plan = c.deep == 0.0;
        let seen = if (16.4..=53.7).contains(&t) { tiles_seen(&c, height) } else { Vec::new() };
        let any = 0.0..f64::INFINITY;

        let hardware = t > 26.38 && t < 53.7;
        let carrier = t > 37.15 && t < 44.6;
        let mut travellers = (0, 0);
        if hardware {
            let rings = self.all(|w| &w.wheels, 4);
            self.put(Of::Ring, "vs_ring", "fs_gear", 1512, rings, Opaque);
            if carrier {
                let parts = courier_parts();
                let at = (self.data.len(), parts.len() as u32 / 2);
                self.data.extend(parts);
                self.put(Of::Courier, "vs_courier", "fs_courier", 36, at, Opaque);
            }
            let at = self.tiles(|w| &w.boxes, &seen, any.clone(), 3.4);
            self.put(Of::Box, "vs_box", "fs_box", 18, at, Opaque);
            let at = self.tiles(|w| &w.cargo, &seen, 68.0 * q..f64::INFINITY, 0.0);
            self.put(Of::Ware, "vs_ware", "fs_thing", 30, at, Opaque);
            let at = self.tiles(|w| &w.drums, &seen, any.clone(), 28.0 * q);
            self.put(Of::Drum, "vs_drum", "fs_gear", 144, at, Opaque);
            let at = self.tiles(|w| &w.arms, &seen, 52.0 * q..f64::INFINITY, 0.0);
            self.put(Of::Arm, "vs_arm", "fs_thing", 150, at, Opaque);
            let mut at = self.tiles(|w| &w.locals, &seen, body / 0.37..f64::INFINITY, 0.0);
            travellers.0 = self.data.len();
            if t >= 26.6 {
                travellers.1 = self.travellers(t, &c, height, body);
            }
            at.1 += travellers.1;
            self.put(Of::Agent, "vs_agent", "fs_agent", 150, at, Opaque);
        }
        if (16.4..53.6).contains(&t) {
            let [low, near] = if plan { [f64::INFINITY; 2] } else { [14.0 * q, 48.0 * q] };
            let at = self.tiles(|w| &w.belts, &seen, near..f64::INFINITY, 0.0);
            self.put(Of::Belt, "vs_belt", "fs_belt", 36, at, Opaque);
            let at = self.tiles(|w| &w.belts, &seen, low..near, 0.0);
            self.put(Of::BeltFar, "vs_belt_far", "fs_belt", 36, at, Opaque);
            let at = self.tiles(|w| &w.belts, &seen, 0.0..low, 0.0);
            self.put(Of::BeltFlat, "vs_belt_flat", "fs_belt", 6, at, Opaque);
        }
        if (16.25..59.12).contains(&t) {
            let at = self.all(|w| &w.bays, 3);
            let fragment = if t < 51.25 {
                "fs_bay"
            } else if t < 57.42 {
                "fs_seal"
            } else {
                "fs_shutter"
            };
            self.put(Of::Bay, "vs_bay", fragment, 6, at, Opaque);
        }
        self.sky();
        if hardware {
            let at = self.tiles(|w| &w.cards, &seen, any, 8.0 * q);
            self.put(Of::Card, "vs_card", "fs_gear", 6, at, Opaque);
        }
        self.put(Of::Shadow, "vs_shadow", "fs_shadow", 6, travellers, Alpha);
        if t > 28.0 && t < 51.4 {
            let at = self.all(|w| &w.puffs, 3);
            self.put(Of::Smoke, "vs_smoke", "fs_smoke", 6, at, Alpha);
        }
        if t > 50.7 && t < 59.2 {
            let at = self.all(|w| &w.crowd, 2);
            self.put(Of::Crowd, "vs_crowd", "fs_crowd", 6, at, Alpha);
        }
        if opening::shows(t) {
            let [line, ground, gold, blue, steel] = [colours::LINE, colours::GROUND, colours::GOLD, colours::BLUE, colours::STEEL].map(hex);
            opening::draw(&mut self.ink, t, w as f64, height, c.half, &opening::Palette { line, ground, gold, blue, steel });
            let at = (self.data.len(), self.ink.len() as u32);
            self.data.extend(self.ink.iter().flatten());
            self.put(Of::Ink, "vs_ink", "fs_ink", 6, at, Alpha);
        }
        // Light comes last, over everything it can reach.
        if let Some(world) = &self.show.world {
            let (people, event) = (world.agents.len().min((world.fixed + ARMY) * 4), world.traits.event);
            if t > 27.9 && t < 52.2 {
                self.draws.push(ShadeDraw { vertex: "vs_aura", fragment: "fs_aura", count: if carrier { 36 } else { 24 }, blend: Additive });
            }
            if t > 30.0 && t < 50.0 {
                self.draws.push(ShadeDraw { vertex: "vs_chips", fragment: "fs_chips", count: 240 * 6, blend: Additive });
            }
            if t > 29.0 && t < 51.4 {
                let at = self.all(|w| &w.lights, 2);
                self.put(Of::Light, "vs_light", "fs_light", 6, at, Additive);
            }
            if t > 21.3 && t < 53.7 {
                let first = self.data.len();
                if let Some(world) = &self.show.world {
                    self.data.extend_from_slice(&world.agents[..people]);
                }
                self.put(Of::Glow, "vs_glow", "fs_glow", 6, (first, people as u32 / 4), Additive);
            }
            if event == Event::Fireworks && t > 44.8 && t < 51.5 {
                self.draws.push(ShadeDraw { vertex: "vs_burst", fragment: "fs_burst", count: 560 * 6, blend: Additive });
            }
        }
        pixel
    }

    /// The rows the shader reads by name.
    fn header(&mut self, t: f64, c: &Camera, [w, h]: [f64; 2], art: bool, body: f64) {
        self.draws.clear();
        self.data.clear();
        self.data.resize(HEADER, [0.0; 4]);
        let tr = self.show.world.as_ref().map_or(&self.show.traits, |w| &w.traits);
        let is = |b: bool| if b { 1.0 } else { 0.0 };
        let row = |v: [f64; 4]| v.map(|v| v as f32);
        let to = |[x, y, z]: [f64; 3]| row([x, y, z, 0.0]);
        let colour = |[r, g, b]: Rgb| [r, g, b, 1.0];
        let d = &mut self.data;
        for i in 0..4 {
            d[i] = row(c.m[i]);
        }
        d[4] = row([c.eye[0], c.eye[1], c.eye[2], t]);
        d[5] = row([w, h, c.far, c.deep]);
        d[6] = row([smooth(t, 51.3, 53.6), c.near, c.focal, body]);
        // Off the avenue its own light is out of the way.
        let street = if tr.spire() || tr.wheel() { 1e4 } else { 16.0 };
        d[7] = row([is(art), if tr.back { -1.0 } else { 1.0 }, (tr.seed % 997) as f64 / 997.0, street]);
        d[8] = row([is(tr.gates()), is(tr.spire()), tr.mist, blackout(t, tr.event)]);
        let turn = match (tr.gates(), tr.back) {
            (false, _) => c.back[0].atan2(c.back[2]),
            (true, true) => std::f64::consts::PI,
            _ => 0.0,
        };
        d[9] = row([(t - 48.1) * 62.0, w / h, turn.cos(), turn.sin()]);
        d[10] = row([tr.pool[0], tr.pool[1], is(tr.spire() || tr.wheel()), 0.0]);
        d[11] = row(route::courier(tr, t, c, w / h));
        for (i, of) in [colours::GROUND, tr.sky, tr.colours[0], tr.colours[1], tr.colours[2], colours::LINE, colours::PLATE, colours::BLUE, colours::STEEL, colours::EDGE].into_iter().enumerate() {
            d[12 + i] = colour(hex(of));
        }
        for (i, ring) in tr.rings.iter().take(4).enumerate() {
            d[22 + i] = row(*ring);
        }
        for (i, of) in colours::swatches(tr, t > 52.0).into_iter().enumerate() {
            d[26 + i] = colour(of);
        }
        d[59] = to(c.right);
        d[60] = to(c.up);
        d[61] = to(c.back);
    }
}

impl Module for Factory {
    fn draw(&mut self, f: &Frame) {
        let w = (f.rect.width() / f.pixel()).round();
        let h = (f.rect.height() / f.pixel()).round();
        if w < 1.0 || h < 1.0 {
            return;
        }
        self.advance(f.dt);
        let pixel = self.frame(w as u32, h as u32);
        if !f.canvas.shade_pixels(f.rect, pixel, include_str!("factory.wgsl"), &self.data, &self.draws) {
            self.fallback(f);
        }
    }
}

impl Factory {
    /// Without shaders the opening is the same, and a ring stands for the
    /// factory it leads to.
    fn fallback(&self, f: &Frame) {
        let paint = |[r, g, b]: Rgb, a: f32| Color32([r, g, b, a].map(|v| (v * 255.0).round() as u8));
        f.canvas.rect_filled(f.rect, 0.0, paint(hex(colours::GROUND), 1.0));
        let t = self.tick as f64 / 60.0;
        if opening::shows(t) {
            let k = f.pixel();
            for [[x, y, w, h], [r, g, b, a]] in &self.ink {
                f.canvas.rect_filled(Rect::from_min_size(pos2(f.rect.left() + x * k, f.rect.top() + y * k), vec2(w * k, h * k)), 0.0, paint([*r, *g, *b], *a));
            }
            return;
        }
        let near = (smooth(t, 23.42, 27.0) * (1.0 - smooth(t, 56.0, 58.65))) as f32;
        let (middle, r) = (f.rect.center(), f.rect.height().min(f.rect.width()) * 0.3 * near);
        f.canvas.circle_stroke(middle, r, r * 0.24, paint(hex(colours::BLUE), near));
        for i in 0..24 {
            let a = i as f32 / 24.0 * std::f32::consts::TAU + t as f32 * 0.3;
            let half = r * 0.045;
            f.canvas.rect_filled(Rect::from_min_size(pos2(middle.x + a.cos() * r - half, middle.y + a.sin() * r - half), vec2(half * 2.0, half * 2.0)), 0.0, paint(hex(colours::GOLD), near));
        }
    }
}

#[cfg(test)]
mod tests;
