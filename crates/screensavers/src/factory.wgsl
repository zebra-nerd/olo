// A factory seen from every distance: a flat plan, a street, and the mark
// on its roofs. The first rows of b_scene are the frame's (`header` in
// factory.rs writes them in this order), then what is its own. The instances
// of each kind are in b_kept and never change. A draw takes a stretch of
// them: vertex_index says which. Lengths are in units of the plan. Colours
// are sRGB.
var<storage, read> b_scene: array<vec4<f32>>;
var<storage, read> b_kept: array<vec4<f32>>;

const INK = vec3f(11.0, 13.0, 20.0) / 255.0;
const YEL = vec3f(1.0, 199.0 / 255.0, 0.0);
const GONE = vec4f(2.0, 2.0, 2.0, 1.0);
const TAU = 6.2831853;

fn now() -> f32 { return b_scene[4].w; }
fn eye() -> vec3f { return b_scene[4].xyz; }
fn px() -> vec2f { return b_scene[5].xy; }
fn reach() -> f32 { return b_scene[5].z; }
fn deep() -> f32 { return b_scene[5].w; }
fn mono() -> f32 { return b_scene[6].x; }
fn near() -> f32 { return b_scene[6].y; }
fn focal() -> f32 { return b_scene[6].z; }
fn body() -> f32 { return b_scene[6].w; }
fn art() -> bool { return b_scene[7].x > 0.5; }
// More colours, on smaller pixels.
fn rich() -> bool { return b_scene[7].x > 1.5; }
fn back() -> f32 { return b_scene[7].y; }
fn luck() -> f32 { return b_scene[7].z; }
fn street() -> f32 { return b_scene[7].w; }
fn gates() -> f32 { return b_scene[8].x; }
fn level() -> bool { return b_scene[8].y > 0.5; }
fn mist() -> f32 { return b_scene[8].z; }
fn dark() -> f32 { return b_scene[8].w; }
fn relit() -> f32 { return b_scene[9].x; }
fn aspect() -> f32 { return b_scene[9].y; }
fn face() -> vec2f { return b_scene[9].zw; }
fn pool() -> vec3f { return b_scene[10].xyz; }
fn pose() -> vec4f { return b_scene[11]; }
fn ground() -> vec3f { return b_scene[12].xyz; }
fn sky() -> vec3f { return b_scene[13].xyz; }
fn hot() -> vec3f { return b_scene[14].xyz; }
fn core() -> vec3f { return b_scene[15].xyz; }
fn freight() -> vec3f { return b_scene[16].xyz; }
fn white() -> vec3f { return b_scene[17].xyz; }
fn plate() -> vec3f { return b_scene[18].xyz; }
fn blue() -> vec3f { return b_scene[19].xyz; }
fn steel() -> vec3f { return b_scene[20].xyz; }
fn edge() -> vec3f { return b_scene[21].xyz; }
fn ring(i: u32) -> vec4f { return b_scene[22u + i]; }
const SWATCH = 34u;
fn base(i: u32) -> u32 { return u32(b_scene[26u + i / 4u][i % 4u]); }

fn clip(p: vec3f) -> vec4f { return b_scene[0] * p.x + b_scene[1] * p.y + b_scene[2] * p.z + b_scene[3]; }
fn depth(p: vec3f) -> f32 { return b_scene[0].w * p.x + b_scene[1].w * p.y + b_scene[2].w * p.z + b_scene[3].w; }
fn corner(i: u32) -> vec2f {
    return vec2f(select(-1.0, 1.0, i == 1u || i == 2u), select(-1.0, 1.0, i >= 2u));
}
// Whole device pixels while the plan is flat.
fn snap(q: vec4f) -> vec4f {
    if now() > 26.0 { return q; }
    return vec4f((round((q.xy / q.w * 0.5 + 0.5) * px()) * 2.0 / px() - 1.0) * q.w, q.zw);
}
fn sprite(q: vec4f, c: vec2f, size: f32) -> vec4f { return vec4f(q.xy + c * size / px() * q.w, q.zw); }
fn ease(v: f32) -> f32 { let x = saturate(v); return x * x * (3.0 - 2.0 * x); }
fn fmod(a: f32, b: f32) -> f32 { return a - b * floor(a / b); }
fn line(d: f32, w: f32) -> f32 { return saturate(0.5 - d / w); }
fn hash(v: vec2f) -> f32 {
    var p = fract(v * vec2f(0.1031, 0.1130));
    p += dot(p, p.yx + 33.33);
    return fract((p.x + p.y) * p.x * 7.13 + p.y);
}
fn turn(p: vec2f, a: f32) -> vec2f { let c = cos(a); let s = sin(a); return vec2f(c * p.x - s * p.y, s * p.x + c * p.y); }
fn faced(p: vec2f) -> vec2f { let f = face(); return vec2f(f.x * p.x + f.y * p.y, f.x * p.y - f.y * p.x); }
fn grown(height: f32, rise: f32, rise_for: f32) -> f32 { return height * ease((now() - rise) / rise_for); }

// ------------------------------------------------------------ light and air
fn unlit(p: vec2f) -> f32 { return dark() * smoothstep(0.0, 9.0, length(p - vec2f(16.0, -14.0)) - relit()); }
fn haziness(p: vec3f) -> f32 {
    let z = max(0.0, dot(eye() - p, -vec3f(b_scene[0].w, b_scene[1].w, b_scene[2].w)) - reach() * 0.72 - 3.0);
    let k = z * mist() / (33.0 + reach() * 0.40);
    return deep() * k * k / (k * k + 1.0);
}
// Cool skylight and long diagonal shadows. The key tracks the avenue during
// the dive, then travels across the roofs as the lens pulls out.
fn haze(c: vec3f, p: vec3f) -> vec3f {
    let t = now();
    // In plan there is no depth to it: only the dark it steps back into.
    if deep() == 0.0 { return mix(c, ground(), max((1.0 - smoothstep(26.5, 27.65, t - min(length(p.xz), 190.0) * 0.014)) * 0.93, mono())); }
    let x = p.x - street();
    let z = p.z;
    let avenue = 1.0 / (1.0 + x * x * 0.047);
    let key = sin((x + z * 0.53) * 0.108 + t * 0.47);
    let wash = 1.0 - smoothstep(26.5, 27.65, t - min(length(p.xz), 190.0) * 0.014);
    let q = p.xz - pool().xy;
    let light = 0.35 + 0.25 * smoothstep(0.0, 13.0, p.y) + 0.46 * smoothstep(0.14, 0.64, key) + 0.36 * avenue + 0.3 * pool().z / (1.0 + dot(q, q) * 0.006);
    var lit = c * mix(vec3f(1.0), vec3f(0.78, 0.94, 1.11) * light, deep());
    lit += blue() * 0.16 * deep() * max(0.0, key) * saturate(p.y / 14.0);
    // Pools of blue on the road beneath the gates.
    let dz = abs(fmod(z + 16.0, 32.0) - 16.0);
    let glare = gates() * avenue / (1.0 + dz * dz * 0.11) * smoothstep(-74.0, -62.0, z) * (1.0 - smoothstep(33.0, 44.0, z));
    lit += deep() * blue() * (0.11 + 0.75 * c.b) * glare * (1.0 - smoothstep(1.0, 5.0, p.y));
    lit *= 1.0 - 0.9 * unlit(p.xz);
    let fog = mix(ground(), sky(), 0.42);
    return mix(mix(lit, fog, haziness(p)), ground(), max(wash * 0.93, mono()));
}
fn ware(k: f32) -> vec3f {
    if k < 0.5 { return mix(white(), steel(), 0.3); }
    if k < 1.5 { return freight(); }
    if k < 2.5 { return blue() * 1.2; }
    return mix(white(), steel(), 0.55);
}
fn lamp(n: vec3f) -> f32 {
    if n.y > 0.5 { return 1.0; }
    if n.y < -0.5 { return 0.2; }
    if n.x > 0.5 { return 0.68; }
    if n.x < -0.5 { return 0.32; }
    return select(0.26, 0.5, n.z > 0.5);
}

// ------------------------------------------------------------ Ultra's light
// One key light with real shadows, the furnace nearest to each thing, the
// great rings, and floors wet enough to give them all back.
const SUN = vec3f(0.3403, 0.9007, 0.2702);
const SUN_X = vec3f(0.6218, 0.0, -0.7831);
const SUN_Y = vec3f(-0.7054, 0.4345, -0.5601);
const SUN_DEEP = 260.0;
const LIGHT = 98u;
fn in_map(p: vec3f, map: u32) -> vec3f {
    let m = b_scene[LIGHT + map];
    return vec3f((dot(p, SUN_X) - m.x) / m.z, (dot(p, SUN_Y) - m.y) / m.z, 0.5 - (dot(p, SUN) - m.w) / SUN_DEEP);
}
// (`sun`, how much of the key light reaches a surface, is in shadows.wgsl.)
// What the key light leaves of a colour that `lamp` has lit already.
fn shaded(c: vec3f, n: vec3f, on: f32) -> vec3f {
    let dim = mix(vec3f(0.68, 0.70, 0.78), vec3f(0.44, 0.48, 0.58), saturate(n.y));
    return c * mix(select(vec3f(1.0), dim, dot(n, SUN) > 0.0), vec3f(1.30, 1.27, 1.20), on);
}
// The light of the furnace at `w` (its radius last) and of the rings.
fn glimmer(p: vec3f, n: vec3f, w: vec4f) -> vec3f {
    let t = now();
    var g = vec3f(0.0);
    if w.w > 0.0 {
        let d = w.xyz - p;
        let far = dot(d, d);
        let size = w.w * w.w;
        g = mix(hot(), core(), 0.25) * (0.22 + 0.78 * max(0.0, dot(n, d) * inverseSqrt(far + 0.01))) * 1.9 * size / (size + 0.55 * far) * (1.0 - smoothstep(20.0, 64.0, far / (size + 1.0)));
    }
    if gates() > 0.5 {
        for (var i = 0u; i < 4u; i++) {
            let o = ring(i);
            if o.w == 0.0 { continue; }
            let d = o.xyz - p;
            let far = dot(d, d);
            g += blue() * 0.62 * (0.35 + 0.65 * max(0.0, dot(n, d) * inverseSqrt(far + 0.01))) * o.w * o.w / (o.w * o.w + 1.3 * far);
        }
    }
    if t > 37.2 && t < 44.6 {
        let d = pose().xyz - vec3f(0.0, 0.7, 0.0) - p;
        let far = dot(d, d);
        g += mix(blue(), edge(), 0.55) * 1.5 * (0.2 + 0.8 * max(0.0, dot(n, d) * inverseSqrt(far + 0.01))) / (1.0 + 0.8 * far);
    }
    return g * smoothstep(28.0, 30.5, t) * (1.0 - smoothstep(50.0, 52.0, t));
}
fn grain(p: vec2f) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), u.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + 1.0), u.x), u.y);
}
// Concrete, damp here and there: what lies on it, `c`, with its shadows and
// what it mirrors. `fw`: units to a pixel.
fn floor_lit(c: vec3f, p: vec3f, fw: f32, w: vec4f) -> vec3f {
    let up = vec3f(0.0, 1.0, 0.0);
    let on = sun(p, up);
    let fine = 1.0 - smoothstep(0.03, 0.14, fw);
    var rough = 0.5;
    if fine > 0.0 { rough = mix(0.5, grain(p.xz * 5.0) * 0.6 + grain(p.xz * 19.0) * 0.4, fine); }
    let damp = smoothstep(0.44, 0.72, grain(p.xz * 0.31) * 0.75 + rough * 0.25);
    var out = c * (0.72 + 0.56 * rough) * mix(vec3f(0.50, 0.54, 0.64), vec3f(1.22), on);
    out += vec3f(0.040, 0.056, 0.084) * on * (0.45 + 1.1 * rough) * (1.0 - 0.55 * damp);
    out += (c * 0.8 + 0.055) * glimmer(p, up, w);
    // Mirrored: the rings, each in its plane, and the sky's beam.
    let d = normalize(p - eye());
    let r = vec3f(d.x, -d.y, d.z);
    let shine = (0.10 + 0.90 * pow(1.0 - r.y, 4.0)) * (0.22 + 0.78 * damp) * smoothstep(28.0, 30.5, now()) * (1.0 - smoothstep(50.0, 52.0, now()));
    var seen = sky() * 0.30 * pow(1.0 - r.y, 5.0);
    if gates() > 0.5 {
        for (var i = 0u; i < 4u; i++) {
            let o = ring(i);
            let k = (o.z - p.z) / r.z;
            if o.w == 0.0 || k <= 0.0 { continue; }
            let q = p + r * k;
            // Rough ground smears it along the way to the eye.
            let soft = 1.0 + k * 0.05;
            seen += mix(blue(), edge(), 0.25) * 1.5 * exp(-abs(length((q.xy - o.xy) * vec2f(1.0, 0.8 + 0.2 / soft)) / o.w - 0.80) * 9.0 / soft) / soft;
        }
    }
    return out + seen * shine;
}
// Sheet metal close by: brushed, dirty under the copings, its paint worn
// off at the edges. `uv` in units, `down` from the top, `rim` to the edge.
fn worn(c: vec3f, uv: vec2f, down: f32, rim: f32, seed: f32, fw: f32) -> vec3f {
    let fade = 1.0 - smoothstep(0.012, 0.055, fw);
    if fade <= 0.0 { return c; }
    let at = uv + seed * 61.0;
    let brushed = grain(vec2f(at.x * 2.5, at.y * 58.0)) - 0.5;
    let dirt = grain(at * 1.6) * 0.62 + grain(at * 6.1) * 0.38;
    let drip = smoothstep(0.5, 0.86, grain(vec2f(at.x * 8.0, down * 0.6 + seed * 9.0))) * exp(-down * 0.8);
    var out = c * (1.0 + fade * (0.20 * brushed * (1.0 - smoothstep(0.006, 0.02, fw)) - 0.42 * smoothstep(0.50, 0.80, dirt) - 0.36 * drip));
    let chip = (1.0 - smoothstep(0.0, 0.085, rim)) * smoothstep(0.50, 0.66, grain(at * 13.0));
    return mix(out, mix(steel(), white(), 0.35) * (0.25 + 0.9 * max(c.r, max(c.g, c.b))), chip * 0.6 * fade);
}

// ------------------------------------------------------------ pixel art
// Few colours and an ordered dither. Solids take the nearest colour,
// what is see-through becomes a stipple, and light comes in a few steps.
const BAYER = array<f32, 16>(0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
fn bayer(p: vec4f) -> f32 {
    let i = vec2u(p.xy) & vec2u(3u);
    var k = BAYER;
    return (k[i.y * 4u + i.x] + 0.5) / 16.0;
}
fn nearest(v: vec3f) -> vec3f {
    let c = vec3u(min(saturate(v) * 32.0, vec3f(31.0)));
    let i = c.x + 32u * c.y + 1024u * c.z;
    return b_scene[SWATCH + ((u32(b_kept[base(13u) + i / 16u][i / 4u % 4u]) >> (i % 4u * 6u)) & 63u)].xyz;
}
fn solid(c: vec3f, p: vec4f) -> vec4f {
    if !art() { return vec4f(c, 1.0); }
    if distance(c, INK) < 0.02 { return vec4f(INK, 1.0); }
    return vec4f(nearest(c + (bayer(p) - 0.5) * select(0.05, 0.035, rich())), 1.0);
}
fn light(c: vec3f, p: vec4f) -> vec4f {
    if !art() { return vec4f(max(c, vec3f(0.0)), 1.0); }
    let steps = select(4.0, 10.0, rich());
    let floor_at = select(0.09, 0.03, rich());
    return vec4f(floor(max(c - floor_at, vec3f(0.0)) * 1.1 * steps + bayer(p)) / steps, 1.0);
}
fn veil(c: vec3f, a: f32, p: vec4f) -> vec4f {
    if !art() { return vec4f(c, saturate(a)); }
    if a < bayer(p) { discard; }
    return vec4f(nearest(c), 1.0);
}

// ------------------------------------------------------------ shapes
struct Cube { at: vec3f, n: vec3f }
fn cube(axis: u32, side: f32, i: u32) -> Cube {
    let c = corner(i);
    var out: Cube;
    if axis == 0u { out.at = vec3f(side, c.x * side, c.y); out.n = vec3f(side, 0.0, 0.0); }
    else if axis == 1u { out.at = vec3f(c.y, side, c.x * side); out.n = vec3f(0.0, side, 0.0); }
    else { out.at = vec3f(c.x * side, c.y, side); out.n = vec3f(0.0, 0.0, side); }
    return out;
}
// Top, the four sides, then the bottom.
fn any_face(f: u32, i: u32) -> Cube {
    switch f {
        case 0u: { return cube(1u, 1.0, i); }
        case 1u: { return cube(0u, 1.0, i); }
        case 2u: { return cube(0u, -1.0, i); }
        case 3u: { return cube(2u, 1.0, i); }
        case 4u: { return cube(2u, -1.0, i); }
        default: { return cube(1u, -1.0, i); }
    }
}

// Of the three pairs of faces, only the ones towards `e`, the eye as the
// solid sees it (from its middle, over half its size).
fn near_face(f: u32, e: vec3f, i: u32) -> Cube {
    if f == 0u { return cube(1u, select(-1.0, 1.0, e.y > -1.0), i); }
    if f == 1u { return cube(0u, select(-1.0, 1.0, e.x > 0.0), i); }
    return cube(2u, select(-1.0, 1.0, e.z > 0.0), i);
}

// ------------------------------------------------------------ the sky
struct Sky { @builtin(position) at: vec4f, @location(0) q: vec2f }
@vertex fn vs_sky(@builtin(vertex_index) i: u32) -> Sky {
    let q = vec2f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u));
    return Sky(vec4f(q, 0.99999, 1.0), q);
}
@fragment fn fs_sky(v: Sky) -> @location(0) vec4f {
    let right = b_scene[31].xyz;
    let up = b_scene[32].xyz;
    let d = normalize(right * v.q.x * aspect() / focal() + up * v.q.y / focal() - b_scene[33].xyz);
    let far = mix(ground(), sky(), 0.42);
    var c: vec3f;
    if d.y > -0.0001 { c = mix(ground() * 0.36, far, exp(-max(d.y, 0.0) * 5.0)); }
    else { c = mix(ground(), far, haziness(eye() + d * (eye().y / -d.y))); }
    let beam = mix(sky() * 1.2, blue(), smoothstep(0.35, 0.6, sky().b - sky().r));
    let x = d.x + 0.11;
    c += beam * 0.2 * exp(-x * x * 12.0 - d.y * d.y * 60.0);
    return solid(mix(ground(), c, deep() * (1.0 - mono())), v.at);
}
// Smooth full-resolution sky for Ultra mode with the 0.0.1 horizon light shaft.
fn sky_look(v: Sky, ultra: bool) -> vec3f {
    let right = b_scene[31].xyz;
    let up = b_scene[32].xyz;
    let d = normalize(right * v.q.x * aspect() / focal() + up * v.q.y / focal() - b_scene[33].xyz);
    let far = mix(ground(), sky(), 0.46);
    var c: vec3f;
    if d.y > -0.0001 { c = mix(ground() * 0.30, far, exp(-max(d.y, 0.0) * 4.6)); }
    else {
        let p = eye() + d * (eye().y / -d.y);
        c = ground();
        if ultra && deep() > 0.0 { c = mix(c, floor_lit(c, p, length(p - eye()) * 2.0 / (focal() * px().y * max(0.08, -d.y)), vec4f(0.0)), smoothstep(0.0, 0.3, deep())); }
        c = mix(c, far, haziness(p));
    }
    let beam = mix(sky() * 1.25, blue(), smoothstep(0.35, 0.6, sky().b - sky().r));
    let shaft = pow(saturate(1.0 - abs(d.x + 0.11)), 6.0);
    c += beam * 0.28 * shaft * exp(-abs(d.y) * 9.5);
    return mix(ground(), c, deep() * (1.0 - mono()));
}
@fragment fn fs_sky_fine(v: Sky) -> @location(0) vec4f { return solid(sky_look(v, false), v.at); }
@fragment fn fs_sky_ultra(v: Sky) -> @location(0) vec4f { return vec4f(sky_look(v, true), 1.0); }

