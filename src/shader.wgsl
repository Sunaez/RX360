struct View { size: vec2f };
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var samp: sampler;
@group(1) @binding(0) var tex: texture_2d<f32>;

struct In {
    @builtin(vertex_index) vi: u32,
    @location(0) rect: vec4f,
    @location(1) clip: vec4f,
    @location(2) c0: vec4f,
    @location(3) c1: vec4f,
    @location(4) params: vec4f, // dir.xy, radius or blur, kind as in render.rs
};
struct Out {
    @builtin(position) pos: vec4f,
    @location(0) p: vec2f,
    @location(1) @interpolate(flat) rect: vec4f,
    @location(2) @interpolate(flat) clip: vec4f,
    @location(3) @interpolate(flat) c0: vec4f,
    @location(4) @interpolate(flat) c1: vec4f,
    @location(5) @interpolate(flat) params: vec4f,
};

@vertex fn vs(i: In) -> Out {
    let corner = vec2f(f32(i.vi & 1u), f32(i.vi >> 1u));
    // Room for the antialiased edge, or for a shadow's blur.
    var pad = 1.0;
    if (i.params.w == 2.0) { pad = i.params.z + 1.0; }
    let p = i.rect.xy - pad + corner * (i.rect.zw + 2.0 * pad);
    var o: Out;
    o.pos = vec4f(p.x / view.size.x * 2.0 - 1.0, 1.0 - p.y / view.size.y * 2.0, 0.0, 1.0);
    o.p = p; o.rect = i.rect; o.clip = i.clip; o.c0 = i.c0; o.c1 = i.c1; o.params = i.params;
    return o;
}

