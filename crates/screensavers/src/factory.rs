//! A line breaks in two, folds into a square, and the square wakes up as
//! an agent. It divides until there is an army, the army draws a plan, and
//! the plan stands up as a factory in pixel art. At the end its roofs and
//! its people make the Olo mark, and all of it folds back into one square.
//!
//! A minute to a factory. Each has a number that decides its streets and
//! machines, its colours, the way the camera takes through it and what may
//! happen there; the next one is made on a thread while this one shows.

mod colours;
mod cull;
mod opening;
mod plan;
mod route;
mod signs;

use crate::{Color32, Frame, Info, Module, Opt, Options, Rect, Rng, ShadeBlend, ShadeDraw, ShadeSoon, Shading, Shadows, get_text, get_usize, pos2, vec2};
use colours::{Rgb, hex};
use cull::CullParams;
use plan::{ACROSS, Layer, TILE, Tile, WORLD, World};
use route::{Camera, Event, Journey, Route, Traits, smooth};
use std::sync::mpsc::{Receiver, channel};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Economic,
    Normal,
    Ultra,
}

impl Mode {
    fn from_options(o: &Options) -> Mode {
        match get_usize(o, "mode", 1) {
            0 => Mode::Economic,
            2 => Mode::Ultra,
            _ => Mode::Normal,
        }
    }
}

pub const FACTORY: Info = Info {
    name: "Factory",
    about: "Factory",
    options: &[
        Opt::Text { key: "number", label: "Seed number", default: "", hint: "Random", note: "Leave it empty for a new factory every minute. The same number always shows the same factory." },
        Opt::Choice { key: "mode", label: "Graphics", choices: &["Economic", "Normal", "Ultra"], default: 1 },
    ],
    uses_desktop: false,
    make: |o, seed| Box::new(Factory::new(get_text(o, "number", "").trim().parse().ok(), Mode::from_options(o), seed)),
};

const LOOP: f64 = 60.0;
const TICKS: usize = 60 * 60;
/// When the plan stands up.
const TILT: f64 = 26.0;
/// The most rectangles worth drawing one by one.
const FEW: usize = 64;
/// How many seconds a new Factory asks for its shaders to be made ready: a
/// few frames' worth, as the window's own format may not be known at first.
const ASKING: f64 = 3.0;
/// The most agents walking the avenues.
const ARMY: usize = 9000;
/// The first rows of the shader's data, before the instances.
const HEADER: usize = LIGHT + 3;
/// Where the shadow maps look, then the kept rows of the furnaces' light.
const LIGHT: usize = 34 + colours::SWATCHES;
/// Where the instances of each kind start is written from this row on.
const BASES: usize = 26;
/// Half the frames of a 60 Hz display.
const HALF: f64 = 1.0 / 30.0;
/// The rows of the small pictures the thresholds of detail are for.
const ROWS: f64 = 256.0;
/// The rows of Normal's own.
const FINE: f64 = 360.0;

/// A minute's show. What needs no plan can start before it is made.
struct Show {
    traits: Traits,
    route: Route,
    world: Option<World>,
    coming: Receiver<World>,
}

impl Show {
    fn new(number: u32, mode: Mode) -> Show {
        let traits = Traits::new(number);
        let (send, coming) = channel();
        let of = traits.clone();
        // Without a thread the show goes on without its machines.
        let _ = std::thread::Builder::new().name("factory".into()).spawn(move || {
            let path = route::fly_through(&of);
            let _ = send.send(World::new(of, &path, mode == Mode::Normal));
        });
        Show { route: Route::new(&traits), traits, world: None, coming }
    }
}

struct Factory {
    /// Seconds into the show.
    time: f64,
    tick: usize,
    rng: Rng,
    /// The number asked for, which stays.
    fixed: Option<u32>,
    mode: Mode,
    show: Show,
    next: Option<Show>,
    /// The journey before this one.
    last: Option<Journey>,
    data: Vec<[f32; 4]>,
    draws: Vec<ShadeDraw>,
    /// What casts Ultra's shadows: near the lens, and all over the city.
    casts: [Vec<ShadeDraw>; 2],
    soon: Vec<ShadeSoon>,
    ink: Vec<opening::Ink>,
    near_ids: Vec<u32>,
    glow_ids: Vec<u32>,
    listed: Vec<u32>,
    /// The ink is all there is, and little enough to be the window's own.
    sparse: bool,
    /// Seconds since it was made, whatever the loop is at.
    age: f64,
    /// The time of day, as the shader takes it (`signs::digits`).
    clock: f32,
}

/// A tile in view, and the pixels a unit takes at its nearest point.
#[derive(Clone, Copy)]
struct Seen {
    tile: usize,
    scale: f64,
}