// ------------------------------------------------------------ machines
struct Panel {
    @builtin(position) at: vec4f,
    @location(0) @interpolate(flat) n: vec3f,
    @location(1) p: vec3f,
    @location(2) uv: vec2f,
    @location(3) @interpolate(flat) size: vec2f,
    // Seed, top, whether it is rising, and where its lamps are in their beat.
    @location(4) @interpolate(flat) a: vec4f,
    @location(5) gain: vec3f,
    @location(6) bias: vec3f,
    @location(7) @interpolate(flat) paint: f32,
    // The furnace nearest to it, and its radius.
    @location(8) @interpolate(flat) warm: vec4f,
}
@vertex fn vs_box(@builtin(vertex_index) id: u32) -> Panel { return panel(id); }
// Only those a frame lists, all in one draw.
fn listed(kind: u32, i: u32) -> u32 { return u32(b_scene[base(kind) + i / 4u][i % 4u]); }
@vertex fn vs_box_listed(@builtin(vertex_index) id: u32) -> Panel { return panel(listed(18u, id / 12u) * 12u + id % 12u); }
fn panel(id: u32) -> Panel { return panel_from(id, eye(), 1.0); }
// Its three faces towards `e`; `top`: the upper one, or the lower.
fn panel_from(id: u32, e: vec3f, top_side: f32) -> Panel {
    var v: Panel;
    v.at = GONE;
    let r = base(0u) + id / 12u * 4u;
    let j = id % 12u;
    let a0 = b_kept[r];
    let a1 = b_kept[r + 1u];
    let a2 = b_kept[r + 2u];
    let a3 = b_kept[r + 3u];
    let t = now();
    let slab = a1.z < 0.0;
    var lo = a1.x;
    var h = a1.y;
    if !slab { h = grown(a1.z, a2.z, a2.w) + select(0.0, 0.03, a3.x == 1.0); }
    var top = a1.y;
    if !slab { top = min(max(0.2, a1.y), h); }
    // The shaft under the small gear of a great ring.
    if a2.x == 26.1 { top = a1.y * ease((t - a2.z) / a2.w * 1.74 - 0.36); }
    if t < a2.x || top <= lo { return v; }
    if a3.y > 0.0 {
        let k = fract(t * a3.z + a3.w);
        let m = a3.y * select(1.0 - ease((k - 0.12) / 0.7), k / 0.12, k < 0.12);
        lo += (a3.y - m) * ease(h - a1.y);
        top += (a3.y - m) * ease(h - a1.y);
    }
    // The top and the two sides towards the eye.
    let f = j >> 2u;
    var c: Cube;
    if f == 0u { c = cube(1u, top_side, j & 3u); }
    else if f == 1u { c = cube(0u, select(-1.0, 1.0, e.x > a0.x), j & 3u); }
    else { c = cube(2u, select(-1.0, 1.0, e.z > a0.y), j & 3u); }
    let s = vec3f(a0.z * 2.0, top - lo, a0.w * 2.0);
    let l = (c.at * 0.5 + 0.5) * s;
    v.p = vec3f(a0.x + c.at.x * a0.z, lo + l.y, a0.y + c.at.z * a0.w);
    v.n = c.n;
    if f == 0u { v.uv = l.xz; v.size = s.xz; }
    else if f == 1u { v.uv = l.zy; v.size = s.zy; }
    else { v.uv = l.xy; v.size = s.xy; }
    v.a = vec4f(a1.w, h, step(a2.z, t) * (1.0 - smoothstep(0.9, 1.0, (t - a2.z) / a2.w)), a3.w);
    v.bias = haze(vec3f(0.0), v.p);
    v.gain = haze(vec3f(1.0), v.p) - v.bias;
    v.paint = a3.x;
    v.warm = b_kept[u32(b_scene[LIGHT + 2u].x) + id / 12u];
    v.at = clip(v.p);
    return v;
}
@fragment fn fs_box(v: Panel) -> @location(0) vec4f {
    let t = now();
    let fw = max(fwidth(v.uv), vec2f(1e-5));
    let roof = v.n.y > 0.5;
    let s = v.a.x;
    let e = min(v.uv, v.size - v.uv) / fw;
    let ed = min(e.x, e.y);
    let room = smoothstep(3.0, 14.0, min(v.size.x / fw.x, v.size.y / fw.y));
    var c: vec3f;
    if v.paint > 2.5 { c = mix(plate(), steel(), 0.25 + 0.3 * s); }
    else if v.paint > 1.5 {
        let st = step(0.5, fract((v.uv.x + v.uv.y) * 2.6));
        c = mix(steel() * 0.54, mix(INK, white() * 0.56, st), 1.0 - smoothstep(0.2, 0.5, (fw.x + fw.y) * 2.0));
    }
    else if s < 0.5 { c = mix(plate(), steel(), s * 2.0); }
    else if s < 0.72 { c = steel(); }
    else if s < 0.94 { c = blue(); }
    else { c = white(); }
    let detail = 1.0 - smoothstep(0.02, 0.07, max(fw.x, fw.y));
    var col = c * lamp(v.n);
    if v.paint < 0.5 && detail > 0.01 {
        let cell = max(v.size / max(floor(v.size / select(0.5, 0.62, roof)), vec2f(1.0)), vec2f(0.01));
        let g = abs(fract(v.uv / cell + 0.5) - 0.5) * cell;
        let seam = 1.0 - smoothstep(0.012, 0.03, min(g.x, g.y));
        let r = hash(floor(v.uv / cell) + floor(s * 977.0) + v.n.xz * 31.0);
        col *= 1.0 - 0.38 * seam * detail;
        let q = fract(v.uv / cell) - 0.5;
        // A vent, or a lamp.
        if r > 0.72 && max(abs(q.x), abs(q.y)) < 0.32 { col *= mix(1.0, 0.55 + 0.3 * step(0.5, fract(q.y * 7.0)), detail); }
        if !roof && r < 0.13 && length(q * cell) < 0.055 { col = mix(col, mix(hot(), vec3f(0.6, 0.85, 1.0), step(0.05, r)) * 1.2, detail); }
    }
    if !roof {
        col *= mix(0.42, 1.0, saturate(v.p.y / 3.5));
        // Light wells, and small recessed windows just beneath the coping.
        let pane = step(0.17, fract(v.uv.x * 3.1)) * step(fract(v.uv.x * 1.55), 0.84);
        let down = v.size.y - v.uv.y;
        let ribbon = smoothstep(0.1, 0.14, down) * (1.0 - smoothstep(0.19, 0.24, down));
        col += mix(blue(), edge(), s) * ribbon * pane * step(0.72, v.size.y);
        if v.p.y > 4.0 && v.size.y > 1.0 {
            let strip = 1.0 - smoothstep(0.025, 0.065 + fw.x, min(v.uv.x, v.size.x - v.uv.x));
            col += mix(blue(), edge(), s) * strip * (0.22 + 0.5 * step(0.74, s));
        }
    }
    let flicker = 0.8 + 0.2 * sin(t * 7.0 + v.a.w * 40.0) * sin(t * 3.1 + v.a.w * 17.0);
    if v.paint > 0.5 && v.paint < 1.5 {
        col = furnace(v.uv, v.size, v.a.w, max(fw.x, fw.y), v.n) * (0.92 + 0.16 * flicker);
    } else {
        col = mix(col, edge(), (1.0 - smoothstep(0.6, 1.6, ed)) * select(0.2, 0.42, roof) * room);
    }
    var glow = 0.8 * exp(-max(v.a.y - v.p.y, 0.0) * 4.5);
    if roof { glow = 0.7 * step(v.a.y - v.p.y, 0.04) * (1.0 - smoothstep(0.6, 2.2, ed)) * room; }
    return solid(v.bias + v.gain * mix(col, blue() * 1.36, v.a.z * glow), v.at);
}
// Full-resolution anti-aliased building shader for Ultra mode with subtle
// directional skylight sheen and ground contact AO.
// A furnace: a steel frame and its bars, and the melt that rises behind
// them, hotter below. `fw`: units to a pixel.
fn furnace(uv: vec2f, size: vec2f, seed: f32, fw: f32, n: vec3f) -> vec3f {
    let t = now();
    let at = uv + seed * 53.0;
    let melt = grain(vec2f(at.x * 1.7, at.y * 1.2 - t * 0.35)) * 0.62 + grain(vec2f(at.x * 4.3 + 7.0, at.y * 3.1 - t * 0.8)) * 0.38;
    let heat = melt * 0.85 + select(0.42 * (1.0 - uv.y / size.y), 0.12, n.y > 0.5);
    var c = mix(hot() * 0.62, hot() * 1.12, smoothstep(0.18, 0.52, heat));
    c = mix(c, core() * 1.2, smoothstep(0.50, 0.92, heat));
    // (Slots and moulds are too small to have any.)
    if min(size.x, size.y) < 0.6 { return c * 1.2; }
    let e = min(uv, size - uv);
    let bars = max(round(size.x / 0.5), 2.0);
    let gap = size.x / bars;
    let bar = (0.5 - abs(fract(uv.x / gap) - 0.5)) * gap;
    let rail = abs(uv.y - size.y * 0.5);
    let soft = max(fw, 0.004);
    var iron = 1.0 - smoothstep(0.05, 0.05 + soft, min(bar, select(9.0, rail, size.y > 1.1)));
    // Too far to tell the bars apart, they only dim it.
    iron = mix(iron, 0.24, smoothstep(gap * 0.16, gap * 0.4, fw));
    iron = max(iron, 1.0 - smoothstep(0.11, 0.11 + soft, min(e.x, e.y)));
    let metal = mix(plate(), steel(), 0.42) * lamp(n) + hot() * 0.16;
    return mix(c * 1.22, metal, iron);
}
fn box_look(v: Panel, ultra: bool) -> vec3f {
    let t = now();
    let fw = max(fwidth(v.uv), vec2f(1e-5));
    let inv_fw = 1.0 / fw;
    let roof = v.n.y > 0.5;
    let s = v.a.x;
    let e = min(v.uv, v.size - v.uv) * inv_fw;
    let ed = min(e.x, e.y);
    let room = smoothstep(3.0, 14.0, min(v.size.x * inv_fw.x, v.size.y * inv_fw.y));
    var c: vec3f;
    if v.paint > 2.5 { c = mix(plate(), steel(), 0.25 + 0.3 * s); }
    else if v.paint > 1.5 {
        let phase = fract((v.uv.x + v.uv.y) * 2.6);
        let aa = clamp((fw.x + fw.y) * 2.6, 0.01, 0.25);
        let st = smoothstep(0.5 - aa, 0.5 + aa, phase) * (1.0 - smoothstep(1.0 - aa, 1.0, phase));
        c = mix(steel() * 0.54, mix(INK, white() * 0.58, st), 1.0 - smoothstep(0.25, 0.6, (fw.x + fw.y) * 2.0));
    }
    else if s < 0.5 { c = mix(plate(), steel(), s * 2.0); }
    else if s < 0.72 { c = steel(); }
    else if s < 0.94 { c = blue(); }
    else { c = white(); }
    let to_eye = eye() - v.p;
    let inv_d = inverseSqrt(max(dot(to_eye, to_eye), 1e-6));
    let fw_max = max(fw.x, fw.y);
    let detail = (1.0 - smoothstep(0.02, 0.065, fw_max)) * smoothstep(0.026, 0.050, inv_d);
    var col = c * lamp(v.n);
    if v.paint < 0.5 && detail > 0.01 {
        let divs = max(floor(v.size * select(2.0, 1.6129032, roof)), vec2f(1.0));
        let inv_cell = divs / max(v.size, vec2f(0.01));
        let cell = 1.0 / inv_cell;
        let uv_c = v.uv * inv_cell;
        let fl = floor(uv_c);
        let fr = uv_c - fl;
        let g = min(fr, 1.0 - fr) * cell;
        let seam = 1.0 - smoothstep(0.012, 0.028 + fw_max * 0.5, min(g.x, g.y));
        let r = hash(fl + floor(s * 977.0) + v.n.xz * 31.0);
        col *= 1.0 - 0.36 * seam * detail;
        let q = fr - 0.5;
        if r > 0.72 && max(abs(q.x), abs(q.y)) < 0.32 { col *= mix(1.0, 0.55 + 0.3 * smoothstep(0.35, 0.65, fract(q.y * 7.0)), detail); }
        if !roof && r < 0.13 {
            let qc = q * cell;
            if dot(qc, qc) < 0.003025 { col = mix(col, mix(hot(), vec3f(0.6, 0.85, 1.0), step(0.05, r)) * 1.25, detail); }
        }
    }
    var on = 1.0;
    if ultra && (v.paint < 0.5 || v.paint > 1.5) {
        let rim = min(v.uv, v.size - v.uv);
        col = worn(col, v.uv, select(v.size.y - v.uv.y, 9.0, roof), min(rim.x, rim.y), s, fw_max);
        on = sun(v.p, v.n);
        col = shaded(col, v.n, on) + (c * 0.75 + 0.03) * glimmer(v.p, v.n, v.warm);
    }
    if !roof {
        col *= mix(0.36, 1.0, smoothstep(0.0, 3.8, v.p.y));
        let down = v.size.y - v.uv.y;
        if v.size.y >= 0.72 && down > 0.1 && down < 0.24 {
            let pane = smoothstep(0.14, 0.20, fract(v.uv.x * 3.1)) * (1.0 - smoothstep(0.81, 0.87, fract(v.uv.x * 1.55)));
            let ribbon = smoothstep(0.1, 0.14, down) * (1.0 - smoothstep(0.19, 0.24, down));
            col += mix(blue(), edge(), s) * ribbon * pane;
        }
        let edge_x = min(v.uv.x, v.size.x - v.uv.x);
        if v.p.y > 4.0 && v.size.y > 1.0 && edge_x < 0.065 + fw.x {
            let strip = 1.0 - smoothstep(0.025, 0.065 + fw.x, edge_x);
            col += mix(blue(), edge(), s) * strip * (0.22 + 0.5 * step(0.74, s));
        }
    }
    if v.paint > 0.5 && v.paint < 1.5 {
        let flicker = 0.8 + 0.2 * sin(t * 7.0 + v.a.w * 40.0) * sin(t * 3.1 + v.a.w * 17.0);
        col = furnace(v.uv, v.size, v.a.w, fw_max, v.n) * (0.92 + 0.16 * flicker);
    } else {
        if dot(v.n, vec3f(0.4216, 0.8232, 0.3815)) > 0.0 {
            let view = to_eye * inv_d;
            let half_v = normalize(view + vec3f(0.4216, 0.8232, 0.3815));
            let ndh = saturate(dot(v.n, half_v));
            let s2 = ndh * ndh;
            let s4 = s2 * s2;
            let s8 = s4 * s4;
            col += mix(steel(), edge(), 0.5) * (s8 * s8) * select(select(0.08, 0.11, roof), 0.30, ultra) * on;
        }
        col = mix(col, edge(), (1.0 - smoothstep(0.5, 1.5, ed)) * select(0.22, 0.46, roof) * room);
    }
    var out = col;
    if v.a.z > 0.001 {
        var glow = 0.8 * exp(-max(v.a.y - v.p.y, 0.0) * 4.5);
        if roof { glow = 0.7 * step(v.a.y - v.p.y, 0.04) * (1.0 - smoothstep(0.6, 2.2, ed)) * room; }
        out = mix(col, blue() * 1.36, v.a.z * glow);
    }
    return v.bias + v.gain * out;
}
@fragment fn fs_box_fine(v: Panel) -> @location(0) vec4f { return solid(box_look(v, false), v.at); }
@fragment fn fs_box_ultra(v: Panel) -> @location(0) vec4f { return vec4f(box_look(v, true), 1.0); }

