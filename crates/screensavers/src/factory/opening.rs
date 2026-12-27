//! The opening, set in whole device pixels: lines come in from the four
//! sides and join as a square, the square becomes an agent, and the agent
//! divides until there is an army.

use super::{
    colours::Rgb,
    route::{lerp, smooth},
};
use std::f64::consts::PI;

/// When each division starts.
const BEATS: [f64; 14] = [11.0, 12.6, 14.05, 15.35, 16.55, 17.6, 18.55, 19.45, 20.25, 20.95, 21.58, 22.15, 22.65, 23.15];
/// How far each one sends the halves.
const SPAN: [f64; 13] = [4.0, 4.0, 2.0, 2.0, 8.0, 8.0, 16.0, 16.0, 32.0, 32.0, 64.0, 64.0, 128.0];

/// Whether there is anything of it to draw.
pub fn shows(t: f64) -> bool {
    !(23.42..58.65).contains(&t)
}

/// A rectangle: its left, top, width and height in device pixels, then its
/// colour and opacity.
pub type Ink = [[f32; 4]; 2];

pub struct Palette {
    pub line: Rgb,
    pub ground: Rgb,
    pub gold: Rgb,
    pub blue: Rgb,
    pub steel: Rgb,
}

fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

struct Sheet<'a> {
    out: &'a mut Vec<Ink>,
    x: f64,
    y: f64,
}

impl Sheet<'_> {
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: Rgb, a: f64) {
        if w < 0.5 || h < 0.5 || a <= 0.0 {
            return;
        }
        self.out.push([[(self.x + round(x)) as f32, (self.y + round(y)) as f32, round(w) as f32, round(h) as f32], [c[0], c[1], c[2], a as f32]]);
    }

    fn block(&mut self, x: f64, y: f64, w: f64, h: f64, c: Rgb, a: f64) {
        self.rect(x - w * 0.5, y - h * 0.5, w, h, c, a);
    }

    fn frame(&mut self, x: f64, y: f64, r: f64, w: f64, c: Rgb, a: f64) {
        let r = round(r);
        if r < w {
            return;
        }
        self.rect(x - r, y - r, r * 2.0, w, c, a);
        self.rect(x - r, y + r - w, r * 2.0, w, c, a);
        self.rect(x - r, y - r + w, w, 2.0 * (r - w), c, a);
        self.rect(x + r - w, y - r + w, w, 2.0 * (r - w), c, a);
    }
}

/// The rectangles of a moment, in the order they are painted. `half`: half
/// the height the camera sees. `eco`: skip decorative sub-frames in the outer grid.
pub fn draw(out: &mut Vec<Ink>, t: f64, w: f64, h: f64, half: f64, c: &Palette, eco: bool) {
    out.clear();
    if !shows(t) {
        return;
    }
    let mut s = Sheet { out, x: round(w / 2.0), y: round(h / 2.0) };
    let unit = w.min(h) / 900.0;
    let weight = round(4.0 * unit).max(2.0);
    let hair = round(2.0 * unit).max(1.0);
    let home = round(68.0 * unit).max(4.0);
    let ramp = |a: f64, b: f64| smooth(t, a, b);
    if t >= 58.65 {
        let width = home * (ramp(58.65, 59.04) + 0.31 * (PI * ramp(58.71, 59.2)).sin());
        s.block(0.0, 0.0, width, width, c.gold, 1.0);
    } else if t < 1.64 {
        let k = ramp(0.36, 0.73);
        let (d, w) = (lerp(home, weight, k), lerp(home, round(132.0 * unit) * 4.0, ramp(0.36, 1.32)));
        s.block(0.0, 0.0, w, d, std::array::from_fn(|i| lerp(c.gold[i] as f64, c.line[i] as f64, k) as f32), 1.0);
    } else if t < 7.0 {
        square(&mut s, t, unit, weight, hair, home, c.line);
    } else {
        army(&mut s, t, h / (2.0 * half), unit, weight, hair, c, eco);
    }
}

