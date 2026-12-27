//! Structure-of-arrays traveller storage and frustum culling.
//!
//! `World` stores up to ~10,100 travellers (flyers and avenue walkers).
//! Culling them once per frame produces both the nearby indices drawn as
//! 3D bodies and shadows (`near`) and the frustum-visible indices drawn as
//! distant yellow glows (`glow`). On x86-64 with AVX2 and FMA, eight lanes
//! advance and project per iteration using hardware `vroundps` and FMA; a
//! portable scalar implementation gives the same results everywhere else.

use super::{plan::WORLD, route::Camera};

/// Padded SoA arrays for flyers (type 3: parabolic arcs between rooftops).
pub struct Flyers {
    pub count: usize,
    x0: Vec<f32>,
    z0: Vec<f32>,
    dx: Vec<f32>,
    dz: Vec<f32>,
    y0: Vec<f32>,
    dy: Vec<f32>,
    arc4: Vec<f32>,
    rate: Vec<f32>,
    phase: Vec<f32>,
    t_start: Vec<f32>,
    t_end: Vec<f32>,
    size: Vec<f32>,
}

/// Padded SoA arrays for avenue walkers (type 1: y = 0, size = 0.42, t_end = 999).
pub struct Walkers {
    pub count: usize,
    x0: Vec<f32>,
    z0: Vec<f32>,
    dx: Vec<f32>,
    dz: Vec<f32>,
    t_start: Vec<f32>,
    speed_norm: Vec<f32>,
    ahead_norm: Vec<f32>,
}

/// Both traveller groups, indexed in the exact order they sit in `b_kept`.
pub struct Travellers {
    pub flyers: Flyers,
    pub walkers: Walkers,
}

/// Parameters for one culling pass.
#[derive(Clone, Copy)]
pub struct CullParams {
    /// Column-major projection-view matrix (only columns 0, 1, 2, 3 used).
    pub m: [[f32; 4]; 4],
    pub near: f32,
    pub focal: f32,
    pub width: f32,
    pub height: f32,
    pub body: f32,
    pub t_alive: f32,
    pub t_pos: f32,
    pub want_near: bool,
    pub want_glow: bool,
    /// Stride for walkers in glow output (1 = all, 2 = half, etc.).
    pub glow_step: usize,
}

impl CullParams {
    #[allow(clippy::too_many_arguments)]
    pub fn new(c: &Camera, width: f64, height: f64, body: f64, t_alive: f64, t_pos: f64, want_near: bool, want_glow: bool, glow_step: usize) -> Self {
        Self {
            m: c.m.map(|col| col.map(|v| v as f32)),
            near: c.near as f32,
            focal: c.focal as f32,
            width: width as f32,
            height: height as f32,
            body: body as f32,
            t_alive: t_alive as f32,
            t_pos: t_pos as f32,
            want_near,
            want_glow,
            glow_step: glow_step.max(1),
        }
    }
}

const WALKER_SIZE: f32 = 0.42;
const MAX_NEAR: usize = 3000;