// ------------------------------------------------------------ the time
// Screens with the time of day, in digits of three by five cells: one cell of
// margin above and below, seven to a screen's height.
const DIGITS = array<u32, 11>(31599u, 11415u, 29671u, 29647u, 23497u, 31183u, 31215u, 29257u, 31727u, 31695u, 0u);
struct Sign {
    @builtin(position) at: vec4f,
    @location(0) p: vec3f,
    // In cells from the middle.
    @location(1) q: vec2f,
    @location(2) @interpolate(flat) half: vec2f,
    @location(3) @interpolate(flat) on: f32,
}
@vertex fn vs_sign(@builtin(vertex_index) id: u32) -> Sign {
    var v: Sign;
    v.at = GONE;
    let r = u32(b_scene[LIGHT + 2u].z) + (id >> 4u) * 2u;
    let a = b_kept[r];
    let b = b_kept[r + 1u];
    let t = now();
    let side = select(1.0, -1.0, (id & 4u) != 0u);
    let along_x = (id & 8u) != 0u;
    let n = select(vec3f(side, 0.0, 0.0), vec3f(0.0, 0.0, side), along_x);
    let wide = select(a.w, a.z, along_x);
    let high = (b.y - b.x) * 0.5;
    let middle = vec3f(a.x, b.x + high, a.y) + n * select(a.z, a.w, along_x);
    let d = eye() - middle;
    // (A hoarding has nothing on its edges.)
    if t < b.z - 0.2 || wide < 1.0 || dot(d, n) <= 0.0 { return v; }
    let c = corner(id & 3u);
    let l = c * (vec2f(wide, high) - 0.06);
    v.p = middle + n * (0.02 + 0.0012 * length(d)) + vec3f(n.z, 0.0, -n.x) * l.x + vec3f(0.0, l.y, 0.0);
    v.half = vec2f(wide, high) * 3.5 / high;
    v.q = l * 3.5 / high;
    // It comes on with a blink, and goes off before the roofs close.
    let up = t - b.z;
    v.on = max(smoothstep(0.0, 0.12, up) * (1.0 - smoothstep(0.16, 0.24, up)) * 0.5, smoothstep(0.3, 0.7, up)) * (1.0 - smoothstep(50.7, 51.4, t));
    v.on *= (1.0 - unlit(v.p.xz)) * (1.0 - mono());
    v.at = clip(v.p);
    return v;
}
// Whether the cell at `q` (from the digits' top left) is lit.
fn cell_lit(q: vec2f, time: u32) -> f32 {
    if q.x < 0.0 || q.y < 0.0 || q.x >= 17.0 || q.y >= 5.0 { return 0.0; }
    let x = u32(q.x);
    let y = u32(q.y);
    if x == 8u { return select(0.0, 1.0, y == 1u || y == 3u); }
    let i = select(x, x - 2u, x > 8u);
    if i % 4u == 3u { return 0.0; }
    var digits = vec4u(time / 1331u, time / 121u % 11u, time / 11u % 11u, time % 11u);
    var all = DIGITS;
    return f32((all[digits[i / 4u]] >> (14u - y * 3u - i % 4u)) & 1u);
}
@fragment fn fs_sign(v: Sign) -> @location(0) vec4f {
    let fw = max(fwidth(v.q), vec2f(1e-4));
    let e = v.half - abs(v.q);
    let known = b_scene[LIGHT + 2u].w;
    var lit = 0.0;
    var near_it = 0.0;
    if known >= 0.0 && min(e.x, e.y) > 0.0 {
        let time = u32(known);
        // (A time of three digits is in the middle too.)
        let q = vec2f(v.q.x + select(8.5, 10.5, time / 1331u == 10u), 2.5 - v.q.y);
        for (var i = 0u; i < 9u; i++) {
            let o = vec2f(f32(i % 3u), f32(i / 3u)) - 1.0;
            lit += cell_lit(q + o * fw * 0.333, time) / 9.0;
            near_it += cell_lit(q + o * 0.62, time) / 9.0;
        }
    }
    // Close by, each cell is four by four lamps.
    let close = 1.0 - smoothstep(0.025, 0.09, max(fw.x, fw.y));
    let lamps = abs(fract(v.q * 4.0) - 0.5);
    let bulb = 1.0 - smoothstep(0.36, 0.5, max(lamps.x, lamps.y));
    let frame = 1.0 - smoothstep(0.22, 0.22 + max(fw.x, fw.y), min(e.x, e.y));
    var c = mix(INK * 0.7 + blue() * 0.035 * (1.0 + v.q.y / 3.5), plate() * 1.3, frame);
    c += (0.018 + 0.02 * v.on) * bulb * close * (1.0 - frame);
    let glow = YEL * v.on * (lit * mix(1.0, 0.45 + 0.75 * bulb, close) + select(0.16 * near_it, 0.0, art()) * (1.0 - lit));
    let air = 1.0 - 0.75 * haziness(v.p);
    return solid(haze(c, v.p) * (1.0 - lit * v.on * air) + glow * air, v.at);
}

// ------------------------------------------------------------ gears
struct Gear {
    @builtin(position) at: vec4f,
    @location(0) p: vec3f,
    @location(1) l: vec2f,
    @location(2) @interpolate(flat) axle: vec3f,
    // Seed, hole, tooth, teeth.
    @location(3) @interpolate(flat) g: vec4f,
    // 0 its face, 1 its wall, 2 a face drawn whole by the fragments.
    @location(4) @interpolate(flat) part: f32,
}
// A tooth's corners: where in it, how far out (hole, root, tip), how high.
const TOOTH = array<vec3f, 36>(
    vec3f(0.0, 0.0, 1.0), vec3f(0.5, 0.0, 1.0), vec3f(0.5, 1.0, 1.0), vec3f(0.0, 1.0, 1.0),
    vec3f(0.5, 0.0, 1.0), vec3f(1.0, 0.0, 1.0), vec3f(1.0, 1.0, 1.0), vec3f(0.5, 1.0, 1.0),
    vec3f(0.0, 1.0, 1.0), vec3f(0.5, 1.0, 1.0), vec3f(0.37, 2.0, 1.0), vec3f(0.13, 2.0, 1.0),
    vec3f(0.0, 0.0, 0.0), vec3f(0.5, 0.0, 0.0), vec3f(0.5, 0.0, 1.0), vec3f(0.0, 0.0, 1.0),
    vec3f(0.5, 0.0, 0.0), vec3f(1.0, 0.0, 0.0), vec3f(1.0, 0.0, 1.0), vec3f(0.5, 0.0, 1.0),
    vec3f(0.0, 1.0, 0.0), vec3f(0.13, 2.0, 0.0), vec3f(0.13, 2.0, 1.0), vec3f(0.0, 1.0, 1.0),
    vec3f(0.13, 2.0, 0.0), vec3f(0.37, 2.0, 0.0), vec3f(0.37, 2.0, 1.0), vec3f(0.13, 2.0, 1.0),
    vec3f(0.37, 2.0, 0.0), vec3f(0.5, 1.0, 0.0), vec3f(0.5, 1.0, 1.0), vec3f(0.37, 2.0, 1.0),
    vec3f(0.5, 1.0, 0.0), vec3f(1.0, 1.0, 0.0), vec3f(1.0, 1.0, 1.0), vec3f(0.5, 1.0, 1.0));
fn gear(r0: u32, k: f32, v: vec3f, part: f32) -> Gear {
    var out: Gear;
    out.at = GONE;
    let g0 = b_kept[r0];
    let g1 = b_kept[r0 + 1u];
    let g2 = b_kept[r0 + 2u];
    let g3 = b_kept[r0 + 3u];
    let t = now();
    if t < g3.w + 0.5 { return out; }
    let o = g2.x;
    let ao = abs(o);
    var h = g0.y;
    if g3.x >= 0.0 { h = grown(g3.x, g3.y, g3.z); }
    var grow: f32;
    var y = g0.y;
    var th = g1.w;
    if ao < 0.5 {
        grow = ease((t - g3.w - 0.5) * 1.6);
        if g2.y == 0.0 {
            grow = 1.0;
            if h <= y { return out; }
            th = min(th, h - y);
        } else if g3.x > 0.0 { y = min(y, max(0.22, h) + 0.01 * y); }
    } else {
        grow = ease((h - y) / max(0.6, g0.w * 0.5));
        if g3.w == 26.1 { grow = ease((t - g3.y) / g3.z * 1.74 - 0.36); }
    }
    if grow <= 0.0 { return out; }
    let spin = g1.y + g1.z * t;
    let tip = g0.w + g2.y * 0.5;
    var c: vec2f;
    if part > 1.5 {
        c = v.xy * tip * grow;
        out.l = turn(v.xy * tip / g0.w, -spin);
    } else {
        var r = tip;
        if v.y < 0.5 { r = g0.w * g2.z; } else if v.y < 1.5 { r = g0.w - g2.y * 0.62; }
        let raw = (k + v.x) * TAU / g1.x;
        c = vec2f(cos(raw + spin), sin(raw + spin)) * r * grow;
        out.l = vec2f(cos(raw), sin(raw)) * r / g0.w;
    }
    let sg = select(1.0, -1.0, o < 0.0);
    let ax = v.z * th * sg;
    var p: vec3f;
    if ao < 0.5 { p = vec3f(c.x, ax, c.y); out.axle = vec3f(0.0, sg, 0.0); }
    else if ao < 1.5 { p = vec3f(c.x, c.y, ax); out.axle = vec3f(0.0, 0.0, sg); }
    else { p = vec3f(ax, c.y, c.x); out.axle = vec3f(sg, 0.0, 0.0); }
    out.p = vec3f(g0.x, y, g0.z) + p;
    out.g = vec4f(g2.w, g2.z, g2.y, g1.x);
    out.part = part;
    out.at = clip(out.p);
    return out;
}
@vertex fn vs_ring(@builtin(vertex_index) id: u32) -> Gear { return ring_part(id); }
fn ring_part(id: u32) -> Gear {
    let j = id % 36u;
    var tooth = TOOTH;
    return gear(base(1u) + id / 1008u * 4u, f32(id % 1008u / 36u), tooth[j], select(0.0, 1.0, j >= 12u));
}
@vertex fn vs_drum(@builtin(vertex_index) id: u32) -> Gear {
    let r0 = base(2u) + id / 72u * 4u;
    let q = (id % 72u) >> 2u;
    let ci = id & 3u;
    if q < 6u {
        let vx = select(3.0 - f32(ci), 0.0, ci == 0u);
        let vy = select(1.0, 0.0, ci == 0u);
        return gear(r0, f32(q * 2u), vec3f(vx, vy, 1.0), 0.0);
    }
    let c = corner(ci) * 0.5 + 0.5;
    var out = gear(r0, f32(q - 6u), vec3f(c.x, 1.0, c.y), 1.0);
    let g1 = b_kept[r0 + 1u];
    let mid = (f32(q - 6u) + 0.5) * TAU / g1.x + g1.y + g1.z * now();
    out.axle = vec3f(cos(mid), 0.0, sin(mid));
    return out;
}
@vertex fn vs_card_listed(@builtin(vertex_index) id: u32) -> Gear {
    return gear(base(3u) + listed(19u, id >> 2u) * 4u, 0.0, vec3f(corner(id & 3u), 1.0), 2.0);
}
@fragment fn fs_drum(v: Gear) -> @location(0) vec4f {
    let r = length(v.l);
    let f = max(fwidth(r), 1e-5);
    if v.p.y < -0.01 { discard; }
    let top = v.part < 0.5;
    let s = v.g.x;
    var c: vec3f;
    if s < 0.35 { c = steel(); } else if s < 0.6 { c = mix(steel(), white(), 0.5); } else if s < 0.85 { c = white() * 0.85; } else { c = blue(); }
    var shine = 0.95;
    if !top {
        var n = v.axle;
        if dot(n, eye() - v.p) < 0.0 { n = -n; }
        shine = (0.28 + 0.5 * saturate(dot(n, normalize(vec3f(0.75, 0.35, 0.5))))) * mix(0.6, 1.0, saturate(v.p.y / 3.0)) * (1.0 - 0.22 * step(0.93, fract(v.p.y * 1.1)));
    }
    var col = c * shine;
    if top {
        col = mix(col, col * 0.55, smoothstep(0.86, 0.86 + f * 2.0, r) * 0.8);
    }
    return solid(haze(col, v.p), v.at);
}
@fragment fn fs_card(v: Gear) -> @location(0) vec4f {
    let r = length(v.l);
    let f = max(fwidth(r), 1e-5);
    if v.p.y < -0.01 { discard; }
    let m = 2.0 / v.g.w;
    if r > 1.0 + 0.5 * m || r < v.g.y { discard; }
    let a = atan2(v.l.y, v.l.x) / TAU;
    let q = fract(a * v.g.w);
    let rim = 1.0 - 0.62 * m + 1.12 * m * saturate(min(q, 0.5 - q) / 0.13);
    if saturate((rim - r) / f + 0.5) * saturate((r - v.g.y) / f + 0.5) < 0.5 { discard; }
    if v.g.y < 0.5 && r > 0.3 && r < 0.72 {
        let big = v.g.w > 13.0;
        let spokes = select(5.0, 6.0, big);
        let b = abs(fract(a * spokes) - 0.5) / spokes * TAU * r;
        if big { if b < 0.5 * TAU / spokes * r - 0.075 { discard; } }
        else if length(vec2f(b, r - 0.52)) < 0.15 { discard; }
    }
    let s = v.g.x;
    var c: vec3f;
    if s < 0.43 { c = mix(steel(), white(), 0.48); } else if s < 0.53 { c = freight() * 0.88; } else if s < 0.81 { c = blue(); } else { c = steel() * 1.2; }
    var col = c * (lamp(v.axle) * 0.25 + 0.72);
    let dim = max(1.0 - smoothstep(f, f * 2.5, abs(r - 0.8)), step(r, 0.24) * step(0.2, 1.0 - v.g.y));
    col = mix(col, col * 0.55, dim * 0.8);
    return solid(haze(col, v.p), v.at);
}
@vertex fn vs_drum_fine(@builtin(vertex_index) id: u32) -> Gear { return drum_part(id); }
fn drum_part(id: u32) -> Gear {
    let r0 = base(2u) + id / 144u * 4u;
    let q = (id % 144u) >> 2u;
    let ci = id & 3u;
    if q < 12u {
        let vx = select((3.0 - f32(ci)) * 0.5, 0.0, ci == 0u);
        let vy = select(1.0, 0.0, ci == 0u);
        return gear(r0, f32(q), vec3f(vx, vy, 1.0), 0.0);
    }
    let c = corner(ci) * 0.5 + 0.5;
    return gear(r0, f32(q - 12u) * 0.5, vec3f(c.x * 0.5, 1.0, c.y), 1.0);
}
fn drum_look(v: Gear, ultra: bool) -> vec3f {
    let r = length(v.l);
    let f = max(fwidth(r), 1e-5);
    let top = v.part < 0.5;
    let s = v.g.x;
    var c: vec3f;
    if s < 0.35 { c = steel(); } else if s < 0.6 { c = mix(steel(), white(), 0.5); } else if s < 0.85 { c = white() * 0.85; } else { c = blue(); }
    var col = c * 0.96;
    var n = vec3f(0.0, 1.0, 0.0);
    if !top {
        n = normalize(vec3f(v.l.x, 0.0, v.l.y));
        if dot(n, eye() - v.p) < 0.0 { n = -n; }
        let light_dir = normalize(vec3f(0.75, 0.35, 0.5));
        let view = normalize(eye() - v.p);
        let half_v = normalize(view + light_dir);
        let diff = 0.28 + 0.54 * saturate(dot(n, light_dir));
        let spec = pow(saturate(dot(n, half_v)), 20.0) * 0.22;
        let band = 1.0 - 0.22 * smoothstep(0.91, 0.95, fract(v.p.y * 1.1));
        col = (c * diff + mix(white(), edge(), 0.5) * spec) * mix(0.56, 1.0, saturate(v.p.y / 3.2)) * band;
    } else {
        col = mix(col, col * 0.55, smoothstep(0.86, 0.86 + f * 2.0, r) * 0.8);
        col += edge() * 0.14 * line(abs(r - 0.84) - 0.025, f * 1.5);
    }
    if ultra {
        let round = vec2f(atan2(v.l.y, v.l.x) * 1.2, v.p.y);
        col = worn(col, select(round, v.l * 1.5, top), fract(-v.p.y * 0.3) * 3.0, 9.0, s, max(fwidth(v.p.y), f));
        col = shaded(col, n, sun(v.p, n)) + c * 0.6 * glimmer(v.p, n, vec4f(0.0));
    }
    return haze(col, v.p);
}
@fragment fn fs_drum_fine(v: Gear) -> @location(0) vec4f { return solid(drum_look(v, false), v.at); }
@fragment fn fs_drum_ultra(v: Gear) -> @location(0) vec4f { return vec4f(drum_look(v, true), 1.0); }
struct Card {
    @builtin(position) at: vec4f,
    @location(0) l: vec2f,
    @location(1) py: f32,
    @location(2) @interpolate(flat) g: vec4f,
    @location(3) @interpolate(flat) lit: f32,
    @location(4) gain: vec3f,
    @location(5) bias: vec3f,
    @location(6) p: vec3f,
    @location(7) @interpolate(flat) axle: vec3f,
}
@vertex fn vs_card_fine(@builtin(vertex_index) id: u32) -> Card {
    let g = gear(base(3u) + (id >> 2u) * 4u, 0.0, vec3f(corner(id & 3u), 1.0), 2.0);
    var out: Card;
    out.at = g.at;
    out.l = g.l;
    out.py = g.p.y;
    out.p = g.p;
    out.axle = g.axle;
    // Precompute tooth depth 2.0 / teeth into g.z so fs_card_fine avoids fdiv.
    out.g = vec4f(g.g.x, g.g.y, 2.0 / max(g.g.w, 1.0), g.g.w);
    out.lit = lamp(g.axle) * 0.25 + 0.72;
    out.bias = haze(vec3f(0.0), g.p);
    out.gain = haze(vec3f(1.0), g.p) - out.bias;
    return out;
}
fn card_look(v: Card, ultra: bool) -> vec4f {
    let r2 = dot(v.l, v.l);
    let r = sqrt(r2);
    let f = max(fwidth(r), 1e-5);
    if v.py < -0.01 { discard; }
    let m = v.g.z;
    if r > 1.0 + 0.5 * m + f || r < v.g.y - f { discard; }
    let inv_f = 1.0 / f;
    var cover = saturate((r - v.g.y) * inv_f + 0.5);
    let need_teeth = r > 1.0 - 0.62 * m - f;
    let need_spokes = v.g.y < 0.5 && r > 0.26 && r < 0.76;
    if need_teeth || need_spokes {
        let a = atan2(v.l.y, v.l.x) * (1.0 / TAU);
        if need_teeth {
            let q = fract(a * v.g.w);
            let rim = 1.0 - 0.62 * m + 1.12 * m * saturate(min(q, 0.5 - q) * (1.0 / 0.13));
            cover *= saturate((rim - r) * inv_f + 0.5);
        }
        if need_spokes {
            let big = v.g.w > 13.0;
            let spokes = select(5.0, 6.0, big);
            let inv_spokes = select(0.2, 1.0 / 6.0, big);
            let b = abs(fract(a * spokes) - 0.5) * (inv_spokes * TAU) * r;
            let cut = select(length(vec2f(b, r - 0.52)) - 0.15, b - (0.5 * TAU * inv_spokes * r - 0.075), big);
            let ring_cut = max(0.3 - r, r - 0.72);
            cover *= saturate(max(cut, ring_cut) * inv_f + 0.5);
        }
    }
    let cutoff = select(0.5, 0.02, b_scene[10].w > 0.5);
    if cover < cutoff { discard; }
    let s = v.g.x;
    var c: vec3f;
    if s < 0.43 { c = mix(steel(), white(), 0.48); } else if s < 0.53 { c = freight() * 0.88; } else if s < 0.81 { c = blue(); } else { c = steel() * 1.2; }
    // cos(2*theta - 0.7) directly from v.l without atan2/cos.
    let inv_r2 = 1.0 / max(r2, 1e-6);
    let sheen = 1.0 + 0.09 * (0.76484 * (v.l.x * v.l.x - v.l.y * v.l.y) + 1.28844 * v.l.x * v.l.y) * inv_r2;
    var col = c * v.lit * sheen;
    let dim = max(1.0 - smoothstep(f, f * 2.5, abs(r - 0.8)), step(r, 0.24) * step(0.2, 1.0 - v.g.y));
    col = mix(col, col * 0.55, dim * 0.8);
    col += edge() * 0.12 * saturate(0.5 - (abs(r - 0.82) - 0.015) * (inv_f * (2.0 / 3.0)));
    if ultra {
        let n = v.axle;
        let on = sun(v.p, n);
        let to_eye = normalize(eye() - v.p);
        // Turned on a lathe: it shines along its spokes.
        let along = normalize(cross(n, select(vec3f(v.l.x, v.l.y, 0.0), vec3f(0.0, v.l.y, v.l.x), abs(n.x) > 0.5) + 1e-4));
        let h = normalize(to_eye + SUN);
        let across = dot(along, h);
        let ridge = 0.84 + 0.32 * grain(vec2f(r * 46.0, s * 40.0));
        col = shaded(col * mix(1.0, ridge, 1.0 - smoothstep(0.01, 0.05, f)), n, on);
        col += mix(c, edge(), 0.5) * pow(saturate(1.0 - across * across), 24.0) * (0.10 + 0.34 * on) * select(0.0, 1.0, abs(n.y) < 0.5);
        // The bevel of its rim catches the light on one side.
        let bevel = saturate(1.0 - abs(r - (1.0 - 0.62 * m)) / 0.035);
        col += edge() * bevel * 0.22 * saturate(0.4 + (v.l.y + v.l.x * 0.5) / max(r, 0.01)) * (0.4 + 0.6 * on);
        col += c * 0.7 * glimmer(v.p, n, vec4f(0.0));
    }
    if art() { return solid(v.bias + v.gain * col, v.at); }
    return vec4f(v.bias + v.gain * col, cover);
}
@fragment fn fs_card_fine(v: Card) -> @location(0) vec4f { return card_look(v, false); }
@fragment fn fs_card_ultra(v: Card) -> @location(0) vec4f { return card_look(v, true); }
fn ring_look(v: Gear, ultra: bool) -> vec3f {
    let r = length(v.l);
    let f = max(fwidth(r), 1e-5);
    let slope = cross(dpdx(v.p), dpdy(v.p));
    if v.p.y < -0.01 { discard; }
    let top = v.part < 0.5;
    var n = v.axle;
    if !top {
        n = normalize(slope);
        if dot(n, eye() - v.p) < 0.0 { n = -n; }
    }
    let view = normalize(eye() - v.p);
    let half_v = normalize(view + normalize(vec3f(0.42, 0.78, 0.45)));
    let metal = mix(plate(), edge(), saturate(n.y * 0.6 + 0.32 + n.x * 0.3));
    var col = metal * 0.70 + edge() * pow(saturate(dot(n, half_v)), 18.0) * 0.20;
    if top {
        let a = atan2(v.l.y, v.l.x) / TAU;
        let z = abs(fract(a * 112.0) - 0.5);
        col = mix(blue() * 0.48, blue() * 1.42, saturate((v.p.y - 1.0) / 12.0));
        col += vec3f(0.54, 0.70, 1.0) * pow(saturate(0.5 + 0.5 * cos(a * 12.566 + now() * 0.43)), 6.0) * 0.46;
        col += edge() * pow(saturate(dot(n, half_v)), 14.0) * 0.14;
        col = mix(col, plate(), line(abs(r - 0.906) - 0.016, f));
        col = mix(col, metal * 0.76, line(abs(r - 0.77) - 0.011, f));
        col += edge() * line(abs(r - 0.79) - 0.004, f);
        col += white() * line(abs(r - 0.738) - 0.007, f) * 1.45;
        col += white() * line(abs(r - 0.906) - 0.005, f) * line(z - 0.24, max(f * 12.0, 0.02));
        let bolt = length(vec2f(abs(fract(a * 28.0 + 0.25) - 0.5) * 0.188, r - 0.841));
        col = mix(col, edge(), line(bolt - 0.014, f));
        col = mix(col, plate(), line(bolt - 0.011, f));
        col += white() * 0.65 * line(bolt - 0.006, f);
    }
    if ultra {
        // Its lamps shine whatever falls on it.
        let own = smoothstep(0.9, 1.5, max(col.g, col.b));
        let on = sun(v.p, n);
        let brushed = 0.86 + 0.28 * grain(vec2f(r * 90.0, atan2(v.l.y, v.l.x) * 3.0));
        col = mix(col * mix(1.0, brushed, 1.0 - smoothstep(0.004, 0.02, f)) * mix(0.62, 1.18, on), col, own);
        let s = pow(saturate(dot(n, half_v)), 60.0);
        col += edge() * s * 0.5 * on;
    }
    return haze(col, v.p);
}
@fragment fn fs_ring_fine(v: Gear) -> @location(0) vec4f { return solid(ring_look(v, false), v.at); }
@fragment fn fs_ring_ultra(v: Gear) -> @location(0) vec4f { return vec4f(ring_look(v, true), 1.0); }
@fragment fn fs_ring(v: Gear) -> @location(0) vec4f {
    let r = length(v.l);
    let f = max(fwidth(r), 1e-5);
    let slope = cross(dpdx(v.p), dpdy(v.p));
    if v.p.y < -0.01 { discard; }
    let top = v.part < 0.5;
    var n = v.axle;
    if !top {
        n = normalize(slope);
        if dot(n, eye() - v.p) < 0.0 { n = -n; }
    }
    // Blue enamel. Running lights, machined lips, a broken gauge and
    // countersunk bolts turn with the ring.
    let metal = mix(plate(), edge(), saturate(n.y * 0.6 + 0.32 + n.x * 0.3));
    var col = metal * 0.68;
    if top {
        let a = atan2(v.l.y, v.l.x) / TAU;
        let z = abs(fract(a * 112.0) - 0.5);
        col = mix(blue() * 0.47, blue() * 1.38, saturate((v.p.y - 1.0) / 12.0));
        col += vec3f(0.54, 0.70, 1.0) * pow(saturate(0.5 + 0.5 * cos(a * 12.566 + now() * 0.43)), 6.0) * 0.43;
        col = mix(col, plate(), line(abs(r - 0.906) - 0.016, f));
        col = mix(col, metal * 0.76, line(abs(r - 0.77) - 0.011, f));
        col += edge() * line(abs(r - 0.79) - 0.004, f);
        col += white() * line(abs(r - 0.738) - 0.007, f) * 1.45;
        col += white() * line(abs(r - 0.906) - 0.005, f) * step(z, 0.24);
        let bolt = length(vec2f(abs(fract(a * 28.0 + 0.25) - 0.5) * 0.188, r - 0.841));
        col = mix(col, edge(), line(bolt - 0.014, f));
        col = mix(col, plate(), line(bolt - 0.011, f));
        col += white() * 0.65 * line(bolt - 0.006, f);
    }
    return solid(haze(col, v.p), v.at);
}

