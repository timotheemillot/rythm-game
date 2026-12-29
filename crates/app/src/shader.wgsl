// Tout l'écran est fait d'un seul type d'objet : un rectangle arrondi, plein ou rempli par un glyphe.

struct Screen { size: vec2f, pad: vec2f }
@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct Instance {
    @location(0) rect: vec4f,    // x, y, largeur, hauteur en pixels
    @location(1) uv: vec4f,      // dans l'atlas ; largeur nulle = rectangle plein
    @location(2) top: vec4f,
    @location(3) bottom: vec4f,
    @location(4) shape: vec2f,   // rayon des coins, douceur du bord
}

struct Varying {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
    @location(1) uv: vec2f,
    @location(2) local: vec2f,
    @location(3) @interpolate(flat) half_size: vec2f,
    @location(4) @interpolate(flat) shape: vec3f,
}

@vertex
fn vs(@builtin(vertex_index) index: u32, i: Instance) -> Varying {
    let corner = vec2f(f32(index & 1u), f32(index >> 1u));
    let is_text = i.uv.z > 0.0;
    let grow = select(i.shape.y * 0.5, 0.0, is_text);
    let half_size = i.rect.zw * 0.5;
    let local = (corner * 2.0 - 1.0) * (half_size + grow);
    let p = i.rect.xy + half_size + local;
    var out: Varying;
    out.position = vec4f(p.x / screen.size.x * 2.0 - 1.0, 1.0 - p.y / screen.size.y * 2.0, 0.0, 1.0);
    out.color = mix(i.top, i.bottom, corner.y);
    out.uv = i.uv.xy + corner * i.uv.zw;
    out.local = local;
    out.half_size = half_size;
    out.shape = vec3f(min(i.shape.x, min(half_size.x, half_size.y)), max(i.shape.y, 1.0), select(0.0, 1.0, is_text));
    return out;
}

@fragment
fn fs(v: Varying) -> @location(0) vec4f {
    let glyph = textureSampleLevel(atlas, atlas_sampler, v.uv, 0.0).r;
    let q = abs(v.local) - v.half_size + v.shape.x;
    let distance = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - v.shape.x;
    let edge = clamp(0.5 - distance / v.shape.y, 0.0, 1.0);
    let coverage = select(edge * edge * (3.0 - 2.0 * edge), glyph, v.shape.z > 0.5);
    return vec4f(v.color.rgb, v.color.a * coverage);
}
