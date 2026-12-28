mod atlas;
mod lines;
pub mod split;

use glow::HasContext;
use last_harvest_game::scene3d::{Card, CardScene, MAX_FLASHES};
use last_harvest_game::{Canvas, SCREEN_H, SCREEN_W, Shape, art};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// OpenGL 3.3 core (macOS).
    Desktop,
    /// OpenGL ES 3.0 (Mali on the device).
    Gles,
}

const VERT: &str = r#"
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec2 a_local;
layout(location = 2) in vec4 a_color;
layout(location = 3) in float a_kind;
layout(location = 4) in vec2 a_uv;
uniform vec2 u_size;
out vec2 v_local;
out vec4 v_color;
out float v_kind;
out vec2 v_uv;
// Centroid: with MSAA, an edge pixel would otherwise sample past the sprite's edge.
centroid out vec2 v_art;
void main() {
    gl_Position = vec4(a_pos.x / u_size.x * 2.0 - 1.0, 1.0 - a_pos.y / u_size.y * 2.0, 0.0, 1.0);
    v_local = a_local;
    v_color = a_color;
    v_kind = a_kind;
    v_uv = a_uv;
    v_art = a_uv;
}
"#;

const FRAG: &str = r#"
in vec2 v_local;
in vec4 v_color;
in float v_kind;
in highp vec2 v_uv;
centroid in highp vec2 v_art;
uniform sampler2D u_atlas;
uniform sampler2D u_art;
out vec4 o_color;
void main() {
    if (v_kind > 2.5) {
        o_color = texture(u_art, v_art) * v_color;
        return;
    }
    if (v_kind > 1.5) {
        o_color = texture(u_atlas, v_uv) * v_color;
        return;
    }
    float a = 1.0;
    if (v_kind > 0.5) {
        float d = length(v_local);
        a = 1.0 - smoothstep(1.0 - fwidth(d), 1.0, d);
    }
    o_color = vec4(v_color.rgb, v_color.a * a);
}
"#;

const CARD_VERT: &str = r#"
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in vec3 a_normal;
layout(location = 3) in vec4 a_tint;
#ifdef ALPHA
layout(location = 4) in float a_alpha;
out float v_alpha;
#endif
uniform mat4 u_view_proj;
#ifdef FLASH
uniform vec3 u_flash_pos[4];
uniform vec3 u_flash_color[4];
uniform float u_flash_range[4];
uniform int u_flash_count;
out vec3 v_flash;
#endif
uniform vec3 u_light;
out vec3 v_world;
centroid out vec2 v_uv;
out float v_facing;
#ifdef TINT
out vec4 v_tint;
#endif
void main() {
    gl_Position = u_view_proj * vec4(a_pos, 1.0);
    v_world = a_pos;
    v_uv = a_uv;
#ifdef TINT
    v_tint = a_tint;
#endif
#ifdef ALPHA
    v_alpha = a_alpha;
#endif
    vec3 n = normalize(a_normal);
    v_facing = 0.45 + 0.55 * abs(dot(n, normalize(u_light - a_pos)));
#ifdef FLASH
    // Flashes are lit per vertex: they are brief and wide, and the device's GPU is short on fill rate.
    vec3 flash = vec3(0.0);
    for (int i = 0; i < u_flash_count; i++) {
        vec3 f = u_flash_pos[i] - a_pos;
        float fd = length(f);
        float k = clamp(1.0 - fd / max(u_flash_range[i], 1e-3), 0.0, 1.0);
        flash += u_flash_color[i] * k * k * (0.45 + 0.55 * abs(dot(n, f / max(fd, 1e-3))));
    }
    v_flash = flash;
#endif
}
"#;

const CARD_FRAG: &str = r#"
in vec3 v_world;
centroid in highp vec2 v_uv;
in float v_facing;
#ifdef TINT
in vec4 v_tint;
#endif
#ifdef FLASH
in vec3 v_flash;
#endif
#ifdef ALPHA
in float v_alpha;
#endif
uniform sampler2D u_art;
uniform vec3 u_eye;
// Shared with the vertex shader, so its precision must match there.
uniform highp vec3 u_light;
uniform vec3 u_light_color;
uniform float u_light_range;
uniform vec3 u_ambient;
uniform float u_saturation;
uniform vec3 u_fog;
uniform vec2 u_fog_range;
out vec4 o_color;
void main() {
    vec4 t = texture(u_art, v_uv);
    if (t.a < 0.5) discard;
#ifdef TINT
    vec3 base = t.rgb * v_tint.rgb;
    float glow = v_tint.a;
#else
    vec3 base = t.rgb;
    float glow = 0.0;
#endif
    vec3 to = u_light - v_world;
    float d = length(to);
    float reach = clamp(1.0 - d / u_light_range, 0.0, 1.0);
    vec3 light = u_ambient + u_light_color * reach * reach * v_facing * 1.6;
#ifdef FLASH
    light += v_flash;
#endif
    vec3 lit = mix(base * light, base, min(glow, 1.0));
    if (u_saturation < 0.99) {
        lit = mix(vec3(dot(lit, vec3(0.3, 0.59, 0.11))), lit, u_saturation);
    }
    float fog = smoothstep(u_fog_range.x, u_fog_range.y, length(v_world - u_eye)) * max(1.0 - 0.7 * glow, 0.0);
#ifdef ALPHA
    o_color = vec4(mix(lit, u_fog, fog), v_alpha);
#else
    o_color = vec4(mix(lit, u_fog, fog), 1.0);
#endif
}
"#;

/// Position, uv, normal, then tint and glow.
const CARD_FLOATS: usize = 12;
/// A see-through card's vertex: an opaque one's, then its alpha.
const CLEAR_FLOATS: usize = CARD_FLOATS + 1;

