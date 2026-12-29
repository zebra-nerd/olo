//! Big screens that tell the time, on the roofs and walls the camera passes.

use super::{
    plan::WORLD,
    route::{Step, smooth},
};

/// A machine a screen may stand on or hang from.
pub struct Site {
    pub x: f64,
    pub z: f64,
    pub hx: f64,
    pub hz: f64,
    pub height: f64,
    pub rise: f64,
    pub rise_for: f64,
    /// The colossal tower: the screens go round it.
    pub spire: bool,
}

/// A screen: its middle, half its size on the ground, its foot and top.
#[derive(Clone, Copy, Debug)]
pub struct Sign {
    pub x: f64,
    pub z: f64,
    pub hx: f64,
    pub hz: f64,
    pub y0: f64,
    pub y1: f64,
    pub site: usize,
    /// It stands on legs, not on a wall.
    pub legs: bool,
    /// How much it is liked: less the longer its legs are.
    good: f64,
}

/// How many cells wide a screen is for one high (seven of them), with the
/// margin round the seventeen by five of the digits.
const WIDE: f64 = 20.0 / 7.0;
/// The rows of the smallest picture it is read on.
const ROWS: f64 = 300.0;
/// While there are machines to see, well before the roofs close.
const SHOWN: std::ops::Range<f64> = 30.0..50.8;

/// How high things are, by square unit of the plan.
pub struct Heights(Vec<f32>);

const SIDE: usize = 2 * WORLD as usize;

impl Heights {
    pub fn new() -> Heights {
        Heights(vec![0.0; SIDE * SIDE])
    }

    fn cells(x: f64, z: f64, hx: f64, hz: f64) -> impl Iterator<Item = usize> {
        let to = |v: f64| ((v + WORLD).max(0.0) as usize).min(SIDE - 1);
        let (x0, x1) = (to(x - hx), to(x + hx));
        (to(z - hz)..=to(z + hz)).flat_map(move |z| (x0..=x1).map(move |x| x + SIDE * z))
    }

    pub fn raise(&mut self, x: f64, z: f64, hx: f64, hz: f64, top: f64) {
        for i in Heights::cells(x, z, hx, hz) {
            self.0[i] = self.0[i].max(top as f32);
        }
    }

    fn over(&self, x: f64, z: f64, hx: f64, hz: f64) -> f64 {
        Heights::cells(x, z, hx, hz).fold(0.0, |a: f32, i| a.max(self.0[i])) as f64
    }

    /// Nothing stands between the two, but for the last bit of the way.
    fn clear(&self, from: [f64; 3], to: [f64; 3]) -> bool {
        let d: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let n = (len - 1.6).max(0.0) as usize;
        (1..=n).all(|i| {
            let k = i as f64 / len;
            let [x, y, z] = std::array::from_fn(|i| from[i] + d[i] * k);
            x.abs() >= WORLD || z.abs() >= WORLD || y > self.0[(x + WORLD) as usize + SIDE * (z + WORLD) as usize] as f64
        })
    }
}

impl Sign {
    fn spire(&self, sites: &[Site]) -> bool {
        sites[self.site].spire
    }

    /// How well the time on it is read at a step: 0 not at all, 1 at a glance.
    fn read(&self, s: &Step, heights: Option<&Heights>) -> f64 {
        let y = (self.y0 + self.y1) / 2.0;
        let high = self.y1 - self.y0;
        let mut best: f64 = 0.0;
        for [nx, nz] in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0_f64]] {
            let (wide, deep) = if nx == 0.0 { (self.hx, self.hz) } else { (self.hz, self.hx) };
            let at = [self.x + nx * deep, y, self.z + nz * deep];
            let d = [s.eye[0] - at[0], s.eye[1] - at[1], s.eye[2] - at[2]];
            let far = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let facing = (nx * d[0] + nz * d[2]) / far;
            if wide < 1.0 || facing < 0.2 {
                continue;
            }
            let share = high * s.camera.focal / (2.0 * far);
            let cell = share * ROWS / 7.0 * facing.min(d[0].hypot(d[2]) / far);
            let k = smooth(cell, 0.9, 2.4) * (1.0 - smooth(share, 0.3, 0.45));
            if k <= best {
                continue;
            }
            let ends = [-0.95, 0.0, 0.95].map(|u| [at[0] + nz * wide * u, y, at[2] - nx * wide * u]);
            let seen = ends.iter().all(|p| {
                let [x, y, w] = s.camera.place(*p);
                w > 0.5 && x.abs() < w * 0.97 && y.abs() < w * 0.92
            });
            if seen && heights.is_none_or(|h| ends.iter().all(|p| h.clear(s.eye, *p))) {
                best = k;
            }
        }
        best
    }

    /// The camera comes nowhere near it.
    fn apart(&self, path: &[Step], by: f64) -> bool {
        path.iter().all(|s| (s.eye[0] - self.x).abs() > self.hx + by || (s.eye[2] - self.z).abs() > self.hz + by || s.eye[1] > self.y1 + by || s.eye[1] < self.y0 - by)
    }
}

