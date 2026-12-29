// What every shader starts with: it is put in front of `shader.wgsl` and `pattern.wgsl`.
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