const FLOATS_PER_VERT: usize = 11;
const KIND_RECT: f32 = 0.0;
const KIND_CIRCLE: f32 = 1.0;
const KIND_TEXTURE: f32 = 2.0;
const KIND_ART: f32 = 3.0;
const UV_INSET: f32 = 0.01;
/// A sheet of the art texture is twice the packed one's width: the right half holds the pictures with a line around
/// them. The texture's sheets are side by side, as devices take no taller one.
const ART_W: u32 = 2 * art::ATLAS_W;

pub struct Renderer {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    u_size: Option<glow::UniformLocation>,
    verts: Vec<f32>,
    /// The rectangle 2D shapes are cut to, from the canvas's last `Shape::Clip`.
    clip: Option<[f32; 4]>,
    atlas: atlas::Atlas,
    texture: glow::Texture,
    art: glow::Texture,
    /// The data set the art texture was loaded from.
    art_set: u32,
    /// The art texture's pixels when a host set its own.
    own_art: Option<Vec<u8>>,
    lines: lines::Lines,
    /// Whether the pictures the data outlines are in `lines` yet.
    lined: bool,
    /// How many sheets the art texture has.
    sheets: usize,
    /// The card shader by [tinted][flash]: most cards are neither, and the device's GPU is short on fill rate,
    /// so the plain variant skips the per-pixel tint and the flash lighting.
    card_programs: [[CardProgram; 2]; 2],
    card_vao: glow::VertexArray,
    card_vbo: glow::Buffer,
    card_ibo: glow::Buffer,
    /// How many cards the index buffer covers.
    card_capacity: usize,
    /// The see-through card shader, tinted, by [flash].
    clear_programs: [CardProgram; 2],
    clear_vao: glow::VertexArray,
    clear_vbo: glow::Buffer,
    batch: CardBatch,
}

/// One frame's cards as the renderer draws them: opaque vertices, plain cards first, then the see-through cards'
/// sorted farthest from the eye first, veiled figures' last. Kept between frames so building one allocates nothing.
#[derive(Default)]
pub struct CardBatch {
    pub opaque: Vec<f32>,
    /// Opaque cards with no tint or glow, at the front of `opaque`.
    pub plain: usize,
    pub clear: Vec<f32>,
    /// How many see-through cards, at the end of `clear`, are veiled figures'.
    pub veiled: usize,
    /// How many sheets the art texture has past the first.
    pub more_sheets: usize,
    order: Vec<(bool, f32, u32)>,
}

impl CardBatch {
    pub fn opaque_cards(&self) -> usize {
        self.opaque.len() / (CARD_FLOATS * 4)
    }

    pub fn clear_cards(&self) -> usize {
        self.clear.len() / (CLEAR_FLOATS * 4)
    }

    /// Fills the batch from `cards` seen from `eye`. `lined` gives a card with a line its picture's part of the art
    /// texture.
    pub fn build(
        &mut self,
        cards: &[Card],
        eye: last_harvest_game::scene3d::Vec3,
        mut lined: impl FnMut(&Card) -> Placed,
    ) {
        let sheets = 1 + self.more_sheets;
        let mut push_card = |out: &mut Vec<f32>, card: &Card, alpha: Option<f32>| {
            if card.line > 0.0 {
                let (corners, uv) = lined(card);
                push_card(
                    out,
                    &Card {
                        corners,
                        uv,
                        ..*card
                    },
                    alpha,
                    sheets,
                );
            } else {
                let [u0, v0, u1, v1] = card.uv;
                let uv = [u0 * 0.5, v0, u1 * 0.5, v1];
                push_card(out, &Card { uv, ..*card }, alpha, sheets);
            }
        };
        self.opaque.clear();
        self.clear.clear();
        self.order.clear();
        let plain = |c: &&Card| c.tint == [1.0; 3] && c.glow == 0.0 && c.alpha >= 1.0;
        let tinted = |c: &&Card| !plain(c) && c.alpha >= 1.0;
        self.plain = 0;
        for card in cards.iter().filter(plain) {
            push_card(&mut self.opaque, card, None);
            self.plain += 1;
        }
        for card in cards.iter().filter(tinted) {
            push_card(&mut self.opaque, card, None);
        }
        for (i, card) in cards.iter().enumerate().filter(|(_, c)| c.alpha < 1.0) {
            let [a, b, c, d] = card.corners;
            let far = ((a + b + c + d) * 0.25).distance_squared(eye);
            self.order.push((card.veil, far, i as u32));
        }
        self.veiled = self.order.iter().filter(|o| o.0).count();
        self.order
            .sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
        for &(_, _, i) in &self.order {
            push_card(
                &mut self.clear,
                &cards[i as usize],
                Some(cards[i as usize].alpha),
            );
        }
    }
}

/// Where a card with a line goes, and its part of the art texture.
type Placed = ([last_harvest_game::scene3d::Vec3; 4], [f32; 4]);

/// The art texture's part for a card with a line, whose picture `lines` keeps; without room for it, the picture alone,
/// and false.
fn placed(lines: &mut lines::Lines, pixels: &[u8], card: &Card) -> (Placed, bool) {
    let (aw, ah, line) = (art::ATLAS_W as f32, art::ATLAS_H as f32, card.line);
    let [u0, v0, u1, v1] = card.uv;
    let (x0, y0) = (u0 * aw + line, v0 * ah + line);
    let (x1, y1) = (u1 * aw - line, v1 * ah);
    let rect = [x0, y0, x1 - x0, y1 - y0].map(|v| v.round() as u16);
    let over = |[x, y, w, h]: [f32; 4]| {
        let (tw, th) = (ART_W as f32, art::ATLAS_H as f32);
        [x / tw, y / th, (x + w) / tw, (y + h) / th]
    };
    if let Some([x, y, w, h]) = lines.place(pixels, rect, line) {
        let at = [x + art::ATLAS_W as usize, y, w, h];
        return ((card.corners, over(at.map(|v| v as f32))), true);
    }
    let [w, h] = [rect[2] as f32, rect[3] as f32];
    let [a, b, c, d] = card.corners;
    let across = (b - a) * (line / (w + 2.0 * line));
    let down = (d - a) * (line / (h + line));
    let corners = [a + across + down, b - across + down, c - across, d + across];
    ((corners, over(rect.map(f32::from))), false)
}