/// The kinds of instance, in the order the shader looks up their rows:
/// kept ones, then this frame's.
#[derive(Clone, Copy)]
enum Of {
    Box,
    Ring,
    Drum,
    Card,
    Belt,
    Ware,
    Arm,
    Local,
    Traveller,
    Light,
    Smoke,
    Bay,
    Crowd,
    Nearest,
    Courier,
    Ink,
    Near,
    Glow,
    BoxList,
    CardList,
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

/// The device pixels to the side of one of the picture's own. The 3D of
/// Normal and Economic is pixel art: about 225 to 290 of them from top to
/// bottom, whatever the screen. The change happens while everything is dark,
/// in two steps. Economic draws the flat parts at about 1080 rows at most.
fn chunk(mode: Mode, t: f64, w: u32, h: u32) -> u32 {
    let whole = |rows: f64| (w.min(h) as f64 / rows).round().max(1.0) as u32;
    let flat = !(TILT..54.95).contains(&t);
    let rows = if mode == Mode::Normal { FINE } else { ROWS };
    match mode {
        Mode::Ultra => 1,
        Mode::Normal if flat => 1,
        Mode::Economic if flat => whole(1080.0),
        _ if t < 26.45 && whole(rows) > 2 => whole(rows).div_ceil(2),
        _ => whole(rows),
    }
}

/// Adaptive render size for Ultra's 3D pass on 4K-class displays.
/// Caps 3D at ~1800p (3200x1800 on 4K, 1.2x smooth wp_viewport scaling) with
/// fullscreen FXAA so 4K holds 60 fps with p99 comfortably below 12 ms even
/// under GPU clock dips, with no hard pixels and no mid-act jumps.
fn ultra_3d_size(mode: Mode, in_3d: bool, w: u32, h: u32) -> Option<[u32; 2]> {
    if mode == Mode::Ultra && in_3d && u64::from(w) * u64::from(h) > 5_800_000 {
        let scale = (5_760_000.0 / (w as f64 * h as f64)).sqrt();
        let rw = ((w as f64 * scale).round() as u32).clamp(1, w);
        let rh = ((h as f64 * scale).round() as u32).clamp(1, h);
        Some([rw, rh])
    } else {
        None
    }
}

/// MSAA sample count for Ultra's 3D pass. 1080p uses 4x MSAA, 1440p uses
/// 2x MSAA, and 4K uses 1800p + fullscreen FXAA.
fn samples_for(mode: Mode, in_3d: bool, w: u32, h: u32) -> u32 {
    if mode == Mode::Ultra && in_3d {
        let [rw, rh] = ultra_3d_size(mode, in_3d, w, h).unwrap_or([w, h]);
        let px = u64::from(rw) * u64::from(rh);
        if px <= 2_500_000 {
            4
        } else if px <= 4_000_000 {
            2
        } else {
            1
        }
    } else {
        1
    }
}

/// The power dips once, holds, then fails. Slow ramps and no strobing:
/// flashing lights can hurt people. It comes back street by street.
fn blackout(t: f64, event: Event) -> f64 {
    if event != Event::Blackout || !(45.5..=51.4).contains(&t) {
        return 0.0;
    }
    (0.5 * smooth(t, 45.5, 45.75) * (1.0 - smooth(t, 45.85, 46.1))).max(smooth(t, 46.25, 46.65))
}

/// The key light of Ultra, and the axes of what it sees. (`SUN` in the shader.)
const SUN: [f64; 3] = [0.3403, 0.9007, 0.2702];
const SUN_X: [f64; 3] = [0.6218, 0.0, -0.7831];
const SUN_Y: [f64; 3] = [-0.7054, 0.4345, -0.5601];
/// Pixels to a shadow map's side, and half the units each covers.
const SHADOW: u32 = 2048;
const COVERS: [f64; 2] = [24.0, 105.0];

/// Where each map looks: its middle on the light's axes, what it covers, and
/// how far along the light. It moves by whole pixels, so shadows don't crawl.
fn shadow_maps(c: &Camera) -> [[f64; 4]; 2] {
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let ground = if c.back[1] > 0.02 { (c.eye[1] - 1.0).max(0.0) / c.back[1] } else { 1e4 };
    COVERS.map(|half| {
        let d = ground.min(half * 0.82).max(if half > 50.0 { ground.min(c.far) } else { 0.0 });
        let at: [f64; 3] = std::array::from_fn(|i| c.eye[i] - c.back[i] * d);
        let step = 2.0 * half / SHADOW as f64;
        let whole = |v: f64| (v / step).round() * step;
        [whole(dot(at, SUN_X)), whole(dot(at, SUN_Y)), half, dot(at, SUN).round()]
    })
}

/// The tiles with something that a shadow map covers.
fn tiles_lit(map: [f64; 4], tiles: &[Tile]) -> Vec<Seen> {
    let mut lit = Vec::new();
    for (tile, holds) in tiles.iter().enumerate() {
        let x = TILE * (tile % ACROSS) as f64 - WORLD;
        let z = TILE * (tile / ACROSS) as f64 - WORLD;
        let m = holds.over.max(0.0) + 0.5;
        let mut out = [0; 4];
        for i in 0..8 {
            let p = [if i & 1 == 0 { x - m } else { x + TILE + m }, if i & 2 == 0 { 0.0 } else { holds.high + 0.5 }, if i & 4 == 0 { z - m } else { z + TILE + m }];
            let [u, v] = [SUN_X, SUN_Y].map(|a| a[0] * p[0] + a[1] * p[1] + a[2] * p[2]);
            for (n, is) in out.iter_mut().zip([u < map[0] - map[2], u > map[0] + map[2], v < map[1] - map[2], v > map[1] + map[2]]) {
                *n += u32::from(is);
            }
        }
        if !out.contains(&8) {
            // What is smaller than two of the map's pixels casts nothing.
            lit.push(Seen { tile, scale: SHADOW as f64 / (2.0 * map[2]) });
        }
    }
    lit
}

/// Only Ultra's shader has shadow maps to read, and so only it needs them.
fn shader(mode: Mode) -> &'static str {
    match mode {
        Mode::Ultra => concat!(include_str!("factory.wgsl"), include_str!("factory/shadows.wgsl")),
        _ => concat!(include_str!("factory.wgsl"), "fn sun(p: vec3f, n: vec3f) -> f32 { return 1.0; }\n"),
    }
}

