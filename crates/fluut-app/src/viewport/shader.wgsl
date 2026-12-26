// SPDX-License-Identifier: MIT OR Apache-2.0
// FluutCAM viewport (D13 §5): shaded faces, lines (edges, stock, toolpaths),
// gradient background, and the ID pass for picking (§5.2).

struct Uniforms {
    view_proj: mat4x4<f32>,
    // The eye (w = 1), or in the flat view the direction to it (w = 0).
    eye: vec4<f32>,
    base: vec4<f32>,       // face colour, linear
    accent: vec4<f32>,     // selection colour, linear
    bg_top: vec4<f32>,
    bg_bottom: vec4<f32>,
    palette: array<vec4<f32>, 8>, // line colours by tag
    rest: array<vec4<f32>, 4>,    // stock by rest class: off, rest, within, gouge
    clips: array<vec4<f32>, 8>,   // stock by toolpath
    // x: display chord, mm; y: world size of two pixels per unit of depth
    bias: vec4<f32>,
    // A section: the model's faces and edges and the simulated stock with
    // dot(xyz, p) > w are cut away (selection.z = 1).
    section: vec4<f32>,
    // The flat colour of the inside of the model seen through a section.
    cap: vec4<f32>,
    // x: picked face index + 1 (0 = none)
    // y: stock colouring: 0 plain, 1 rest class, 2 toolpath
    // z: 1 while a section is on
    selection: vec4<u32>,
};

// Per draw call (dynamic offset).
struct Draw {
    // x: brightness of lines; zw: shift of lines, in clip space
    style: vec4<f32>,
    // x: pick id of the draw (lines); faces encode their own
    id: vec4<u32>,
    // rgb: tint of a highlight redraw; a: how much of it
    tint: vec4<f32>,
    // lines: where the X and the Y of the scene go, and from where
    turn: vec4<f32>,
    shift: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var<uniform> d: Draw;

const FACE_LAYER: u32 = 0x10000000u;
const EDGE_LAYER: u32 = 0x30000000u;
// Line tags of the model's edges and wires (render.rs), which a section cuts.
const TAG_EDGE: u32 = 4u;
const TAG_WIRE: u32 = 5u;
// Stock vertices: this bit, then the tag (class in bits 16-17, toolpath + 1
// in bits 0-15).
const STOCK_BIT: u32 = 0x80000000u;

// The target is a plain RGBA8 texture that egui samples without conversion,
// so the shader writes sRGB-encoded values.
fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

// The direction from a point to the eye.
fn to_eye(world: vec3<f32>) -> vec3<f32> {
    return normalize(u.eye.xyz - world * u.eye.w);
}

struct MeshOut {
    // Invariant: a highlight redraws a face over itself at equal depth.
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) face: u32,
};

@vertex
fn vs_mesh(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) face: u32,
) -> MeshOut {
    var out: MeshOut;
    out.clip = u.view_proj * vec4<f32>(pos, 1.0);
    out.world = pos;
    out.normal = normal;
    out.face = face;
    return out;
}

// Whether a section cuts the point away.
fn cut(world: vec3<f32>) -> bool {
    return u.selection.z == 1u && dot(u.section.xyz, world) > u.section.w;
}