/// `uv` drawn in a hair from its edges, where rounding can sample past them.
fn inside([u0, v0, u1, v1]: [f32; 4]) -> [f32; 4] {
    let inset = |a: f32, b: f32, size: u32| {
        let by = (UV_INSET / size as f32).min((b - a).abs() / 2.0);
        (a + by * (b - a).signum(), b - by * (b - a).signum())
    };
    let ((u0, u1), (v0, v1)) = (inset(u0, u1, ART_W), inset(v0, v1, art::ATLAS_H));
    [u0, v0, u1, v1]
}

/// `uv` on sheets one above the other, as part of the texture that has `sheets` side by side.
fn beside([u0, v0, u1, v1]: [f32; 4], sheets: usize) -> [f32; 4] {
    let (sheet, all) = (((v0 + v1) / 2.0).floor(), sheets as f32);
    [
        (u0 + sheet) / all,
        v0 - sheet,
        (u1 + sheet) / all,
        v1 - sheet,
    ]
}

fn push_card(out: &mut Vec<f32>, card: &Card, alpha: Option<f32>, sheets: usize) {
    let [u0, v0, u1, v1] = beside(inside(card.uv), sheets);
    let uvs = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    let n = card.normal.to_array();
    let [r, g, b] = card.tint;
    for (corner, uv) in card.corners.iter().zip(uvs) {
        let p = corner.to_array();
        out.extend_from_slice(&[
            p[0], p[1], p[2], uv[0], uv[1], n[0], n[1], n[2], r, g, b, card.glow,
        ]);
        out.extend(alpha);
    }
}

/// A card shader and its uniforms' locations; a variant without flashes has none for them.
struct CardProgram {
    program: glow::Program,
    view_proj: Option<glow::UniformLocation>,
    eye: Option<glow::UniformLocation>,
    light: Option<glow::UniformLocation>,
    light_color: Option<glow::UniformLocation>,
    light_range: Option<glow::UniformLocation>,
    flash_pos: Option<glow::UniformLocation>,
    flash_color: Option<glow::UniformLocation>,
    flash_range: Option<glow::UniformLocation>,
    flash_count: Option<glow::UniformLocation>,
    ambient: Option<glow::UniformLocation>,
    saturation: Option<glow::UniformLocation>,
    fog: Option<glow::UniformLocation>,
    fog_range: Option<glow::UniformLocation>,
}

impl CardProgram {
    unsafe fn new(gl: &glow::Context, program: glow::Program) -> Self {
        unsafe {
            let loc = |name| gl.get_uniform_location(program, name);
            gl.use_program(Some(program));
            gl.uniform_1_i32(loc("u_art").as_ref(), 1);
            Self {
                program,
                view_proj: loc("u_view_proj"),
                eye: loc("u_eye"),
                light: loc("u_light"),
                light_color: loc("u_light_color"),
                light_range: loc("u_light_range"),
                flash_pos: loc("u_flash_pos"),
                flash_color: loc("u_flash_color"),
                flash_range: loc("u_flash_range"),
                flash_count: loc("u_flash_count"),
                ambient: loc("u_ambient"),
                saturation: loc("u_saturation"),
                fog: loc("u_fog"),
                fog_range: loc("u_fog_range"),
            }
        }
    }

    unsafe fn set(&self, gl: &glow::Context, scene: &CardScene, view_proj: &[f32; 16]) {
        unsafe {
            gl.uniform_matrix_4_f32_slice(self.view_proj.as_ref(), false, view_proj);
            gl.uniform_3_f32_slice(self.eye.as_ref(), &scene.eye.to_array());
            gl.uniform_3_f32_slice(self.light.as_ref(), &scene.light.to_array());
            gl.uniform_3_f32_slice(self.light_color.as_ref(), &scene.light_color);
            gl.uniform_1_f32(self.light_range.as_ref(), scene.light_range);
            let mut pos = [0.0; 3 * MAX_FLASHES];
            let mut color = [0.0; 3 * MAX_FLASHES];
            let mut range = [0.0; MAX_FLASHES];
            for (i, f) in scene.flashes.iter().take(MAX_FLASHES).enumerate() {
                pos[i * 3..i * 3 + 3].copy_from_slice(&f.pos.to_array());
                color[i * 3..i * 3 + 3].copy_from_slice(&f.color);
                range[i] = f.range;
            }
            gl.uniform_3_f32_slice(self.flash_pos.as_ref(), &pos);
            gl.uniform_3_f32_slice(self.flash_color.as_ref(), &color);
            gl.uniform_1_f32_slice(self.flash_range.as_ref(), &range);
            gl.uniform_1_i32(
                self.flash_count.as_ref(),
                scene.flashes.len().min(MAX_FLASHES) as i32,
            );
            gl.uniform_3_f32_slice(self.ambient.as_ref(), &scene.ambient);
            gl.uniform_1_f32(self.saturation.as_ref(), scene.saturation);
            gl.uniform_3_f32_slice(self.fog.as_ref(), &scene.fog);
            gl.uniform_2_f32_slice(self.fog_range.as_ref(), &scene.fog_range);
        }
    }
}

/// `headers` go before the vertex and the fragment shader's sources.
unsafe fn link(
    gl: &glow::Context,
    headers: [&str; 2],
    vert: &str,
    frag: &str,
) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        let mut shaders = Vec::new();
        for ((kind, src), header) in [(glow::VERTEX_SHADER, vert), (glow::FRAGMENT_SHADER, frag)]
            .into_iter()
            .zip(headers)
        {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, &format!("{header}{src}"));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            shaders.push(shader);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        for shader in shaders {
            gl.detach_shader(program, shader);
            gl.delete_shader(shader);
        }
        Ok(program)
    }
}