// ------------------------------------------------------------ belts, wares, arms
struct Belt {
    @builtin(position) at: vec4f,
    @location(0) p: vec3f,
    @location(1) q: vec2f,
    @location(2) @interpolate(flat) n: vec3f,
    // Half its width, its speed, and what it carries on each side.
    @location(3) @interpolate(flat) a: vec4f,
    // Its wares are painted on it.
    @location(4) @interpolate(flat) far: f32,
}
fn belt(r: u32, id: u32, far: f32) -> Belt {
    var v: Belt;
    v.at = GONE;
    let l0 = b_kept[r];
    let l1 = b_kept[r + 1u];
    let l2 = b_kept[r + 2u];
    let u = saturate((now() - l1.z) / l1.w);
    if u <= 0.0 { return v; }
    let len = distance(l0.xy, l0.zw);
    let d = (l0.zw - l0.xy) / len;
    let n = vec2f(-d.y, d.x);
    let e = eye().xz - l0.xy;
    let c = near_face(id >> 2u, vec3f(dot(e, n), eye().y - l1.x, dot(e, d) - len * u * 0.5), id & 3u);
    let on = (c.at.z * 0.5 + 0.5) * len * u;
    let q = l0.xy + d * on + n * c.at.x * l1.y;
    v.p = vec3f(q.x, l1.x - select(0.14, 0.0, c.at.y > 0.0), q.y);
    v.q = vec2f(c.at.x * l1.y, on);
    v.a = vec4f(l1.y, l2.x, l2.zw);
    v.far = far;
    if c.n.y != 0.0 { v.n = c.n; } else if c.n.x != 0.0 { v.n = vec3f(n.x, 0.0, n.y) * c.n.x; } else { v.n = vec3f(d.x, 0.0, d.y) * c.n.z; }
    v.at = snap(clip(v.p));
    return v;
}
@vertex fn vs_belt(@builtin(vertex_index) id: u32) -> Belt { return belt(base(4u) + id / 12u * 3u, id % 12u, 0.0); }
@vertex fn vs_belt_far(@builtin(vertex_index) id: u32) -> Belt { return belt(base(4u) + id / 12u * 3u, id % 12u, 1.0); }
@vertex fn vs_belt_flat(@builtin(vertex_index) id: u32) -> Belt { return belt(base(4u) + (id >> 2u) * 3u, id & 3u, 1.0); }
struct BeltFlat {
    @builtin(position) at: vec4f,
    @location(0) q: vec2f,
    @location(1) @interpolate(flat) a: vec4f,
    @location(2) gain: vec3f,
    @location(3) bias: vec3f,
    @location(4) p: vec3f,
}
// Distant flat belts for Ultra: interpolates haze per vertex to avoid
// per-fragment haze over the full-screen overhead pullback.
@vertex fn vs_belt_flat_fine(@builtin(vertex_index) id: u32) -> BeltFlat {
    let b = belt(base(4u) + (id >> 2u) * 3u, id & 3u, 1.0);
    var v: BeltFlat;
    v.at = b.at;
    v.q = b.q;
    v.a = b.a;
    v.p = b.p;
    v.bias = haze(vec3f(0.0), b.p);
    v.gain = haze(vec3f(1.0), b.p) - v.bias;
    return v;
}
fn belt_flat_look(v: BeltFlat, ultra: bool) -> vec3f {
    let t = now();
    let f = max(fwidth(v.q.y), 1e-5);
    let half = v.a.x;
    let speed = v.a.y;
    let ax = abs(v.q.x);
    var c: vec3f;
    if ax > half - 0.055 {
        c = mix(steel(), white(), 0.07);
    } else {
        c = mix(ground(), plate(), 0.35);
        if f < 0.35 {
            let k = fract((v.q.y + ax * 1.1 - t * speed) / 0.8);
            let a = smoothstep(0.0, f * 1.5, k) * (1.0 - smoothstep(0.2, 0.2 + f * 1.5, k));
            c = mix(c, white(), mix(0.09, a * 0.26, 1.0 - smoothstep(0.1, 0.35, f)));
        } else {
            c = mix(c, white(), 0.09);
        }
        if abs(ax - half * 0.44) <= 0.17 {
            let lane = select(1.0, -1.0, v.q.x < 0.0);
            var w = 0.0;
            if v.a.z * lane > 0.0 { w = abs(v.a.z); } else if v.a.w * lane > 0.0 { w = abs(v.a.w); }
            let it = v.q.y - t * speed;
            if w > 0.5 && hash(vec2f(floor(it / 0.8), w * 7.0)) < 0.8 {
                c = mix(c, mix(ware(w - 1.0), c, 0.35), mix(step(fract(it / 0.8), 0.45), 0.45, smoothstep(0.3, 0.8, f)));
            }
        }
    }
    if t < 26.5 {
        let k = step(fmod(floor((v.q.y - min(t, 24.4) * speed) / f), max(4.0, round(0.86 / f))), max(1.0, round(0.28 / f)));
        c = mix(mix(plate(), mix(steel(), white(), k), 0.85), c, smoothstep(26.0, 26.5, t));
    }
    if ultra { c = shaded(c, vec3f(0.0, 1.0, 0.0), sun(v.p, vec3f(0.0, 1.0, 0.0))); }
    return v.bias + v.gain * c;
}
@fragment fn fs_belt_flat_fine(v: BeltFlat) -> @location(0) vec4f { return solid(belt_flat_look(v, false), v.at); }
@fragment fn fs_belt_flat_ultra(v: BeltFlat) -> @location(0) vec4f { return vec4f(belt_flat_look(v, true), 1.0); }
fn belt_look(v: Belt, ultra: bool) -> vec3f {
    let t = now();
    let f = max(fwidth(v.q.y), 1e-5);
    let half = v.a.x;
    let speed = v.a.y;
    var c = mix(plate(), steel(), 0.6) * lamp(v.n);
    if v.n.y > 0.5 && t > 26.0 {
        let ax = abs(v.q.x);
        if ax > half - 0.055 { c = mix(steel(), white(), 0.07); }
        else {
            c = mix(ground(), plate(), 0.35);
            let k = fract((v.q.y + ax * 1.1 - t * speed) / 0.8);
            let a = smoothstep(0.0, f * 1.5, k) * (1.0 - smoothstep(0.2, 0.2 + f * 1.5, k));
            c = mix(c, white(), mix(0.09, a * 0.26, 1.0 - smoothstep(0.1, 0.35, f)));
            let it = v.q.y - t * speed;
            let lane = select(1.0, -1.0, v.q.x < 0.0);
            var w = 0.0;
            if v.a.z * lane > 0.0 { w = abs(v.a.z); } else if v.a.w * lane > 0.0 { w = abs(v.a.w); }
            if v.far > 0.5 && w > 0.5 && hash(vec2f(floor(it / 0.8), w * 7.0)) < 0.8 {
                c = mix(c, mix(ware(w - 1.0), c, 0.35), mix(step(fract(it / 0.8), 0.45), 0.45, smoothstep(0.3, 0.8, f)) * step(abs(ax - half * 0.44), 0.17));
            }
        }
    }
    if t < 26.5 {
        let k = step(fmod(floor((v.q.y - min(t, 24.4) * speed) / f), max(4.0, round(0.86 / f))), max(1.0, round(0.28 / f)));
        c = mix(mix(plate(), mix(steel(), white(), k), 0.85), c, smoothstep(26.0, 26.5, t));
    }
    if ultra {
        let near_by = 1.0 - smoothstep(0.01, 0.05, f);
        if near_by > 0.0 { c *= mix(1.0, 0.70 + 0.6 * grain(vec2f(v.q.x * 24.0, (v.q.y - t * speed * step(abs(v.q.x), half - 0.055)) * 24.0)), near_by); }
        c = shaded(c, v.n, sun(v.p, v.n)) + (c * 0.7 + 0.02) * glimmer(v.p, v.n, vec4f(0.0));
    }
    return haze(c, v.p);
}
@fragment fn fs_belt(v: Belt) -> @location(0) vec4f { return solid(belt_look(v, false), v.at); }
@fragment fn fs_belt_ultra(v: Belt) -> @location(0) vec4f { return vec4f(belt_look(v, true), 1.0); }
// Flat plan belts have no 3D lighting, no lanes, and fixed 93% ground haze.
@fragment fn fs_plan_belt(v: Belt) -> @location(0) vec4f {
    let f = max(fwidth(v.q.y), 1e-5);
    let k = step(fmod(floor((v.q.y - min(now(), 24.4) * v.a.y) / f), max(4.0, round(0.86 / f))), max(1.0, round(0.28 / f)));
    let c = mix(plate(), mix(steel(), white(), k), 0.85);
    return vec4f(mix(c, ground(), 0.93), 1.0);
}