/// Every screen there could be: over a roof, four-sided or a hoarding, or on
/// a wall. `most`: how high they may reach.
fn all(sites: &[Site], heights: &Heights, most: f64) -> Vec<Sign> {
    let mut out = Vec::new();
    for (site, l) in sites.iter().enumerate() {
        let r = l.hx.min(l.hz);
        if l.spire {
            for y in [16.6, 29.6] {
                out.push(Sign { x: l.x, z: l.z, hx: 5.7, hz: 5.7, y0: y, y1: y + 2.0 * 5.7 / WIDE, site, legs: false, good: 2.0 });
            }
            continue;
        }
        if r < 1.2 {
            continue;
        }
        let mut over = |hx: f64, hz: f64, wide: f64| {
            let y0 = heights.over(l.x, l.z, hx, hz).max(l.height) + 0.45;
            let y1 = y0 + 2.0 * wide / WIDE;
            if y1 < most {
                out.push(Sign { x: l.x, z: l.z, hx, hz, y0, y1, site, legs: true, good: if hx == hz { 1.0 } else { 0.85 } / (1.0 + 0.12 * (y0 - l.height - 0.45)) });
            }
        };
        let w = r.min(3.4);
        over(w, w, w);
        for w in [3.6, 5.6] {
            over(w, 0.3, w);
            over(0.3, w, w);
        }
        if l.height > 5.0 {
            for [nx, nz] in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
                let wide = if nx == 0.0 { l.hx } else { l.hz } * 0.98;
                let (hx, hz) = if nx == 0.0 { (wide, 0.2) } else { (0.2, wide) };
                let high = 2.0 * wide / WIDE;
                for k in [0.3, 0.5, 0.7, 0.9] {
                    let y0 = l.height * k - high;
                    if y0 > 1.0 {
                        out.push(Sign { x: l.x + nx * (l.hx + 0.12), z: l.z + nz * (l.hz + 0.12), hx, hz, y0, y1: y0 + high, site, legs: false, good: 1.0 });
                        // Or sticking out of it, as a shop's.
                        let (hx, hz) = if nx == 0.0 { (0.16, 1.25) } else { (1.25, 0.16) };
                        out.push(Sign { x: l.x + nx * (l.hx + 1.1), z: l.z + nz * (l.hz + 1.1), hx, hz, y0, y1: y0 + 2.5 / WIDE, site, legs: false, good: 0.8 });
                    }
                }
            }
        }
    }
    out
}

/// How well the best of them is read at each step.
#[cfg(test)]
pub fn legible(signs: &[Sign], heights: &Heights, way: &[Step]) -> Vec<f64> {
    way.iter().filter(|s| SHOWN.contains(&s.t)).step_by(3).map(|s| signs.iter().map(|k| k.read(s, Some(heights))).fold(0.0, f64::max)).collect()
}

/// The few that together show the time for the longest.
pub fn place(sites: &[Site], heights: &Heights, way: &[Step], most: f64, many: usize) -> Vec<Sign> {
    let path: Vec<&Step> = way.iter().filter(|s| SHOWN.contains(&s.t)).step_by(3).collect();
    // The best of each part of the way, from a look now and then, before
    // asking what hides them.
    const PARTS: usize = 6;
    let part = |i: usize| i * PARTS / path.len().max(1);
    let mut by: [Vec<(f64, usize)>; PARTS] = Default::default();
    let signs: Vec<Sign> = all(sites, heights, most).into_iter().filter(|s| s.apart(way, if s.legs { 3.0 } else { 0.9 })).collect();
    for (i, sign) in signs.iter().enumerate() {
        let mut sums = [0.0; PARTS];
        for (n, s) in path.iter().enumerate().step_by(3) {
            sums[part(n)] += sign.read(s, None);
        }
        for (all, sum) in by.iter_mut().zip(sums) {
            if sum > 0.15 {
                all.push((sum, i));
            }
        }
    }
    let mut few: Vec<usize> = Vec::new();
    for all in &mut by {
        all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        few.extend(all.iter().take(100).map(|a| a.1));
    }
    few.sort_unstable();
    few.dedup();
    let mut left: Vec<(Sign, Vec<f64>)> = few.into_iter().map(|i| (signs[i], path.iter().map(|s| signs[i].read(s, Some(heights))).collect())).collect();

    let spread = if many > 5 { 9.0 } else { 22.0 };
    let mut best = vec![0.0_f64; path.len()];
    let mut out: Vec<Sign> = Vec::new();
    while out.len() < many {
        let gain = |k: &[f64]| k.iter().zip(&best).map(|(k, b)| (k - b).max(0.0) + 0.1 * k).sum::<f64>();
        let gain = |s: &(Sign, Vec<f64>)| s.0.good * gain(&s.1);
        let Some((i, most)) = left.iter().enumerate().map(|(i, s)| (i, gain(s))).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))) else { break };
        if most < 2.0 && out.len() > 1 {
            break;
        }
        let (sign, read) = left.swap_remove(i);
        left.retain(|(s, _)| s.spire(sites) || (s.x - sign.x).hypot(s.z - sign.z) > spread);
        for (b, k) in best.iter_mut().zip(read) {
            *b = b.max(k);
        }
        out.push(sign);
    }
    out
}

/// The time as the shader takes it: four digits to base eleven, ten where
/// there is none; -1 for a time it can't show.
pub fn digits(time: &str) -> f32 {
    let mut parts = time.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty());
    let (Some(hour), Some(minute)) = (parts.next(), parts.next()) else { return -1.0 };
    match (hour.parse::<u32>(), minute.parse::<u32>()) {
        (Ok(h @ 0..=23), Ok(m @ 0..=59)) => {
            // As it was written: 09:05, or 9:05.
            let first = if hour.len() < 2 { 10 } else { h / 10 };
            [first, h % 10, m / 10, m % 10].iter().fold(0, |a, d| a * 11 + d) as f32
        }
        _ => -1.0,
    }
}