/// Whether the art texture fits a device that draws textures up to `most` pixels a side.
fn check_size(most: i32) -> Result<(), String> {
    let need = [ART_W * art::SHEETS as u32, art::ATLAS_H];
    if need.iter().all(|&side| side as i32 <= most) {
        return Ok(());
    }
    Err(format!(
        "the game's sprites are a {}x{} texture, but this device's graphics take at most {most}x{most}",
        need[0], need[1]
    ))
}

impl Renderer {
    pub fn new(gl: &glow::Context, profile: Profile) -> Result<Self, String> {
        // World positions are in tiles, which mediump can't place finely across a big map.
        let [vert, frag] = match profile {
            Profile::Desktop => ["#version 330 core\n"; 2],
            Profile::Gles => [
                "#version 300 es\nprecision highp float;\n",
                "#version 300 es\nprecision mediump float;\n",
            ],
        };
        unsafe {
            check_size(gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE))?;
            let program = link(gl, [vert, frag], VERT, FRAG)?;
            let card = |defines: &str| {
                link(
                    gl,
                    [&format!("{vert}{defines}"), &format!("{frag}{defines}")],
                    CARD_VERT,
                    CARD_FRAG,
                )
                .map(|p| CardProgram::new(gl, p))
            };
            let card_programs = [
                [card("")?, card("#define FLASH\n")?],
                [
                    card("#define TINT\n")?,
                    card("#define TINT\n#define FLASH\n")?,
                ],
            ];
            let clear_programs = [
                card("#define TINT\n#define ALPHA\n")?,
                card("#define TINT\n#define ALPHA\n#define FLASH\n")?,
            ];
            let card_vao = gl.create_vertex_array()?;
            let card_vbo = gl.create_buffer()?;
            let card_ibo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(card_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(card_vbo));
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(card_ibo));
            for (loc, size, offset) in [(0, 3, 0), (1, 2, 3), (2, 3, 5), (3, 4, 8)] {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(
                    loc,
                    size,
                    glow::FLOAT,
                    false,
                    (CARD_FLOATS * 4) as i32,
                    offset * 4,
                );
            }
            let clear_vao = gl.create_vertex_array()?;
            let clear_vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(clear_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(clear_vbo));
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(card_ibo));
            for (loc, size, offset) in [(0, 3, 0), (1, 2, 3), (2, 3, 5), (3, 4, 8), (4, 1, 12)] {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(
                    loc,
                    size,
                    glow::FLOAT,
                    false,
                    (CLEAR_FLOATS * 4) as i32,
                    offset * 4,
                );
            }

            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = (FLOATS_PER_VERT * 4) as i32;
            for (loc, size, offset) in [(0, 2, 0), (1, 2, 2), (2, 4, 4), (3, 1, 8), (4, 2, 9)] {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, size, glow::FLOAT, false, stride, offset * 4);
            }

            let atlas = atlas::Atlas::build()?;
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            let size = atlas::SIZE as i32;
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                size,
                size,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&atlas.rgba)),
            );
            gl.generate_mipmap(glow::TEXTURE_2D);
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR_MIPMAP_LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            let art = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(art));
            let pixels = art::pixels();
            let sheets = pixels.len() / art::SHEET;
            allocate(gl, sheets);
            load_sheets(gl, &pixels);
            for (param, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, param, value as i32);
            }
            gl.use_program(Some(program));
            gl.uniform_1_i32(gl.get_uniform_location(program, "u_atlas").as_ref(), 0);
            gl.uniform_1_i32(gl.get_uniform_location(program, "u_art").as_ref(), 1);

            let u_size = gl.get_uniform_location(program, "u_size");
            Ok(Self {
                program,
                vao,
                vbo,
                u_size,
                verts: Vec::new(),
                clip: None,
                atlas,
                texture,
                art,
                art_set: last_harvest_game::data::set_number(),
                own_art: None,
                lines: lines::Lines::default(),
                lined: false,
                card_programs,
                card_vao,
                card_vbo,
                card_ibo,
                card_capacity: 0,
                clear_programs,
                clear_vao,
                clear_vbo,
                sheets,
                batch: CardBatch {
                    more_sheets: sheets - 1,
                    ..CardBatch::default()
                },
            })
        }
    }

    /// Replaces the art texture's pixels; `pixels` is whole sheets, at most `art::SHEETS`.
    pub fn set_art(&mut self, gl: &glow::Context, pixels: &[u8]) {
        assert!((1..=art::SHEETS).any(|n| pixels.len() == n * art::SHEET));
        self.load_art(gl, pixels);
        self.own_art = Some(pixels.to_vec());
    }

    fn load_art(&mut self, gl: &glow::Context, pixels: &[u8]) {
        self.lines.clear();
        self.lined = false;
        let sheets = pixels.len() / art::SHEET;
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.art));
            if sheets != self.sheets {
                allocate(gl, sheets);
                (self.sheets, self.batch.more_sheets) = (sheets, sheets - 1);
            }
            load_sheets(gl, pixels);
        }
    }

    /// Loads the sprites again once another data set is in use.
    fn follow_data(&mut self, gl: &glow::Context) {
        let now = last_harvest_game::data::set_number();
        if now != self.art_set {
            self.art_set = now;
            self.own_art = None;
            self.load_art(gl, &art::pixels());
        }
    }

    /// Draws one screen's canvas into `viewport` (x, y, w, h in framebuffer pixels, GL origin).
    pub fn draw(&mut self, gl: &glow::Context, canvas: &Canvas, viewport: [i32; 4]) {
        self.paint(gl, canvas, viewport, viewport, [1.0; 2]);
    }

    /// Draws a canvas into `view` (GL origin) whatever its shape: the 3D scene fills it at the view's own aspect,
    /// and the 2D shapes keep their proportions, as large as fits and centred, cut to the view.
    pub fn draw_view(&mut self, gl: &glow::Context, canvas: &Canvas, view: [i32; 4]) {
        let size = canvas.size.unwrap_or([SCREEN_W, SCREEN_H]);
        let aspect = view[2].max(1) as f32 / view[3].max(1) as f32;
        self.paint(
            gl,
            canvas,
            view,
            split::fit(view, size),
            split::widen(aspect, SCREEN_W / SCREEN_H),
        );
    }

    /// Clears `view` and draws the 3D scene in it, its clip x and y scaled by `widen`, then the 2D shapes in `flat`.
    fn paint(
        &mut self,
        gl: &glow::Context,
        canvas: &Canvas,
        view: [i32; 4],
        flat: [i32; 4],
        widen: [f32; 2],
    ) {
        self.follow_data(gl);
        self.verts.clear();
        self.clip = None;
        for shape in &canvas.shapes {
            match *shape {
                Shape::Clip { rect } => self.clip = rect,
                Shape::Rect { x, y, w, h, color } => self.quad(x, y, w, h, color, KIND_RECT),
                Shape::Circle { x, y, r, color } => {
                    self.quad(x - r, y - r, 2.0 * r, 2.0 * r, color, KIND_CIRCLE)
                }
                Shape::Art {
                    art,
                    x,
                    y,
                    scale,
                    flip,
                    angle,
                    show,
                    color,
                } => {
                    let [ax, ay, aw, ah] = art.rect().map(f32::from);
                    let ah = ah * show;
                    let (sw, sh) = (ART_W as f32, art::ATLAS_H as f32);
                    // Nearest sampling at a fractional scale can land a hair outside the sprite and pick up its neighbor.
                    let (u0, u1) = ((ax + UV_INSET) / sw, (ax + aw - UV_INSET) / sw);
                    let uv = [
                        if flip { u1 } else { u0 },
                        (ay + UV_INSET) / sh,
                        if flip { u0 } else { u1 },
                        (ay + ah - UV_INSET) / sh,
                    ];
                    let uv = beside(uv, self.sheets);
                    let k = scale / art.texels() as f32;
                    let (hw, hh) = (aw * k / 2.0, ah * k / 2.0);
                    let (cx, cy, s, c) = (x + hw, y + hh, angle.sin(), angle.cos());
                    let corner = |dx: f32, dy: f32| [cx + dx * c - dy * s, cy + dx * s + dy * c];
                    self.push_quad(
                        [
                            corner(-hw, -hh),
                            corner(hw, -hh),
                            corner(hw, hh),
                            corner(-hw, hh),
                        ],
                        uv,
                        [color[0], color[1], color[2], color[3] * art.alpha()],
                        KIND_ART,
                    );
                }
                Shape::Text {
                    ref text,
                    x,
                    y,
                    size,
                    color,
                    align,
                    face,
                } => {
                    for g in self.atlas.layout(face, text, x, y, size, align) {
                        let [gx, gy, gw, gh] = g.rect;
                        self.textured(gx, gy, gw, gh, g.uv, color);
                    }
                }
            }
        }
        let [x, y, w, h] = view;
        let [r, g, b, a] = canvas.clear;
        unsafe {
            gl.viewport(x, y, w, h);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(x, y, w, h);
            gl.clear_color(r, g, b, a);
            // A clear color with no alpha leaves what is under the canvas, for an overlay.
            gl.clear(if a > 0.0 {
                glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT
            } else {
                glow::DEPTH_BUFFER_BIT
            });
            gl.disable(glow::SCISSOR_TEST);
            if let Some(cards) = &canvas.cards {
                self.draw_cards(gl, cards, widened(cards.view_proj.to_cols_array(), widen));
            }
            let [fx, fy, fw, fh] = flat;
            gl.viewport(fx, fy, fw, fh);
            let cut = flat != view;
            if cut {
                gl.enable(glow::SCISSOR_TEST);
            }

            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.use_program(Some(self.program));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.art));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            let [sw, sh] = canvas.size.unwrap_or([SCREEN_W, SCREEN_H]);
            gl.uniform_2_f32(self.u_size.as_ref(), sw, sh);
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&self.verts), glow::STREAM_DRAW);
            gl.draw_arrays(
                glow::TRIANGLES,
                0,
                (self.verts.len() / FLOATS_PER_VERT) as i32,
            );
            if cut {
                gl.disable(glow::SCISSOR_TEST);
            }
        }
    }

    /// Batches `cards`, with every new picture that has a line ready to load.
    fn build(&mut self, cards: &[Card], eye: last_harvest_game::scene3d::Vec3) {
        let game;
        let pixels: &[u8] = match &self.own_art {
            Some(own) => own,
            None => {
                game = art::pixels();
                &game
            }
        };
        // All of them at once: loading a few a frame would stall the device's GPU as each first shows.
        if !std::mem::replace(&mut self.lined, true) && self.own_art.is_none() {
            for (rect, line) in last_harvest_game::outlined() {
                self.lines.place(pixels, rect, line);
            }
        }
        let mut full = false;
        self.batch.build(cards, eye, |c| {
            let (at, room) = placed(&mut self.lines, pixels, c);
            full |= !room;
            at
        });
        if full {
            self.lines.clear();
            self.batch
                .build(cards, eye, |c| placed(&mut self.lines, pixels, c).0);
        }
    }

    fn draw_cards(&mut self, gl: &glow::Context, scene: &CardScene, view_proj: [f32; 16]) {
        self.build(&scene.cards, scene.eye);
        let (plain, opaque, clear) = (
            self.batch.plain,
            self.batch.opaque_cards(),
            self.batch.clear_cards(),
        );
        let flash = !scene.flashes.is_empty() as usize;
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.disable(glow::BLEND);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.art));
            for b in self.lines.new.drain(..) {
                let ([x, y], tall) = (b.at, art::ATLAS_H as usize);
                load(
                    gl,
                    [
                        y / tall * ART_W as usize + art::ATLAS_W as usize + x,
                        y % tall,
                    ],
                    b.size,
                    &b.rgba,
                );
            }
            gl.bind_vertex_array(Some(self.card_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.card_vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                as_bytes(&self.batch.opaque),
                glow::STREAM_DRAW,
            );
            let most = opaque.max(clear);
            if most > self.card_capacity {
                self.card_capacity = most.next_power_of_two();
                let indices: Vec<u32> = (0..self.card_capacity as u32)
                    .flat_map(|k| [0, 1, 2, 0, 2, 3].map(|i| k * 4 + i))
                    .collect();
                gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.card_ibo));
                gl.buffer_data_u8_slice(
                    glow::ELEMENT_ARRAY_BUFFER,
                    as_bytes(&indices),
                    glow::STATIC_DRAW,
                );
            }
            for (tinted, range) in [(0, 0..plain), (1, plain..opaque)] {
                if range.is_empty() {
                    continue;
                }
                let p = &self.card_programs[tinted][flash];
                gl.use_program(Some(p.program));
                p.set(gl, scene, &view_proj);
                gl.draw_elements(
                    glow::TRIANGLES,
                    (range.len() * 6) as i32,
                    glow::UNSIGNED_INT,
                    (range.start * 6 * 4) as i32,
                );
            }
            if clear > 0 {
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                gl.depth_mask(false);
                gl.bind_vertex_array(Some(self.clear_vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.clear_vbo));
                gl.buffer_data_u8_slice(
                    glow::ARRAY_BUFFER,
                    as_bytes(&self.batch.clear),
                    glow::STREAM_DRAW,
                );
                let p = &self.clear_programs[flash];
                gl.use_program(Some(p.program));
                p.set(gl, scene, &view_proj);
                let veiled = self.batch.veiled;
                let plain = clear - veiled;
                let draw = |from: usize, count: usize| {
                    gl.draw_elements(
                        glow::TRIANGLES,
                        (count * 6) as i32,
                        glow::UNSIGNED_INT,
                        (from * 6 * 4) as i32,
                    )
                };
                if plain > 0 {
                    draw(0, plain);
                }
                gl.depth_mask(true);
                if veiled > 0 {
                    // Depth alone first, so each pixel blends one figure's nearest face and no other.
                    gl.color_mask(false, false, false, false);
                    draw(plain, veiled);
                    gl.color_mask(true, true, true, true);
                    draw(plain, veiled);
                }
            }
            gl.disable(glow::DEPTH_TEST);
        }
    }

    fn quad(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4], kind: f32) {
        let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
        self.push_quad(corners, [0.0; 4], color, kind);
    }

    fn textured(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], color: [f32; 4]) {
        self.push_quad(
            [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            uv,
            color,
            KIND_TEXTURE,
        );
    }

    /// Corners run clockwise from top-left; `uv` is (u0, v0, u1, v1) for the same corners.
    fn push_quad(
        &mut self,
        corners: [[f32; 2]; 4],
        [u0, v0, u1, v1]: [f32; 4],
        [r, g, b, a]: [f32; 4],
        kind: f32,
    ) {
        let local = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        let uvs = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
        let Some((corners, local, uvs)) = clip_quad(corners, local, uvs, self.clip) else {
            return;
        };
        for i in [0, 1, 2, 0, 2, 3] {
            let ([px, py], [lx, ly], [u, v]) = (corners[i], local[i], uvs[i]);
            self.verts
                .extend_from_slice(&[px, py, lx, ly, r, g, b, a, kind, u, v]);
        }
    }
}