impl Travellers {
    pub fn new(agents: &[[f64; 16]], flights: usize) -> Self {
        let f_pad = (flights + 7) & !7;
        let mut flyers = Flyers {
            count: flights,
            x0: vec![0.0; f_pad],
            z0: vec![0.0; f_pad],
            dx: vec![0.0; f_pad],
            dz: vec![0.0; f_pad],
            y0: vec![0.0; f_pad],
            dy: vec![0.0; f_pad],
            arc4: vec![0.0; f_pad],
            rate: vec![0.0; f_pad],
            phase: vec![0.0; f_pad],
            t_start: vec![f32::INFINITY; f_pad],
            t_end: vec![0.0; f_pad],
            size: vec![0.0; f_pad],
        };
        for (i, a) in agents[..flights].iter().enumerate() {
            let long = (a[0] - a[2]).hypot(a[1] - a[3]);
            flyers.x0[i] = a[0] as f32;
            flyers.z0[i] = a[1] as f32;
            flyers.dx[i] = (a[2] - a[0]) as f32;
            flyers.dz[i] = (a[3] - a[1]) as f32;
            flyers.y0[i] = a[5] as f32;
            flyers.dy[i] = (a[9] - a[5]) as f32;
            flyers.arc4[i] = (a[10] * 4.0) as f32;
            flyers.rate[i] = (0.9 / (4.0 + long * 0.5)) as f32;
            flyers.phase[i] = a[11] as f32;
            flyers.t_start[i] = a[4] as f32;
            flyers.t_end[i] = a[6] as f32;
            flyers.size[i] = a[7] as f32;
        }

        let w_agents = &agents[flights..];
        let w_count = w_agents.len();
        let w_pad = (w_count + 7) & !7;
        let inv_span = 1.0 / (2.0 * WORLD);
        let mut walkers = Walkers {
            count: w_count,
            x0: vec![0.0; w_pad],
            z0: vec![0.0; w_pad],
            dx: vec![0.0; w_pad],
            dz: vec![0.0; w_pad],
            t_start: vec![f32::INFINITY; w_pad],
            speed_norm: vec![0.0; w_pad],
            ahead_norm: vec![0.0; w_pad],
        };
        for (i, a) in w_agents.iter().enumerate() {
            debug_assert!((a[7] - f64::from(WALKER_SIZE)).abs() < 1e-6 && a[8] > 0.5 && a[8] < 1.5 && a[6] > 900.0);
            walkers.x0[i] = a[0] as f32;
            walkers.z0[i] = a[1] as f32;
            walkers.dx[i] = (a[2] - a[0]) as f32;
            walkers.dz[i] = (a[3] - a[1]) as f32;
            walkers.t_start[i] = a[4] as f32;
            walkers.speed_norm[i] = (a[5] * inv_span) as f32;
            walkers.ahead_norm[i] = (a[9] * inv_span) as f32;
        }
        Self { flyers, walkers }
    }

