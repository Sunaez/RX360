fn box_distance(p: vec2f, r: vec4f, radius: f32) -> f32 {
    let half = r.zw * 0.5;
    let q = abs(p - r.xy - half) - half + radius;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

/// How far a point is outside of an arc, which has parallel sides and corners that are a little round.
/// `turned` is how far it is around the ring from the middle of the arc.
fn arc_distance(far: f32, turned: f32, count: f32, r: f32) -> f32 {
    let soft = r * 0.03;
    let gap = r * select(0.062, 0.115, count < 5.0);
    let side = far * sin(clamp(3.14159265 / count - abs(turned), -1.5707963, 1.5707963)) - gap;
    let band = min(r * 0.925 - far, far - r * 0.70);
    let q = vec2f(soft - band, soft - side);
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - soft;
}

/// A ring of arcs, counted clockwise from the top. d.y is the one that is lit, or 8 for all of them, and d.x
/// is how much it shines. c0 is lit, c1 is not.
fn ring_of_light(o: Out, count: f32) -> vec4f {
    let r = o.params.z;
    let v = o.p - o.rect.xy - o.rect.zw * 0.5;
    let far = length(v);
    let turn = fract(atan2(v.x, -v.y) / 6.2831853 + 1.0) * count;
    let near = (fract(turn) - 0.5) * 6.2831853 / count;
    var lit = near;
    if (o.params.y < 7.5) {
        let off = turn - o.params.y - 0.5;
        lit = (off - count * round(off / count)) * 6.2831853 / count;
    }
    let dark = clamp(0.5 - arc_distance(far, near, count, r), 0.0, 1.0);
    let out = arc_distance(far, lit, count, r);
    let light = clamp(0.5 - out, 0.0, 1.0);
    // Like a lamp behind it: brightest along the middle, a little darker at the edges.
    let across = (far - r * 0.8125) / (r * 0.1125);
    let lamp = mix(o.c0.rgb, vec3f(1.0), 0.34 * o.params.x * exp(-across * across * 2.2)) * mix(1.0, 0.86, across * across);
    let dull = o.c1.rgb * mix(1.12, 0.88, uvy(o));
    let shine = o.params.x * 0.62 * exp(-max(out, 0.0) / (r * 0.085)) * clamp((r - far) / (r * 0.05), 0.0, 1.0);
    var c = vec4f(dull, 1.0) * dark * o.c1.a;
    let glow = clamp(shine, 0.0, 1.0) * o.c0.a;
    c = vec4f(o.c0.rgb, 1.0) * glow + c * (1.0 - glow);
    let a = light * o.c0.a;
    return vec4f(clamp(lamp, vec3f(0.0), vec3f(1.0)), 1.0) * a + c * (1.0 - a);
}

fn uvy(o: Out) -> f32 { return clamp((o.p.y - o.rect.y) / o.rect.w, 0.0, 1.0); }

/// A ball of brushed metal, lit from above on the left. c0 is its colour in the light and c1 in the shade.
fn orb(o: Out) -> vec4f {
    let r = o.params.z;
    let v = (o.p - o.rect.xy - o.rect.zw * 0.5) / r;
    let far = length(v);
    let n = vec3f(v, sqrt(max(1.0 - far * far, 0.0)));
    let sun = normalize(vec3f(-0.42, -0.72, 0.62));
    let half = normalize(sun + vec3f(0.0, 0.0, 1.0));
    var c = mix(o.c1.rgb, o.c0.rgb, smoothstep(-0.25, 0.95, dot(n, sun)));
    // What is below it throws some light back, and the edge turns away.
    c = c + vec3f(0.16) * smoothstep(0.35, 1.0, v.y) * smoothstep(0.55, 0.95, far);
    c = c * (1.0 - 0.38 * smoothstep(0.80, 1.0, far));
    c = c + vec3f(0.55) * pow(max(dot(n, half), 0.0), 26.0);
    let a = clamp((1.0 - far) * r + 0.5, 0.0, 1.0) * o.c0.a;
    return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)) * a, a);
}

@fragment fn fs(o: Out) -> @location(0) vec4f {
    let uv = clamp((o.p - o.rect.xy) / o.rect.zw, vec2f(0.0), vec2f(1.0));
    // Sampled before any early exit, as WGSL requires.
    let t = textureSample(tex, samp, uv);
    if (any(o.p < o.clip.xy) || any(o.p >= o.clip.xy + o.clip.zw)) { discard; }
    let d = o.params.xy;
    var c = mix(o.c0, o.c1, dot(uv, d) / (d.x + d.y));
    var cover = 0.0;
    if (o.params.w > 10.5) { return orb(o); }
    if (o.params.w > 8.5) {
        return ring_of_light(o, select(8.0, 4.0, o.params.w > 9.5));
    } else if (o.params.w > 7.5) {
        // Shine: light on the upper half that ends in a gentle curve, a glow from below, and a bright rim.
        let inside = -box_distance(o.p, o.rect, o.params.z);
        let bow = 0.50 - 0.09 * (uv.x - 0.5) * (uv.x - 0.5) * 4.0;
        let soft = 1.2 / o.rect.w;
        let upper = (1.0 - smoothstep(bow - soft, bow + soft, uv.y)) * mix(0.50, 0.15, clamp(uv.y / bow, 0.0, 1.0));
        let below = (uv - vec2f(0.5, 1.12)) * vec2f(1.0, 1.7);
        let lower = 0.34 * (1.0 - smoothstep(0.0, 0.85, length(below)));
        let rim = 0.34 * (1.0 - smoothstep(d.x, d.x * 1.9, inside)) * mix(1.0, 0.35, uv.y);
        cover = clamp(0.5 + inside, 0.0, 1.0) * clamp(max(upper, lower) + rim, 0.0, 1.0);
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