/// Gives the bound texture room for `sheets` of art, their lined halves among them.
unsafe fn allocate(gl: &glow::Context, sheets: usize) {
    unsafe {
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            sheets as i32 * ART_W as i32,
            art::ATLAS_H as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
    }
}

/// Loads `pixels`, sheet after sheet, into the bound texture's left halves.
unsafe fn load_sheets(gl: &glow::Context, pixels: &[u8]) {
    let all = [art::ATLAS_W, art::ATLAS_H].map(|v| v as usize);
    for (i, sheet) in pixels.as_chunks::<{ art::SHEET }>().0.iter().enumerate() {
        unsafe { load(gl, [i * ART_W as usize, 0], all, sheet) };
    }
}

/// Loads `size` RGBA pixels into the bound texture at `at`.
unsafe fn load(gl: &glow::Context, at: [usize; 2], size: [usize; 2], rgba: &[u8]) {
    let ([x, y], [w, h]) = (at.map(|v| v as i32), size.map(|v| v as i32));
    unsafe {
        gl.tex_sub_image_2d(
            glow::TEXTURE_2D,
            0,
            x,
            y,
            w,
            h,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(rgba)),
        );
    }
}

/// A column-major view-projection with its clip x and y scaled by `[sx, sy]`.
fn widened(mut m: [f32; 16], [sx, sy]: [f32; 2]) -> [f32; 16] {
    for col in 0..4 {
        m[col * 4] *= sx;
        m[col * 4 + 1] *= sy;
    }
    m
}

