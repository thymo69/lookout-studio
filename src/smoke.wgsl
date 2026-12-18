// Living mist: the four fog stills (one per channel of `fog`) are pushed around by a slow curl-noise
// flow (two staggered phases, so the restart never shows), swell and thin with a domain-warped fBm
// "breath", and cross-fade from one still to the next. Output is premultiplied alpha.

struct U {
    w: vec4<f32>,    // weight of each still
    a: vec4<f32>,    // time, energy, alpha, edge mask on (1) / off (0)
    b: vec4<f32>,    // screen size (points), this window's origin on the screen (points)
    c: vec4<f32>,    // pixels per point, feather (points; 0 = none), audio glow 0..1, seconds since the beat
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
    // Over the whole screen (edge mode) the border is a ring of pale cumulus: puffy billows that
    // lean in from the edge, lit near-white where they face the light (up and left) and soft
    // lavender in their creases, fading to clear inward. On each beat the ring swells a little and
    // a ripple runs along it; louder sound tints it a touch more lavender.
    if (u.a.w > 0.5) {
        let sz = u.b.xy;
        let dpt = min(min(pt.x, pt.y), min(sz.x - pt.x, sz.y - pt.y));
        let since = u.c.w;
        let beat = exp(-since * 6.0);
        let g = u.c.z;
        // wind from the orb: each beat is a gust that leaves the orb (top centre) and travels out
        // across the screen, so it reaches the near border first and the far corners last; the
        // louder the sound, the stronger it blows
        let orb = vec2<f32>(sz.x * 0.5, 150.0); // keep in step with ORB_Y
        let away = pt - orb;
        let dist = length(away);
        let dir = away / max(dist, 1.0);
        let arrive = since - dist / 1100.0;
        let gust = select(0.0, exp(-arrive * 4.0) * (1.0 - exp(-arrive * 40.0)), arrive > 0.0) * (0.45 + 0.9 * g);
        let band = min(sz.x, sz.y) * 0.055 * (1.0 + 0.3 * beat);
        let along = (pt.x + pt.y) / max(sz.x, sz.y);
        let ripple = sin(along * 26.0 - t * 5.0) * beat;
        // how near the edge, with the clouds' outline pushed in and out by the billows
        // churn, like smoke in a scrying orb: the clouds are pushed through a curl-noise swirl
        // that itself turns over time, twice over (folding in on itself), so they roil in place
        // rather than slide; the second fold turns the other way. The beat stirs it a little.
        // little twirls here and there: a few vortices, each born at a random spot along the
        // border, winding the mist into a spiral over a few seconds, then unwinding as it fades
        // the gust pushes the mist outward (sample from nearer the orb) and streaks it along the wind
        var tp = pt - dir * gust * band * 0.9;
        // Each twirl is a real vortex, like a curl of smoke rolling into itself: the mist spins
        // fastest at the core and slower outward, so whatever noise passes through is wound into
        // thin streaks spiralling in (several turns at the centre, a gentle bend at the rim).
        // A log-spiral of arms lights the streaks, with clear gaps between them. Four of them,
        // each living a few seconds at a random spot near the border, leaning into the screen.
        var arms = 0.0;
        var swirl = 0.0;
        for (var k = 0; k < 4; k++) {
            let kf = f32(k);
            let period = 7.0 + kf * 1.9;
            let ph = t / period + kf * 0.29;
            let cyc = floor(ph);
            let life = fract(ph);
            let h1 = hash(vec2<f32>(cyc, kf * 7.1));
            let h2 = hash(vec2<f32>(kf * 3.3, cyc + 1.7));
            let per = h1 * 4.0;
            let inset = band * (0.8 + 0.9 * h2);
            var cpos = vec2<f32>(0.0, 0.0);
            if (per < 1.0) { cpos = vec2<f32>(per * sz.x, inset); }
            else if (per < 2.0) { cpos = vec2<f32>(sz.x - inset, (per - 1.0) * sz.y); }
            else if (per < 3.0) { cpos = vec2<f32>((per - 2.0) * sz.x, sz.y - inset); }
            else { cpos = vec2<f32>(inset, (per - 3.0) * sz.y); }
            let rad = band * (1.5 + 1.0 * h2);
            let sgn = select(1.0, -1.0, (k & 1) == 1);
            // rolls up, holds, then frays out
            let env = smoothstep(0.0, 0.35, life) * (1.0 - smoothstep(0.7, 1.0, life));
            let rel = tp - cpos;
            let r = length(rel);
            // differential rotation: up to ~1.5 turns at the core, a slight bend at the rim
            let turn = sgn * env * (9.0 * exp(-r / (rad * 0.38)) + 0.8 * exp(-r * r / (rad * rad)))
                + sgn * t * 0.6 * exp(-r / (rad * 0.5));
            let cs = cos(turn);
            let sn = sin(turn);
            tp = cpos + vec2<f32>(rel.x * cs - rel.y * sn, rel.x * sn + rel.y * cs);
            // the spiral arms, winding inward, turning with the vortex
            let reach = exp(-r * r / (rad * rad * 1.3)) * env;
            let th = atan2(rel.y, rel.x);
            let spiral = th * sgn - log(max(r, 2.0) / rad) * 4.2 - t * 1.1 * sgn;
            let a = pow(0.5 + 0.5 * cos(spiral), 2.5) * smoothstep(rad * 0.04, rad * 0.25, r);
            arms = max(arms, a * reach);
            swirl = max(swirl, reach);
        }
        let c0 = vec2<f32>(tp.x / sz.x * aspect, tp.y / sz.y) * 3.2;
        let stir = 0.22 + 0.10 * beat + 0.06 * g;
        let w1 = curl(c0 * 0.7 + vec2<f32>(sin(t * 0.07), cos(t * 0.05)) * 1.3 + t * 0.03);
        let c1 = c0 + w1 * stir;
        let w2 = curl(c1 * 1.3 - vec2<f32>(cos(t * 0.09), sin(t * 0.06)) * 1.1 - t * 0.04);
        let cq = c1 - w2 * stir * 0.6 + flow * 0.4;
        let big = fbm(cq);
        let reach = band * (1.25 + 1.6 * (big - 0.5) + 0.35 * ripple - 0.35 * gust);
        let near = 1.0 - smoothstep(0.0, max(reach, band * 0.3), dpt);
        // puffy: a second, finer octave carves the round lobes; the edge is soft but defined
        // streaks: during a gust the fine lobes stretch along the wind
        let along_w = dot(cq, vec2<f32>(dir.x, dir.y));
        let across_w = dot(cq, vec2<f32>(-dir.y, dir.x));
        let stretched = vec2<f32>(along_w / (1.0 + 2.5 * gust), across_w);
        let lobes = mix(fbm(cq * 2.3 + vec2<f32>(3.1, 7.7)), fbm(stretched * 2.3 + vec2<f32>(3.1, 7.7) - dir * t * 0.3), clamp(gust, 0.0, 1.0));
        // a twirl lifts mist off the edge into its spiral: streaks where the arms are, clear gaps
        let edge_cloud = near * 0.85 + (lobes - 0.5) * 0.55 + (big - 0.5) * 0.4;
        let twirl_cloud = arms * (0.85 + 0.6 * (lobes - 0.5)) + swirl * 0.15;
        let cloud = smoothstep(0.30, 0.75, mix(edge_cloud, max(edge_cloud * 0.6, twirl_cloud), swirl));
        // light from the upper left: brighter where the density rises towards the light
        let ld = vec2<f32>(-0.06, -0.06);
        let lit = clamp(0.62 + (fbm(cq + ld) - big) * 3.0 + (fbm(cq * 2.3 + vec2<f32>(3.1, 7.7) + ld * 2.3) - lobes) * 1.8, 0.0, 1.0);
        let lavender = vec3<f32>(0.76, 0.72, 0.88);
        let white = vec3<f32>(0.985, 0.98, 1.0);
        // the spiral's streaks catch the light; its gaps stay in shade
        let col = mix(mix(lavender, white, clamp(lit + 0.5 * arms - 0.2 * swirl, 0.0, 1.0)), vec3<f32>(0.70, 0.62, 0.92), 0.25 * g + 0.15 * beat);
        // a faint lavender bloom right at the edge, breathing with the sound
        let bloom = exp(-dpt / (band * 0.35)) * (0.03 + 0.18 * g + 0.08 * beat);
        // light and see-through, like the reference: pale clouds over the screen, never a wall
        let alpha = clamp(cloud * cloud * (0.30 + 0.18 * d + 0.12 * arms) * u.a.z + bloom, 0.0, 0.6);
        return vec4<f32>(col * alpha, alpha);
    }
    // a small veil (behind panels and the line): the stills, feathered to its clip edge
    var m = 1.0;
    if (u.c.y > 0.0) {
        let lp = frag.xy / u.c.x;
        let dd = max(max(u.r.x - lp.x, lp.x - u.r.z), max(u.r.y - lp.y, lp.y - u.r.w));
        m = m * (1.0 - smoothstep(-u.c.y, 0.0, dd));
    }
    let alpha = clamp(pow(d, 0.75) * 1.35 * m * u.a.z, 0.0, 0.9);
    let col = mix(vec3<f32>(0.52, 0.48, 0.66), vec3<f32>(0.9, 0.88, 0.97), d);
    return vec4<f32>(col * alpha, alpha);
}