/// Every draw a minute has, in the order it needs them, for a picture whose
/// 3D takes `samples`. (A test keeps it whole.)
fn soon(mode: Mode, samples: u32) -> Vec<ShadeSoon> {
    use ShadeBlend::{Additive, Alpha, AlphaToCoverage, Opaque};
    let ultra = mode == Mode::Ultra;
    // What each mode calls its own.
    let of = |eco: &'static str, normal: &'static str, best: &'static str| match mode {
        Mode::Economic => eco,
        Mode::Normal => normal,
        Mode::Ultra => best,
    };
    let kind = |vertex, fragment, blend, depth| ShadeSoon {
        draw: ShadeDraw { vertex, fragment, first: 0, count: 0, blend, quads: vertex != "vs_sky" },
        depth,
        samples: if depth { samples } else { 1 },
        fxaa: ultra && depth && samples == 1,
        shadowed: ultra && depth,
        casts: false,
    };
    let flat = [
        ("vs_bay", "fs_plan_bay_build", Opaque),
        ("vs_belt_flat", "fs_plan_belt", Opaque),
        ("vs_glow", "fs_glow", Additive),
        ("vs_glow_local", "fs_glow", Additive),
        ("vs_bay", "fs_plan_bay", Opaque),
    ];
    let (thing, agent) = (of("fs_thing", "fs_thing", "fs_thing_ultra"), of("fs_agent", "fs_agent", "fs_agent_ultra"));
    let belt = of("fs_belt", "fs_belt", "fs_belt_ultra");
    let solid = [
        ("vs_bay", of("fs_bay", "fs_bay", "fs_bay_ultra"), Opaque),
        ("vs_belt", belt, Opaque),
        ("vs_belt_far", belt, Opaque),
        (of("vs_belt_flat", "vs_belt_flat_fine", "vs_belt_flat_fine"), of("fs_belt", "fs_belt_flat_fine", "fs_belt_flat_ultra"), Opaque),
        ("vs_sky", of("fs_sky", "fs_sky_fine", "fs_sky_ultra"), Opaque),
        ("vs_ring", of("fs_ring", "fs_ring_fine", "fs_ring_ultra"), Opaque),
        (of("vs_box_listed", "vs_box", "vs_box"), of("fs_box", "fs_box_fine", "fs_box_ultra"), Opaque),
        (of("vs_drum", "vs_drum_fine", "vs_drum_fine"), of("fs_drum", "fs_drum_fine", "fs_drum_ultra"), Opaque),
        (of("vs_card_listed", "vs_card_fine", "vs_card_fine"), of("fs_card", "fs_card_fine", "fs_card_ultra"), if ultra && samples > 1 { AlphaToCoverage } else { Opaque }),
        ("vs_ware", thing, Opaque),
        ("vs_arm", thing, Opaque),
        ("vs_sign", "fs_sign", Opaque),
        ("vs_local", agent, Opaque),
        ("vs_traveller", agent, Opaque),
        ("vs_glow", "fs_glow", Additive),
        ("vs_glow_local", "fs_glow", Additive),
        ("vs_shadow", "fs_shadow", Alpha),
        ("vs_aura", of("fs_aura", "fs_aura_fine", "fs_aura_fine"), Additive),
        ("vs_smoke", "fs_smoke", Alpha),
        ("vs_light", of("fs_light", "fs_light_fine", "fs_light_fine"), Additive),
        ("vs_chips", "fs_chips", Additive),
        ("vs_courier", of("fs_courier", "fs_courier_fine", "fs_courier_fine"), Opaque),
        ("vs_bay", of("fs_seal", "fs_seal", "fs_seal_ultra"), Opaque),
        ("vs_crowd", "fs_crowd", Alpha),
        ("vs_burst", "fs_burst", Additive),
    ];
    let mark = [
        ("vs_bay_outer", "fs_mark_outer", Opaque),
        ("vs_bay_emblem", "fs_mark_emblem", Opaque),
        ("vs_bay_bar", "fs_mark_bar", Opaque),
        ("vs_bay_word", "fs_mark_word", Opaque),
        ("vs_crowd", "fs_crowd", Alpha),
    ];
    let mut all: Vec<_> = flat.into_iter().map(|(v, f, b)| kind(v, f, b, false)).collect();
    if ultra {
        let casts = [
            ("vs_cast_box", ""),
            ("vs_cast_drum", ""),
            ("vs_cast_ring", ""),
            ("vs_cast_card", "fs_cast_card"),
            ("vs_cast_belt", ""),
            ("vs_cast_ware", ""),
            ("vs_cast_arm", ""),
            ("vs_cast_local", ""),
            ("vs_cast_agent", ""),
            ("vs_cast_far_box", ""),
            ("vs_cast_far_drum", ""),
            ("vs_cast_far_ring", ""),
            ("vs_cast_far_card", "fs_cast_card"),
        ];
        all.extend(casts.map(|(v, f)| ShadeSoon { casts: true, ..kind(v, f, Opaque, true) }));
    }
    // (Ultra's workers cast real ones.)
    all.extend(solid.into_iter().filter(|(v, ..)| !ultra || *v != "vs_shadow").map(|(v, f, b)| kind(v, f, b, true)));
    all.extend(mark.into_iter().map(|(v, f, b)| kind(v, f, b, false)));
    all
}