type Quad = [[f32; 2]; 4];

/// Cuts a quad to `clip` (x, y, w, h), its shape coordinates and texture coordinates with it; None if nothing is left.
/// A turned quad is kept whole unless it lies wholly outside.
fn clip_quad(
    corners: Quad,
    local: Quad,
    uvs: Quad,
    clip: Option<[f32; 4]>,
) -> Option<(Quad, Quad, Quad)> {
    let Some([cx, cy, cw, ch]) = clip else {
        return Some((corners, local, uvs));
    };
    let xs = corners.map(|c| c[0]);
    let ys = corners.map(|c| c[1]);
    let (lo, hi) = (
        |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min),
        |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max),
    );
    if hi(xs) <= cx || lo(xs) >= cx + cw || hi(ys) <= cy || lo(ys) >= cy + ch {
        return None;
    }
    let [[x0, y0], [x1, y1b], [x2, y2], [x3, y3]] = corners;
    let square = y0 == y1b && x1 == x2 && y2 == y3 && x3 == x0 && x1 > x0 && y3 > y0;
    if !square {
        return Some((corners, local, uvs));
    }
    let (fx0, fx1) = (
        ((cx - x0) / (x1 - x0)).max(0.0),
        ((cx + cw - x0) / (x1 - x0)).min(1.0),
    );
    let (fy0, fy1) = (
        ((cy - y0) / (y3 - y0)).max(0.0),
        ((cy + ch - y0) / (y3 - y0)).min(1.0),
    );
    let at = |q: &Quad, fx: f32, fy: f32| {
        let top = [
            q[0][0] + (q[1][0] - q[0][0]) * fx,
            q[0][1] + (q[1][1] - q[0][1]) * fx,
        ];
        let bottom = [
            q[3][0] + (q[2][0] - q[3][0]) * fx,
            q[3][1] + (q[2][1] - q[3][1]) * fx,
        ];
        [
            top[0] + (bottom[0] - top[0]) * fy,
            top[1] + (bottom[1] - top[1]) * fy,
        ]
    };
    let cut = |q: &Quad| {
        [
            at(q, fx0, fy0),
            at(q, fx1, fy0),
            at(q, fx1, fy1),
            at(q, fx0, fy1),
        ]
    };
    Some((cut(&corners), cut(&local), cut(&uvs)))
}