struct Thing { @builtin(position) at: vec4f, @location(0) p: vec3f, @location(1) @interpolate(flat) c: vec3f }
@vertex fn vs_ware(@builtin(vertex_index) id: u32) -> Thing { return ware_(id, false); }
fn ware_(id: u32, casts: bool) -> Thing {
    var v: Thing;
    v.at = GONE;
    // Its belt, how far along it, its side and what it is.
    let it = b_kept[base(5u) + id / 12u];
    let r = base(4u) + u32(it.x) * 3u;
    let l0 = b_kept[r];
    let l1 = b_kept[r + 1u];
    let speed = b_kept[r + 2u].x;
    let size = 0.75 + l1.y * 0.9;
    let len = distance(l0.xy, l0.zw);
    let d = (l0.zw - l0.xy) / len;
    let n = vec2f(-d.y, d.x);
    let on = fract((it.y + now() * speed) / len) * len;
    let at = l0.xy + d * on + n * it.z * l1.y * 0.44;
    let w = depth(vec3f(at.x, l1.x, at.y));
    if now() < l1.z + 0.3 || on > len * saturate((now() - l1.z) / l1.w) || w < near() || focal() / w * px().y * 0.12 * size < 0.45 { return v; }
    var h = vec3f(0.09, 0.08, 0.18);
    if it.w < 0.5 { h = vec3f(0.15, 0.05, 0.19); } else if it.w < 1.5 { h = vec3f(0.1); } else if it.w < 2.5 { h = vec3f(0.14, 0.04, 0.14); }
    h *= size;
    let from_ = select(eye(), vec3f(at.x, l1.x, at.y) - SUN * 1e4, casts);
    let e = from_.xz - at;
    let c = near_face((id % 12u) >> 2u, vec3f(dot(e, n), (from_.y - l1.x - h.y) / h.y, dot(e, d)), id & 3u);
    let l = c.at * h;
    let q = at + d * l.z + n * l.x;
    v.p = vec3f(q.x, l1.x + h.y + l.y, q.y);
    v.c = ware(it.w) * select(0.6, 1.0, c.n.y > 0.5);
    v.at = clip(v.p);
    return v;
}
@fragment fn fs_thing(v: Thing) -> @location(0) vec4f { return solid(haze(v.c, v.p), v.at); }
@fragment fn fs_thing_ultra(v: Thing) -> @location(0) vec4f {
    let slope = cross(dpdx(v.p), dpdy(v.p));
    let to_eye = normalize(eye() - v.p);
    var n = slope * inverseSqrt(max(dot(slope, slope), 1e-20));
    if dot(n, to_eye) < 0.0 { n = -n; }
    let on = sun(v.p, n);
    var c = shaded(v.c, n, on) + v.c * 0.7 * glimmer(v.p, n, vec4f(0.0));
    c += edge() * 0.35 * on * pow(saturate(dot(n, normalize(to_eye + SUN))), 24.0);
    return vec4f(haze(c, v.p), 1.0);
}

@vertex fn vs_arm(@builtin(vertex_index) id: u32) -> Thing { return arm(id, false); }
fn arm(id: u32, casts: bool) -> Thing {
    var v: Thing;
    v.at = GONE;
    let r = base(6u) + id / 60u * 2u;
    let r0 = b_kept[r];
    let r1 = b_kept[r + 1u];
    let j = id % 60u;
    let part = j / 12u;
    let k = ease((now() - r1.x) * 2.0);
    let w = depth(vec3f(r0.x, 0.2, r0.y));
    if k <= 0.0 || w < near() || focal() / w * px().y * r0.z < 2.0 { return v; }
    let beat = fract(now() * r1.y + r1.z);
    var out = 1.0;
    if beat >= 0.1 && beat < 0.4 { out = 1.0 - ease((beat - 0.1) / 0.3); }
    else if beat >= 0.4 && beat < 0.55 { out = 0.0; }
    else if beat >= 0.55 && beat < 0.85 { out = ease((beat - 0.55) / 0.3); }
    let a = r0.w + 3.14159 * (1.0 - out);
    let far = r0.z;
    let m = clamp(far / 0.7, 0.8, 1.7);
    var q: vec3f;
    var h: vec3f;
    var paint = mix(steel(), white(), 0.4);
    var d = vec2f(cos(a), sin(a));
    switch part {
        case 0u: { q = vec3f(0.0, 0.12, 0.0); h = vec3f(0.15, 0.12, 0.15) * m; d = vec2f(1.0, 0.0); paint = plate() * 1.5; }
        case 1u: { q = vec3f(0.0, 0.42, 0.0) * m; h = vec3f(0.08, 0.22, 0.08) * m; }
        case 2u: { q = vec3f(far * 0.44, 0.62 * m, 0.0); h = vec3f(far * 0.54, 0.045 * m, 0.055 * m); paint = white(); }
        case 3u: { q = vec3f(far, 0.46 * m, 0.0); h = vec3f(0.05, 0.17 * m, 0.09 * m); }
        default: {
            if beat <= 0.06 || beat >= 0.46 { return v; }
            q = vec3f(far, 0.26 * m, 0.0);
            h = vec3f(0.11) * m;
            paint = ware(r1.w);
        }
    }
    let e = select(eye() - vec3f(r0.x, 0.2, r0.y), SUN * -1e4, casts);
    let c = near_face((j % 12u) >> 2u, (vec3f(dot(e.xz, d), e.y, dot(e.xz, vec2f(-d.y, d.x))) / k - q) / h, j & 3u);
    let l = (q + c.at * h) * k;
    v.p = vec3f(r0.x + d.x * l.x - d.y * l.z, 0.2 + l.y, r0.y + d.y * l.x + d.x * l.z);
    v.c = paint * select(select(0.52, 0.7, c.n.x > 0.5), 1.0, c.n.y > 0.5);
    v.at = clip(v.p);
    return v;
}

// ------------------------------------------------------------ agents
struct Agent { g0: vec4f, g1: vec4f, g2: vec4f, g3: vec4f }
fn agent(r: u32) -> Agent { return Agent(b_kept[r], b_kept[r + 1u], b_kept[r + 2u], b_kept[r + 3u]); }
fn trip(a: Agent, t: f32) -> f32 { return abs(fract(t * a.g1.y * 0.5 / distance(a.g0.xy, a.g0.zw) + a.g2.w) * 2.0 - 1.0); }
fn flight(a: Agent, t: f32) -> f32 { return fract(t * 0.9 / (4.0 + distance(a.g0.xy, a.g0.zw) * 0.5) + a.g2.w) * 2.0; }
// Row and all, for the ones each draw is of.
fn local_(i: u32) -> Agent { return agent(base(7u) + i * 4u); }
fn traveller(i: u32) -> Agent { return agent(base(8u) + i * 4u); }
fn near_one(i: u32) -> Agent { return traveller(u32(b_scene[base(16u) + i / 4u][i % 4u])); }
fn glow_one(i: u32) -> Agent { return traveller(u32(b_scene[base(17u) + i / 4u][i % 4u])); }
fn place(a: Agent, t: f32) -> vec3f {
    let g0 = a.g0;
    let g1 = a.g1;
    let g2 = a.g2;
    if g2.x > 2.5 {
        var u = flight(a, t);
        if u > 1.0 { u = 2.0 - u; }
        u = ease(u);
        return vec3f(mix(g0.x, g0.z, u), mix(g1.y, g2.y, u) + g2.z * 4.0 * u * (1.0 - u), mix(g0.y, g0.w, u));
    }
    if g2.x > 1.5 { let q = mix(g0.xy, g0.zw, ease(trip(a, t))); return vec3f(q.x, 0.06, q.y); }
    if g2.x > 0.5 { let q = mix(g0.xy, g0.zw, fract((g2.y + t * g1.y) / distance(g0.xy, g0.zw))); return vec3f(q.x, 0.0, q.y); }
    // Goes to its plot, builds it, then goes round the machine or stays on it.
    let lasts = min(g1.z, g1.y + 0.65) - g1.y;
    let c = g0.zw + vec2f(-0.7 * g2.y, 0.8 * g2.z);
    if t < g1.y { let q = mix(g0.xy, g0.zw, ease((t - g1.x) / (g1.y - g1.x))); return vec3f(q.x, 0.22, q.y); }
    let w = saturate((t - g1.y) / lasts);
    var q = c + vec2f(cos(w * 9.42478) * 0.7 * g2.y, (w * 2.0 - 1.0) * 0.8 * g2.z);
    var y = 0.22;
    if t > g1.y + lasts {
        let r = ease((t - g1.y - lasts) / 1.5);
        if min(g2.y, g2.z) > 0.9 {
            let k = fract(t * 0.8 / (g2.y + g2.z) * 0.25 + g2.w) * 4.0;
            var side = vec2f(-1.0, 1.0);
            var to = vec2f(-1.0, -1.0);
            if k < 1.0 { side = vec2f(-1.0, -1.0); to = vec2f(1.0, -1.0); }
            else if k < 2.0 { side = vec2f(1.0, -1.0); to = vec2f(1.0, 1.0); }
            else if k < 3.0 { side = vec2f(1.0, 1.0); to = vec2f(-1.0, 1.0); }
            q = mix(q, c + mix(side, to, ease(fract(k))) * g2.yz * 0.93, r);
        } else {
            let an = t * (0.5 + g2.w) + g2.w * 40.0;
            q = mix(q, c + vec2f(cos(an), sin(an)) * g2.yz * 0.3, r);
            y = max(y, grown(a.g3.x, a.g3.y, a.g3.z));
        }
    }
    return vec3f(q.x, y, q.y);
}
fn alive(a: Agent) -> f32 {
    let t = now();
    if t < a.g1.x || t >= a.g1.z { return 0.0; }
    if a.g2.x > 0.5 { return ease((t - a.g1.x) * 2.0) * select(1.0, 1.0 - ease(t - a.g1.z + 1.2), a.g1.z < 500.0); }
    return 1.0;
}
struct Walker {
    @builtin(position) at: vec4f,
    @location(0) p: vec3f,
    @location(1) l: vec3f,
    @location(2) @interpolate(flat) n: vec3f,
    // Part, seed, whether it is the giant.
    @location(3) @interpolate(flat) a: vec3f,
}
fn walker(a: Agent, j: u32) -> Walker { return walker_from(a, j, false); }
// `casts`: the faces away from the key light, for its shadow.
fn walker_from(a: Agent, j: u32, casts: bool) -> Walker {
    var v: Walker;
    v.at = GONE;
    let part = j / 12u;
    let t = now();
    let size = alive(a) * a.g1.w;
    let p = place(a, t);
    // Along an avenue it is always the same way (and at its end the next
    // step is back at its start).
    let avenue = a.g2.x > 0.5 && a.g2.x < 1.5;
    var n = p;
    if !avenue { n = place(a, t + 0.04); }
    var d = select(n.xz - p.xz, a.g0.zw - a.g0.xy, avenue);
    if length(d) > 1e-5 { d = normalize(d); } else { d = vec2f(0.0, 1.0); }
    let w = depth(p);
    let flies = a.g2.x > 2.5;
    let carries = part == 4u;
    var empty = t > a.g1.y && (a.g1.z < 500.0 || a.g2.w < 0.5);
    if flies { empty = flight(a, t) > 1.0; }
    else if a.g2.x > 1.5 { empty = all(n == p) || trip(a, t + 0.04) < trip(a, t); }
    else if a.g2.x > 0.5 { empty = a.g2.w < 0.4; }
    if size <= 0.0 || w < near() || size * focal() / w * px().y * 0.5 < body() || (carries && empty) { return v; }
    let step_ = select(sin(t * 10.0 * sqrt(0.42 / a.g1.w) + a.g2.w * 6.3) * 0.16, 0.0, flies);
    var c: vec3f;
    var h: vec3f;
    if part == 0u { c = vec3f(0.0, 0.56, 0.0); h = vec3f(0.4, 0.28, 0.36); }
    else if part == 1u { c = vec3f(0.0, 1.03, 0.1); h = vec3f(0.27, 0.19, 0.23); }
    else if part < 4u {
        let s = select(1.0, -1.0, part == 2u);
        if flies { c = vec3f(s * 0.62, 0.86, 0.0); h = vec3f(0.3, 0.03, 0.3); } else { c = vec3f(s * 0.2, 0.14, -s * step_); h = vec3f(0.11, 0.14, 0.13); }
    } else { c = select(vec3f(0.0, 0.68, 0.72), vec3f(0.0, 0.02, 0.0), flies); h = vec3f(0.3); }
    if part < 2u || carries { c.y += abs(step_) * 0.25; }
    let e = select(eye() - p, SUN * -1e4, casts);
    let f = near_face((j % 12u) >> 2u, (vec3f(dot(e.xz, vec2f(d.y, -d.x)), e.y, dot(e.xz, d)) / size - c) / h, j & 3u);
    let l = (c + f.at * h) * size;
    v.p = vec3f(p.x + d.y * l.x + d.x * l.z, p.y + l.y, p.z - d.x * l.x + d.y * l.z);
    v.l = f.at;
    v.n = f.n;
    v.a = vec3f(f32(part), a.g2.w, step(4.0, a.g1.w));
    v.at = clip(v.p);
    return v;
}
@vertex fn vs_local(@builtin(vertex_index) id: u32) -> Walker { return walker(local_(id / 60u), id % 60u); }
@vertex fn vs_traveller(@builtin(vertex_index) id: u32) -> Walker { return walker(near_one(id / 60u), id % 60u); }
fn agent_look(v: Walker, ultra: bool) -> vec3f {
    let part = v.a.x;
    var shine = select(0.78, 0.94, v.n.z > 0.5);
    if v.n.y > 0.5 { shine = 1.0; } else if abs(v.n.x) > 0.5 { shine = 0.72; }
    var c = YEL;
    var eye_ = false;
    if part > 0.5 && part < 1.5 {
        c = INK * 1.6;
        var e = vec2f(abs(v.l.x) - 0.45, v.l.y * 0.8);
        if v.n.y > 0.5 { e.y = (v.l.z - 0.35) * 0.8; }
        if (v.n.y > 0.5 || v.n.z > 0.5) && max(abs(e.x), abs(e.y)) < 0.24 { c = vec3f(1.0); shine = 1.0; eye_ = true; }
    } else if part > 3.5 { c = ware(floor(fract(v.a.y * 13.0) * 3.0)); }
    else if part > 1.5 { c = YEL * 0.55; }
    if ultra {
        // Enamel: rounded at the edges, darker towards the feet, and a visor
        // that mirrors the sky.
        let to_eye = normalize(eye() - v.p);
        let l = abs(v.l);
        let bend = smoothstep(0.86, 1.0, max(max(min(l.x, l.y), min(l.y, l.z)), min(l.z, l.x)));
        if !eye_ {
            let on = sun(v.p, v.n);
            let visor = part > 0.5 && part < 1.5;
            if visor { c += vec3f(0.10, 0.17, 0.27) * pow(saturate(v.l.y * 0.5 + 0.5), 2.0) * step(v.n.y, 0.5); }
            c *= mix(select(1.0, 0.62, dot(v.n, SUN) > 0.0), 1.22, on) * mix(0.72, 1.0, saturate(v.l.y * 0.5 + 0.8));
            c = c + c * 0.55 * glimmer(v.p, v.n, vec4f(0.0));
            c += mix(c, edge(), 0.4) * bend * 0.45;
            c += edge() * pow(saturate(dot(v.n, normalize(to_eye + SUN))), 30.0) * 0.5 * on;
        }
    }
    return mix(c * shine, haze(c * shine, v.p), mix(0.38, 0.05, v.a.z) + 0.62 * haziness(v.p));
}
@fragment fn fs_agent(v: Walker) -> @location(0) vec4f { return solid(agent_look(v, false), v.at); }
@fragment fn fs_agent_ultra(v: Walker) -> @location(0) vec4f { return vec4f(agent_look(v, true), 1.0); }
struct Shade { @builtin(position) at: vec4f, @location(0) q: vec2f, @location(1) a: f32 }
@vertex fn vs_shadow(@builtin(vertex_index) id: u32) -> Shade {
    var v: Shade;
    v.at = GONE;
    let a = near_one(id >> 2u);
    if a.g2.x > 1.5 { return v; }
    v.q = corner(id & 3u);
    let p = place(a, now()).xz + (v.q * vec2f(0.89, 0.67) + vec2f(0.19, 0.05)) * a.g1.w;
    v.a = 0.69 * alive(a);
    v.at = clip(vec3f(p.x, 0.023, p.y));
    return v;
}
@fragment fn fs_shadow(v: Shade) -> @location(0) vec4f {
    return veil(vec3f(0.01, 0.02, 0.04), v.a * (1.0 - smoothstep(0.25, 1.0, dot(v.q, v.q))), v.at);
}
struct Dot { @builtin(position) at: vec4f, @location(0) q: vec2f, @location(1) @interpolate(flat) g: f32, @location(2) @interpolate(flat) small: f32 }
fn dot_of(a: Agent, id: u32) -> Dot {
    var v: Dot;
    v.at = GONE;
    let t = now();
    v.q = corner(id);
    let k = alive(a) * a.g1.w;
    if k <= 0.0 { return v; }
    let p = place(a, select(t - 1.6 * (1.0 - smoothstep(26.0, 30.0, t)), min(t, 24.4), t < 26.0));
    let q = clip(p + vec3f(0.0, 0.6 * k, 0.0));
    if q.w < near() { return v; }
    let size = k * focal() / q.w * px().y * 0.5;
    if size >= body() && deep() > 0.5 && size > body() * 2.2 { return v; }
    v.small = step(size, body());
    if v.small > 0.5 { v.at = sprite(q, v.q, max(select(1.6, 1.0, art()), size * mix(1.3, 0.86, smoothstep(26.0, 28.0, t)))); }
    else { v.at = sprite(q, v.q, min(size * 3.2, 80.0)); }
    v.at = snap(v.at);
    v.g = (1.0 - haziness(p)) * (1.0 - mono()) * select(0.145, 0.82, v.small > 0.5);
    v.g *= 1.0 - 0.88 * smoothstep(24.48, 25.4, t) * (1.0 - smoothstep(26.0, 27.0, t));
    v.g *= smoothstep(21.32, 23.48, t);
    return v;
}
@vertex fn vs_glow(@builtin(vertex_index) id: u32) -> Dot { return dot_of(glow_one(id >> 2u), id & 3u); }
@vertex fn vs_glow_local(@builtin(vertex_index) id: u32) -> Dot { return dot_of(local_(id >> 2u), id & 3u); }
@fragment fn fs_glow(v: Dot) -> @location(0) vec4f {
    let a = max(0.0, 1.0 - length(v.q));
    let c = YEL * select(a * a, 1.0, v.small > 0.5) * v.g;
    if !art() { return vec4f(c, 1.0); }
    if v.small < 0.5 { return light(c, v.at); }
    if v.g < 0.05 { discard; }
    var k = 1.0;
    if v.g < 0.18 { k = 0.12; } else if v.g < 0.3 { k = 0.25; } else if v.g < 0.55 { k = 0.55; }
    return vec4f(YEL * k, 1.0);
}

