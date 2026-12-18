// Living mist: the four fog stills (one per channel of `fog`) are pushed around by a slow curl-noise
// flow (two staggered phases, so the restart never shows), swell and thin with a domain-warped fBm
// "breath", and cross-fade from one still to the next. Output is premultiplied alpha.

struct U {
    w: vec4<f32>,    // weight of each still
    a: vec4<f32>,    // time, energy, alpha, edge mask on (1) / off (0)
    b: vec4<f32>,    // screen size (points), this window's origin on the screen (points)
    c: vec4<f32>,    // pixels per point, feather (points; 0 = none), audio glow 0..1, -
    r: vec4<f32>,    // veil rect in this window (points): min x, min y, max x, max y
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var fog: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}
fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), s.x),
               mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), s.x), s.y);
}
fn fbm(p: vec2<f32>) -> f32 {
    var q = p;
    var amp = 0.5;
    var sum = 0.0;
    for (var k = 0; k < 4; k++) {
        sum += amp * noise(q);
        q = q * 2.03 + vec2<f32>(1.7, 9.2);
        amp *= 0.5;
    }
    return sum;
}
fn curl(p: vec2<f32>) -> vec2<f32> {
    let e = 0.05;
    let dy = fbm(p + vec2<f32>(0.0, e)) - fbm(p - vec2<f32>(0.0, e));
    let dx = fbm(p + vec2<f32>(e, 0.0)) - fbm(p - vec2<f32>(e, 0.0));
    return vec2<f32>(dy, -dx) / (2.0 * e);
}
fn dens(uv: vec2<f32>) -> f32 {
    return dot(textureSampleLevel(fog, smp, uv, 0.0), u.w);
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let t = u.a.x;
    let energy = u.a.y;
    let pt = u.b.zw + frag.xy / u.c.x;
    let uv0 = pt / u.b.xy;
    let aspect = u.b.x / u.b.y;
    // slow overall drift and swell, like the old cross-fade
    let swell = 1.06 + 0.03 * sin(t * 0.05);
    let drift = vec2<f32>(sin(t * 0.031) * 0.03, cos(t * 0.023) * 0.03);
    let uv = (uv0 - 0.5) / swell + 0.5 + drift;
    // the smoke: a curl-noise flow pushes the fog along, in two staggered phases
    let q = vec2<f32>(uv.x * aspect, uv.y) * 1.4;
    let flow = curl(q + vec2<f32>(t * 0.015, -t * 0.01)) * (0.03 + 0.02 * energy);
    let speed = 0.045 + 0.04 * energy;
    let p0 = fract(t * speed);
    let p1 = fract(t * speed + 0.5);
    let d0 = dens(uv - flow * p0);
    let d1 = dens(uv - flow * p1 + vec2<f32>(0.013, 0.007));
    var d = mix(d0, d1, abs(1.0 - 2.0 * p0));
    // the breath: a warped fBm swells and thins the density, plus a slow whole-veil pulse
    let warp = fbm(q * 0.9 + vec2<f32>(t * 0.03, 0.0));
    let breath = (0.55 + 0.6 * fbm(q * 1.3 + vec2<f32>(warp * 1.8, t * 0.02)))
        * (0.78 + 0.22 * sin(t * 6.2832 / (7.0 - 2.5 * energy)));
    d = clamp(d * breath, 0.0, 1.0);
    // alpha shaped up (partial alpha reads weak on this window). Over the whole screen the fog
    // hugs the border: a band about a twelfth of the screen deep whose inner edge wanders with
    // the noise, so it reads as fog creeping in, not a frame; the rest stays almost clear.
    var m = 1.0;
    var glow = 0.0;
    if (u.a.w > 0.5) {
        let sz = u.b.xy;
        let dpt = min(min(pt.x, pt.y), min(sz.x - pt.x, sz.y - pt.y));
        let band = min(sz.x, sz.y) * 0.085;
        let wob = (fbm(q * 2.6 + vec2<f32>(t * 0.04, -t * 0.03)) - 0.5) * band * 1.0;
        let e = 1.0 - smoothstep(band * 0.1, max(band + wob, band * 0.3), dpt);
        m = 0.015 + 0.985 * pow(e, 1.5);
        // the violet glow hugs the very edge and swells with the sound
        let g = u.c.z;
        let gw = band * (0.45 + 0.45 * g);
        glow = exp(-dpt / gw) * (0.08 + 0.6 * g) * (0.88 + 0.12 * sin(t * 1.7 + warp * 3.0));
    }
    if (u.c.y > 0.0) {
        let lp = frag.xy / u.c.x;
        let dd = max(max(u.r.x - lp.x, lp.x - u.r.z), max(u.r.y - lp.y, lp.y - u.r.w));
        m = m * (1.0 - smoothstep(-u.c.y, 0.0, dd));
    }
    let alpha = clamp(pow(d, 0.75) * 1.35 * m * u.a.z, 0.0, 0.9);
    // fog near the glow picks up its colour
    let tint = clamp(glow * 1.5, 0.0, 0.6);
    let col = mix(mix(vec3<f32>(0.52, 0.48, 0.66), vec3<f32>(0.9, 0.88, 0.97), d), vec3<f32>(0.72, 0.55, 1.0), tint);
    let gl = clamp(glow * u.a.z, 0.0, 0.7);
    let violet = vec3<f32>(0.62, 0.40, 0.98);
    return vec4<f32>(col * alpha + violet * gl, clamp(alpha + gl * 0.55, 0.0, 0.92));
}
