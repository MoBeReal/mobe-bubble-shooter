//! Graphics resources and the frame pipeline:
//!   * shaded bubble, shine, shadow and glow sprites, generated at start-up
//!   * the bundled font
//!   * the scene is drawn into an off-screen texture at up to 2x resolution
//!     (smooth edges everywhere), then a bloom pass and a final "composite"
//!     shader add glow, shockwave/wobble distortion, vignette, danger tint and
//!     flashes on the way to the screen
//!   * a shimmering shader for the rainbow bubble
//!
//! With simple graphics on, or if shaders can't be compiled on a machine, the
//! scene is drawn straight to the window instead, which is far less work.

use crate::config::*;
use crate::shapes::draw_triangle;
use crate::ui;
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
use macroquad::prelude::*;
use std::cell::{Cell, RefCell};

// ---------------------------------------------------------------------------
// Sprites
// ---------------------------------------------------------------------------

/// The sprites share one texture, so that a whole board of them goes to the
/// graphics chip in one go. Changing texture for every bubble is slow.
pub struct Sprites {
    sheet: Texture2D,
    /// Grey-shaded sphere; tinted per colour.
    body: Rect,
    /// White glossy highlights; drawn untinted on top of the body.
    shine: Rect,
    /// Both together in the usual colours, which is half the work to draw.
    ready: [(Color, Rect); READY],
    shadow: Rect,
    glow: Rect,
    /// A plain white disc.
    dot: Rect,
    /// The middle of a white patch, in 0..1 across the sheet.
    white: Vec2,
    gradient: Texture2D,
}

thread_local! {
    static SPRITES: RefCell<Option<Sprites>> = const { RefCell::new(None) };
    static RAINBOW: RefCell<Option<Material>> = const { RefCell::new(None) };
    /// The texture this frame is being drawn into; none if that's the window.
    static SCENE: RefCell<Option<RenderTarget>> = const { RefCell::new(None) };
    /// Where the virtual screen goes in window pixels.
    static VIEWPORT: Cell<Rect> = const { Cell::new(Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }) };
    static SIMPLE: Cell<bool> = const { Cell::new(false) };
}

/// Less detail, for slower devices: no glow, bending, shadows or backdrop lights.
pub fn set_simple(on: bool) {
    SIMPLE.with(|s| s.set(on));
}