fn square(s: &mut Sheet, t: f64, unit: f64, weight: f64, hair: f64, home: f64, white: Rgb) {
    let ramp = |a: f64, b: f64| smooth(t, a, b);
    // Fast in, a soft landing.
    let land = |a: f64, d: f64| 1.0 - (1.0 - ((t - a) / d).clamp(0.0, 1.0)).powi(4);
    let side = round(132.0 * unit);
    if t < 3.0 {
        // The line breaks at the middle. Its two halves reel in, turn two
        // corners in opposite directions, and meet each other's tails.
        let (u, v, w) = (ramp(1.64, 2.19), ramp(2.02, 2.55), ramp(2.43, 2.99));
        let (a, b, h) = (round(side * u), round(side * (2.0 - u)), round(2.0 * side * v));
        let y = -a - round(weight * 0.5 * (1.0 - u));
        let len = side * w;
        for [x, y, w, h] in [[0.0, y, b, weight], [b - weight, y, weight, h], [-b, -y - weight, b, weight], [-b, -y - h, weight, h], [b - len, -y - weight, len, weight], [-b, y, len, weight]] {
            s.rect(x, y, w, h, white, 1.0);
        }
    }
    for i in 0..7 {
        if i == 0 && t < 3.0 {
            continue;
        }
        let n = i as f64;
        let iris = ramp(5.32 + n * 0.115, 6.22 + n * 0.094);
        let r = round(lerp(side + round(unit * 31.0 * n), home * 0.65 + (7.0 - n) * unit * 3.0, iris));
        let w = if i > 0 { hair } else { weight };
        let g = round(r * 0.64 * (PI * iris).sin());
        let len = 2.0 * r - g;
        let fade = ramp(6.34 - n * 0.054, 6.73 - n * 0.054);
        let a = if i > 0 { (1.0 - n * 0.087) * (1.0 - fade) } else { 1.0 - fade * 0.38 };
        let odd = i % 2 == 1;
        let l = if odd { g } else { 0.0 };
        // Each side flies in whole from its own edge of the screen, a beat
        // apart. Odd circuits run the other way round.
        let fly = |j: usize, far: f64| if i > 0 { round((far + r) * (1.0 - land(3.02 + n * 0.16 + j as f64 * 0.085, 1.02)) * if odd { 1.0 } else { -1.0 }) } else { 0.0 };
        let (x, y) = (s.x, s.y);
        s.rect(-r + l + fly(0, x), -r, len, w, white, a);
        s.rect(-r + g - l - fly(2, x), r - w, len, w, white, a);
        s.rect(r - w, -r + w + l + fly(1, y), w, len - 2.0 * w, white, a);
        s.rect(-r, -r + w + g - l - fly(3, y), w, len - 2.0 * w, white, a);
    }
}