@fragment
fn fs_mesh(in: MeshOut) -> @location(0) vec4<f32> {
    let v = to_eye(in.world);
    // The true facing of the triangle, toward the eye, before any branch.
    var g = cross(dpdx(in.world), dpdy(in.world));
    g = select(g, -g, dot(g, v) < 0.0);
    // A section cuts the model and the simulated stock alike.
    if (cut(in.world)) {
        discard;
    }
    // Through a section the inside of the model or the stock shows: its
    // faces turn away from the eye. They take the flat cap colour, so the
    // cut reads solid.
    if (u.selection.z == 1u && dot(in.normal, g) < 0.0) {
        return vec4<f32>(to_srgb(mix(u.cap.rgb, d.tint.rgb, d.tint.a)), 1.0);
    }
    // Two-sided: light the side facing the eye.
    var n = normalize(in.normal);
    n = select(n, -n, dot(n, v) < 0.0);
    let key = normalize(vec3<f32>(-0.5, -0.7, 0.6));
    let diffuse = max(dot(n, key), 0.0) * 0.6 + max(dot(n, v), 0.0) * 0.25;
    let fill = mix(0.08, 0.25, 0.5 + 0.5 * n.z);
    let h = normalize(key + v);
    let spec = pow(max(dot(n, h), 0.0), 48.0) * 0.12;
    var base = u.base.rgb;
    if ((in.face & STOCK_BIT) != 0u) {
        let rest = (in.face >> 16u) & 3u;
        let tp = in.face & 0xFFFFu;
        if (u.selection.y == 1u && rest != 0u) {
            base = u.rest[rest].rgb;
        } else if (u.selection.y == 2u && tp != 0u) {
            base = u.clips[(tp - 1u) % 7u].rgb;
        }
    } else if (in.face + 1u == u.selection.x) {
        base = mix(base, u.accent.rgb, 0.6);
    }
    base = mix(base, d.tint.rgb, d.tint.a);
    let col = base * (diffuse + fill) + vec3<f32>(spec);
    return vec4<f32>(to_srgb(col), 1.0);
}

@fragment
fn fs_mesh_pick(in: MeshOut) -> @location(0) u32 {
    if (cut(in.world)) {
        discard;
    }
    return FACE_LAYER | in.face;
}

struct LineOut {
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) colour: vec3<f32>,
    @location(1) @interpolate(flat) pick: u32,
    @location(2) world: vec3<f32>,
    @location(3) @interpolate(flat) tag: u32,
};

// A model edge or wire that a section cuts away here.
fn line_cut(in: LineOut) -> bool {
    return (in.tag == TAG_EDGE || in.tag == TAG_WIRE) && cut(in.world);
}

@vertex
fn vs_line(
    @location(0) at: vec3<f32>,
    @location(1) tag: u32,
    @location(2) pick: u32,
) -> LineOut {
    var out: LineOut;
    // Artwork that is being dragged: its lines stay as they are, and the draw
    // says where they are now.
    let flat_pos = d.turn.xy * at.x + d.turn.zw * at.y + d.shift.xy;
    let pos = vec3<f32>(flat_pos, at.z);
    out.clip = u.view_proj * vec4<f32>(pos, 1.0);
    // Pull lines toward the eye along their own ray, so edges on faces stay
    // visible but edges behind them do not: by the display chord, or two
    // pixels at that depth (viewport/bias.rs, line_pull).
    let pull = max(u.bias.x, u.bias.y * out.clip.w);
    let near = u.view_proj * vec4<f32>(pos + to_eye(pos) * pull, 1.0);
    out.clip.z = near.z / near.w * out.clip.w;
    let lit = u.palette[min(tag, 7u)].rgb * d.style.x;
    out.colour = mix(lit, d.tint.rgb, d.tint.a);
    out.clip = vec4<f32>(out.clip.xy + d.style.zw * out.clip.w, out.clip.zw);
    out.pick = pick;
    out.world = pos;
    out.tag = tag;
    return out;
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4<f32> {
    if (line_cut(in)) {
        discard;
    }
    return vec4<f32>(to_srgb(in.colour), 1.0);
}

@fragment
fn fs_line_pick(in: LineOut) -> @location(0) u32 {
    if (line_cut(in)) {
        discard;
    }
    // Edges carry their own index; the stock box in their buffer has none.
    if (in.pick != 0u) {
        return EDGE_LAYER | (in.pick - 1u);
    }
    if (d.id.x == 0u) {
        discard;
    }
    return d.id.x;
}

struct BgOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) t: f32,
};

@vertex
fn vs_bg(@builtin(vertex_index) i: u32) -> BgOut {
    // One triangle covering the screen.
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    var out: BgOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.t = 0.5 + 0.5 * y;
    return out;
}

@fragment
fn fs_bg(in: BgOut) -> @location(0) vec4<f32> {
    return vec4<f32>(to_srgb(mix(u.bg_bottom.rgb, u.bg_top.rgb, clamp(in.t, 0.0, 1.0))), 1.0);
}
