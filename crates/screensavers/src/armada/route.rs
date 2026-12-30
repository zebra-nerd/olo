//! What a factory's number decides besides its layout, and the way the
//! camera flies through it.

use super::plan::{Kind, Random};

pub fn smooth(t: f64, a: f64, b: f64) -> f64 {
    let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

pub fn lerp(a: f64, b: f64, k: f64) -> f64 {
    a + (b - a) * k
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Journey {
    /// Down an avenue through one to three rings.
    Gates,
    /// Between walls of towers.
    Canyon,
    /// Round one colossal tower.
    Spire,
    /// Over the roofs to a great wheel half in the ground.
    Wheel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    None,
    Giant,
    Flyover,
    Blackout,
    Fireworks,
}

/// Accent, its hot core, and the freight that goes with it.
const ACCENTS: [[u32; 3]; 7] = [
    [0xff521b, 0xff993d, 0xd15729],
    [0xff521b, 0xff993d, 0xd15729],
    [0xff2d78, 0xff8fb4, 0xb8326b],
    [0x19e38a, 0xa6ffd0, 0x1f9c6b],
    [0x9a4dff, 0xd3b0ff, 0x7142b8],
    [0xff2b2b, 0xff8a6b, 0xb03434],
    [0x1fd6e8, 0xb5f7ff, 0x2b8f9e],
];
const SKIES: [u32; 10] = [0x3662a3, 0x3662a3, 0x4a4fa8, 0x6a4a9c, 0x2b7a96, 0x8a4a78, 0x3a4a66, 0xb0566a, 0x2f8a8f, 0x7a5ac0];

/// Number 0 is the one made by hand.
#[derive(Clone, Debug)]
pub struct Traits {
    pub seed: u32,
    /// The camera enters from the other end.
    pub back: bool,
    side: f64,
    exit: f64,
    sway: f64,
    low: f64,
    lane: [f64; 4],
    lens: f64,
    pub tall: f64,
    pub grain: f64,
    /// One avenue in so many is wide.
    pub every: i64,
    pub hills: Vec<[f64; 4]>,
    pub zones: Vec<(f64, f64, Kind)>,
    pub colours: [u32; 3],
    pub sky: u32,
    pub journey: Journey,
    /// x, y, z and radius of each great ring.
    pub rings: Vec<[f64; 4]>,
    /// The middle of the spire or the wheel.
    pub pool: [f64; 2],
    down: bool,
    pub mist: f64,
    pub event: Event,
}

impl Traits {
    pub fn new(seed: u32) -> Traits {
        let mut t = Traits {
            seed,
            back: false,
            side: 1.0,
            exit: -1.0,
            sway: 1.0,
            low: 1.0,
            lane: [0.0; 4],
            lens: 0.0,
            tall: 1.0,
            grain: 0.0,
            every: 4,
            hills: vec![[-6.0, -4.0, 34.0, 1.1], [-70.0, 40.0, 26.0, 0.8], [74.0, -46.0, 30.0, 0.9], [60.0, 76.0, 22.0, 0.6], [-52.0, -84.0, 24.0, 0.7]],
            zones: Vec::new(),
            colours: ACCENTS[0],
            sky: SKIES[0],
            journey: Journey::Gates,
            rings: [32.0, 0.0, -32.0, -64.0].map(|z| [16.0, 4.75, z, 8.6]).to_vec(),
            pool: [0.0; 2],
            down: false,
            mist: 1.0,
            event: Event::None,
        };
        if seed == 0 {
            return t;
        }
        let r = Random::new(seed ^ 0x5bd1_e995);
        for _ in 0..8 {
            r.next();
        }
        t.back = r.next() < 0.5;
        (t.side, t.exit, t.sway) = (r.sign(), r.sign(), r.sign());
        r.next();
        t.lens = (r.next() - 0.5) * 8.0;
        t.tall = 0.75 + r.next() * 0.6;
        t.grain = (r.next() - 0.5) * 0.3;
        t.every = r.pick(&[3, 4, 4, 5]);
        t.hills = vec![[(r.next() - 0.7) * 34.0, (r.next() - 0.5) * 34.0, 26.0 + r.next() * 14.0, 0.95 + r.next() * 0.3]];
        for _ in 0..3 + (r.next() * 4.0) as usize {
            let (a, d) = (r.next() * std::f64::consts::TAU, 62.0 + r.next() * 52.0);
            t.hills.push([a.cos() * d, a.sin() * d, 18.0 + r.next() * 16.0, 0.5 + r.next() * 0.6]);
        }
        for _ in 0..5 {
            t.zones.push(((r.next() - 0.5) * 220.0, (r.next() - 0.5) * 220.0, r.pick(&[Kind::Gear, Kind::Furnace, Kind::Tanks, Kind::Crates, Kind::Press, Kind::Assembler])));
        }
        t.colours = r.pick(&ACCENTS);
        let w = r.sign() * (0.5 + r.next());
        t.lane = [w, if r.next() < 0.5 { w } else { -w }, if r.next() < 0.6 { -w } else { w }, w * (r.next() - 0.5)];
        t.low = 0.9 + r.next() * 1.5;
        t.sky = r.pick(&SKIES);
        t.mist = 0.7 + r.next() * 0.75;
        t.journey = r.pick(&[Journey::Gates, Journey::Canyon, Journey::Spire, Journey::Wheel]);
        if t.gates() {
            let keep = 1 + (r.next() * 3.0) as usize;
            let mut rings: Vec<_> = t.rings.iter().map(|g| (r.next(), *g)).collect();
            rings.sort_by(|a, b| a.0.total_cmp(&b.0));
            t.rings = rings.into_iter().take(keep).map(|g| g.1).collect();
        } else {
            t.back = false;
            t.rings.clear();
            t.down = r.next() < 0.5;
            if t.spire() {
                let (x, z) = (24.0 * r.sign(), 24.0 * r.sign());
                t.pool = [x, z];
                t.rings = [13.0, 26.0, 39.0].iter().enumerate().map(|(i, y)| [x, *y, z, 11.5 - i as f64 * 1.1]).collect();
            } else if t.wheel() {
                let (x, z) = ((r.next() - 0.5) * 24.0, -40.0);
                t.pool = [x, z];
                t.mist = t.mist.min(0.8);
                t.rings = vec![[x, 9.0, z, 24.0]];
            }
        }
        t.event = r.pick(&[Event::None, Event::None, Event::Giant, Event::Flyover, Event::Blackout, Event::Fireworks]);
        t
    }

    pub fn classic(&self) -> bool {
        self.seed == 0
    }

    pub fn gates(&self) -> bool {
        self.journey == Journey::Gates
    }

    pub fn canyon(&self) -> bool {
        self.journey == Journey::Canyon
    }

    pub fn spire(&self) -> bool {
        self.journey == Journey::Spire
    }

    pub fn wheel(&self) -> bool {
        self.journey == Journey::Wheel
    }

    /// Whether the square of the plan here is the spire's.
    pub fn is_spire(&self, side: f64, cx: f64, cz: f64) -> bool {
        self.spire() && side == 16.0 && [cx, cz] == self.pool
    }

    /// Carriers cross the sky: a giant one, or a formation.
    pub fn flight(&self) -> Option<bool> {
        matches!(self.event, Event::Giant | Event::Flyover).then_some(self.event == Event::Giant)
    }

    /// There was no way across the sky for it.
    pub fn no_event(&mut self) {
        self.event = Event::None;
    }
}

/// Seconds, x, z, y, pitch, yaw, half the height in view, and the lens in
/// degrees. A plan is a view from very far through a very narrow lens:
/// widening the lens while tilting takes 2D to 3D without a cut.
type Key = [f64; 8];

const KEYS: [Key; 21] = [
    [0.0, 0.0, 0.0, 0.0, 90.0, 0.0, 10.5, 1.5],
    [15.2, 0.0, 0.0, 0.0, 90.0, 0.0, 10.5, 1.5],
    [17.0, 0.0, 0.0, 0.0, 90.0, 0.0, 15.0, 1.5],
    [19.0, 0.0, 0.0, 0.0, 90.0, 0.0, 30.0, 1.5],
    [21.0, 0.0, 0.0, 0.0, 90.0, 0.0, 52.0, 1.5],
    [23.9, 0.0, 0.0, 0.0, 90.0, 0.0, 74.0, 1.5],
    [26.0, 0.0, 0.0, 0.0, 90.0, 0.0, 74.0, 1.5],
    [27.5, 0.0, 0.0, 0.0, 81.0, 5.0, 68.0, 10.0],
    [30.0, 3.0, 3.0, 3.0, 40.0, 30.0, 42.0, 38.0],
    [32.4, 7.0, 4.0, 6.0, 23.0, 38.0, 29.0, 45.0],
    [35.0, 14.0, 11.0, 6.0, 17.0, 17.0, 18.0, 50.0],
    [37.5, 16.0, 20.0, 3.2, 10.0, 0.0, 7.5, 55.0],
    [39.5, 16.0, 6.0, 1.5, 4.0, 0.0, 3.7, 59.0],
    [42.0, 16.0, -17.0, 1.05, 1.0, 0.0, 3.1, 61.0],
    [44.0, 16.0, -39.0, 2.1, 3.0, 0.0, 5.3, 58.0],
    [45.4, 16.0, -45.0, 5.0, 12.0, 0.0, 13.0, 53.0],
    [47.4, 10.0, -28.0, 6.0, 28.0, -18.0, 35.0, 46.0],
    [50.0, 0.0, -6.0, 4.0, 41.0, -29.0, 67.0, 39.0],
    [52.5, 0.0, 0.0, 0.0, 69.0, -11.0, 93.0, 21.0],
    [55.1, 0.0, 0.0, 0.0, 90.0, 0.0, 112.0, 1.5],
    [60.0, 0.0, 0.0, 0.0, 90.0, 0.0, 112.0, 1.5],
];

/// Other factories are entered from the other end, or approached and left
/// on another side. Seen from the far end the avenue is the same, turned
/// half round its middle.
fn keys(tr: &Traits) -> Vec<Key> {
    if tr.classic() {
        return KEYS.to_vec();
    }
    if !tr.gates() {
        return journey(tr);
    }
    KEYS.iter()
        .map(|&[t, mut x, z, mut y, pitch, mut yaw, hh, mut lens]| {
            if !(27.0..=55.0).contains(&t) {
                let yaw = if t > 55.0 && tr.back { 360.0 * tr.side } else { yaw };
                return [t, x, z, y, pitch, yaw, hh, lens];
            }
            let street = t > 34.0 && t < 45.6;
            if street {
                if let Some(i) = [37.5, 39.5, 42.0, 44.0].iter().position(|k| *k == t) {
                    x += tr.lane[i];
                    yaw -= tr.lane[i] * 1.5;
                }
                if t == 42.0 {
                    y = (y * tr.low).max(1.9);
                } else if t > 38.0 && t < 45.0 {
                    y *= tr.low;
                }
                lens += tr.lens;
                if t < 37.0 && !tr.back {
                    yaw *= tr.side;
                }
                return if tr.back { [t, 32.0 - x, -32.0 - z, y, pitch, 180.0 * tr.side + yaw, hh, lens] } else { [t, x, z, y, pitch, yaw, hh, lens] };
            }
            if !tr.back {
                return [t, x, z, y, pitch, yaw * if t > 45.6 { -tr.exit } else { tr.side }, hh, lens];
            }
            let (turn, x, z) = match t {
                27.5 => (20.0, x, z),
                30.0 => (85.0, x, z),
                32.4 => (140.0, 11.0, -14.0),
                47.4 => (226.0, 12.0, -4.0),
                50.0 => (290.0, x, z),
                _ => (336.0, x, z),
            };
            [t, x, z, y, pitch, turn * tr.side, hh, lens]
        })
        .collect()
}

/// These are flown by eye: where the lens is and what it looks at, every
/// half second from 35 to 45.5, between the same way in and the same way out.
fn journey(tr: &Traits) -> Vec<Key> {
    use std::f64::consts::PI;
    let s = tr.side;
    let [px, pz] = tr.pool;
    let mut fly: Vec<Key> = Vec::new();
    for i in 0..22 {
        let t = 35.0 + 0.5 * i as f64;
        let u = (t - 35.0) / 10.5;
        let lens = 60.0 + tr.lens * 0.6;
        let mut out = 11.0;
        let (eye, yaw, pitch);
        match tr.journey {
            Journey::Canyon => {
                yaw = 26.0 * (u * 7.6).sin() * s;
                pitch = 7.0 - 27.0 * (PI * u).sin().powi(2) + 6.0 * u;
                eye = [16.0 + 0.7 * (u * 9.0).sin() * s, 13.0 - 6.5 * (PI * u).sin() + 7.0 * u * u, 60.0 - 114.0 * u];
            }
            Journey::Spire => {
                yaw = (70.0 + 262.0 * u) * s;
                let v = if tr.down { 1.0 - u } else { u };
                out = 25.0 - 9.0 * (PI * u).sin();
                pitch = -9.0 + 27.0 * v;
                let (b, a) = yaw.to_radians().sin_cos();
                eye = [px + b * out, 11.0 + 36.0 * v, pz + a * out];
            }
            _ => {
                let up = smooth(u, 0.5, 1.0);
                eye = [px + s * (-50.0 + 58.0 * u), 10.5 + 28.0 * up + 1.2 * (u * 8.0).sin(), 34.0 - 52.0 * u];
                let (dx, dz) = (eye[0] - px, eye[2] - pz);
                yaw = dx.atan2(dz).to_degrees();
                pitch = (eye[1] - 13.0).atan2(dx.hypot(dz)).to_degrees() * (0.35 + 0.65 * up);
            }
        }
        let (sa, ca) = pitch.to_radians().sin_cos();
        let (sb, cb) = yaw.to_radians().sin_cos();
        fly.push([t, eye[0] - ca * sb * out, eye[2] - ca * cb * out, eye[1] - sa * out, pitch, yaw, out * (lens / 2.0).to_radians().tan(), lens]);
    }
    let (first, last) = (fly[0], fly[fly.len() - 1]);
    let whole = if tr.spire() { 360.0 * s } else { 0.0 };
    let o = if tr.spire() {
        -s
    } else if last[5] == 0.0 {
        s
    } else {
        last[5].signum()
    };
    let mut all: Vec<Key> = KEYS.iter().copied().filter(|k| k[0] < 30.0).collect();
    all.push([30.0, 3.0, 3.0, 3.0, 40.0, first[5] * 0.45, 42.0, 38.0]);
    all.push([32.4, lerp(3.0, first[1], 0.5), lerp(3.0, first[2], 0.5), lerp(3.0, first[3], 0.6), 24.0, first[5] * 0.8, 30.0, 46.0]);
    all.extend(fly);
    all.extend([
        [47.4, lerp(last[1], 8.0, 0.5), lerp(last[2], -20.0, 0.5), 8.0, 30.0, whole + 20.0 * o, 37.0, 47.0],
        [50.0, 0.0, -6.0, 4.0, 42.0, whole + 27.0 * o, 67.0, 39.0],
        [52.5, 0.0, 0.0, 0.0, 69.0, whole + 11.0 * o, 93.0, 21.0],
        [55.1, 0.0, 0.0, 0.0, 90.0, whole, 112.0, 1.5],
        [60.0, 0.0, 0.0, 0.0, 90.0, whole, 112.0, 1.5],
    ]);
    all
}

/// The keys joined by monotone cubics, which never overshoot. The height in
/// view and the lens are joined by their logarithms.
pub struct Route {
    keys: Vec<Key>,
    slopes: Vec<[f64; 7]>,
}

impl Route {
    pub fn new(tr: &Traits) -> Route {
        let mut keys = keys(tr);
        for k in &mut keys {
            k[6] = k[6].ln();
            k[7] = k[7].ln();
        }
        let n = keys.len();
        let mut slopes = vec![[0.0; 7]; n];
        for c in 0..7 {
            let d: Vec<f64> = keys.windows(2).map(|k| (k[1][c + 1] - k[0][c + 1]) / (k[1][0] - k[0][0])).collect();
            slopes[n - 1][c] = d[n - 2];
            for i in 1..n - 1 {
                if d[i - 1] * d[i] > 0.0 {
                    let (a, b) = (keys[i][0] - keys[i - 1][0], keys[i + 1][0] - keys[i][0]);
                    let (p, q) = (2.0 * b + a, b + 2.0 * a);
                    slopes[i][c] = (p + q) / (p / d[i - 1] + q / d[i]);
                }
            }
        }
        Route { keys, slopes }
    }

    fn at(&self, t: f64) -> [f64; 7] {
        let n = self.keys.len();
        let i = self.keys[1..n - 1].iter().take_while(|k| t > k[0]).count();
        let (a, b) = (&self.keys[i], &self.keys[i + 1]);
        let h = b[0] - a[0];
        let s = ((t - a[0]) / h).clamp(0.0, 1.0);
        let (s2, s3) = (s * s, s * s * s);
        std::array::from_fn(|c| {
            let v = (2.0 * s3 - 3.0 * s2 + 1.0) * a[c + 1] + (s3 - 2.0 * s2 + s) * h * self.slopes[i][c] + (3.0 * s2 - 2.0 * s3) * b[c + 1] + (s3 - s2) * h * self.slopes[i + 1][c];
            if c >= 5 { v.exp() } else { v }
        })
    }
}

pub struct Camera {
    /// Column by column; depth runs from 0 (near) to 1.
    pub m: [[f64; 4]; 4],
    pub eye: [f64; 3],
    /// To the right, up, and back towards the eye.
    pub right: [f64; 3],
    pub up: [f64; 3],
    pub back: [f64; 3],
    /// From the eye to what it looks at.
    pub far: f64,
    pub focal: f64,
    /// Half the height in view there.
    pub half: f64,
    pub near: f64,
    /// 0 in plan, 1 in full perspective.
    pub deep: f64,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Camera {
    pub fn new(route: &Route, t: f64, aspect: f64) -> Camera {
        let [tx, tz, ty, pitch, yaw, half, lens] = route.at(t);
        // Narrow screens see the opening from further back, and the whole mark.
        let opening = lerp((0.86 / aspect).max(1.0), 1.0, smooth(t, 16.0, 26.0));
        let fit = (184.0 / (112.0 * aspect)).max(1.0);
        let half = half * opening * lerp(1.0, fit, smooth(t, 50.0, 55.1));
        let focal = 1.0 / (lens / 2.0).to_radians().tan();
        let far = half * focal;
        let (sa, ca) = pitch.to_radians().sin_cos();
        let (sb, cb) = yaw.to_radians().sin_cos();
        let (back, right, up) = ([ca * sb, sa, ca * cb], [cb, 0.0, -sb], [-sa * sb, ca, -sa * cb]);
        let target = [tx, ty, tz];
        let near = (far - 700.0).max(0.15);
        let end = far + 700.0;
        let a = (end + near) / (end - near);
        let b = -2.0 * end * near / (end - near);
        let w = far + dot(back, target);
        let rx = focal / aspect;
        let mut m = [[0.0; 4]; 4];
        for i in 0..3 {
            m[i] = [right[i] * rx, up[i] * focal, -0.5 * (a + 1.0) * back[i], -back[i]];
        }
        m[3] = [-dot(right, target) * rx, -dot(up, target) * focal, 0.5 * (a * w + b + w), w];
        Camera { m, eye: std::array::from_fn(|i| target[i] + back[i] * far), right, up, back, far, focal, half, near, deep: ((lens - 4.0) / 26.0).clamp(0.0, 1.0) }
    }

    /// Where a point of the world lands: x, y and w in clip space.
    pub fn place(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let m = &self.m;
        [0, 1, 3].map(|i| m[0][i] * x + m[1][i] * y + m[2][i] * z + m[3][i])
    }
}

/// Where the lens is and looks at a moment, for the plan to keep clear.
pub struct Step {
    pub t: f64,
    pub eye: [f64; 3],
    pub look: [f64; 3],
    pub lowest: f64,
    pub camera: Camera,
}

pub fn fly_through(tr: &Traits) -> Vec<Step> {
    let route = Route::new(tr);
    let mut out = Vec::new();
    let mut t = 26.6;
    while t < 53.0 {
        let c = Camera::new(&route, t, 16.0 / 9.0);
        // The camera would fly higher over a factory twice as tall.
        let lift = smooth(t, 35.0, 38.0) * (1.0 - smooth(t, 44.0, 47.0));
        let rise = 2.5 * smooth(t, 37.5, 39.2) * (1.0 - smooth(t, 44.0, 45.5)) + 17.0 * smooth(t, 44.6, 46.3) * (1.0 - smooth(t, 46.6, 48.5));
        let target = c.eye[1] - c.back[1] * c.far;
        let tall = c.eye[1] + target * lift + rise;
        out.push(Step { t, eye: c.eye, look: c.back.map(|v| -v), lowest: c.eye[1].min(tall / 2.0), camera: c });
        t += 0.12;
    }
    out
}

/// The courier leads the way: where it is, and its roll.
pub fn courier(tr: &Traits, t: f64, c: &Camera, aspect: f64) -> [f64; 4] {
    let run = smooth(t, 38.25, 40.55);
    let leave = smooth(t, 41.5, 44.65);
    let swing = (t - 39.66) * 2.45;
    let close = 3.9 * (0.77 / aspect).max(1.0);
    let drop = 12.0 * (1.0 - smooth(t, 37.28, 38.47));
    if !tr.gates() {
        // Ahead of the lens, facing it.
        let x = (1.72 * (1.0 - run) - 0.6 * swing.sin() + 2.4 * leave) * tr.sway;
        let y = 0.34 + 0.16 * (t * 3.25).sin() + (1.0 - run) * 4.0 + leave * 13.0 + drop * 0.75;
        let d = close + 9.0 * (1.0 - run) + 80.0 * leave;
        let at = |i: usize| c.eye[i] - c.back[i] * d + c.right[i] * x;
        return [at(0), at(1) + y, at(2), (-0.34 * swing.cos() + 0.32 * leave) * tr.sway];
    }
    // Down the clear middle of the avenue.
    let x = (1.72 * (1.0 - run) - 0.6 * swing.sin() + 2.9 * leave) * tr.sway;
    let roll = -0.34 * swing.cos() - 0.16 * (1.0 - run) + 0.32 * leave;
    let y = lerp((c.eye[1] + 0.36 + 0.14 * (t * 3.25).sin()).max(1.55), 5.55, 1.0 - run) + leave * 1.6 + drop;
    let back = if tr.back { -1.0 } else { 1.0 };
    let aside = if tr.classic() { 0.0 } else { (c.eye[0] - 16.0) * 0.75 * (1.0 - leave) };
    [16.0 + x * back + aside, y, c.eye[2] - back * (close + 10.0 * (1.0 - run) + 94.0 * leave), roll * tr.sway]
}