/// `p`: pixels to a unit of the plan.
#[allow(clippy::too_many_arguments)]
fn army(s: &mut Sheet, t: f64, p: f64, unit: f64, weight: f64, hair: f64, c: &Palette, eco: bool) {
    let ramp = |a: f64, b: f64| smooth(t, a, b);
    let age = t - 7.0;
    if age < 1.5 {
        for j in 0..4 {
            let a = smooth(age - j as f64 * 0.07, 0.0, 1.32);
            s.frame(0.0, 0.0, (65.0 + 375.0 * (1.0 - (1.0 - a).powi(3))) * unit, if j > 0 { hair } else { weight }, c.line, (1.0 - a).powi(2) * (1.0 - j as f64 * 0.16));
        }
    }
    let vanish = 1.0 - ramp(22.86, 23.42);
    let routes = 1.0 - ramp(17.4, 20.05);
    let mut points = vec![[0.0, 0.0]];
    if t < 12.4 {
        let (k, v, b) = (ramp(8.83, 9.34), ramp(9.46, 10.25), ramp(10.31, 10.83));
        let (left, right) = (-4.0 * k, 4.0 * v);
        s.block((left + right) * p * 0.5, 0.0, (right - left) * p, weight, c.line, 1.0 - ramp(10.94, 11.45));
        for sign in [-1.0, 1.0] {
            let f = if sign > 0.0 { v } else { k };
            s.frame(sign * 4.0 * p, 0.0, round(f * 1.42 * p), hair, c.line, f * (1.0 - ramp(11.2, 12.2)));
        }
        if t < 11.0 {
            points[0][0] = left + 8.0 * v - 4.0 * b;
        }
    }
    // Each branch doubles. The line it came by stays, and splits into two
    // rails. A light travels to each new junction.
    let mut gen_ = 0;
    while gen_ < SPAN.len() && t >= BEATS[gen_] {
        let i = gen_;
        gen_ += 1;
        let k = smooth((t - BEATS[i]) / (BEATS[i + 1] - BEATS[i]), 0.0, 0.54);
        let across = i % 2 == 0;
        let d = SPAN[i] * k;
        let mut next = Vec::with_capacity(points.len() * 2);
        for &[x, z] in &points {
            if routes > 0.0 && i < 4 {
                let a = (1.0 - 0.63 * smooth(t - BEATS[i], 0.55, 1.42)) * routes;
                let (px, pz) = (x * p, z * p);
                let line = round(p * 0.09).max(hair);
                let mut rail = |w: f64, colour: Rgb, f: f64| {
                    let (w, h) = if across { (2.0 * d * p, w) } else { (w, 2.0 * d * p) };
                    s.block(px, pz, w, h, colour, f * a);
                };
                if i < 2 {
                    rail(line * 3.5, c.steel, 0.63);
                }
                rail(line, if i < 2 { c.line } else { c.blue }, 1.0);
                if i > 0 {
                    let r = round(0.39 * p);
                    s.block(px, pz, 2.0 * r, 2.0 * r, c.blue, a);
                    s.block(px, pz, r, r, c.line, a);
                }
            }
            let (from, to) = if i < 4 {
                (-d, d)
            } else {
                let v = if across { x } else { z };
                (0.0, if v == 0.0 { 0.0 } else { v.signum() * 2.0 * (SPAN[i] - v.abs()) * k })
            };
            for d in [from, to] {
                next.push(if across { [x + d, z] } else { [x, z + d] });
            }
        }
        points = next;
    }
    if t > 11.0 && t < 20.2 {
        // The space between the rails gets divided one beat later.
        for i in -6..=6_i32 {
            for j in -6..=6_i32 {
                let (steps, far) = ((i.abs() + j.abs()) as f64 * 0.65, (i as f64).hypot(j as f64));
                let a = ramp(11.26 + steps, 12.43 + steps) * (1.0 - ramp(16.9 + 0.05 * far, 18.7 + 0.17 * far));
                if a == 0.0 {
                    continue;
                }
                let (x, y) = (i as f64 * 8.0 * p, j as f64 * 8.0 * p);
                s.frame(x, y, round(3.54 * p), hair, c.line, 0.54 * a);
                let v = ramp(12.8 + far * 0.7, 13.5 + far * 0.7);
                if eco {
                    continue;
                }
                for u in [-1.0, 1.0] {
                    for b in [-1.0, 1.0] {
                        let (x, y) = (x + u * 2.0 * p, y + b * 2.0 * p);
                        s.frame(x, y, 1.42 * p, hair, c.line, 0.86 * a * v);
                        s.frame(x, y, 1.15 * p, hair, c.blue, 0.8 * a * v * ramp(14.48, 15.26));
                        for h in [-1.0, 0.0, 1.0] {
                            s.block(x + h * 0.39 * p, y, 0.16 * p, 0.48 * p, c.line, v * a * ramp(14.64, 15.39));
                        }
                    }
                }
            }
        }
    }
    let of = gen_ as f64;
    let dt = if gen_ > 0 { (t - BEATS[gen_ - 1]) / (BEATS[gen_] - BEATS[gen_ - 1]) } else { 0.0 };
    let kick = (PI * (dt / 0.52).clamp(0.0, 1.0)).sin();
    let mut size = p * if gen_ > 0 { (1.83 - of * 0.143).max(0.65) } else { 1.93 };
    if gen_ > 5 {
        // However far the camera is, the army stays legible.
        size = size.max(9.0 * unit).max(4.0);
    }
    // Squash, then part. For the first instant of a division the two faces
    // still share a case, so a visor never shears through an eye.
    if (1..=4).contains(&gen_) && dt < 0.28 {
        let d = SPAN[gen_ - 1] * smooth(dt, 0.0, 0.54) * p;
        size += p * if gen_ == 1 { 0.51 } else { 0.143 } * (1.0 - smooth(dt, 0.0, 0.22));
        if 2.0 * d < size {
            points = points.iter().step_by(2).map(|&[x, z]| if gen_ % 2 == 1 { [x + d / p, z] } else { [x, z + d / p] }).collect();
            size += 0.27 * d;
        }
    }
    if gen_ == 0 {
        size *= 1.0 + 0.68 * (1.0 - ramp(7.0, 7.32)) - 0.086 * (PI * ramp(7.3, 7.64)).sin() + 0.14 * ramp(10.72, 11.0);
    }
    let eyes = ramp(7.56, 7.74) * (1.0 - smooth(of, 4.0, 6.0));
    let blink = 1.0 - ramp(8.35, 8.42) + ramp(8.47, 8.56);
    let dark = [11.0 / 255.0, 13.0 / 255.0, 20.0 / 255.0];
    let (tall, broad) = if gen_ % 2 == 1 { (-0.10, 0.14) } else { (0.14, -0.10) };
    for [x, z] in points {
        let (a, b) = (x * p, z * p);
        if a.abs() > s.x + size || b.abs() > s.y + size {
            continue;
        }
        let (w, h) = (round(size * (1.0 + broad * kick)), round(size * (1.0 + tall * kick)));
        let margin = round(0.1 * w).max(hair);
        if gen_ < 7 || dt < 0.6 {
            s.block(a, b, w + 2.0 * margin, h + 2.0 * margin, c.ground, vanish);
        }
        s.block(a, b, w, h, c.gold, vanish);
        if eyes > 0.0 {
            let gaze = 0.065 * w * (ramp(8.1, 8.31) - 2.0 * ramp(8.48, 8.7) + 2.0 * ramp(9.33, 9.48) - ramp(10.25, 10.4));
            s.block(a + gaze, b - h * 0.06, w * 0.72, h * 0.46 * eyes, dark, eyes);
            for side in [-1.0, 1.0] {
                s.block(a + gaze + side * w * 0.157, b - h * 0.06, w * 0.11, (h * 0.178 * blink).max(hair) * eyes, c.line, eyes);
            }
        }
    }
}