fn box_distance(p: vec2f, r: vec4f, radius: f32) -> f32 {
    let half = r.zw * 0.5;
    let q = abs(p - r.xy - half) - half + radius;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

/// How much of a pattern covers this point. `p` is in design units, of which `unit` is the size in pixels.
fn pattern(which: f32, p: vec2f, middle: vec2f, unit: f32) -> f32 {
    // How far outside the shape the point is.
    var d = 0.0;
    if (which < 1.5) { // dots
        d = length(fract(p / 26.0) * 26.0 - 13.0) - 2.6;
    } else if (which < 2.5) { // stripes
        d = abs(fract((p.x + p.y) / 60.0) * 60.0 - 30.0) * 0.7071 - 10.0;
    } else if (which < 3.5) { // squares
        let q = abs(fract(p / 58.0) * 58.0 - 29.0);
        d = 1.0 - (29.0 - max(q.x, q.y)) * 1.0;
    } else if (which < 4.5) { // rings
        d = abs(fract(length(p - middle) / 44.0) * 44.0 - 22.0) - 1.3;
    } else if (which < 5.5) { // waves
        d = abs(fract((p.y + sin(p.x / 62.0) * 13.0) / 36.0) * 36.0 - 18.0) - 1.3;
    } else { // hexagons
        let s = vec2f(1.0, 1.7320508);
        let h = p / 46.0;
        let a = fract(h / s) * s - s * 0.5;
        let b = fract((h - s * 0.5) / s) * s - s * 0.5;
        let c = abs(select(b, a, dot(a, a) < dot(b, b)));
        d = 1.0 - (0.5 - max(c.x, dot(c, s * 0.5))) * 46.0;
    }
    return clamp(0.5 - d * unit, 0.0, 1.0);
}

@fragment fn fs(o: Out) -> @location(0) vec4f {
    let uv = clamp((o.p - o.rect.xy) / o.rect.zw, vec2f(0.0), vec2f(1.0));
    // Sampled before any early exit, as WGSL requires.
    let t = textureSample(tex, samp, uv);
    if (any(o.p < o.clip.xy) || any(o.p >= o.clip.xy + o.clip.zw)) { discard; }
    let d = o.params.xy;
    var c = mix(o.c0, o.c1, dot(uv, d) / (d.x + d.y));
    var cover = 0.0;
    if (o.params.w > 6.5) {
        c = mix(o.c0, o.c1, uv.y);
        let unit = o.params.y;
        cover = pattern(d.x, o.p / unit, (o.rect.xy + o.rect.zw * vec2f(0.76, 0.82)) / unit, unit);
    } else if (o.params.w > 5.5) {
        let out = box_distance(o.p, o.rect, o.params.z);
        cover = clamp(0.5 - out, 0.0, 1.0) * clamp(0.5 + out + d.x, 0.0, 1.0);
    } else if (o.params.w > 4.5) {
        cover = smoothstep(0.0, d.x, -box_distance(o.p, o.rect, o.params.z));
    } else if (o.params.w > 1.5) {
        let blur = o.params.z;
        cover = 1.0 - smoothstep(-blur, blur, box_distance(o.p, o.rect, blur * 0.5));
    } else {
        cover = clamp(0.5 - box_distance(o.p, o.rect, o.params.z), 0.0, 1.0);
        if (o.params.w > 0.5) { c = c * t; }
    }
    let a = c.a * cover;
    return vec4f(c.rgb * a, a);
}

// Copies of what lies behind: one a little soft, one more so.
@group(2) @binding(0) var blurred: texture_2d<f32>;

/// Which way is out from the middle of a rounded box, for points near its edge.
fn outward(p: vec2f, r: vec4f, radius: f32) -> vec2f {
    let half = r.zw * 0.5;
    let off = p - r.xy - half;
    let q = abs(off) - half + radius;
    let corner = max(q, vec2f(0.0));
    let side = select(vec2f(0.0, 1.0), vec2f(1.0, 0.0), q.x > q.y);
    let n = select(side, corner / max(length(corner), 0.001), q.x > 0.0 && q.y > 0.0);
    return n * sign(off);
}

// A piece of clear glass with a rounded rim. c0.a and c1.a are how strongly it is tinted and lit;
// params are the size of a design unit, the opacity, the corner radius, and the kind.
@fragment fn fs_glass(o: Out) -> @location(0) vec4f {
    if (any(o.p < o.clip.xy) || any(o.p >= o.clip.xy + o.clip.zw)) { discard; }
    let unit = o.params.x;
    let d = box_distance(o.p, o.rect, o.params.z);
    let cover = clamp(0.5 - d, 0.0, 1.0) * o.params.y;
    let depth = max(-d, 0.0) / unit;
    let n = outward(o.p, o.rect, o.params.z);

    // The rim curves away like the edge of a lens, so near it one sees what lies further in.
    let small = min(o.rect.z, o.rect.w) / unit;
    let rim = min(24.0, small * 0.34);
    let x = 1.0 - clamp(depth / rim, 0.0, 1.0);
    let bend = (1.0 - sqrt(max(1.0 - x * x, 0.0))) * rim * 3.4 * unit;
    let mid = o.rect.xy + o.rect.zw * 0.5;
    // The rest is ever so slightly a magnifier.
    let at = mix(o.p, mid, 0.03) - n * bend;
    let split = n * bend * 0.10;
    let near = vec3f(
        textureSampleLevel(tex, samp, (at + split) / view.size, 0.0).r,
        textureSampleLevel(tex, samp, at / view.size, 0.0).g,
        textureSampleLevel(tex, samp, (at - split) / view.size, 0.0).b);
    let far = textureSampleLevel(blurred, samp, at / view.size, 0.0).rgb;
    var c = mix(far, near, 0.45 + 0.45 * x);
    // Colours seen through it are richer than they are.
    c = max(mix(vec3f(dot(c, vec3f(0.30, 0.59, 0.11))), c, 1.35), vec3f(0.0));

    let uv = clamp((o.p - o.rect.xy) / o.rect.zw, vec2f(0.0), vec2f(1.0));
    let tint = mix(o.c0.rgb, o.c1.rgb, (uv.x + uv.y) * 0.5);
    c = mix(c, tint, o.c0.a * (1.0 - 0.60 * x * x));
    // White writing has to stay readable over a bright background.
    let bright = dot(c, vec3f(0.30, 0.59, 0.11));
    c = c * min(1.0, 0.50 / max(bright, 0.001) * 0.75 + 0.25);

    // Light from the top left runs along the rim and leaves again at the opposite corner.
    let light = dot(n, vec2f(-0.55, -0.835));
    let lit = o.c1.a;
    let line = 1.0 - smoothstep(0.5, 1.7, depth);
    let glow = exp(-depth / 3.2);
    let gleam = line * (0.10 + 0.85 * pow(abs(light), 2.6)) * (0.75 + 0.5 * lit) + glow * (0.26 * pow(abs(light), 3.0) + 0.12 * lit);
    let sheen = 0.07 * (1.0 - smoothstep(0.0, 0.55, uv.y)) * (1.0 - x);
    if (o.params.w > 3.5) {
        // Only the rim, for laying over a picture.
        let a = clamp(gleam, 0.0, 1.0) * cover;
        return vec4f(vec3f(a), a);
    }
    c = c * (1.0 - 0.30 * exp(-depth / 9.0) * max(-light, 0.0)) + vec3f(gleam + sheen);
    return vec4f(min(c, vec3f(1.0)) * cover, cover);
}

@vertex fn vs_all(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

/// A soft copy of a picture along one direction. `size` is that of the picture being made.
fn smear(pos: vec4f, dir: vec2f, size: vec2f) -> vec4f {
    var c = vec4f(0.0);
    var total = 0.0;
    for (var i = -7; i <= 7; i++) {
        let w = exp(-f32(i * i) / 18.0);
        c += w * textureSampleLevel(tex, samp, (pos.xy + dir * f32(i)) / size, 0.0);
        total += w;
    }
    return c / total;
}
// The first of the two passes also makes it half as large.
@fragment fn fs_across(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return smear(pos, vec2f(1.0, 0.0), max(floor(vec2f(textureDimensions(tex)) * 0.5), vec2f(1.0)));
}
@fragment fn fs_down(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return smear(pos, vec2f(0.0, 1.0), vec2f(textureDimensions(tex)));
}