// ------------------------------------------------------------ the courier
struct Part { @builtin(position) at: vec4f, @location(0) n: vec3f, @location(1) l: vec3f, @location(2) @interpolate(flat) paint: f32 }
@vertex fn vs_courier(@builtin(vertex_index) id: u32) -> Part {
    var v: Part;
    let r = base(14u) + id / 24u * 2u;
    let c0 = b_scene[r];
    let c1 = b_scene[r + 1u];
    let c = any_face((id % 24u) >> 2u, id & 3u);
    let t = now();
    let half = vec3f(c0.w, c1.xy);
    var p = c0.xyz + c.at * half;
    v.paint = c1.z;
    if v.paint == 3.0 {
        p.y = c0.y + c.at.y * half.y * (0.15 + 0.85 * smoothstep(0.0, 0.066, abs(t - 40.94)));
        p.x += 0.038 * sin((t - 40.0) * 2.2);
    }
    let hinge = c1.w * (0.41 + 0.29 * sin(t * 8.0) + 0.28 * sin(t * 3.0));
    let pivot = vec2f(0.48 * c1.w, -0.10);
    let roll = pose().w;
    let q = turn(pivot + turn(p.xy - pivot, hinge), roll);
    let m = turn(turn(c.n.xy, hinge), roll);
    v.n = vec3f(m, c.n.z);
    let nz = turn(v.n.xz, roll * 0.73);
    v.n = vec3f(nz.x, v.n.y, nz.y);
    let xz = faced(turn(vec2f(q.x, p.z), roll * 0.73));
    v.l = c.at;
    v.at = clip(pose().xyz + vec3f(xz.x, q.y, xz.y));
    return v;
}
@fragment fn fs_courier(v: Part) -> @location(0) vec4f {
    var c = mix(INK, steel(), 0.28);
    if v.paint < 0.5 { c = YEL; } else if v.paint < 1.5 { c = INK; }
    let l = abs(v.l);
    c *= 0.63 + 0.44 * dot(v.n, vec3f(-0.37, 0.66, 0.56)) + 0.066 * v.l.y;
    c += vec3f(0.21, 0.36, 0.57) * pow(max(v.n.y, 0.0), 2.0);
    c += edge() * 0.46 * smoothstep(0.956, 1.0, max(max(min(l.x, l.y), min(l.y, l.z)), min(l.z, l.x)));
    if v.paint == 1.0 { c = INK * (1.0 + 0.48 * v.l.y); }
    if v.paint > 2.5 { c = select(edge(), vec3f(1.0), v.paint < 3.5); }
    return solid(c, v.at);
}
@fragment fn fs_courier_fine(v: Part) -> @location(0) vec4f {
    var c = mix(INK, steel(), 0.28);
    if v.paint < 0.5 { c = YEL; } else if v.paint < 1.5 { c = INK; }
    let l = abs(v.l);
    let n = normalize(v.n);
    c *= 0.63 + 0.44 * dot(n, vec3f(-0.37, 0.66, 0.56)) + 0.066 * v.l.y;
    c += vec3f(0.24, 0.39, 0.60) * pow(max(n.y, 0.0), 2.0);
    c += edge() * 0.48 * smoothstep(0.950, 0.995, max(max(min(l.x, l.y), min(l.y, l.z)), min(l.z, l.x)));
    if v.paint == 1.0 { c = INK * (1.0 + 0.52 * v.l.y) + vec3f(0.10, 0.16, 0.26) * pow(saturate(v.l.y * 0.5 + 0.5), 3.0); }
    if v.paint > 2.5 { c = select(edge(), vec3f(1.0), v.paint < 3.5); }
    return solid(c, v.at);
}

// ------------------------------------------------------------ light in the air
struct Halo { @builtin(position) at: vec4f, @location(0) q: vec2f, @location(1) @interpolate(flat) energy: f32, @location(2) @interpolate(flat) small: f32 }
// In the plane of each ring, then under the courier's two engines.
@vertex fn vs_aura(@builtin(vertex_index) id: u32) -> Halo {
    var v: Halo;
    v.at = GONE;
    let i = id >> 2u;
    let t = now();
    v.q = corner(id & 3u);
    v.energy = smoothstep(27.9, 30.7, t) * (1.0 - smoothstep(50.0, 52.2, t));
    var p: vec3f;
    if i < 4u {
        let g = ring(i);
        if g.w == 0.0 { return v; }
        p = vec3f(g.x, g.y, g.z + 0.88 * back());
        if level() { p = vec3f(g.x, g.y + 1.2, g.z); }
        v.energy *= (1.0 - 0.95 * unlit(p.xz)) * (1.0 - haziness(p)) * select(smoothstep(0.72, 1.0, (t - 26.8 - abs(g.z) * 0.018) / 3.4 * 1.74 - 0.36), smoothstep(31.5, 33.5, t), level());
        let q = v.q * g.w * 1.163;
        if level() { p += vec3f(q.x, 0.0, q.y); } else { p += vec3f(q, 0.0); }
    } else {
        v.small = 1.0;
        let s = select(1.0, -1.0, i == 4u);
        let a = pose().w;
        let xz = faced(vec2f(0.3 * s * cos(a) + 0.64 * sin(a), 0.20));
        p = pose().xyz + vec3f(xz.x, 0.3 * s * sin(a) - 0.64 * cos(a), xz.y) + vec3f(v.q * vec2f(0.42, 0.59), 0.0);
    }
    v.at = clip(p);
    return v;
}
@fragment fn fs_aura(v: Halo) -> @location(0) vec4f {
    let d = length(v.q);
    var k = 0.42 * exp(-abs(d - 0.635) * 23.0);
    if v.small > 0.5 { k = 1.1 * pow(max(0.0, 1.0 - d), 3.0); }
    return light(mix(blue(), edge(), v.small * 0.37) * v.energy * k, v.at);
}
// Smooth Ultra ring aura restores 0.0.1's soft interior portal glow.
@fragment fn fs_aura_fine(v: Halo) -> @location(0) vec4f {
    let d = length(v.q);
    var k = (1.0 - smoothstep(0.63, 1.0, d)) * 0.055 + 0.42 * exp(-abs(d - 0.635) * 23.0);
    if v.small > 0.5 { k = 1.15 * pow(max(0.0, 1.0 - d), 3.0); }
    return light(mix(blue(), edge(), v.small * 0.37) * v.energy * k, v.at);
}
struct Spark { @builtin(position) at: vec4f, @location(0) @interpolate(flat) c: vec3f, @location(1) q: vec2f }
// Hot chips thrown off where a small gear engages a great ring.
@vertex fn vs_chips(@builtin(vertex_index) id: u32) -> Spark {
    var v: Spark;
    v.at = GONE;
    let n = id >> 2u;
    let j = f32(n % 60u);
    let i = f32(n / 60u);
    let g = ring(n / 60u);
    if g.w == 0.0 || level() { return v; }
    let t = now();
    let c = corner(id & 3u);
    let seed = hash(vec2f(j, 3.0 + i));
    let life = fract(t * 1.25 + j / 60.0);
    let tooth = vec2f(cos(0.42), sin(0.42));
    let way = vec2f(-tooth.y, tooth.x) * select(-1.0, 1.0, n / 60u % 2u == 1u);
    let kick = (0.56 + 0.44 * sin((t - life * 0.8) * 8.5 + i * 2.0)) * (1.0 + seed);
    let xy = g.xy + g.w * tooth + life * (way * 3.5 * kick + tooth * (seed - 0.5) * 4.0);
    let p = vec3f(xy.x, xy.y - life * life * 5.0, g.z + back() * (0.88 + life * (2.0 + seed * 2.0)));
    let d = normalize(way * 3.5 * kick - vec2f(-0.01, life * 10.0));
    let q = clip(p);
    v.c = vec3f(0.69, 0.86, 1.0) * (1.0 - life) * (1.0 - 0.95 * unlit(p.xz)) * (1.0 - haziness(p)) * kick * smoothstep(30.0, 32.0, t) * (1.0 - smoothstep(48.0, 50.0, t));
    v.at = vec4f(q.xy + (d * c.y * (2.0 + kick * 4.0) * 0.3 + vec2f(-d.y, d.x) * c.x * 0.7) / px() * q.w, q.zw);
    return v;
}
@fragment fn fs_chips(v: Spark) -> @location(0) vec4f { return light(v.c, v.at); }
// Seven shells of eighty sparks, falling and fading.
@vertex fn vs_burst(@builtin(vertex_index) id: u32) -> Spark {
    var v: Spark;
    v.at = GONE;
    let n = id >> 2u;
    let k = f32(n / 80u);
    let j = f32(n % 80u);
    let t = now() - 45.2 - k * 0.62 - 0.3 * hash(vec2f(k, luck() * 91.0));
    if t < 0.0 || t > 2.2 { return v; }
    v.q = corner(id & 3u);
    let a = j * 2.39996;
    let z = 1.0 - 2.0 * (j + 0.5) / 80.0;
    let r = sqrt(1.0 - z * z);
    let l = luck() * 57.0;
    var p = vec3f(-26.0 + 58.0 * hash(vec2f(k, 3.0 + l)), 27.0 + 13.0 * hash(vec2f(k, 7.0 + l)), -48.0 + 52.0 * hash(vec2f(k, 11.0 + l)));
    p += vec3f(r * cos(a), z, r * sin(a)) * (1.0 - exp(-t * 2.6)) * (9.0 + 4.0 * hash(vec2f(j, k)));
    p.y -= t * t * 1.5;
    let q = clip(p);
    if q.w < near() { return v; }
    let hue = fmod(floor(k + luck() * 3.0), 3.0);
    v.c = hot();
    if hue < 0.5 { v.c = YEL; } else if hue < 1.5 { v.c = mix(blue(), edge(), 0.4); }
    v.c *= (1.0 - t / 2.2) * (1.3 + 0.5 * sin(now() * 30.0 + j));
    v.at = sprite(q, v.q, clamp(0.62 * focal() / q.w * px().y, 1.2, 9.0));
    return v;
}
@fragment fn fs_burst(v: Spark) -> @location(0) vec4f { return light(v.c * (1.4 - length(v.q) * 0.8), v.at); }
@vertex fn vs_light(@builtin(vertex_index) id: u32) -> Shade {
    var v: Shade;
    v.at = GONE;
    let r = base(9u) + (id >> 2u) * 2u;
    let c0 = b_kept[r];
    let c1 = b_kept[r + 1u];
    let t = now();
    let q = clip(vec3f(c0.x, min(c0.y, 2.0), c0.z));
    if t < c1.x || q.w < near() || q.w > 62.0 + 0.9 * reach() { return v; }
    v.q = corner(id & 3u);
    v.a = 0.36 * ease(t - c1.x) * smoothstep(28.0, 30.0, t) * (0.8 + 0.2 * sin(t * 7.0 + c1.y * 40.0) * sin(t * 3.1 + c1.y * 17.0)) * (1.0 - unlit(c0.xz)) * (1.0 - haziness(c0.xyz)) * (1.0 - mono());
    v.at = sprite(q, v.q, min(c0.w * focal() / q.w * px().y * 1.1, 240.0));
    return v;
}
@fragment fn fs_light(v: Shade) -> @location(0) vec4f {
    let a = max(0.0, 1.0 - length(v.q));
    return light(hot() * a * a * v.a * 0.55, v.at);
}
@fragment fn fs_light_fine(v: Shade) -> @location(0) vec4f {
    let a = max(0.0, 1.0 - length(v.q));
    return light(hot() * a * a * v.a * 0.85, v.at);
}
struct Smoke { @builtin(position) at: vec4f, @location(0) q: vec2f, @location(1) c: vec3f, @location(2) a: f32 }
@vertex fn vs_smoke(@builtin(vertex_index) id: u32) -> Smoke {
    var v: Smoke;
    v.at = GONE;
    let i = base(10u) + (id >> 2u) * 3u;
    let c0 = b_kept[i];
    let c1 = b_kept[i + 1u];
    let c2 = b_kept[i + 2u];
    let t = now();
    let l = fract(t * 0.16 + c2.x);
    let r = c0.w * (1.0 + l * 5.0);
    let p = vec3f(c0.x + l * l * 4.0 + sin(t * 0.7 + c2.y * 30.0) * l * 0.5, min(c0.y, grown(c1.x, c1.y, c1.z)) + l * 5.0, c0.z - l * 1.6);
    let q = clip(p);
    if t < c1.w + 1.5 || q.w < near() || q.w > 39.0 + reach() || r * focal() * px().y < q.w * 16.0 { return v; }
    v.q = corner(id & 3u);
    v.a = 0.19 * smoothstep(28.0, 30.0, t) * smoothstep(0.0, 0.12, l) * (1.0 - l) * (1.0 - l) * mix(0.6, 1.0, deep()) * (1.0 - mono());
    v.c = haze(mix(steel(), white(), 0.35), p);
    v.at = sprite(q, v.q, min(r * focal() / q.w * px().y, 150.0));
    return v;
}
@fragment fn fs_smoke(v: Smoke) -> @location(0) vec4f { return veil(v.c, max(0.0, 1.0 - length(v.q)) * v.a * 1.6, v.at); }

// ------------------------------------------------------------ the opening
struct Mark { @builtin(position) at: vec4f, @location(0) @interpolate(flat) c: vec4f }
@vertex fn vs_ink(@builtin(vertex_index) id: u32) -> Mark {
    let r = base(15u) + (id >> 2u) * 2u;
    let b = b_scene[r];
    let q = (b.xy + b.zw * (corner(id & 3u) * 0.5 + 0.5)) * 2.0 / px() - 1.0;
    return Mark(vec4f(q.x, -q.y, 0.0, 1.0), b_scene[r + 1u]);
}
@fragment fn fs_ink(v: Mark) -> @location(0) vec4f { return v.c; }

