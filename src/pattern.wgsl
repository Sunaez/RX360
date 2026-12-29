// The patterns behind the dashboard. They are a shader of their own because compiling them takes longer
// than everything else together, and most themes have none.

/// Three numbers from 0 to 1 that belong to a square of a grid, the same on every graphics card.
fn chance(square: vec2f, seed: u32) -> vec3f {
    var h = vec3u(vec2u(vec2i(square) + 4096), seed) * vec3u(1664525u, 1013904223u, 69069u) + 1013904223u;
    h.x += h.y * h.z; h.y += h.z * h.x; h.z += h.x * h.y;
    h ^= h >> vec3u(16u);
    h.x += h.y * h.z; h.y += h.z * h.x; h.z += h.x * h.y;
    return vec3f(h >> vec3u(8u)) / 16777216.0;
}

/// Something that lies about in the squares of a grid: where the point is seen from its middle, and its
/// size, which is 0 where there is none. It never reaches out of its square.
fn strewn(p: vec2f, square: f32, seed: u32, share: f32) -> vec3f {
    let at = floor(p / square);
    let c = chance(at, seed);
    let r = square * mix(0.20, 0.44, c.z);
    let middle = mix(vec2f(r + 1.0), vec2f(square - r - 1.0), c.xy);
    return vec3f(p - at * square - middle, select(0.0, r, fract(c.x * 7.0 + c.y * 13.0) < share));
}

fn turned(p: vec2f, by: f32) -> vec2f {
    return vec2f(p.x * cos(by) - p.y * sin(by), p.x * sin(by) + p.y * cos(by));
}

/// A soap bubble: thin in the middle, with light in its rim and on its shoulder.
fn bubble(b: vec3f, unit: f32) -> f32 {
    let r = b.z;
    if (r <= 0.0) { return 0.0; }
    let far = length(b.xy) / r;
    let shine = 1.0 - smoothstep(0.10, 0.30, length((b.xy / r - vec2f(-0.36, -0.44)) * vec2f(1.0, 1.35)));
    let below = pow(clamp(far, 0.0, 1.0), 6.0) * clamp(dot(b.xy / r, vec2f(0.5, 0.7)), 0.0, 1.0);
    return (0.10 + 0.55 * pow(clamp(far, 0.0, 1.0), 9.0) + 0.85 * shine + 0.45 * below) * clamp(0.5 - (far - 1.0) * r * unit, 0.0, 1.0);
}

/// A light that is out of focus.
fn blurred_light(b: vec3f, square: f32) -> f32 {
    if (b.z <= 0.0) { return 0.0; }
    let far = length(b.xy) / b.z;
    let strength = 0.22 + 0.5 * fract(b.z * 0.37);
    return strength * (0.72 + 0.28 * smoothstep(0.55, 0.95, far)) * (1.0 - smoothstep(0.93, 1.0, far));
}

fn flower(b: vec3f, unit: f32) -> f32 {
    if (b.z <= 0.0) { return 0.0; }
    let q = turned(b.xy, b.z * 1.7);
    let far = length(q) / b.z;
    let petal = 0.34 + 0.64 * pow(abs(cos(atan2(q.y, q.x) * 2.5)), 0.55);
    let edge = clamp(0.5 - (far - petal) * b.z * unit, 0.0, 1.0);
    // The petals are lighter towards their ends, and the middle stands apart.
    let gap = smoothstep(0.17, 0.21, far) + 1.0 - smoothstep(0.11, 0.14, far);
    return edge * (0.34 + 0.52 * far + 0.5 * (1.0 - smoothstep(0.11, 0.14, far))) * clamp(gap, 0.0, 1.0);
}

fn leaf(b: vec3f, unit: f32) -> f32 {
    if (b.z <= 0.0) { return 0.0; }
    let q = turned(b.xy, b.z * 2.3) / b.z;
    // Where two circles overlap.
    let d = length(vec2f(q.x, abs(q.y) + 0.78)) - 1.26;
    let edge = clamp(0.5 - d * b.z * unit, 0.0, 1.0);
    let rib = smoothstep(0.012, 0.035, abs(q.y));
    let veins = smoothstep(0.04, 0.12, abs(fract((q.x + abs(q.y) * 0.9) * 4.0) - 0.5));
    return edge * (0.42 + 0.30 * (0.5 + 0.5 * sign(q.y))) * (0.35 + 0.65 * rib) * (0.72 + 0.28 * veins);
}