/// The tiles in view, the nearest first: what they hide costs nothing.
fn tiles_seen(c: &Camera, height: f64, tiles: &[Tile]) -> Vec<Seen> {
    let mut seen = Vec::new();
    let near = |v: f64, lo: f64, hi: f64| (lo - v).max(0.0).max(v - hi);
    for (tile, holds) in tiles.iter().enumerate() {
        let x = TILE * (tile % ACROSS) as f64 - WORLD;
        let z = TILE * (tile / ACROSS) as f64 - WORLD;
        let around = |m: f64| ([x - m, x + TILE + m], [z - m, z + TILE + m]);
        let ([x0, x1], [z0, z1]) = around(holds.over.max(0.0) + 0.5);
        let mut out = [0; 5];
        for i in 0..8 {
            let [x, y, w] = c.place([if i & 1 == 0 { x0 } else { x1 }, if i & 2 == 0 { -0.2 } else { holds.high + 0.5 }, if i & 4 == 0 { z0 } else { z1 }]);
            for (n, is) in out.iter_mut().zip([x < -w, x > w, y < -w, y > w, w < c.near]) {
                *n += u32::from(is);
            }
        }
        if out.contains(&8) {
            continue;
        }
        let [ex, ey, ez] = c.eye;
        let ([x0, x1], [z0, z1]) = around(4.0);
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
    fn new(fixed: Option<u32>, mode: Mode, seed: u64) -> Factory {
        let mut rng = Rng::new(seed);
        let number = fixed.unwrap_or_else(|| (rng.next_u64() >> 32) as u32);
        Factory {
            time: 0.0,
            tick: 0,
            rng,
            fixed,
            mode,
            show: Show::new(number, mode),
            next: None,
            last: None,
            data: Vec::new(),
            draws: Vec::new(),
            casts: Default::default(),
            soon: Vec::new(),
            ink: Vec::new(),
            near_ids: Vec::new(),
            glow_ids: Vec::new(),
            listed: Vec::new(),
            sparse: false,
            age: 0.0,
            clock: -1.0,
        }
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
        // (A second at most: a rest, not a night with the lid closed.)
        self.time += f64::from(dt.clamp(0.0, 1.2));
        if self.time >= LOOP {
            self.time %= LOOP;
            if let Some(next) = self.next.take() {
                self.last = Some(self.show.traits.journey);
                self.show = next;
            }
        }
        self.tick = ((self.time * 60.0) as usize).min(TICKS - 1);
        if self.show.world.is_none()
            && let Ok(world) = self.show.coming.try_recv()
        {
            self.show.world = Some(world);
        }
        // Only as this one ends, so there are hardly ever two.
        if self.fixed.is_none() && self.next.is_none() && self.time > 55.0 {
            let number = self.another();
            self.next = Some(Show::new(number, self.mode));
        }
    }

    fn put(&mut self, vertex: &'static str, fragment: &'static str, first: u32, count: u32, blend: ShadeBlend) {
        self.put_mode(vertex, fragment, first, count, blend, true);
    }

    fn put_mode(&mut self, vertex: &'static str, fragment: &'static str, first: u32, count: u32, blend: ShadeBlend, quads: bool) {
        if count == 0 {
            return;
        }
        // Stretches that follow each other are one.
        if let Some(d) = self.draws.last_mut()
            && (d.vertex, d.fragment, d.blend, d.quads, d.first + d.count) == (vertex, fragment, blend, quads, first)
        {
            d.count += count;
            return;
        }
        self.draws.push(ShadeDraw { vertex, fragment, first, count, blend, quads });
    }

    /// The instances of `layer` in the tiles seen at a scale in `within`
    /// that are at least `least` pixels, each of `vertices`.
    #[allow(clippy::too_many_arguments)]
    fn tiles(&mut self, layer: fn(&World) -> &Layer, seen: &[Seen], within: std::ops::Range<f64>, least: f64, [vertex, fragment]: [&'static str; 2], vertices: u32, blend: ShadeBlend) {
        let Some(world) = self.show.world.take() else { return };
        let layer = layer(&world);
        for s in seen.iter().filter(|s| within.contains(&s.scale)) {
            let (from, count) = layer.tiles[s.tile];
            let sizes = &layer.sizes[from as usize..(from + count) as usize];
            let n = if least > 0.0 { sizes.partition_point(|v| *v as f64 * s.scale >= least) as u32 } else { count };
            self.put(vertex, fragment, from * vertices, n * vertices, blend);
        }
        self.show.world = Some(world);
    }

    /// As `tiles`, as a list of instances and one draw: with few frames a
    /// second, what the driver does for each draw is much of their cost.
    #[allow(clippy::too_many_arguments)]
    fn listed(&mut self, of: Of, layer: fn(&World) -> &Layer, seen: &[Seen], least: f64, [vertex, fragment]: [&'static str; 2], vertices: u32) {
        let Some(world) = &self.show.world else { return };
        let layer = layer(world);
        self.listed.clear();
        for s in seen {
            let (from, count) = layer.tiles[s.tile];
            let sizes = &layer.sizes[from as usize..(from + count) as usize];
            self.listed.extend(from..from + sizes.partition_point(|v| *v as f64 * s.scale >= least) as u32);
        }
        let ids = std::mem::take(&mut self.listed);
        let n = self.pack_indices(of, &ids);
        self.listed = ids;
        self.put(vertex, fragment, 0, n * vertices, ShadeBlend::Opaque);
    }

    /// Pack a slice of instance indices into `self.data`, four to a row.
    fn pack_indices(&mut self, of: Of, ids: &[u32]) -> u32 {
        self.here(of);
        for chunk in ids.chunks(4) {
            let mut row = [0.0; 4];
            for (slot, &id) in row.iter_mut().zip(chunk) {
                *slot = id as f32;
            }
            self.data.push(row);
        }
        ids.len() as u32
    }

    /// Culls travellers into `near_ids` (3D bodies/shadows) and `glow_ids`
    /// (distant yellow glows) using SoA SIMD.
    #[allow(clippy::too_many_arguments)]
    fn cull_travellers(&mut self, t: f64, c: &Camera, width: f64, height: f64, body: f64, want_near: bool, want_glow: bool, glow_step: usize) {
        self.near_ids.clear();
        self.glow_ids.clear();
        let Some(world) = &self.show.world else { return };
        let big = if world.traits.event == Event::Giant { 18.0 } else { 1.0 };
        let need_near = want_near && height / (2.0 * c.half) * big > 0.7 * body;
        if !need_near && !want_glow {
            return;
        }
        let t_glow = if t < 26.0 {
            t.min(24.4)
        } else if t < 30.0 {
            t - 1.6 * (1.0 - smooth(t, 26.0, 30.0))
        } else {
            t
        };
        if !want_glow || (t_glow - t).abs() < 1e-9 {
            let p = CullParams::new(c, width, height, body, t, t, need_near, want_glow, glow_step);
            world.cull.cull(&p, &mut self.near_ids, &mut self.glow_ids);
        } else {
            if need_near {
                let p = CullParams::new(c, width, height, body, t, t, true, false, glow_step);
                world.cull.cull(&p, &mut self.near_ids, &mut self.glow_ids);
            }
            let p = CullParams::new(c, width, height, body, t, t_glow, false, true, glow_step);
            world.cull.cull(&p, &mut self.near_ids, &mut self.glow_ids);
        }
    }

    /// The second to draw. A step of a sixtieth would show in Economic's
    /// longer frames: one of them would last two and the next one none.
    fn now(&self) -> f64 {
        if self.mode == Mode::Economic { self.time.min(LOOP - 1e-6) } else { self.tick as f64 / 60.0 }
    }

    /// The opening's rectangles on a picture of this size.
    fn ink(&mut self, t: f64, [w, h]: [f64; 2], c: &Camera) {
        let [line, ground, gold, blue, steel] = [colours::LINE, colours::GROUND, colours::GOLD, colours::BLUE, colours::STEEL].map(hex);
        opening::draw(&mut self.ink, t, w, h, c.half, &opening::Palette { line, ground, gold, blue, steel });
    }

    /// What casts shadows at this moment. `near`: the agents by the lens.
    fn cast(&mut self, c: &Camera, near: u32) {
        use ShadeBlend::Opaque;
        let maps = shadow_maps(c);
        for (n, map) in maps.iter().enumerate() {
            self.data[LIGHT + n] = map.map(|v| v as f32);
        }
        let draws = std::mem::take(&mut self.draws);
        for (n, map) in maps.into_iter().enumerate() {
            let Some(world) = &self.show.world else { break };
            let rings = world.wheels.1;
            let lit = tiles_lit(map, &world.tiles);
            let any = 0.0..f64::INFINITY;
            let far = n == 1;
            self.tiles(|w| &w.boxes, &lit, any.clone(), 2.0, [if far { "vs_cast_far_box" } else { "vs_cast_box" }, ""], 12, Opaque);
            self.tiles(|w| &w.drums, &lit, any.clone(), 3.0, [if far { "vs_cast_far_drum" } else { "vs_cast_drum" }, ""], 144, Opaque);
            self.put(if far { "vs_cast_far_ring" } else { "vs_cast_ring" }, "", 0, rings * 1008, Opaque);
            if !far {
                self.tiles(|w| &w.belts, &lit, any.clone(), 0.0, ["vs_cast_belt", ""], 12, Opaque);
                self.tiles(|w| &w.cargo, &lit, any.clone(), 0.0, ["vs_cast_ware", ""], 12, Opaque);
                self.tiles(|w| &w.arms, &lit, any.clone(), 0.0, ["vs_cast_arm", ""], 60, Opaque);
                self.tiles(|w| &w.locals, &lit, any.clone(), 0.0, ["vs_cast_local", ""], 60, Opaque);
                self.put("vs_cast_agent", "", 0, near * 60, Opaque);
            }
            self.tiles(|w| &w.cards, &lit, any, 6.0, [if far { "vs_cast_far_card" } else { "vs_cast_card" }, "fs_cast_card"], 4, Opaque);
            self.casts[n] = std::mem::take(&mut self.draws);
        }
        self.draws = draws;
    }

    /// This frame's own rows of a kind start here.
    fn here(&mut self, of: Of) {
        self.data[BASES + of as usize / 4][of as usize % 4] = self.data.len() as f32;
    }

    /// Everything the shader needs for this moment on a picture of `w` by
    /// `h` device pixels. Returns the size of its own pixels.
    fn frame(&mut self, w: u32, h: u32) -> u32 {
        use ShadeBlend::{Additive, Alpha, Opaque};
        let t = self.now();
        let eco = self.mode == Mode::Economic;
        let ultra = self.mode == Mode::Ultra;
        let fine = !eco;
        let inked = opening::shows(t) && !(16.25..59.12).contains(&t);
        let mut pixel = chunk(self.mode, t, w, h);
        if inked && pixel > 1 {
            // Little enough of it is drawn whole, as the window's own.
            let c = Camera::new(&self.show.route, t, w as f64 / h as f64);
            self.ink(t, [w as f64, h as f64], &c);
            if self.ink.len() <= FEW {
                pixel = 1;
            }
        }
        let in_3d = (TILT..54.95).contains(&t);
        let [w, h] = ultra_3d_size(self.mode, in_3d, w, h).unwrap_or([w.div_ceil(pixel), h.div_ceil(pixel)]);
        let art = !ultra && in_3d;
        // What is worth drawing is a matter of the picture's own rows, not
        // of the display's: 4K shows the same ones, larger. Ultra shows
        // finer near detail at native resolution.
        let rows = h as f64 / ROWS;
        let q = if in_3d { 0.325 * if ultra { rows } else { rows.round() }.max(1.0) } else { 1.0 };
        let body = if t < 26.6 { 1e5 } else { 12.0 * q };
        let aspect = w as f64 / h as f64;
        let height = h as f64;
        let c = Camera::new(&self.show.route, t, aspect);
        self.sparse = false;
        self.draws.clear();
        self.casts.iter_mut().for_each(Vec::clear);
        self.data.clear();
        if opening::shows(t) {
            self.ink(t, [w as f64, height], &c);
            // A few rectangles on a still ground are the window's own: only
            // what moves is drawn again, by it and by the desktop. (Not while
            // shaders are asked for, which only a shaded picture does.)
            self.sparse = inked && pixel == 1 && self.ink.len() <= FEW && self.age >= ASKING;
            if self.sparse {
                return pixel;
            }
        }
        let msaa = samples_for(self.mode, in_3d, w, h) > 1;
        self.header(t, &c, [w as f64, height], art, body, msaa);
        // (The camera is as straight above when the mark forms.)
        let plan = t < TILT;
        let seen = match &self.show.world {
            Some(world) if (16.25..=53.7).contains(&t) => tiles_seen(&c, height, &world.tiles),
            _ => Vec::new(),
        };
        // Layers whose draw order does not affect visibility sort by tile so
        // adjacent tiles coalesce into fewer Vulkan draw calls.
        let mut seen_tile = seen.clone();
        seen_tile.sort_unstable_by_key(|s| s.tile);
        // Boxes keep coarse front-to-back distance bands for early-Z while
        // still merging adjacent tiles inside each band.
        let mut seen_box = seen.clone();
        seen_box.sort_unstable_by_key(|s| {
            let band = if s.scale >= 40.0 {
                0u8
            } else if s.scale >= 20.0 {
                1u8
            } else if s.scale >= 10.0 {
                2u8
            } else {
                3u8
            };
            (band, s.tile)
        });
        let (any, inf) = (0.0..f64::INFINITY, f64::INFINITY);
        let of = |world: Option<&World>, f: fn(&World) -> (u32, u32)| world.map_or(0, |w| f(w).1);

        let hardware = t > 26.38 && t < 53.7;
        let carrier = t > 37.15 && t < 44.6;
        let want_near = hardware && t >= 26.6;
        let want_glow = self.show.world.is_some() && t > 21.3 && t < 53.7;
        self.cull_travellers(t, &c, w as f64, height, body, want_near, want_glow, 1);
        let seal_first = ultra && !plan && (52.9..53.7).contains(&t);
        if seal_first {
            // Closing roofs sit over the machines; draw them first so early-Z
            // skips occluded buildings and gears underneath.
            self.tiles(|w| &w.bays, &seen_tile, any.clone(), 0.0, ["vs_bay", "fs_seal_ultra"], 4, Opaque);
        }
        let (thing, agent) = if ultra { ("fs_thing_ultra", "fs_agent_ultra") } else { ("fs_thing", "fs_agent") };
        let mut near = 0;
        if hardware {
            let n = of(self.show.world.as_ref(), |w| w.wheels);
            self.put(
                "vs_ring",
                if ultra {
                    "fs_ring_ultra"
                } else if fine {
                    "fs_ring_fine"
                } else {
                    "fs_ring"
                },
                0,
                n * 1008,
                Opaque,
            );
            if carrier {
                self.here(Of::Courier);
                let parts = courier_parts();
                let n = parts.len() as u32 / 2;
                self.data.extend(parts);
                self.put("vs_courier", if fine { "fs_courier_fine" } else { "fs_courier" }, 0, n * 24, Opaque);
            }
            if eco {
                self.listed(Of::BoxList, |w| &w.boxes, &seen, 3.4, ["vs_box_listed", "fs_box"], 12);
            } else if ultra {
                self.tiles(|w| &w.boxes, &seen, any.clone(), 3.4 * rows.max(1.0), ["vs_box", "fs_box_ultra"], 12, Opaque);
            } else {
                self.tiles(|w| &w.boxes, &seen_box, any.clone(), 3.4, ["vs_box", "fs_box_fine"], 12, Opaque);
            }
            self.tiles(|w| &w.cargo, &seen_tile, 68.0 * q..inf, 0.0, ["vs_ware", thing], 12, Opaque);
            if fine {
                self.tiles(|w| &w.drums, if ultra { &seen } else { &seen_tile }, any.clone(), 28.0 * q, ["vs_drum_fine", if ultra { "fs_drum_ultra" } else { "fs_drum_fine" }], 144, Opaque);
            } else {
                self.tiles(|w| &w.drums, &seen_tile, any.clone(), 28.0 * q, ["vs_drum", "fs_drum"], 72, Opaque);
            }
            self.tiles(|w| &w.arms, &seen_tile, 52.0 * q..inf, 0.0, ["vs_arm", thing], 60, Opaque);
            let n = of(self.show.world.as_ref(), |w| w.signs);
            self.put("vs_sign", "fs_sign", 0, n * 16, Opaque);
            self.tiles(|w| &w.locals, &seen_tile, body / 0.37..inf, 0.0, ["vs_local", agent], 60, Opaque);
            if want_near {
                let ids = std::mem::take(&mut self.near_ids);
                near = self.pack_indices(Of::Near, &ids);
                self.near_ids = ids;
            }
            self.put("vs_traveller", agent, 0, near * 60, Opaque);
            if ultra && c.deep > 0.0 {
                self.cast(&c, near);
            }
        }
        let draw_bays = |this: &mut Factory, seen_tile: &[Seen]| {
            if !(16.25..59.12).contains(&t) {
                return;
            }
            if t >= 54.95 {
                let n = this.show.world.as_ref().map_or(0, |w| w.bays.sizes.len() as u32);
                if t < 56.45 {
                    this.put("vs_bay_outer", "fs_mark_outer", 0, n * 4, Opaque);
                }
                this.put("vs_bay_emblem", "fs_mark_emblem", 0, n * 4, Opaque);
                this.put("vs_bay_bar", "fs_mark_bar", 0, n * 4, Opaque);
                this.put("vs_bay_word", "fs_mark_word", 0, n * 4, Opaque);
                return;
            }
            let fragment = if plan {
                if t < 22.0 { "fs_plan_bay_build" } else { "fs_plan_bay" }
            } else {
                match (t < 51.25, ultra) {
                    (true, true) => "fs_bay_ultra",
                    (true, false) => "fs_bay",
                    (false, true) => "fs_seal_ultra",
                    (false, false) => "fs_seal",
                }
            };
            if seen_tile.is_empty() {
                let n = this.show.world.as_ref().map_or(0, |w| w.bays.sizes.len() as u32);
                this.put("vs_bay", fragment, 0, n * 4, Opaque);
            } else {
                this.tiles(|w| &w.bays, seen_tile, any.clone(), 0.0, ["vs_bay", fragment], 4, Opaque);
            }
        };
        // Flat plan draws bays under belts in painter's order so no depth buffer is needed.
        if plan {
            draw_bays(self, &seen_tile);
        }
        if (16.4..53.6).contains(&t) {
            let [low, near_b] = if plan { [inf; 2] } else { [14.0 * q, 48.0 * q] };
            let belt_fs = if plan {
                "fs_plan_belt"
            } else if ultra {
                "fs_belt_ultra"
            } else {
                "fs_belt"
            };
            let belt_seen = if plan || eco || ultra { &seen_tile } else { &seen };
            self.tiles(|w| &w.belts, belt_seen, near_b..inf, 0.0, ["vs_belt", belt_fs], 12, Opaque);
            self.tiles(|w| &w.belts, belt_seen, low..near_b, 0.0, ["vs_belt_far", belt_fs], 12, Opaque);
            let flat_prog = if fine && !plan { ["vs_belt_flat_fine", if ultra { "fs_belt_flat_ultra" } else { "fs_belt_flat_fine" }] } else { ["vs_belt_flat", belt_fs] };
            self.tiles(|w| &w.belts, belt_seen, 0.0..low, 0.0, flat_prog, 4, Opaque);
        }
        if !plan && !seal_first {
            draw_bays(self, &seen_tile);
        }
        // (From above, and round the mark, there is only the ground.)
        if !ultra && t > 26.25 && t < 54.6 {
            self.put_mode("vs_sky", if fine { "fs_sky_fine" } else { "fs_sky" }, 0, 3, Opaque, false);
        }
        if hardware {
            if eco {
                self.listed(Of::CardList, |w| &w.cards, &seen, 8.0 * q, ["vs_card_listed", "fs_card"], 4);
            } else if ultra {
                let blend = if msaa { ShadeBlend::AlphaToCoverage } else { Opaque };
                self.tiles(|w| &w.cards, &seen, any.clone(), 9.5 * q, ["vs_card_fine", "fs_card_ultra"], 4, blend);
            } else {
                self.tiles(|w| &w.cards, &seen_tile, any.clone(), 8.0 * q, ["vs_card_fine", "fs_card_fine"], 4, Opaque);
            }
        }
        if ultra && t > 26.25 && t < 54.6 {
            self.put_mode("vs_sky", "fs_sky_ultra", 0, 3, Opaque, false);
        }
        if !ultra {
            self.put("vs_shadow", "fs_shadow", 0, near * 4, Alpha);
        }
        if t > 28.0 && t < 51.4 {
            let n = of(self.show.world.as_ref(), |w| w.puffs);
            self.put("vs_smoke", "fs_smoke", 0, n * 4, Alpha);
        }
        if t > 50.7 && t < 59.2 {
            let n = of(self.show.world.as_ref(), |w| w.crowd);
            self.put("vs_crowd", "fs_crowd", 0, n * 4, Alpha);
        }
        if opening::shows(t) {
            self.here(Of::Ink);
            self.data.extend(self.ink.iter().flatten());
            self.put("vs_ink", "fs_ink", 0, self.ink.len() as u32 * 4, Alpha);
        }
        // Light comes last, over everything it can reach.
        if let Some(event) = self.show.world.as_ref().map(|w| w.traits.event) {
            if t > 27.9 && t < 52.2 {
                self.put("vs_aura", if fine { "fs_aura_fine" } else { "fs_aura" }, 0, if carrier { 24 } else { 16 }, Additive);
            }
            if t > 30.0 && t < 50.0 {
                self.put("vs_chips", "fs_chips", 0, 240 * 4, Additive);
            }
            if t > 29.0 && t < 51.4 {
                let n = of(self.show.world.as_ref(), |w| w.lights);
                self.put("vs_light", if fine { "fs_light_fine" } else { "fs_light" }, 0, n * 4, Additive);
            }
            if t > 21.3 && t < 53.7 {
                self.tiles(|w| &w.locals, &seen_tile, any, 0.0, ["vs_glow_local", "fs_glow"], 4, Additive);
                let ids = std::mem::take(&mut self.glow_ids);
                let n = self.pack_indices(Of::Glow, &ids);
                self.glow_ids = ids;
                self.put("vs_glow", "fs_glow", 0, n * 4, Additive);
            }
            if event == Event::Fireworks && t > 44.8 && t < 51.5 {
                self.put("vs_burst", "fs_burst", 0, 560 * 4, Additive);
            }
        }
        pixel
    }

    /// The rows the shader reads by name.
    fn header(&mut self, t: f64, c: &Camera, [w, h]: [f64; 2], art: bool, body: f64, msaa: bool) {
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
        d[7] = row([is(art) * if self.mode == Mode::Normal { 2.0 } else { 1.0 }, if tr.back { -1.0 } else { 1.0 }, (tr.seed % 997) as f64 / 997.0, street]);
        d[8] = row([is(tr.gates()), is(tr.spire()), tr.mist, blackout(t, tr.event)]);
        let turn = match (tr.gates(), tr.back) {
            (false, _) => c.back[0].atan2(c.back[2]),
            (true, true) => std::f64::consts::PI,
            _ => 0.0,
        };
        d[9] = row([(t - 48.1) * 62.0, w / h, turn.cos(), turn.sin()]);
        d[10] = row([tr.pool[0], tr.pool[1], is(tr.spire() || tr.wheel()), is(msaa)]);
        d[11] = row(route::courier(tr, t, c, w / h));
        for (i, of) in [colours::GROUND, tr.sky, tr.colours[0], tr.colours[1], tr.colours[2], colours::LINE, colours::PLATE, colours::BLUE, colours::STEEL, colours::EDGE].into_iter().enumerate() {
            d[12 + i] = colour(hex(of));
        }
        for (i, ring) in tr.rings.iter().take(4).enumerate() {
            d[22 + i] = row(*ring);
        }
        for (i, of) in colours::swatches(tr, t > 52.0, self.mode == Mode::Normal).into_iter().take(colours::SWATCHES).enumerate() {
            d[34 + i] = colour(of);
        }
        if let Some(w) = &self.show.world {
            let first = [
                (Of::Box, w.boxes.base),
                (Of::Ring, w.wheels.0),
                (Of::Drum, w.drums.base),
                (Of::Card, w.cards.base),
                (Of::Belt, w.belts.base),
                (Of::Ware, w.cargo.base),
                (Of::Arm, w.arms.base),
                (Of::Local, w.locals.base),
                (Of::Traveller, w.travellers.0),
                (Of::Light, w.lights.0),
                (Of::Smoke, w.puffs.0),
                (Of::Bay, w.bays.base),
                (Of::Crowd, w.crowd.0),
                (Of::Nearest, w.nearest[usize::from(t > 52.0)]),
            ];
            for (of, row) in first {
                d[BASES + of as usize / 4][of as usize % 4] = row as f32;
            }
        }
        if let Some(w) = &self.show.world {
            d[LIGHT + 2] = row([f64::from(w.warm[0]), f64::from(w.warm[1]), f64::from(w.signs.0), f64::from(self.clock)]);
        }
        d[31] = to(c.right);
        d[32] = to(c.up);
        d[33] = to(c.back);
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
        // (Twice a second is soon enough.)
        if self.clock < 0.0 || (self.age * 2.0).floor() != ((self.age - f64::from(f.dt)) * 2.0).floor() {
            self.clock = f.canvas.clock().map_or(-1.0, |(time, _)| signs::digits(&time));
        }
        let pixel = self.frame(w as u32, h as u32);
        let asking = self.age < ASKING;
        self.age += f.dt as f64;
        let t = self.now();
        let depth = (TILT..54.95).contains(&t);
        let render_size = ultra_3d_size(self.mode, depth, w as u32, h as u32);
        let samples = samples_for(self.mode, depth, w as u32, h as u32);
        let fxaa = self.mode == Mode::Ultra && depth && samples == 1;
        let viewport_scale = render_size.is_some();
        let kept = self.show.world.as_ref().map(|w| &w.kept);
        if asking && self.soon.is_empty() {
            self.soon = soon(self.mode, samples_for(self.mode, true, w as u32, h as u32));
        }
        let soon = if asking { &self.soon[..] } else { &[] };
        let shadows = (self.mode == Mode::Ultra && depth).then_some(Shadows { size: SHADOW, maps: &self.casts });
        if self.sparse
            || !f.canvas.shade_scene(
                f.rect,
                &Shading {
                    shader: shader(self.mode),
                    pixel,
                    depth,
                    samples,
                    fxaa,
                    render_size,
                    viewport_scale,
                    ground: hex(colours::GROUND),
                    kept,
                    data: &self.data,
                    draws: &self.draws,
                    shadows,
                    soon,
                },
            )
        {
            self.plain(f);
        }
    }

    fn rests(&self) -> f64 {
        // The opening holds briefly between beats, the mark holds until its
        // shutters fold, and the last square holds until it becomes the first
        // line.
        for (from, to) in [(1.33, 1.63), (6.74, 6.99), (56.46, 57.41), (59.21, LOOP + 0.35)] {
            if (from..to).contains(&self.time) {
                return to - self.time;
            }
        }
        if self.time < 0.35 {
            return 0.35 - self.time;
        }
        // As often as the display shows them, and every other one at 240 Hz.
        if self.mode == Mode::Ultra {
            return 1.0 / 190.0;
        }
        // What moves over black shows every step. The rest has enough going
        // on to look right at half the display's frames.
        if self.mode == Mode::Economic && (11.0..54.95).contains(&self.time) {
            return HALF;
        }
        1.0 / 95.0
    }
}

impl Factory {
    /// The opening's rectangles. Where there are no shaders a ring stands
    /// for the factory they lead to.
    fn plain(&self, f: &Frame) {
        let paint = |[r, g, b]: Rgb, a: f32| Color32([r, g, b, a].map(|v| (v * 255.0).round() as u8));
        f.canvas.rect_filled(f.rect, 0.0, paint(hex(colours::GROUND), 1.0));
        let t = self.now();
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