// ------------------------------------------------------------ the plan and the mark
struct Bay {
    @builtin(position) at: vec4f,
    @location(0) l: vec2f,
    @location(1) world: vec2f,
    // Its kind of machine, two seeds, and how far it has been filled.
    @location(2) @interpolate(flat) a: vec4f,
    // Half its size, its age.
    @location(3) @interpolate(flat) b: vec3f,
    // Its paint; and how awake it is, how far it has stepped back, the
    // flash as it's finished and how much of it all shows.
    @location(4) @interpolate(flat) paint: vec3f,
    @location(5) @interpolate(flat) mood: vec4f,
    // The furnace nearest to it, and its radius.
    @location(6) @interpolate(flat) warm: vec4f,
}
// Shutters fold in ranks from the outside in. The blue and white surfaces
// become the first horizontal stroke, then retract.
fn shutter(at: vec4f, p: vec2f) -> vec4f {
    let t = now();
    if t < 57.42 { return at; }
    let late = 0.26 * (1.0 - abs(p.x) / 132.0) + 0.17 * hash(p);
    let a = ease((t - 57.42 - late) / 0.7);
    let b = ease((t - 58.37 - late * 0.4) / 0.52);
    let c = clip(vec3f(p.x, 0.0, p.y)).xy;
    var q = c * vec2f(1.0 - b, 1.0 - a) + (at.xy - c) * vec2f(1.0 - b, 1.0 - 0.93 * a);
    q.x += 0.046 * at.w * sin(a * 3.14159) * sign(p.x);
    return vec4f(q, at.zw);
}
@vertex fn vs_bay(@builtin(vertex_index) id: u32) -> Bay {
    var v: Bay;
    v.at = GONE;
    let i = base(11u) + (id >> 2u) * 3u;
    let plot = b_kept[i];
    let pad = b_kept[i + 1u];
    let data = b_kept[i + 2u];
    let t = now();
    let ready = ease((t - plot.w) / 0.46);
    if ready <= 0.0 { return v; }
    let weld = smoothstep(52.9, 54.88, t);
    let c = mix(pad.xy, plot.xy, weld);
    let half = mix(pad.zw, plot.zz, weld);
    v.l = corner(id & 3u) * half;
    v.world = c + v.l;
    v.warm = b_kept[u32(b_scene[LIGHT + 2u].y) + (id >> 2u)];
    let y = (0.012 + smoothstep(51.25 + data.y * 0.9, 53.65, t) * (0.34 + data.w)) * (1.0 - smoothstep(53.66, 54.98, t));
    v.a = vec4f(data.xyz, ready);
    v.b = vec3f(half, t - plot.w);
    v.paint = mix(steel(), white(), 0.45);
    if data.y < 0.33 { v.paint = blue(); } else if data.y < 0.59 { v.paint = steel(); } else if data.y < 0.84 { v.paint = plate(); }
    let wake = smoothstep(16.75, 19.55, t);
    // A finished machine steps back, so the builders are what you see.
    v.mood = vec4f(wake, 0.56 * smoothstep(0.5, 1.7, v.b.z) * wake * (1.0 - smoothstep(26.1, 27.0, t)), 0.85 * (1.0 - smoothstep(0.0, 0.45, v.b.z - 0.2)), smoothstep(16.3, 17.4, t));
    v.at = snap(clip(vec3f(v.world.x, y, v.world.y)));
    return v;
}
// Mark and shutter bays split by region so each fragment shader only runs
// on bays that can touch its shape.
fn bay_mark(id: u32, region: u32) -> Bay {
    var v: Bay;
    v.at = GONE;
    let i = base(11u) + (id >> 2u) * 3u;
    let plot = b_kept[i];
    let x0 = plot.x - plot.z;
    let x1 = plot.x + plot.z;
    let y0 = plot.y - plot.z;
    let y1 = plot.y + plot.z;
    let is_emblem = x0 < -18.0 && x1 > -130.0 && y0 < 54.0 && y1 > -54.0;
    let is_bar = x0 < 2.0 && x1 > -3.0 && y0 < 46.0 && y1 > -46.0;
    let is_word = x0 < 131.0 && x1 > 16.5 && y0 < 27.0 && y1 > -27.0;
    if region == 0u {
        if is_emblem || is_bar || is_word { return v; }
        let hit = now() - 54.95;
        if abs(length(plot.xy) - 118.0 * hit) - plot.z * 1.415 > 90.0 { return v; }
    } else if region == 1u {
        if !is_emblem { return v; }
    } else if region == 2u {
        if !is_bar { return v; }
    } else if !is_word {
        return v;
    }
    let data = b_kept[i + 2u];
    let t = now();
    let c = plot.xy;
    let half = plot.zz;
    v.l = corner(id & 3u) * half;
    v.world = c + v.l;
    let y = (0.012 + (0.34 + data.w)) * (1.0 - smoothstep(53.66, 54.98, t));
    v.a = vec4f(data.xyz, 1.0);
    v.b = vec3f(half, t - plot.w);
    v.at = shutter(clip(vec3f(v.world.x, y, v.world.y)), c);
    return v;
}
@vertex fn vs_bay_outer(@builtin(vertex_index) id: u32) -> Bay { return bay_mark(id, 0u); }
@vertex fn vs_bay_emblem(@builtin(vertex_index) id: u32) -> Bay { return bay_mark(id, 1u); }
@vertex fn vs_bay_bar(@builtin(vertex_index) id: u32) -> Bay { return bay_mark(id, 2u); }
@vertex fn vs_bay_word(@builtin(vertex_index) id: u32) -> Bay { return bay_mark(id, 3u); }
// What passes over the plan once its machines are made.
fn waves(under: vec3f, far: f32, r: f32) -> vec3f {
    let t = now();
    var c = under + blue() * max(0.0, 1.0 - abs(far - 76.0 * (t - 22.25)) * 0.076) * 0.73;
    // (The far ones fall silent first.)
    if t < 24.06 { return c; }
    let lock = smoothstep(24.63, 25.35, t + min(far * 0.005, 0.57));
    let release = smoothstep(26.1, 26.8, t - far * 0.014);
    c = mix(c, ground(), (lock - release) * 0.91);
    c += blue() * exp(-abs(far - 74.0 * (t - 26.38)) * 0.113) * 0.8;
    c = mix(c, ground(), 0.82 * smoothstep(26.75, 28.7, t - far * 0.009));
    // The last live cell sets off the wave.
    let pulse = smoothstep(24.4, 25.5, t) * (1.0 - smoothstep(26.1, 27.2, t));
    c += pulse * (blue() * 0.56 * exp(-far * 0.26) + edge() * 0.44 * step(far, 4.0) * step(0.67, r));
    return c;
}
fn print_bay_core(v: Bay, density: vec2f, p: vec2f, r: f32) -> vec3f {
    let t = now();
    let k = v.a.x;
    let seed = v.a.y;
    let half = v.b.xy;
    let size = half * 2.0 / density;
    let s = (half - abs(v.l)) / density;
    let ed = min(s.x, s.y);
    let front = p.y * 0.5 + 0.5;
    let clock = min(t, 24.4);
    let ink = mix(steel(), white(), 0.45);
    let paint = v.paint;
    var c = mix(ground(), plate(), 0.76);
    if ed < 1.0 { c = mix(steel(), ink, 0.52); }
    else if r < 0.81 {
        c = mix(plate(), paint, 0.77);
        if k < 0.5 {
            let a = length(p);
            var teeth = 0.67;
            if a > 0.67 && a < 0.77 { teeth += 0.10 * step(0.5, fract(atan2(p.y, p.x) * 1.90986 + clock * (v.a.z + 0.5))); }
            if a > teeth { c = ground(); }
            else if a < 0.104 { c = white(); }
            else if a < 0.23 { c = plate(); }
            else if a < 0.38 { c = ink; }
            else if a < 0.49 { c = plate(); }
            else { c = mix(ink, blue(), seed); }
        } else if k < 1.5 {
            if abs(p.x) < 0.53 && abs(p.y) < 0.51 { c = select(ink, plate(), abs(p.y) < 0.34); }
            if abs(p.x) < 0.32 && abs(p.y) < 0.17 { c = blue(); }
        } else if k < 2.5 {
            let b = length(abs(p) - 0.38);
            if b > 0.345 { c = plate(); } else if b > 0.232 { c = paint; } else if b > 0.18 { c = steel(); } else { c = ground(); }
        } else if abs(p.x) < 0.6 && abs(p.y) < 0.54 { c = select(steel(), ground(), fract(p.x * 2.4 + 0.19) < 0.42); }
    }
    let d = min(size.x, size.y);
    if d > 10.0 && abs(p.x) < 0.32 && p.y < -0.64 && p.y > -0.84 { c = white(); }
    if d > 22.0 && abs(p.x) > 0.68 && abs(p.y) > 0.68 && ed > 1.0 { c = ink; }
    if v.mood.x < 1.0 {
        var first = ground();
        if ed < 1.5 { first = white(); } else if ed < 3.0 { first = blue(); }
        c = mix(first, c, v.mood.x);
    }
    c = mix(mix(c, ground(), v.mood.y), blue(), v.mood.z);
    if v.a.w < 1.0 && abs(front - v.a.w) * size.y < 2.0 { c = white(); }
    return c;
}
fn print_bay(v: Bay, density: vec2f) -> vec3f { return print_lit(v, density, false); }
fn print_lit(v: Bay, density: vec2f, ultra: bool) -> vec3f {
    let p = v.l / v.b.xy;
    if p.y * 0.5 + 0.5 > v.a.w { return ground(); }
    let r = max(abs(p.x), abs(p.y));
    var c = print_bay_core(v, density, p, r);
    let t = now();
    let far = length(v.world);
    // One last ripple. The outside falls silent first, leaving only the
    // launch cell powered.
    if t > 22.0 { c = waves(c, far, r); }
    if ultra && t < 52.6 && deep() > 0.0 {
        let k = smoothstep(0.0, 0.3, deep()) * (1.0 - smoothstep(51.25, 52.6, t));
        c = mix(c, floor_lit(c, vec3f(v.world.x, 0.02, v.world.y), max(density.x, density.y), v.warm), k);
    }
    var fog = 0.0;
    if t > 28.0 && t < 51.25 { fog = haziness(vec3f(v.world.x, 0.0, v.world.y)) * smoothstep(28.0, 30.0, t) * (1.0 - smoothstep(50.0, 51.25, t)); }
    return mix(mix(ground(), c, v.mood.w), mix(ground(), sky(), 0.42), fog);
}
@fragment fn fs_plan_bay_build(v: Bay) -> @location(0) vec4f {
    let density = max(fwidth(v.l), vec2f(1e-5));
    let p = v.l / v.b.xy;
    if p.y * 0.5 + 0.5 > v.a.w { return vec4f(ground(), 1.0); }
    let r = max(abs(p.x), abs(p.y));
    return vec4f(mix(ground(), print_bay_core(v, density, p, r), v.mood.w), 1.0);
}
@fragment fn fs_plan_bay(v: Bay) -> @location(0) vec4f {
    let density = max(fwidth(v.l), vec2f(1e-5));
    let p = v.l / v.b.xy;
    if p.y * 0.5 + 0.5 > v.a.w { return vec4f(ground(), 1.0); }
    let r = max(abs(p.x), abs(p.y));
    let c = waves(print_bay_core(v, density, p, r), length(v.world), r);
    return vec4f(mix(ground(), c, v.mood.w), 1.0);
}
@fragment fn fs_bay(v: Bay) -> @location(0) vec4f {
    return solid(print_bay(v, max(fwidth(v.l), vec2f(1e-5))), v.at);
}
@fragment fn fs_bay_ultra(v: Bay) -> @location(0) vec4f {
    return vec4f(print_lit(v, max(fwidth(v.l), vec2f(1e-5)), true), 1.0);
}