pub fn simple() -> bool {
    SIMPLE.with(|s| s.get())
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Sprites are packed onto one image, in rows from the top.
struct Sheet {
    image: Image,
    x: u32,
    y: u32,
    row: u32,
}

/// Pixels each sprite carries on for past its edge, so that smoothing there
/// never picks up a neighbour.
const GAP: u32 = 2;

impl Sheet {
    /// Draws an n x n sprite from a function of (u, v) in -1..1 returning RGBA
    /// 0..1, and returns its place.
    fn add(&mut self, n: u32, f: impl Fn(f32, f32) -> [f32; 4]) -> Rect {
        let full = n + 2 * GAP;
        if self.x + full > self.image.width as u32 {
            (self.x, self.y, self.row) = (0, self.y + self.row, 0);
        }
        let (left, top) = (self.x, self.y);
        self.x += full;
        self.row = self.row.max(full);
        let at = |i: u32| (i as f32 - GAP as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        for y in 0..full {
            for x in 0..full {
                let [r, g, b, a] = f(at(x), at(y)).map(|c| c.clamp(0.0, 1.0));
                self.image.set_pixel(left + x, top + y, Color::new(r, g, b, a));
            }
        }
        Rect::new((left + GAP) as f32, (top + GAP) as f32, n as f32, n as f32)
    }
}

fn make_sprites() -> Sprites {
    const N: u32 = 128;
    let mut sheet = Sheet { image: Image::gen_image_color(1024, 512, BLANK), x: 0, y: 0, row: 0 };
    let edge = 2.5 / (N as f32 / 2.0); // anti-aliased rim, in radius units
    let light = vec3(-0.45, -0.55, 0.7).normalize();

    let shade = |u: f32, v: f32| {
        let r = (u * u + v * v).sqrt();
        let a = ((1.0 - r) / edge).clamp(0.0, 1.0);
        let z = (1.0 - r * r).max(0.0).sqrt();
        let diffuse = vec3(u, v, z).dot(light).max(0.0);
        let mut s = 0.45 + 0.6 * diffuse;
        s *= 1.0 - 0.3 * smoothstep(0.72, 1.0, r); // darker rim
        s += 0.16 * smoothstep(0.55, 0.97, r) * (0.6 * u + 0.75 * v).max(0.0); // bounce light
        [s, s, s, a]
    };
    let gloss = |u: f32, v: f32| {
        let r = (u * u + v * v).sqrt();
        let inside = ((1.0 - r) / edge).clamp(0.0, 1.0);
        // Main soft highlight: an ellipse tilted towards the light.
        let (cx, cy) = (u + 0.34, v + 0.4);
        let (ca, sa) = ((-0.6f32).cos(), (-0.6f32).sin());
        let (ex, ey) = ((cx * ca - cy * sa) / 0.3, (cx * sa + cy * ca) / 0.19);
        let main = (1.0 - smoothstep(0.15, 1.0, (ex * ex + ey * ey).sqrt())) * 0.75;
        // Small hot spot.
        let hot = (1.0 - smoothstep(0.0, 0.09, ((u + 0.4).powi(2) + (v + 0.47).powi(2)).sqrt())) * 0.9;
        // Thin rim light on the shadow side.
        let rim = 0.22 * smoothstep(0.8, 0.92, r) * (1.0 - smoothstep(0.93, 1.0, r)) * (0.5 * u + 0.8 * v).max(0.0);
        [1.0, 1.0, 1.0, main.max(hot).max(rim) * inside]
    };
    let body = sheet.add(N, shade);
    let shine = sheet.add(N, gloss);
    let ready = std::array::from_fn(|i| {
        let color = ready_color(i);
        let place = sheet.add(N, |u, v| {
            let ([s, _, _, a], [_, _, _, m]) = (shade(u, v), gloss(u, v));
            let lit = |c: f32| s.min(1.0) * c * (1.0 - m) + m;
            [lit(color.r), lit(color.g), lit(color.b), a]
        });
        (color, place)
    });

    let shadow = sheet.add(64, |u, v| {
        let r = (u * u + v * v).sqrt();
        [0.0, 0.0, 0.0, 0.5 * (1.0 - smoothstep(0.35, 1.0, r))]
    });
    let glow = sheet.add(64, |u, v| {
        let r = (u * u + v * v).sqrt();
        [1.0, 1.0, 1.0, (1.0 - r).max(0.0).powf(2.2)]
    });
    let dot = sheet.add(64, |u, v| [1.0, 1.0, 1.0, (1.0 - (u * u + v * v).sqrt()) * 16.0]);
    let white = sheet.add(8, |_, _| [1.0; 4]).center() / vec2(sheet.image.width as f32, sheet.image.height as f32);

    // Vertical background gradient, from full brightness to a third of it.
    let mut bytes = Vec::with_capacity(256 * 4);
    for y in 0..256 {
        let t = y as f32 / 255.0;
        let v = ((1.0 - 0.67 * t * t * (3.0 - 2.0 * t)) * 255.0) as u8;
        bytes.extend_from_slice(&[v, v, v, 255]);
    }
    let gradient = Texture2D::from_image(&Image { bytes, width: 1, height: 256 });
    gradient.set_filter(FilterMode::Linear);

    let sheet = Texture2D::from_image(&sheet.image);
    sheet.set_filter(FilterMode::Linear);

    Sprites { sheet, body, shine, ready, shadow, glow, dot, white, gradient }
}

/// The colours that most balls have, drawn ready-made.
const READY: usize = MAX_COLORS + 1;

fn ready_color(i: usize) -> Color {
    if i < MAX_COLORS { palette(i as u8) } else { STONE }
}

fn with_sprites(f: impl FnOnce(&Sprites)) {
    SPRITES.with(|s| {
        if let Some(s) = s.borrow().as_ref() {
            f(s)
        }
    });
}

/// Draws a sprite from the sheet, or all of it for a shader that only needs a square.
fn quad(s: &Sprites, sprite: Option<Rect>, center: Vec2, size: Vec2, color: Color) {
    let p = center - size / 2.0;
    draw_texture_ex(&s.sheet, p.x, p.y, color, DrawTextureParams { dest_size: Some(size), source: sprite, ..Default::default() });
}

/// A shaded, glossy ball. `squash` scales x/y for jelly wobble.
pub fn ball(pos: Vec2, r: f32, color: Color, alpha: f32, squash: Vec2) {
    with_sprites(|s| {
        let size = vec2(2.0 * r * squash.x, 2.0 * r * squash.y);
        if let Some((_, ready)) = s.ready.iter().find(|(c, _)| *c == color) {
            return quad(s, Some(*ready), pos, size, Color::new(1.0, 1.0, 1.0, alpha));
        }
        quad(s, Some(s.body), pos, size, Color::new(color.r, color.g, color.b, color.a * alpha));
        quad(s, Some(s.shine), pos, size, Color::new(1.0, 1.0, 1.0, alpha));
    });
}

/// Soft drop shadow (draw before the thing that casts it).
pub fn shadow(pos: Vec2, r: f32, alpha: f32) {
    if simple() {
        return;
    }
    with_sprites(|s| quad(s, Some(s.shadow), pos, Vec2::splat(2.0 * r), Color::new(1.0, 1.0, 1.0, alpha)));
}

/// Soft radial glow in the given colour (its alpha sets the strength).
pub fn glow(pos: Vec2, r: f32, color: Color) {
    with_sprites(|s| quad(s, Some(s.glow), pos, Vec2::splat(2.0 * r), color));
}

/// A small filled circle, with less to draw than `draw_circle`.
pub fn dot(pos: Vec2, r: f32, color: Color) {
    with_sprites(|s| quad(s, Some(s.dot), pos, Vec2::splat(2.0 * r), color));
}

/// Triangles in one colour, for `shapes`.
pub fn solid(points: &[Vec2], indices: Vec<u16>, color: Color) {
    with_sprites(|s| {
        let vertices = points.iter().map(|p| Vertex::new(p.x, p.y, 0.0, s.white.x, s.white.y, color)).collect();
        draw_mesh(&Mesh { vertices, indices, texture: Some(s.sheet.clone()) });
    });
}

/// Fills `rect` with `top`, darkening towards the bottom.
pub fn gradient(rect: Rect, top: Color) {
    with_sprites(|s| {
        draw_texture_ex(&s.gradient, rect.x, rect.y, top, DrawTextureParams {
            dest_size: Some(vec2(rect.w, rect.h)),
            ..Default::default()
        })
    });
}

/// The rainbow bubble: a shimmering shader when available, colour wedges otherwise.
pub fn rainbow(pos: Vec2, r: f32, time: f32) {
    let shaded = RAINBOW.with(|m| {
        let m = m.borrow();
        let Some(mat) = m.as_ref() else { return false };
        mat.set_uniform("time", time);
        gl_use_material(mat);
        with_sprites(|s| quad(s, None, pos, Vec2::splat(2.0 * r), WHITE));
        gl_use_default_material();
        true
    });
    if !shaded {
        let segs = 36;
        for i in 0..segs {
            let a0 = time * 1.5 + i as f32 / segs as f32 * std::f32::consts::TAU;
            let a1 = time * 1.5 + (i + 1) as f32 / segs as f32 * std::f32::consts::TAU;
            draw_triangle(
                pos,
                pos + vec2(a0.cos(), a0.sin()) * (r - 1.0),
                pos + vec2(a1.cos(), a1.sin()) * (r - 1.0),
                palette((i * MAX_COLORS / segs) as u8),
            );
        }
    }
    with_sprites(|s| quad(s, Some(s.shine), pos, Vec2::splat(2.0 * r), WHITE));
}

// ---------------------------------------------------------------------------
// Shaders
// ---------------------------------------------------------------------------

const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec4 color;
varying highp vec2 uv;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    color = color0 / 255.0;
    uv = texcoord;
}
"#;

/// Downsamples 4x and keeps only the bright parts, for bloom.
const BRIGHT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
#define PREC highp
#else
#define PREC mediump
#endif
precision PREC float;
varying lowp vec4 color;
varying PREC vec2 uv;
uniform sampler2D Texture;
uniform vec2 texel;
void main() {
    vec3 c = texture2D(Texture, uv + texel * vec2(-1.0, -1.0)).rgb
           + texture2D(Texture, uv + texel * vec2( 1.0, -1.0)).rgb
           + texture2D(Texture, uv + texel * vec2(-1.0,  1.0)).rgb
           + texture2D(Texture, uv + texel * vec2( 1.0,  1.0)).rgb;
    c *= 0.25;
    float l = dot(c, vec3(0.299, 0.587, 0.114));
    gl_FragColor = vec4(c * smoothstep(0.78, 1.0, l), 1.0);
}
"#;

/// One direction of a separable Gaussian blur (linear-sampling 9-tap).
const BLUR: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
#define PREC highp
#else
#define PREC mediump
#endif
precision PREC float;
varying lowp vec4 color;
varying PREC vec2 uv;
uniform sampler2D Texture;
uniform vec2 dir;
void main() {
    vec3 c = texture2D(Texture, uv).rgb * 0.227027;
    c += texture2D(Texture, uv + dir * 1.3846153).rgb * 0.3162162;
    c += texture2D(Texture, uv - dir * 1.3846153).rgb * 0.3162162;
    c += texture2D(Texture, uv + dir * 3.2307692).rgb * 0.0702703;
    c += texture2D(Texture, uv - dir * 3.2307692).rgb * 0.0702703;
    gl_FragColor = vec4(c, 1.0);
}
"#;

/// Final pass: distortion, bloom, vignette, danger tint, flash.
const COMPOSITE: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
#define PREC highp
#else
#define PREC mediump
#endif
precision PREC float;
varying lowp vec4 color;
varying PREC vec2 uv;
uniform sampler2D Texture;
uniform sampler2D Bloom;
uniform float time;
uniform vec4 shock;     // xy: centre (view space 0..1), z: radius, w: strength
uniform float wobble;
uniform float danger;
uniform float flash;
uniform float aspect;   // width / height
uniform float ydown;    // 1 if uv.y grows downwards on screen
uniform float bloom_amount;
void main() {
    // Work in "view space": (0,0) top-left, (1,1) bottom-right.
    vec2 v = vec2(uv.x, mix(1.0 - uv.y, uv.y, ydown));

    // Jelly wobble of the whole board after a new row drops.
    vec2 off = vec2(sin(v.y * 16.0 + time * 18.0) * 0.006 * wobble, 0.0);

    // Shockwave ring from a bomb.
    vec2 d = v - shock.xy;
    d.x *= aspect;
    float dist = length(d);
    float band = 1.0 - smoothstep(0.0, 0.07, abs(dist - shock.z));
    if (dist > 0.0001) {
        vec2 dir = d / dist;
        dir.x /= aspect;
        off -= dir * band * 0.03 * shock.w;
    }
    vec2 p = uv + vec2(off.x, mix(-off.y, off.y, ydown));

    vec3 col = texture2D(Texture, p).rgb;
    col += texture2D(Bloom, p).rgb * bloom_amount;
    col += band * shock.w * 0.12;

    // Vignette.
    vec2 q = v - 0.5;
    col *= mix(0.7, 1.0, smoothstep(0.85, 0.3, length(q * vec2(1.0, 0.8))));

    // Pulsing red glow from the bottom when bubbles near the line.
    float bottom = smoothstep(0.55, 1.0, v.y) + 0.5 * smoothstep(0.35, 0.5, abs(v.x - 0.5)) * smoothstep(0.4, 1.0, v.y);
    col = mix(col, vec3(0.95, 0.12, 0.1), clamp(danger * bottom * (0.32 + 0.14 * sin(time * 6.0)), 0.0, 0.6));

    col += vec3(flash);
    gl_FragColor = vec4(col, 1.0);
}
"#;

const RAINBOW_FRAG: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
#define PREC highp
#else
#define PREC mediump
#endif
precision PREC float;
varying lowp vec4 color;
varying PREC vec2 uv;
uniform float time;
void main() {
    vec2 p = uv * 2.0 - 1.0;
    float r = length(p);
    float a = smoothstep(1.0, 0.95, r);
    float ang = atan(p.y, p.x);
    float h = fract(ang / 6.2831853 + time * 0.25 + r * 0.3);
    vec3 c = clamp(abs(mod(h * 6.0 + vec3(0.0, 4.0, 2.0), 6.0) - 3.0) - 1.0, 0.0, 1.0);
    vec3 n = vec3(p, sqrt(max(1.0 - r * r, 0.0)));
    c *= 0.5 + 0.55 * max(dot(n, normalize(vec3(-0.45, -0.55, 0.7))), 0.0);
    c += 0.35 * pow(max(sin(ang * 3.0 - time * 5.0 + r * 7.0), 0.0), 10.0);
    gl_FragColor = vec4(c, a * color.a);
}
"#;

fn material(fragment: &str, uniforms: &[(&str, UniformType)], textures: &[&str], blend: bool) -> Option<Material> {
    let pipeline_params = if blend {
        PipelineParams {
            color_blend: Some(BlendState::new(
                Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
            )),
            ..Default::default()
        }
    } else {
        PipelineParams::default()
    };
    match load_material(
        ShaderSource::Glsl { vertex: VERTEX, fragment },
        MaterialParams {
            pipeline_params,
            uniforms: uniforms.iter().map(|(n, t)| UniformDesc::new(n, *t)).collect(),
            textures: textures.iter().map(|t| t.to_string()).collect(),
        },
    ) {
        Ok(m) => Some(m),
        Err(e) => {
            eprintln!("shader unavailable, using plain drawing: {e:?}");
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Frame pipeline
// ---------------------------------------------------------------------------

/// Screen-wide effects for this frame, in virtual coordinates.
pub struct PostFx {
    pub shock_pos: Vec2,
    /// Seconds since the last shockwave started.
    pub shock_t: f32,
    pub wobble: f32,
    pub danger: f32,
    pub flash: f32,
}

impl Default for PostFx {
    fn default() -> Self {
        PostFx { shock_pos: Vec2::ZERO, shock_t: 99.0, wobble: 0.0, danger: 0.0, flash: 0.0 }
    }
}

const SHOCK_TIME: f32 = 0.6;

struct Post {
    bright: Material,
    blur: Material,
    composite: Material,
}

pub struct Gfx {
    post: Option<Post>,
    scene: RenderTarget,
    bloom_a: RenderTarget,
    bloom_b: RenderTarget,
    size: (u32, u32),
}

fn target(w: u32, h: u32) -> RenderTarget {
    let rt = render_target(w.max(1), h.max(1));
    rt.texture.set_filter(FilterMode::Linear);
    rt
}

fn target_camera(rt: &RenderTarget) -> Camera2D {
    let mut cam = Camera2D::from_display_rect(layout().view);
    cam.render_target = Some(rt.clone());
    cam
}

fn window_camera() -> Camera2D {
    let v = VIEWPORT.with(|v| v.get());
    let mut cam = Camera2D::from_display_rect(layout().view);
    // With a viewport, macroquad draws straight to the window, whose y axis
    // runs the other way; flip so (0, 0) stays at the top-left.
    cam.zoom.y = -cam.zoom.y;
    cam.viewport = Some((v.x.round() as i32, v.y.round() as i32, v.w.round() as i32, v.h.round() as i32));
    cam
}

/// Clears the window, bars at the sides included, and starts drawing to it.
fn start_window() {
    set_default_camera();
    clear_background(OUTER_BG);
    set_camera(&window_camera());
}

/// Draws a render-target texture over the whole virtual screen. Render
/// targets are stored bottom-up, so each copy flips back to keep orientation.
fn draw_full(tex: &Texture2D) {
    let v = layout().view;
    draw_texture_ex(tex, v.x, v.y, WHITE, DrawTextureParams {
        dest_size: Some(v.size()),
        flip_y: true,
        ..Default::default()
    });
}

/// Draws everything after this `dy` lower, until `shift(0.0)`.
pub fn shift(dy: f32) {
    let mut cam = SCENE.with(|t| t.borrow().as_ref().map_or_else(window_camera, target_camera));
    cam.target.y -= dy;
    set_camera(&cam);
}

impl Gfx {
    pub fn new() -> Self {
        SPRITES.with(|s| *s.borrow_mut() = Some(make_sprites()));
        match load_ttf_font_from_bytes(include_bytes!("../assets/Fredoka-SemiBold.ttf")) {
            Ok(font) => ui::set_font(font),
            Err(e) => eprintln!("font unavailable, using built-in: {e:?}"),
        }
        let rainbow = material(RAINBOW_FRAG, &[("time", UniformType::Float1)], &[], true);
        RAINBOW.with(|m| *m.borrow_mut() = rainbow);

        let bright = material(BRIGHT, &[("texel", UniformType::Float2)], &[], false);
        let blur = material(BLUR, &[("dir", UniformType::Float2)], &[], false);
        let composite = material(
            COMPOSITE,
            &[
                ("time", UniformType::Float1),
                ("shock", UniformType::Float4),
                ("wobble", UniformType::Float1),
                ("danger", UniformType::Float1),
                ("flash", UniformType::Float1),
                ("aspect", UniformType::Float1),
                ("ydown", UniformType::Float1),
                ("bloom_amount", UniformType::Float1),
            ],
            &["Bloom"],
            false,
        );
        let post = match (bright, blur, composite) {
            (Some(bright), Some(blur), Some(composite)) => Some(Post { bright, blur, composite }),
            _ => None,
        };
        Gfx {
            post,
            scene: target(1, 1),
            bloom_a: target(1, 1),
            bloom_b: target(1, 1),
            size: (1, 1),
        }
    }

    /// Starts a frame. `viewport` is where the virtual screen (`layout().view`) goes in
    /// window pixels. Returns how many texture pixels one virtual unit spans
    /// (for crisp text).
    pub fn begin(&mut self, viewport: Rect) -> f32 {
        VIEWPORT.with(|v| v.set(viewport));
        if simple() || self.post.is_none() {
            self.resize(1, 1); // gives back the memory
            SCENE.with(|t| *t.borrow_mut() = None);
            start_window();
            return viewport.w.round().max(1.0) / VW;
        }
        // Supersample 2x, within sane limits.
        let ss = 2.0f32.min(2400.0 / viewport.h.max(1.0)).max(1.0);
        let w = (viewport.w * ss).round().max(1.0) as u32;
        let h = (viewport.h * ss).round().max(1.0) as u32;
        self.resize(w, h);
        SCENE.with(|t| *t.borrow_mut() = Some(self.scene.clone()));
        set_camera(&target_camera(&self.scene));
        clear_background(BG);
        w as f32 / VW
    }

    fn resize(&mut self, w: u32, h: u32) {
        if (w, h) != self.size {
            self.size = (w, h);
            self.scene = target(w, h);
            self.bloom_a = target(w / 4, h / 4);
            self.bloom_b = target(w / 4, h / 4);
        }
    }

    /// Finishes the frame: bloom, composite and present to the window.
    pub fn end(&self, fx: &PostFx) {
        let in_window = SCENE.with(|t| t.borrow().is_none());
        let Some(p) = self.post.as_ref().filter(|_| !in_window) else {
            return danger_glow(fx.danger);
        };
        let time = get_time() as f32;
        let (bw, bh) = ((self.size.0 / 4).max(1) as f32, (self.size.1 / 4).max(1) as f32);

        set_camera(&target_camera(&self.bloom_a));
        clear_background(BLACK);
        p.bright.set_uniform("texel", vec2(1.0 / self.size.0 as f32, 1.0 / self.size.1 as f32));
        gl_use_material(&p.bright);
        draw_full(&self.scene.texture);

        for step in [1.0, 2.5] {
            set_camera(&target_camera(&self.bloom_b));
            p.blur.set_uniform("dir", vec2(step / bw, 0.0));
            gl_use_material(&p.blur);
            draw_full(&self.bloom_a.texture);

            set_camera(&target_camera(&self.bloom_a));
            p.blur.set_uniform("dir", vec2(0.0, step / bh));
            gl_use_material(&p.blur);
            draw_full(&self.bloom_b.texture);
        }
        gl_use_default_material();

        start_window();
        let view = layout().view;
        let k = (fx.shock_t / SHOCK_TIME).clamp(0.0, 1.0);
        p.composite.set_texture("Bloom", self.bloom_a.texture.clone());
        p.composite.set_uniform("time", time);
        p.composite.set_uniform(
            "shock",
            [fx.shock_pos.x / view.w, (fx.shock_pos.y - view.y) / view.h, k * 0.75, if k < 1.0 { 1.0 - k } else { 0.0 }],
        );
        p.composite.set_uniform("wobble", fx.wobble);
        p.composite.set_uniform("danger", fx.danger);
        p.composite.set_uniform("flash", fx.flash);
        p.composite.set_uniform("aspect", view.w / view.h);
        p.composite.set_uniform("ydown", YDOWN);
        p.composite.set_uniform("bloom_amount", 0.9f32);
        gl_use_material(&p.composite);
        draw_full(&self.scene.texture);
        gl_use_default_material();
    }
}

/// The red warning at the bottom of the screen, without the shader.
fn danger_glow(danger: f32) {
    if danger > 0.0 {
        let v = layout().view;
        let pulse = 0.4 + 0.14 * (get_time() as f32 * 6.0).sin();
        with_sprites(|s| {
            let size = vec2(v.w * 2.0, v.h * 0.5);
            quad(s, Some(s.glow), vec2(v.center().x, v.bottom()), size, Color::new(0.95, 0.12, 0.1, danger * pulse));
        });
    }
}

/// Whether texture v grows downwards on screen in the final pass.
const YDOWN: f32 = 0.0;
