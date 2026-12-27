
// What Ultra's shader has besides factory.wgsl: the maps its shadows are
// read from. What is near is on the left, the city on the right.
var t_shadow: texture_depth_2d;
var s_shadow: sampler_comparison;
// How much of the key light reaches a surface.
fn sun(p: vec3f, n: vec3f) -> f32 {
    if dot(n, SUN) <= 0.0 { return 0.0; }
    if deep() <= 0.0 { return 1.0; }
    var map = 0u;
    var q = in_map(p + n * 0.035 + SUN * 0.03, 0u);
    if max(abs(q.x), abs(q.y)) > 0.97 {
        map = 1u;
        q = in_map(p + n * 0.13 + SUN * 0.12, 1u);
        if max(abs(q.x), abs(q.y)) > 0.99 { return 1.0; }
    }
    let uv = vec2f((q.x * 0.5 + 0.5 + f32(map)) * 0.5, 0.5 - q.y * 0.5);
    let o = 0.85 / vec2f(textureDimensions(t_shadow, 0));
    var k = textureSampleCompareLevel(t_shadow, s_shadow, uv + vec2f(-0.4, -1.0) * o, q.z);
    k += textureSampleCompareLevel(t_shadow, s_shadow, uv + vec2f(1.0, -0.4) * o, q.z);
    k += textureSampleCompareLevel(t_shadow, s_shadow, uv + vec2f(0.4, 1.0) * o, q.z);
    k += textureSampleCompareLevel(t_shadow, s_shadow, uv + vec2f(-1.0, 0.4) * o, q.z);
    return mix(1.0, k * 0.25, saturate(deep() * 3.0));
}