    /// Dispatches to AVX2+FMA when the CPU supports both, else portable scalar.
    pub fn cull(&self, p: &CullParams, near_out: &mut Vec<u32>, glow_out: &mut Vec<u32>) {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma") {
            // SAFETY: CPU feature detection above confirmed AVX2 and FMA.
            unsafe { self.cull_avx2(p, near_out, glow_out) };
            return;
        }
        self.cull_scalar(p, near_out, glow_out);
    }

    /// Portable SoA culling (reference and non-AVX2 fallback).
    pub fn cull_scalar(&self, p: &CullParams, near_out: &mut Vec<u32>, glow_out: &mut Vec<u32>) {
        if p.want_near {
            near_out.clear();
        }
        if p.want_glow {
            glow_out.clear();
        }
        let m = &p.m;
        let near_k = p.focal * p.height * 0.5;
        let body_near = p.body * 0.95;
        let small_px = (p.body * 1.35 + 4.0).clamp(6.0, 84.0);
        let gx_small = 1.0 + small_px / p.width;
        let gy_small = 1.0 + small_px / p.height;
        let gx_big = 1.0 + 84.0 / p.width;
        let gy_big = 1.0 + 84.0 / p.height;
        let m10_abs = m[1][0].abs() * 0.6;
        let m11_abs = m[1][1].abs() * 0.6;
        let m13_abs = m[1][3].abs() * 0.6;

        // Flyers: indices 0..flyers.count
        let f = &self.flyers;
        for i in 0..f.count {
            if p.t_alive < f.t_start[i] || p.t_alive >= f.t_end[i] {
                continue;
            }
            let raw = p.t_pos * f.rate[i] + f.phase[i];
            let mut u = (raw - raw.floor()) * 2.0;
            if u > 1.0 {
                u = 2.0 - u;
            }
            let u = u * u * (3.0 - 2.0 * u);
            let px = f.x0[i] + f.dx[i] * u;
            let pz = f.z0[i] + f.dz[i] * u;
            let py = f.y0[i] + f.dy[i] * u + f.arc4[i] * u * (1.0 - u);
            let w = m[0][3] * px + m[1][3] * py + m[2][3] * pz + m[3][3];
            let sz = f.size[i];
            let y_w = m13_abs * sz;
            if w + y_w < p.near {
                continue;
            }
            let cx = m[0][0] * px + m[1][0] * py + m[2][0] * pz + m[3][0];
            let cy = m[0][1] * px + m[1][1] * py + m[2][1] * pz + m[3][1];
            let ax = cx.abs();
            let ay = cy.abs();
            if p.want_near && near_out.len() < MAX_NEAR && w >= p.near && sz * near_k >= w * body_near {
                let edge = w + (1.2 + 2.0 * sz) * p.focal;
                if ax <= edge && ay <= edge {
                    near_out.push(i as u32);
                }
            }
            if p.want_glow {
                let w_hi = w + y_w;
                let large = sz * near_k >= w * body_near;
                let ex = w_hi * if large { gx_big } else { gx_small } + m10_abs * sz;
                let ey = w_hi * if large { gy_big } else { gy_small } + m11_abs * sz;
                if ax <= ex && ay <= ey {
                    glow_out.push(i as u32);
                }
            }
        }

        // Walkers: indices flyers.count..flyers.count + walkers.count
        let wk = &self.walkers;
        let base_idx = f.count as u32;
        let y_w = m13_abs * WALKER_SIZE;
        let y_x = m10_abs * WALKER_SIZE;
        let y_y = m11_abs * WALKER_SIZE;
        let near_min_w = p.near - y_w;
        let walker_near_wmax = if p.want_near && body_near > 0.0 { WALKER_SIZE * near_k / body_near } else { -1.0 };
        let walker_near_pad = (1.2 + 2.0 * WALKER_SIZE) * p.focal;
        let step = p.glow_step;
        for i in 0..wk.count {
            if p.t_alive < wk.t_start[i] {
                continue;
            }
            let raw = wk.ahead_norm[i] + p.t_pos * wk.speed_norm[i];
            let u = raw - raw.floor();
            let px = wk.x0[i] + wk.dx[i] * u;
            let pz = wk.z0[i] + wk.dz[i] * u;
            let w = m[0][3] * px + m[2][3] * pz + m[3][3];
            if w < near_min_w {
                continue;
            }
            let cx = m[0][0] * px + m[2][0] * pz + m[3][0];
            let cy = m[0][1] * px + m[2][1] * pz + m[3][1];
            let ax = cx.abs();
            let ay = cy.abs();
            let is_near_w = w <= walker_near_wmax;
            if p.want_near && is_near_w && w >= p.near && near_out.len() < MAX_NEAR {
                let edge = w + walker_near_pad;
                if ax <= edge && ay <= edge {
                    near_out.push(base_idx + i as u32);
                }
            }
            if p.want_glow && (step == 1 || i % step == 0) {
                let w_hi = w + y_w;
                let ex = w_hi * if is_near_w { gx_big } else { gx_small } + y_x;
                let ey = w_hi * if is_near_w { gy_big } else { gy_small } + y_y;
                if ax <= ex && ay <= ey {
                    glow_out.push(base_idx + i as u32);
                }
            }
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,fma")]
    pub unsafe fn cull_avx2(&self, p: &CullParams, near_out: &mut Vec<u32>, glow_out: &mut Vec<u32>) {
        use std::arch::x86_64::*;
        // SAFETY: caller verified AVX2 and FMA support; all SoA vectors are
        // padded to multiples of 8 so unaligned 8-lane loads stay in bounds.
        unsafe {
            if p.want_near {
                near_out.clear();
            }
            if p.want_glow {
                glow_out.clear();
            }
            let m = &p.m;
            let near_k = p.focal * p.height * 0.5;
            let body_near = p.body * 0.95;
            let small_px = (p.body * 1.35 + 4.0).clamp(6.0, 84.0);
            let gx_small = 1.0 + small_px / p.width;
            let gy_small = 1.0 + small_px / p.height;
            let gx_big = 1.0 + 84.0 / p.width;
            let gy_big = 1.0 + 84.0 / p.height;
            let m10_abs = m[1][0].abs() * 0.6;
            let m11_abs = m[1][1].abs() * 0.6;
            let m13_abs = m[1][3].abs() * 0.6;

            let sign_clear = _mm256_castsi256_ps(_mm256_set1_epi32(0x7fff_ffff));
            let v_t_alive = _mm256_set1_ps(p.t_alive);
            let v_t_pos = _mm256_set1_ps(p.t_pos);
            let v_near = _mm256_set1_ps(p.near);
            let v_focal = _mm256_set1_ps(p.focal);
            let v_near_k = _mm256_set1_ps(near_k);
            let v_body_near = _mm256_set1_ps(body_near);
            let v_gx_small = _mm256_set1_ps(gx_small);
            let v_gy_small = _mm256_set1_ps(gy_small);
            let v_gx_big = _mm256_set1_ps(gx_big);
            let v_gy_big = _mm256_set1_ps(gy_big);
            let v_m00 = _mm256_set1_ps(m[0][0]);
            let v_m10 = _mm256_set1_ps(m[1][0]);
            let v_m20 = _mm256_set1_ps(m[2][0]);
            let v_m30 = _mm256_set1_ps(m[3][0]);
            let v_m01 = _mm256_set1_ps(m[0][1]);
            let v_m11 = _mm256_set1_ps(m[1][1]);
            let v_m21 = _mm256_set1_ps(m[2][1]);
            let v_m31 = _mm256_set1_ps(m[3][1]);
            let v_m03 = _mm256_set1_ps(m[0][3]);
            let v_m13 = _mm256_set1_ps(m[1][3]);
            let v_m23 = _mm256_set1_ps(m[2][3]);
            let v_m33 = _mm256_set1_ps(m[3][3]);
            let v_m10_abs = _mm256_set1_ps(m10_abs);
            let v_m11_abs = _mm256_set1_ps(m11_abs);
            let v_m13_abs = _mm256_set1_ps(m13_abs);
            let v_one = _mm256_set1_ps(1.0);
            let v_two = _mm256_set1_ps(2.0);
            let v_three = _mm256_set1_ps(3.0);
            let v_1_2 = _mm256_set1_ps(1.2);

            // Flyers (8 at a time).
            let f = &self.flyers;
            let f_len = f.x0.len();
            let mut i = 0;
            while i < f_len {
                let t_start = _mm256_loadu_ps(f.t_start.as_ptr().add(i));
                let t_end = _mm256_loadu_ps(f.t_end.as_ptr().add(i));
                let alive = _mm256_and_ps(_mm256_cmp_ps::<_CMP_GE_OQ>(v_t_alive, t_start), _mm256_cmp_ps::<_CMP_LT_OQ>(v_t_alive, t_end));
                if _mm256_movemask_ps(alive) != 0 {
                    let rate = _mm256_loadu_ps(f.rate.as_ptr().add(i));
                    let phase = _mm256_loadu_ps(f.phase.as_ptr().add(i));
                    let raw = _mm256_fmadd_ps(v_t_pos, rate, phase);
                    let frac = _mm256_sub_ps(raw, _mm256_floor_ps(raw));
                    let u2 = _mm256_mul_ps(frac, v_two);
                    let u_tri = _mm256_min_ps(u2, _mm256_sub_ps(v_two, u2));
                    let u = _mm256_mul_ps(_mm256_mul_ps(u_tri, u_tri), _mm256_fnmadd_ps(v_two, u_tri, v_three));

                    let x0 = _mm256_loadu_ps(f.x0.as_ptr().add(i));
                    let dx = _mm256_loadu_ps(f.dx.as_ptr().add(i));
                    let z0 = _mm256_loadu_ps(f.z0.as_ptr().add(i));
                    let dz = _mm256_loadu_ps(f.dz.as_ptr().add(i));
                    let y0 = _mm256_loadu_ps(f.y0.as_ptr().add(i));
                    let dy = _mm256_loadu_ps(f.dy.as_ptr().add(i));
                    let arc4 = _mm256_loadu_ps(f.arc4.as_ptr().add(i));
                    let sz = _mm256_loadu_ps(f.size.as_ptr().add(i));

                    let px = _mm256_fmadd_ps(dx, u, x0);
                    let pz = _mm256_fmadd_ps(dz, u, z0);
                    let py_lin = _mm256_fmadd_ps(dy, u, y0);
                    let u1mu = _mm256_mul_ps(u, _mm256_sub_ps(v_one, u));
                    let py = _mm256_fmadd_ps(arc4, u1mu, py_lin);

                    let w = _mm256_fmadd_ps(v_m03, px, _mm256_fmadd_ps(v_m13, py, _mm256_fmadd_ps(v_m23, pz, v_m33)));
                    let y_w = _mm256_mul_ps(v_m13_abs, sz);
                    let w_hi = _mm256_add_ps(w, y_w);
                    let front = _mm256_and_ps(alive, _mm256_cmp_ps::<_CMP_GE_OQ>(w_hi, v_near));
                    if _mm256_movemask_ps(front) != 0 {
                        let cx = _mm256_fmadd_ps(v_m00, px, _mm256_fmadd_ps(v_m10, py, _mm256_fmadd_ps(v_m20, pz, v_m30)));
                        let cy = _mm256_fmadd_ps(v_m01, px, _mm256_fmadd_ps(v_m11, py, _mm256_fmadd_ps(v_m21, pz, v_m31)));
                        let ax = _mm256_and_ps(cx, sign_clear);
                        let ay = _mm256_and_ps(cy, sign_clear);
                        let large = _mm256_cmp_ps::<_CMP_GE_OQ>(_mm256_mul_ps(sz, v_near_k), _mm256_mul_ps(w, v_body_near));

                        if p.want_near && near_out.len() < MAX_NEAR {
                            let pad = _mm256_mul_ps(_mm256_fmadd_ps(v_two, sz, v_1_2), v_focal);
                            let edge = _mm256_add_ps(w, pad);
                            let ok = _mm256_and_ps(
                                _mm256_and_ps(front, large),
                                _mm256_and_ps(
                                    _mm256_cmp_ps::<_CMP_GE_OQ>(w, v_near),
                                    _mm256_and_ps(_mm256_cmp_ps::<_CMP_LE_OQ>(ax, edge), _mm256_cmp_ps::<_CMP_LE_OQ>(ay, edge)),
                                ),
                            );
                            let mut mask = _mm256_movemask_ps(ok) as u32;
                            while mask != 0 && near_out.len() < MAX_NEAR {
                                let lane = mask.trailing_zeros();
                                near_out.push(i as u32 + lane);
                                mask &= mask - 1;
                            }
                        }
                        if p.want_glow {
                            let gx = _mm256_blendv_ps(v_gx_small, v_gx_big, large);
                            let gy = _mm256_blendv_ps(v_gy_small, v_gy_big, large);
                            let ex = _mm256_fmadd_ps(w_hi, gx, _mm256_mul_ps(v_m10_abs, sz));
                            let ey = _mm256_fmadd_ps(w_hi, gy, _mm256_mul_ps(v_m11_abs, sz));
                            let ok = _mm256_and_ps(front, _mm256_and_ps(_mm256_cmp_ps::<_CMP_LE_OQ>(ax, ex), _mm256_cmp_ps::<_CMP_LE_OQ>(ay, ey)));
                            let mut mask = _mm256_movemask_ps(ok) as u32;
                            while mask != 0 {
                                let lane = mask.trailing_zeros();
                                glow_out.push(i as u32 + lane);
                                mask &= mask - 1;
                            }
                        }
                    }
                }
                i += 8;
            }

            // Walkers (8 at a time): y = 0 and size = 0.42 are constant.
            let wk = &self.walkers;
            let w_len = wk.x0.len();
            let base_idx = f.count as u32;
            let y_w = m13_abs * WALKER_SIZE;
            let y_x = m10_abs * WALKER_SIZE;
            let y_y = m11_abs * WALKER_SIZE;
            let v_near_min_w = _mm256_set1_ps(p.near - y_w);
            let v_y_w = _mm256_set1_ps(y_w);
            let v_y_x = _mm256_set1_ps(y_x);
            let v_y_y = _mm256_set1_ps(y_y);
            let walker_near_wmax = if p.want_near && body_near > 0.0 { WALKER_SIZE * near_k / body_near } else { -1.0 };
            let v_wmax = _mm256_set1_ps(walker_near_wmax);
            let v_near_pad = _mm256_set1_ps((1.2 + 2.0 * WALKER_SIZE) * p.focal);
            let step = p.glow_step;
            let step_mask: u32 = match step {
                1 => 0xff,
                2 => 0x55,
                4 => 0x11,
                _ => 0,
            };

            let mut i = 0;
            while i < w_len {
                let t_start = _mm256_loadu_ps(wk.t_start.as_ptr().add(i));
                let alive = _mm256_cmp_ps::<_CMP_GE_OQ>(v_t_alive, t_start);
                if _mm256_movemask_ps(alive) != 0 {
                    let ahead = _mm256_loadu_ps(wk.ahead_norm.as_ptr().add(i));
                    let speed = _mm256_loadu_ps(wk.speed_norm.as_ptr().add(i));
                    let raw = _mm256_fmadd_ps(v_t_pos, speed, ahead);
                    let u = _mm256_sub_ps(raw, _mm256_floor_ps(raw));

                    let x0 = _mm256_loadu_ps(wk.x0.as_ptr().add(i));
                    let dx = _mm256_loadu_ps(wk.dx.as_ptr().add(i));
                    let z0 = _mm256_loadu_ps(wk.z0.as_ptr().add(i));
                    let dz = _mm256_loadu_ps(wk.dz.as_ptr().add(i));
                    let px = _mm256_fmadd_ps(dx, u, x0);
                    let pz = _mm256_fmadd_ps(dz, u, z0);

                    let w = _mm256_fmadd_ps(v_m03, px, _mm256_fmadd_ps(v_m23, pz, v_m33));
                    let front = _mm256_and_ps(alive, _mm256_cmp_ps::<_CMP_GE_OQ>(w, v_near_min_w));
                    if _mm256_movemask_ps(front) != 0 {
                        let cx = _mm256_fmadd_ps(v_m00, px, _mm256_fmadd_ps(v_m20, pz, v_m30));
                        let cy = _mm256_fmadd_ps(v_m01, px, _mm256_fmadd_ps(v_m21, pz, v_m31));
                        let ax = _mm256_and_ps(cx, sign_clear);
                        let ay = _mm256_and_ps(cy, sign_clear);
                        let is_near_w = _mm256_cmp_ps::<_CMP_LE_OQ>(w, v_wmax);

                        if p.want_near && near_out.len() < MAX_NEAR {
                            let edge = _mm256_add_ps(w, v_near_pad);
                            let ok = _mm256_and_ps(
                                _mm256_and_ps(front, is_near_w),
                                _mm256_and_ps(
                                    _mm256_cmp_ps::<_CMP_GE_OQ>(w, v_near),
                                    _mm256_and_ps(_mm256_cmp_ps::<_CMP_LE_OQ>(ax, edge), _mm256_cmp_ps::<_CMP_LE_OQ>(ay, edge)),
                                ),
                            );
                            let mut mask = _mm256_movemask_ps(ok) as u32;
                            while mask != 0 && near_out.len() < MAX_NEAR {
                                let lane = mask.trailing_zeros();
                                near_out.push(base_idx + i as u32 + lane);
                                mask &= mask - 1;
                            }
                        }
                        if p.want_glow {
                            let w_hi = _mm256_add_ps(w, v_y_w);
                            let gx = _mm256_blendv_ps(v_gx_small, v_gx_big, is_near_w);
                            let gy = _mm256_blendv_ps(v_gy_small, v_gy_big, is_near_w);
                            let ex = _mm256_fmadd_ps(w_hi, gx, v_y_x);
                            let ey = _mm256_fmadd_ps(w_hi, gy, v_y_y);
                            let ok = _mm256_and_ps(front, _mm256_and_ps(_mm256_cmp_ps::<_CMP_LE_OQ>(ax, ex), _mm256_cmp_ps::<_CMP_LE_OQ>(ay, ey)));
                            let mut mask = _mm256_movemask_ps(ok) as u32;
                            if step_mask != 0 {
                                mask &= step_mask;
                            }
                            while mask != 0 {
                                let lane = mask.trailing_zeros();
                                if step_mask != 0 || (i + lane as usize).is_multiple_of(step) {
                                    glow_out.push(base_idx + i as u32 + lane);
                                }
                                mask &= mask - 1;
                            }
                        }
                    }
                }
                i += 8;
            }
        }
    }
}
