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
    @location(4) params: vec4f, // dir.xy, radius or blur, kind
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
    let pad = select(1.0, i.params.z + 1.0, i.params.w > 1.5);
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

@fragment fn fs(o: Out) -> @location(0) vec4f {
    let uv = clamp((o.p - o.rect.xy) / o.rect.zw, vec2f(0.0), vec2f(1.0));
    // Sampled before any early exit, as WGSL requires.
    let t = textureSample(tex, samp, uv);
    if (any(o.p < o.clip.xy) || any(o.p >= o.clip.xy + o.clip.zw)) { discard; }
    let d = o.params.xy;
    var c = mix(o.c0, o.c1, dot(uv, d) / (d.x + d.y));
    var cover = 0.0;
    if (o.params.w > 1.5) {
        let blur = o.params.z;
        cover = 1.0 - smoothstep(-blur, blur, box_distance(o.p, o.rect, blur * 0.5));
    } else {
        cover = clamp(0.5 - box_distance(o.p, o.rect, o.params.z), 0.0, 1.0);
        if (o.params.w > 0.5) { c = c * t; }
    }
    let a = c.a * cover;
    return vec4f(c.rgb * a, a);
}