fn as_bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: f32 and u32 have no padding, and any bytes read back as them.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use last_harvest_game::scene3d::Vec3;

    #[test]
    fn a_device_too_small_for_the_art_says_so() {
        let need = (ART_W * art::SHEETS as u32).max(art::ATLAS_H) as i32;
        assert_eq!(check_size(need), Ok(()));
        let e = check_size(1024).unwrap_err();
        assert!(e.contains("at most 1024x1024"), "{e}");
    }

    #[test]
    fn a_second_sheets_pictures_are_beside_the_firsts() {
        let uv = [0.25, 0.5, 0.5, 1.0];
        assert_eq!(beside(uv, 1), uv);
        assert_eq!(beside(uv, 2), [0.125, 0.5, 0.25, 1.0]);
        assert_eq!(beside([0.5, 1.75, 0.25, 1.5], 2), [0.75, 0.75, 0.625, 0.5]);
        let card = Card {
            uv: [0.0, 1.25, 1.0, 1.5],
            ..card_at(-1.0, 1.0)
        };
        let mut batch = CardBatch {
            more_sheets: 1,
            ..CardBatch::default()
        };
        batch.build(&[card], Vec3::ZERO, |_| unreachable!("it has no line"));
        let [u, v] = [batch.opaque[3], batch.opaque[4]];
        assert!((u - 0.5).abs() < 1e-3 && (v - 0.25).abs() < 1e-3, "{u} {v}");
    }

    #[test]
    fn a_clipped_quad_is_cut_to_the_rectangle_with_its_texture_and_shape() {
        let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let local = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        assert_eq!(
            clip_quad(corners, local, uvs, None),
            Some((corners, local, uvs))
        );
        assert_eq!(
            clip_quad(corners, local, uvs, Some([20.0, 0.0, 5.0, 5.0])),
            None,
            "wholly outside"
        );
        let (c, l, u) = clip_quad(corners, local, uvs, Some([5.0, -5.0, 20.0, 10.0])).unwrap();
        assert_eq!(c, [[5.0, 0.0], [10.0, 0.0], [10.0, 5.0], [5.0, 5.0]]);
        assert_eq!(l, [[0.0, -1.0], [1.0, -1.0], [1.0, 0.0], [0.0, 0.0]]);
        assert_eq!(u, [[0.5, 0.0], [1.0, 0.0], [1.0, 0.5], [0.5, 0.5]]);
    }

    #[test]
    fn an_edge_pixel_samples_only_inside_its_sprite() {
        for (vert, frag) in [(VERT, FRAG), (CARD_VERT, CARD_FRAG)] {
            let at = frag.split("texture(u_art, ").nth(1).unwrap();
            let at = at.split(')').next().unwrap();
            assert!(vert.contains(&format!("\ncentroid out vec2 {at};")));
            assert!(frag.contains(&format!("\ncentroid in highp vec2 {at};")));
        }
        let mut out = Vec::new();
        let uv = [0.5, 0.25, 0.125, 0.75];
        push_card(
            &mut out,
            &Card {
                uv,
                ..card_at(0.0, 1.0)
            },
            None,
            1,
        );
        for v in out.chunks(CARD_FLOATS) {
            assert!(v[3] > uv[2] && v[3] < uv[0], "u {} is on the edge", v[3]);
            assert!(v[4] > uv[1] && v[4] < uv[3], "v {} is on the edge", v[4]);
        }
        let point = [0.5; 4];
        assert_eq!(inside(point), point);
    }

    #[test]
    fn a_widened_projection_scales_clip_x_and_y_only() {
        let m = last_harvest_game::scene3d::Mat4::from_cols_array(&[
            1.5, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.25, 0.5, -1.0, -1.0, 0.0, 0.0, -0.6, 0.0,
        ]);
        let p = last_harvest_game::scene3d::Vec3::new(2.0, 1.0, -5.0).extend(1.0);
        let at = |cols: [f32; 16]| last_harvest_game::scene3d::Mat4::from_cols_array(&cols) * p;
        let (plain, wide) = (
            at(m.to_cols_array()),
            at(widened(m.to_cols_array(), [0.5, 0.25])),
        );
        assert_eq!(
            [wide.x, wide.y, wide.z, wide.w],
            [plain.x * 0.5, plain.y * 0.25, plain.z, plain.w]
        );
    }

    fn no_line(_: &Card) -> Placed {
        unreachable!()
    }

    fn card_at(z: f32, alpha: f32) -> Card {
        let c = |x: f32, y: f32| Vec3::new(x, y, z);
        Card {
            alpha,
            ..Card::new(
                [c(0.0, 1.0), c(1.0, 1.0), c(1.0, 0.0), c(0.0, 0.0)],
                [0.0, 0.0, 1.0, 1.0],
                Vec3::Z,
            )
        }
    }

    #[test]
    fn see_through_cards_draw_after_the_opaque_ones_farthest_first() {
        let cards = [
            card_at(-2.0, 0.5),
            card_at(-1.0, 1.0),
            card_at(-9.0, 0.8),
            Card {
                tint: [0.5; 3],
                ..card_at(-3.0, 1.0)
            },
            card_at(-5.0, 0.3),
        ];
        let mut batch = CardBatch::default();
        batch.build(&cards, Vec3::ZERO, no_line);
        assert_eq!(
            (batch.plain, batch.opaque_cards(), batch.clear_cards()),
            (1, 2, 3)
        );
        let z_of = |verts: &[f32], floats: usize, k: usize| verts[k * 4 * floats + 2];
        assert_eq!(
            [0, 1].map(|k| z_of(&batch.opaque, CARD_FLOATS, k)),
            [-1.0, -3.0],
            "plain, then tinted"
        );
        assert_eq!(
            [0, 1, 2].map(|k| z_of(&batch.clear, CLEAR_FLOATS, k)),
            [-9.0, -5.0, -2.0],
            "back to front"
        );
        let alpha_of = |k: usize| batch.clear[k * 4 * CLEAR_FLOATS + CARD_FLOATS];
        assert_eq!([0, 1, 2].map(alpha_of), [0.8, 0.3, 0.5]);
    }

    #[test]
    fn veiled_cards_draw_after_every_other_see_through_one() {
        let veiled = |z: f32| Card {
            veil: true,
            ..card_at(z, 0.5)
        };
        let mut batch = CardBatch::default();
        batch.build(
            &[
                veiled(-9.0),
                card_at(-1.0, 0.5),
                veiled(-3.0),
                card_at(-5.0, 0.5),
            ],
            Vec3::ZERO,
            no_line,
        );
        assert_eq!((batch.clear_cards(), batch.veiled), (4, 2));
        let z_of = |k: usize| batch.clear[k * 4 * CLEAR_FLOATS + 2];
        assert_eq!([0, 1, 2, 3].map(z_of), [-5.0, -1.0, -9.0, -3.0]);
    }

    #[test]
    fn a_card_with_a_line_takes_its_picture_from_the_right_half_and_costs_one_card() {
        let texel = [1.0 / art::ATLAS_W as f32, 1.0 / art::ATLAS_H as f32];
        // A picture 8 by 4 at (16, 32), with a line a pixel wide.
        let card = Card {
            uv: [15.0, 31.0, 25.0, 36.0],
            line: 1.0,
            ..card_at(-1.0, 1.0)
        };
        let [u0, v0, u1, v1] = card.uv;
        let uv = [u0 * texel[0], v0 * texel[1], u1 * texel[0], v1 * texel[1]];
        let card = Card { uv, ..card };
        let px = vec![255; (art::ATLAS_W * art::ATLAS_H * 4) as usize];
        let mut lines = lines::Lines::default();
        let ((corners, uv), room) = placed(&mut lines, &px, &card);
        assert!(room && corners == card.corners);
        assert_eq!(lines.new[0].size, [10, 5]);
        assert!(uv[0] > 0.5);
        assert!(((uv[2] - uv[0]) * ART_W as f32 - 10.0).abs() < 1e-3);
        assert!(((uv[3] - uv[1]) * art::ATLAS_H as f32 - 5.0).abs() < 1e-3);
        let mut batch = CardBatch::default();
        let both = [card_at(-2.0, 1.0), card];
        batch.build(&both, Vec3::ZERO, |c| placed(&mut lines, &px, c).0);
        assert_eq!(
            (batch.plain, batch.opaque_cards(), lines.new.len()),
            (2, 2, 1)
        );
        let u1 = batch.opaque[2 * CARD_FLOATS + 3];
        assert!((u1 - 0.5).abs() < 1e-4, "the left half's: {u1}");

        // Too wide to keep with its line.
        let uv = [-texel[0], v0 * texel[1], 1.0, v1 * texel[1]];
        let other = Card { uv, ..card };
        let ((corners, _), room) = placed(&mut lines, &px, &other);
        assert!(
            !room && corners[0].x > 0.0 && corners[0].y < 1.0,
            "the picture alone"
        );
        assert_eq!((corners[2].y, corners[3].y), (0.0, 0.0));
    }

    #[test]
    fn an_opaque_scene_has_no_see_through_cards_and_a_batch_reuses_its_room() {
        let cards: Vec<Card> = (0..50).map(|i| card_at(-(i as f32), 1.0)).collect();
        let mut batch = CardBatch::default();
        batch.build(&cards, Vec3::ZERO, no_line);
        assert_eq!((batch.opaque_cards(), batch.clear_cards()), (50, 0));
        let room = (batch.opaque.capacity(), batch.opaque.as_ptr());
        batch.build(&cards, Vec3::ZERO, no_line);
        assert_eq!(
            (batch.opaque.capacity(), batch.opaque.as_ptr()),
            room,
            "the next frame builds in the same room"
        );
    }
}