/// Long sweeps of light, each with a bright upper edge that fades downwards.
fn ribbons(p: vec2f, size: vec2f) -> f32 {
    let x = p.x / size.x;
    var v = 0.0;
    for (var i = 0; i < 5; i++) {
        let n = f32(i);
        let y = size.y * (0.40 + 0.085 * n + 0.13 * sin(x * (2.6 + 0.35 * n) + 0.7 * n + 0.4) + 0.05 * sin(x * 6.1 - 1.3 * n));
        let d = p.y - y;
        let wide = 26.0 + 44.0 * (0.5 + 0.5 * sin(x * 3.0 + n * 1.9));
        v += select(exp(d / 1.6) * 0.55, 0.62 * exp(-d / 2.4) + 0.30 * exp(-d / wide), d > 0.0) * (0.45 + 0.55 * sin(x * 3.1416));
    }
    return v;
}

/// The distance to either of two shapes, which melt into one another.
fn joined(a: f32, b: f32) -> f32 {
    let h = max(16.0 - abs(a - b), 0.0) / 16.0;
    return min(a, b) - h * h * 4.0;
}

/// Clouds above rolling hills.
fn hills(p: vec2f, size: vec2f, unit: f32) -> f32 {
    var v = 0.0;
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let y = size.y * (0.66 + 0.10 * n) + 34.0 * sin(p.x / (250.0 - 34.0 * n) + 2.1 * n + 0.6) + 12.0 * sin(p.x / 97.0 + n);
        let d = p.y - y;
        v += clamp(0.5 + d * unit, 0.0, 1.0) * (0.10 + 0.42 * exp(-max(d, 0.0) / 34.0));
    }
    let wide = 430.0;
    let at = floor(p.x / wide);
    let c = chance(vec2f(at, 0.0), 5u);
    let q = p - vec2f((at + 0.38 + 0.24 * c.x) * wide, size.y * (0.07 + 0.30 * c.y));
    let k = 0.75 + 0.5 * c.z;
    var d = length(q) - 40.0 * k;
    d = joined(d, length(q - vec2f(-46.0, 14.0) * k) - 26.0 * k);
    d = joined(d, length(q - vec2f(46.0, 8.0) * k) - 32.0 * k);
    d = joined(d, length(q - vec2f(92.0, 20.0) * k) - 20.0 * k);
    d = joined(d, length(q - vec2f(-88.0, 24.0) * k) - 14.0 * k);
    // Clouds are flat below, and soft all round.
    d = max(d, q.y - 34.0 * k);
    return v + 0.60 * (1.0 - smoothstep(-13.0, 2.0, d)) * clamp(0.62 - q.y / (62.0 * k), 0.12, 1.0);
}

/// How much of a pattern covers this point. `p` is in design units, of which `unit` is the size in pixels.
/// `size` is that of the whole window.
fn pattern(which: f32, p: vec2f, size: vec2f, unit: f32) -> f32 {
    if (which > 6.5) {
        var v = 0.0;
        if (which < 7.5) {
            v = bubble(strewn(p, 236.0, 1u, 0.55), unit) + bubble(strewn(p + 60.0, 118.0, 2u, 0.42), unit) + bubble(strewn(p + 25.0, 52.0, 3u, 0.24), unit);
        } else if (which < 8.5) {
            v = blurred_light(strewn(p, 290.0, 1u, 0.62), 290.0) + blurred_light(strewn(p + 90.0, 170.0, 2u, 0.5), 170.0) + blurred_light(strewn(p + 40.0, 84.0, 3u, 0.3), 84.0);
        } else if (which < 9.5) {
            v = ribbons(p, size);
        } else if (which < 10.5) {
            v = hills(p, size, unit);
        } else if (which < 11.5) {
            v = flower(strewn(p, 210.0, 1u, 0.62), unit) + 0.8 * flower(strewn(p + 70.0, 104.0, 2u, 0.42), unit);
        } else {
            v = leaf(strewn(p, 200.0, 1u, 0.66), unit) + 0.8 * leaf(strewn(p + 55.0, 112.0, 2u, 0.5), unit);
        }
        return clamp(v, 0.0, 1.0);
    }
    let middle = size * vec2f(0.76, 0.82);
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

@fragment fn fs_pattern(o: Out) -> @location(0) vec4f {
    if (any(o.p < o.clip.xy) || any(o.p >= o.clip.xy + o.clip.zw)) { discard; }
    let uv = clamp((o.p - o.rect.xy) / o.rect.zw, vec2f(0.0), vec2f(1.0));
    let c = mix(o.c0, o.c1, uv.y);
    let unit = o.params.y;
    let a = c.a * pattern(o.params.x, (o.p - o.rect.xy) / unit, o.rect.zw / unit, unit);
    return vec4f(c.rgb * a, a);
}