// All distances in the mark are in olo-mark.svg's units. The point is
// turned, keeping the ellipses' axes and both holes' centres.
const PAPER = vec3f(244.0, 246.0, 250.0) / 255.0;
fn svg(p: vec2f) -> vec2f { return turn((p + vec2f(74.0, 0.0)) / 1.87, radians(40.2)) + vec2f(29.7, 32.7); }
fn ell(q: vec2f, r: vec2f) -> f32 {
    let a = q / r;
    let k = length(a);
    return (k - 1.0) * max(k, 0.001) / max(0.00001, length(a / r));
}
fn rings(p: vec2f) -> vec4f {
    return vec4f(ell(p - vec2f(29.7, 32.7), vec2f(31.4, 24.2)), ell(p - vec2f(30.4, 27.85), vec2f(29.2, 19.2)),
        ell(turn(p - vec2f(30.53, 28.11), radians(5.3)), vec2f(15.16, 8.57)), ell(turn(p - vec2f(28.63, 35.41), radians(5.3)), vec2f(15.16, 8.57)));
}
fn gradient4(k: f32, a: vec3f, b: vec3f, c: vec3f, d: vec3f) -> vec3f {
    return mix(mix(mix(a, b, saturate(k / 0.35)), c, saturate((k - 0.35) / 0.35)), d, saturate((k - 0.7) / 0.3)) / 255.0;
}
fn enamel(q: vec2f, aa: f32) -> vec3f {
    let y = (q.y - 8.6) / 38.4;
    var c = mix(mix(vec3f(63.0, 151.0, 255.0), vec3f(17.0, 119.0, 254.0), saturate(y / 0.4)), vec3f(6.0, 97.0, 246.0), saturate((y - 0.4) / 0.6)) / 255.0;
    let h = turn(q - vec2f(15.0, 16.0), radians(20.0));
    c = mix(c, vec3f(1.0), 0.62 * saturate(1.0 - length(h) / 15.0) * line(ell(h, vec2f(17.0, 8.5)), aa));
    let stripe = abs(ell(q - vec2f(30.4, 27.85), vec2f(28.4, 18.4))) - 0.275;
    c = mix(c, vec3f(1.0), 0.8 * line(max(stripe, max(q.x - 41.0, q.y - 23.2)), aa));
    let r = turn(q - vec2f(30.53, 28.11), radians(5.3));
    let arc = abs(ell(r, vec2f(15.8, 9.2))) - 0.225;
    return mix(c, vec3f(0.6157, 0.8, 1.0), 0.9 * line(max(arc, 3.8 - r.y), aa));
}
fn rim(q: vec2f, e: vec4f, aa: f32) -> vec3f {
    if e.z < 0.0 { return gradient4((q.x - 15.0) / 31.0, vec3f(255.0, 210.0, 10.0), vec3f(255.0, 226.0, 26.0), vec3f(240.0, 168.0, 0.0), vec3f(194.0, 115.0, 0.0)); }
    let c = gradient4(dot(q - vec2f(30.0, 42.0), vec2f(-1.2, 15.5)) / 241.69, vec3f(255.0, 210.0, 26.0), vec3f(255.0, 196.0, 0.0), vec3f(248.0, 169.0, 0.0), vec3f(220.0, 128.0, 0.0));
    return mix(c, vec3f(1.0, 0.953, 0.659), 0.85 * line(abs(ell(q - vec2f(30.3, 28.4), vec2f(29.2, 19.2))) - 0.3, aa));
}
// The word in Sora ExtraBold, in font units. Each contour is split by
// angle, so only one of its curves is worked out for a point.
fn bez(p: vec2f, a: vec2f, b: vec2f, c: vec2f) -> f32 {
    let u = b - a;
    let v = c - b - u;
    var t = saturate(dot(p - a, c - a) / dot(c - a, c - a));
    for (var i = 0; i < 2; i++) {
        let r = a + t * (2.0 * u + t * v) - p;
        let d = u + t * v;
        t = saturate(t - dot(r, d) / max(1.0, 2.0 * dot(d, d) + dot(r, v)));
    }
    let d = normalize(u + t * v);
    let r = p - a - t * (2.0 * u + t * v);
    return dot(r, vec2f(d.y, -d.x));
}
fn contour0(p: vec2f, t: f32) -> f32 {
    var a: vec2f; var b: vec2f; var c: vec2f;
    if t < 3.14159265 { if t < 1.54542106 { if t < 0.84910340 { if t < 0.45736915 { a = vec2f(0.0, -386.0); b = vec2f(99.0, -386.0); c = vec2f(173.0, -351.5); } else { a=vec2f(173.0, -351.5); b = vec2f(247.0, -317.0); c = vec2f(296.0, -260.5); } } else { if t < 1.21336097 { a = vec2f(296.0, -260.5); b = vec2f(345.0, -204.0); c = vec2f(369.5, -138.0); } else { a=vec2f(369.5, -138.0); b = vec2f(394.0, -72.0); c = vec2f(394.0, -10.0); }} } else { if t < 1.95153662 { if t < 1.60124377 { a = vec2f(394.0, -10.0); b = vec2f(394.0, 1.0); c = vec2f(394.0, 12.0); } else { a=vec2f(394.0, 12.0); b = vec2f(394.0, 81.0); c = vec2f(368.5, 147.5); } } else { if t < 2.31166067 { a = vec2f(368.5, 147.5); b = vec2f(343.0, 214.0); c = vec2f(293.0, 268.0); } else { if t < 2.69503740 { a = vec2f(293.0, 268.0); b = vec2f(243.0, 322.0); c = vec2f(169.5, 354.0); } else { a=vec2f(169.5, 354.0); b = vec2f(96.0, 386.0); c = vec2f(0.0, 386.0); }}}} } else { if t < 4.68194154 { if t < 3.97322120 { if t < 3.59044339 { a = vec2f(0.0, 386.0); b = vec2f(-97.0, 386.0); c = vec2f(-170.5, 354.0); } else { a=vec2f(-170.5, 354.0); b = vec2f(-244.0, 322.0); c = vec2f(-294.0, 268.0); } } else { if t < 4.33211625 { a = vec2f(-294.0, 268.0); b = vec2f(-344.0, 214.0); c = vec2f(-369.0, 147.5); } else { a=vec2f(-369.0, 147.5); b = vec2f(-394.0, 81.0); c = vec2f(-394.0, 12.0); }} } else { if t < 5.06938135 { if t < 4.73776424 { a = vec2f(-394.0, 12.0); b = vec2f(-394.0, 1.0); c = vec2f(-394.0, -10.0); } else { a=vec2f(-394.0, -10.0); b = vec2f(-394.0, -72.0); c = vec2f(-370.0, -138.0); } } else { if t < 5.43240960 { a = vec2f(-370.0, -138.0); b = vec2f(-346.0, -204.0); c = vec2f(-297.0, -260.5); } else { if t < 5.82352855 { a = vec2f(-297.0, -260.5); b = vec2f(-248.0, -317.0); c = vec2f(-174.0, -351.5); } else { a=vec2f(-174.0, -351.5); b = vec2f(-100.0, -386.0); c = vec2f(0.0, -386.0); }}}}}
    return bez(p, a, b, c);
}
fn contour1(p: vec2f, t: f32) -> f32 {
    var a: vec2f; var b: vec2f; var c: vec2f;
    if t < 3.14159265 { if t < 1.57079633 { if t < 0.78539816 { if t < 0.41348053 { a = vec2f(0.0, -212.0); b = vec2f(48.0, -212.0); c = vec2f(86.0, -196.0); } else { a=vec2f(86.0, -196.0); b = vec2f(124.0, -180.0); c = vec2f(151.0, -151.0); } } else { if t < 1.16057377 { a = vec2f(151.0, -151.0); b = vec2f(178.0, -122.0); c = vec2f(192.0, -83.5); } else { a=vec2f(192.0, -83.5); b = vec2f(206.0, -45.0); c = vec2f(206.0, 0.0); }} } else { if t < 2.36935163 { if t < 1.99722709 { a = vec2f(206.0, 0.0); b = vec2f(206.0, 48.0); c = vec2f(191.5, 87.0); } else { a=vec2f(191.5, 87.0); b = vec2f(177.0, 126.0); c = vec2f(150.0, 154.0); } } else { if t < 2.73425289 { a = vec2f(150.0, 154.0); b = vec2f(123.0, 182.0); c = vec2f(85.0, 197.0); } else { a=vec2f(85.0, 197.0); b = vec2f(47.0, 212.0); c = vec2f(0.0, 212.0); }}} } else { if t < 4.71238898 { if t < 3.91715507 { if t < 3.55320395 { a = vec2f(0.0, 212.0); b = vec2f(-48.0, 212.0); c = vec2f(-86.0, 197.0); } else { a=vec2f(-86.0, 197.0); b = vec2f(-124.0, 182.0); c = vec2f(-151.0, 154.0); } } else { if t < 4.28693934 { a = vec2f(-151.0, 154.0); b = vec2f(-178.0, 126.0); c = vec2f(-192.0, 87.0); } else { a=vec2f(-192.0, 87.0); b = vec2f(-206.0, 48.0); c = vec2f(-206.0, 0.0); }} } else { if t < 5.49778714 { if t < 5.12261154 { a = vec2f(-206.0, 0.0); b = vec2f(-206.0, -45.0); c = vec2f(-192.0, -83.5); } else { a=vec2f(-192.0, -83.5); b = vec2f(-178.0, -122.0); c = vec2f(-151.0, -151.0); } } else { if t < 5.86970478 { a = vec2f(-151.0, -151.0); b = vec2f(-124.0, -180.0); c = vec2f(-86.0, -196.0); } else { a=vec2f(-86.0, -196.0); b = vec2f(-48.0, -212.0); c = vec2f(0.0, -212.0); }}}}
    return bez(p, a, b, c);
}
fn contour2(p: vec2f, t: f32) -> f32 {
    var a: vec2f; var b: vec2f; var c: vec2f;
    if t < 3.14159265 { if t < 1.52522529 { if t < 0.81610523 { if t < 0.44300158 { a = vec2f(0.0, -296.0); b = vec2f(73.0, -296.0); c = vec2f(130.0, -274.0); } else { a=vec2f(130.0, -274.0); b = vec2f(187.0, -252.0); c = vec2f(226.5, -213.0); } } else { if t < 1.16527283 { a = vec2f(226.5, -213.0); b = vec2f(266.0, -174.0); c = vec2f(286.5, -123.0); } else { a=vec2f(286.5, -123.0); b = vec2f(307.0, -72.0); c = vec2f(307.0, -14.0); }} } else { if t < 1.97463081 { if t < 1.60335810 { a = vec2f(307.0, -14.0); b = vec2f(307.0, -2.0); c = vec2f(307.0, 10.0); } else { a=vec2f(307.0, 10.0); b = vec2f(307.0, 70.0); c = vec2f(285.5, 122.0); } } else { if t < 2.33102818 { a = vec2f(285.5, 122.0); b = vec2f(264.0, 174.0); c = vec2f(224.0, 213.0); } else { if t < 2.70606494 { a = vec2f(224.0, 213.0); b = vec2f(184.0, 252.0); c = vec2f(127.5, 274.0); } else { a=vec2f(127.5, 274.0); b = vec2f(71.0, 296.0); c = vec2f(0.0, 296.0); }}}} } else { if t < 4.67982720 { if t < 3.95215713 { if t < 3.57561930 { a = vec2f(0.0, 296.0); b = vec2f(-70.0, 296.0); c = vec2f(-127.0, 274.0); } else { a=vec2f(-127.0, 274.0); b = vec2f(-184.0, 252.0); c = vec2f(-224.0, 213.0); } } else { if t < 4.30855450 { a = vec2f(-224.0, 213.0); b = vec2f(-264.0, 174.0); c = vec2f(-285.5, 122.0); } else { a=vec2f(-285.5, 122.0); b = vec2f(-307.0, 70.0); c = vec2f(-307.0, 10.0); }} } else { if t < 5.11791248 { if t < 4.75796001 { a = vec2f(-307.0, 10.0); b = vec2f(-307.0, -2.0); c = vec2f(-307.0, -14.0); } else { a=vec2f(-307.0, -14.0); b = vec2f(-307.0, -72.0); c = vec2f(-286.5, -123.0); } } else { if t < 5.46708008 { a = vec2f(-286.5, -123.0); b = vec2f(-266.0, -174.0); c = vec2f(-226.5, -213.0); } else { if t < 5.84018373 { a = vec2f(-226.5, -213.0); b = vec2f(-187.0, -252.0); c = vec2f(-130.0, -274.0); } else { a=vec2f(-130.0, -274.0); b = vec2f(-73.0, -296.0); c = vec2f(0.0, -296.0); }}}}}
    return bez(p, a, b, c);
}
fn contour3(p: vec2f, t: f32) -> f32 {
    var a: vec2f; var b: vec2f; var c: vec2f;
    if t < 3.14159265 { if t < 1.55479769 { if t < 0.50406105 { a = vec2f(0.0, -144.0); b = vec2f(42.0, -144.0); c = vec2f(69.5, -126.0); } else { if t < 0.97349647 { a = vec2f(69.5, -126.0); b = vec2f(97.0, -108.0); c = vec2f(111.0, -75.5); } else { a=vec2f(111.0, -75.5); b = vec2f(125.0, -43.0); c = vec2f(125.0, -2.0); }} } else { if t < 2.15775400 { a = vec2f(125.0, -2.0); b = vec2f(125.0, 41.0); c = vec2f(110.5, 73.5); } else { if t < 2.64336764 { a = vec2f(110.5, 73.5); b = vec2f(96.0, 106.0); c = vec2f(68.0, 125.0); } else { a=vec2f(68.0, 125.0); b = vec2f(40.0, 144.0); c = vec2f(0.0, 144.0); }}} } else { if t < 4.72838762 { if t < 3.63981767 { a = vec2f(0.0, 144.0); b = vec2f(-40.0, 144.0); c = vec2f(-68.0, 125.0); } else { if t < 4.12543131 { a = vec2f(-68.0, 125.0); b = vec2f(-96.0, 106.0); c = vec2f(-110.5, 73.5); } else { a=vec2f(-110.5, 73.5); b = vec2f(-125.0, 41.0); c = vec2f(-125.0, -2.0); }} } else { if t < 5.30968884 { a = vec2f(-125.0, -2.0); b = vec2f(-125.0, -43.0); c = vec2f(-111.0, -75.5); } else { if t < 5.78217192 { a = vec2f(-111.0, -75.5); b = vec2f(-97.0, -108.0); c = vec2f(-69.0, -126.0); } else { a=vec2f(-69.0, -126.0); b = vec2f(-41.0, -144.0); c = vec2f(0.0, -144.0); }}}}
    return bez(p, a, b, c);
}
fn word(p: vec2f) -> f32 {
    var q = (p - vec2f(18.5, 0.0)) * vec2f(15.875, -15.875) + vec2f(0.0, 366.0);
    if q.x < 830.0 {
        q -= vec2f(394.0, 366.0);
        if abs(q.x) > 410.0 || abs(q.y) > 402.0 { return 10.0; }
        let t = fmod(atan2(q.x, -q.y) + TAU, TAU);
        return max(contour0(q, t), -contour1(q, t)) / 16.0;
    }
    if q.x < 1088.0 { return max(abs(q.x - 961.0) - 91.0, abs(q.y - 365.0) - 365.0) / 16.0; }
    q -= vec2f(1431.0, 276.0);
    if abs(q.x) > 323.0 || abs(q.y) > 312.0 { return 10.0; }
    let t = fmod(atan2(q.x, -q.y) + TAU, TAU);
    return max(contour2(q, t), -contour3(q, t)) / 16.0;
}
// The roofs of the factory become the mark (during 51.25..54.95).
fn seal_look(v: Bay, ultra: bool) -> vec3f {
    let t = now();
    let under = print_lit(v, max(fwidth(v.l), vec2f(1e-5)), ultra);
    let f = max(0.001, length(fwidth(v.world)) * 0.7071);
    let p = v.world;
    let far = length(p);
    let seed = v.a.y;
    // Whole panels change colour first. A second wave closes the seams and
    // bevels the silhouette.
    let power = smoothstep(51.25, 53.58, t - 0.74 * seed);
    let weld = smoothstep(53.73, 55.13, t);
    var c = ground() + (under - ground()) * mix(1.0, 2.7, smoothstep(51.25, 52.26, t));
    c = mix(c, INK, smoothstep(52.28, 54.64, t - 0.45 * v.a.z + 0.003 * far));
    let z = mix(p - v.l, p, smoothstep(53.36, 54.93, t));
    if power <= 0.001 || abs(z.y) > 56.0 || abs(z.x) > 135.0 { return c; }
    var d = 10.0;
    var paint = PAPER;
    if p.x < -12.0 {
        let q = svg(z);
        if abs(q.x - 29.7) < 33.0 && abs(q.y - 32.7) < 26.0 {
            let e = rings(q);
            d = max(max(e.y, -e.z + 0.35), e.x) * 1.87;
            if d < f { paint = enamel(q, f / 1.87); }
        }
    } else if p.x < 11.0 {
        d = max(abs(p.x + 0.5) - 0.5, abs(p.y) - 44.25);
        paint = vec3f(161.0, 167.0, 179.0) / 255.0;
    } else if z.x > 17.5 && z.x < 130.0 && abs(z.y) < 26.0 {
        d = word(z);
    }
    let value = line(d, f);
    c = mix(c, mix(under * 1.6 + paint * (0.26 + 0.46 * v.a.z), paint, weld), power * value);
    c += paint * value * (1.0 - weld) * 0.22 * exp(-abs(t - 53.7 - p.x * 0.006 - seed * 0.38) * 7.0);
    return c;
}
@fragment fn fs_seal(v: Bay) -> @location(0) vec4f { return solid(seal_look(v, false), v.at); }
@fragment fn fs_seal_ultra(v: Bay) -> @location(0) vec4f { return vec4f(seal_look(v, true), 1.0); }
// The mark from 54.95 onward: outer bays only carry the blue wave, and
// each part of the logo runs only on the bays that can touch it.
@fragment fn fs_mark_outer(v: Bay) -> @location(0) vec4f {
    let p = v.world;
    let f = max(0.001, length(fwidth(p)) * 0.7071);
    let hit = now() - 54.95;
    let wave = exp(-abs(length(p) - 118.0 * hit) * 0.075) * (1.0 - smoothstep(0.7, 1.5, hit));
    let s = (v.b.xy - abs(v.l)) / f;
    return vec4f(INK + blue() * wave * (0.13 + 0.95 * step(min(s.x, s.y), 1.6)), 1.0);
}
fn mark_finish(v: Bay, d: f32, paint: vec3f, f: f32) -> vec4f {
    let t = now();
    let value = line(d, f);
    if t >= 57.42 {
        if value < 0.05 { discard; }
        let c = mix(INK, paint, value);
        return vec4f(mix(c, PAPER, value * smoothstep(57.6, 58.58, t)), 1.0);
    }
    var c = INK;
    let hit = t - 54.95;
    if hit < 1.5 {
        let wave = exp(-abs(length(v.world) - 118.0 * hit) * 0.075) * (1.0 - smoothstep(0.7, 1.5, hit));
        let s = (v.b.xy - abs(v.l)) / f;
        c += blue() * wave * (0.13 + 0.95 * step(min(s.x, s.y), 1.6));
    }
    if t < 55.2 {
        let weld = smoothstep(53.73, 55.13, t);
        c = mix(c, mix(INK * 1.6 + paint * (0.26 + 0.46 * v.a.z), paint, weld), value);
        c += paint * value * (1.0 - weld) * 0.22 * exp(-abs(t - 53.7 - v.world.x * 0.006 - v.a.y * 0.38) * 7.0);
    } else {
        c = mix(c, paint, value);
    }
    return vec4f(c, 1.0);
}
@fragment fn fs_mark_emblem(v: Bay) -> @location(0) vec4f {
    let p = v.world;
    let f = max(0.001, length(fwidth(p)) * 0.7071);
    var d = 10.0;
    var paint = PAPER;
    if p.x < -12.0 && p.x > -135.0 && abs(p.y) < 56.0 {
        let q = svg(p);
        if abs(q.x - 29.7) < 33.0 && abs(q.y - 32.7) < 26.0 {
            let e = rings(q);
            d = max(max(e.y, -e.z + 0.35), e.x) * 1.87;
            if d < f { paint = enamel(q, f / 1.87); }
        }
    }
    return mark_finish(v, d, paint, f);
}
@fragment fn fs_mark_bar(v: Bay) -> @location(0) vec4f {
    let p = v.world;
    let f = max(0.001, length(fwidth(p)) * 0.7071);
    let d = max(abs(p.x + 0.5) - 0.5, abs(p.y) - 44.25);
    return mark_finish(v, d, vec3f(161.0, 167.0, 179.0) / 255.0, f);
}
@fragment fn fs_mark_word(v: Bay) -> @location(0) vec4f {
    let p = v.world;
    let f = max(0.001, length(fwidth(p)) * 0.7071);
    var d = 10.0;
    if p.x > 17.5 && p.x < 130.0 && abs(p.y) < 26.0 { d = word(p); }
    return mark_finish(v, d, PAPER, f);
}
// The gold of the mark is a crowd.
struct Gold { @builtin(position) at: vec4f, @location(0) world: vec2f, @location(1) @interpolate(flat) a: vec3f }
fn crowd_vertex(agent_i: u32, ci: u32, quad_scale: vec2f) -> Gold {
    var v: Gold;
    v.at = GONE;
    let i = base(12u) + agent_i * 2u;
    let path = b_kept[i];
    let m = b_kept[i + 1u];
    let t = now();
    let age = t - 50.7 - 0.74 * m.x - 0.31 * m.w;
    let u = ease(age / 3.16);
    let q = path.zw;
    let scatter = ease((t - 57.45 - 0.2 * m.w - 0.17 * abs(q.x) / 135.0) / 1.16);
    if age < 0.0 || scatter >= 1.0 { return v; }
    // They stay in lanes before sweeping into the curve.
    let mid = vec2f(path.x, sign(path.y) * 42.0);
    var p = mix(mix(path.xy, mid, u), mix(mid, q, u), u);
    p.x += sin(u * TAU) * 12.0 * sign(path.y);
    let arc = sin(scatter * 3.14159);
    let lane = floor(m.w * 7.0) - 3.0;
    p = mix(p, vec2f(0.0), scatter);
    p.y += arc * (lane * 5.0 + 8.0 * cos(m.y)) - 0.38 * arc * q.y;
    p.x += arc * (lane * 2.0 + 8.0 * sin(m.y));
    let k = ease((age - 2.95) / 0.44);
    let size = mix(mix(0.45 + 0.14 * m.x, m.z, k), 0.72, scatter);
    let scale = mix(vec2f(1.0), quad_scale, k * (1.0 - scatter));
    v.world = p + corner(ci) * size * scale * 0.5;
    let y = (1.0 - u) * (6.32 + m.x * 12.0) * 4.0 * u + 3.5 * (1.0 - k);
    var c = clip(vec3f(v.world.x, y, v.world.y));
    // Over everything.
    c.z = 0.0;
    v.at = c;
    v.a = vec3f(k * select(1.0, 1.0 - smoothstep(0.0, 0.024, scatter), scatter > 0.0), m.x, smoothstep(0.0, 0.34, age));
    return v;
}
@vertex fn vs_crowd(@builtin(vertex_index) id: u32) -> Gold { return crowd_vertex(id >> 2u, id & 3u, vec2f(1.0)); }
@fragment fn fs_crowd(v: Gold) -> @location(0) vec4f {
    let q = svg(v.world);
    let aa = max(length(fwidth(q)) * 0.53, 0.002);
    if v.a.x == 0.0 {
        let c = YEL * (0.72 + 0.4 * v.a.y);
        if !art() { return vec4f(c, v.a.z); }
        return vec4f(nearest(c + (bayer(v.at) - 0.5) * 0.05), step(0.5, v.a.z));
    }
    let e = rings(q);
    let cover = line(max(e.x, min(-e.y, max(e.z + 0.35, 0.35 - e.w))), aa);
    let c = mix(YEL * (0.72 + 0.4 * v.a.y), rim(q, e, aa), v.a.x);
    let a = v.a.z * mix(1.0, cover, v.a.x);
    if !art() { return vec4f(c, a); }
    return vec4f(nearest(c + (bayer(v.at) - 0.5) * 0.05), step(0.5, a));
}

// ------------------------------------------------------------ shadows cast
// Solids cast the ones of their far sides, so the near ones never lie in
// their own.
fn thrown(at: vec4f, p: vec3f, map: u32) -> vec4f {
    if at.z == GONE.z && at.x == GONE.x { return GONE; }
    let q = in_map(p, map);
    return vec4f(q.xy, max(q.z, 0.0), 1.0);
}
fn cast_box(id: u32, map: u32) -> vec4f { let v = panel_from(id, vec3f(-1e6), -1.0); return thrown(v.at, v.p, map); }
@vertex fn vs_cast_box(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { return cast_box(id, 0u); }
@vertex fn vs_cast_far_box(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { return cast_box(id, 1u); }
fn cast_drum(id: u32, map: u32) -> vec4f { let v = drum_part(id); return thrown(v.at, v.p, map); }
@vertex fn vs_cast_drum(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { return cast_drum(id, 0u); }
@vertex fn vs_cast_far_drum(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { return cast_drum(id, 1u); }
fn cast_ring(id: u32, map: u32) -> vec4f { let v = ring_part(id); return thrown(v.at, v.p, map); }
@vertex fn vs_cast_ring(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { return cast_ring(id, 0u); }
@vertex fn vs_cast_far_ring(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { return cast_ring(id, 1u); }
@vertex fn vs_cast_agent(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { let v = walker_from(near_one(id / 60u), id % 60u, true); return thrown(v.at, v.p, 0u); }
@vertex fn vs_cast_local(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { let v = walker_from(local_(id / 60u), id % 60u, true); return thrown(v.at, v.p, 0u); }
@vertex fn vs_cast_ware(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { let v = ware_(id, true); return thrown(v.at, v.p, 0u); }
@vertex fn vs_cast_arm(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { let v = arm(id, true); return thrown(v.at, v.p, 0u); }
@vertex fn vs_cast_belt(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f { let v = belt(base(4u) + id / 12u * 3u, id % 12u, 0.0); return thrown(v.at, v.p, 0u); }
struct Hole { @builtin(position) at: vec4f, @location(0) l: vec2f, @location(1) @interpolate(flat) g: vec4f }
fn cast_card(id: u32, map: u32) -> Hole {
    let g = gear(base(3u) + (id >> 2u) * 4u, 0.0, vec3f(corner(id & 3u), 1.0), 2.0);
    return Hole(thrown(g.at, g.p, map), g.l, g.g);
}
@vertex fn vs_cast_card(@builtin(vertex_index) id: u32) -> Hole { return cast_card(id, 0u); }
@vertex fn vs_cast_far_card(@builtin(vertex_index) id: u32) -> Hole { return cast_card(id, 1u); }
@fragment fn fs_cast_card(v: Hole) {
    let r = length(v.l);
    let a = atan2(v.l.y, v.l.x) / TAU;
    let teeth = 1.0 - 1.24 / v.g.w + 2.24 / v.g.w * step(abs(fract(a * v.g.w) - 0.5), 0.27);
    let b = abs(fract(a * 5.0) - 0.5) * 0.2 * TAU * r;
    if r > teeth || r < v.g.y || (v.g.y < 0.5 && length(vec2f(b, r - 0.52)) < 0.15) { discard; }
}
