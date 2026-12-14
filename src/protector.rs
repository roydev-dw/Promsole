//! Protector de pantalla «Singularidad»: tras unos minutos sin teclado ni ratón
//! cubre la ventana con el disco inclinado del ícono, estrellas y estrellas
//! fugaces. Solo tapa la ventana: los PTY siguen corriendo debajo.
//!
//! La decisión de activar/descartar son funciones puras (con pruebas); el
//! dibujo es un port del prototipo HTML (`singularidad`, `drawBands`,
//! `drawStars`, `drawComet`, `glow`) con las primitivas de egui: los degradados
//! radiales son mallas con color por vértice.

use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

use egui::epaint::Mesh;
use egui::{pos2, vec2, Align2, Color32, Context, Event, FontId, Key, LayerId, Order, Painter, PointerButton, Pos2, Shape, Stroke};

/// Entrada ignorada justo tras activarse (p. ej. el clic de «Probar ahora»).
pub const GRACE: Duration = Duration::from_millis(300);
/// Intervalo de repintado mientras está activo (~30 fps).
pub const FRAME: Duration = Duration::from_millis(33);

// ------------------------------------------------------------ decisiones puras

fn threshold(minutes: u32) -> Duration {
    Duration::from_secs(60 * u64::from(minutes.max(1)))
}

/// ¿Hay que mostrar el protector? Nunca con un diálogo de aprobación abierto.
pub fn should_activate(enabled: bool, active: bool, idle: Duration, minutes: u32, approval_open: bool) -> bool {
    enabled && !active && !approval_open && idle >= threshold(minutes)
}

/// Tiempo que falta para activarse (para `request_repaint_after`); `None` si
/// no hay nada que esperar.
pub fn time_until_activation(enabled: bool, active: bool, idle: Duration, minutes: u32, approval_open: bool) -> Option<Duration> {
    (enabled && !active && !approval_open).then(|| threshold(minutes).saturating_sub(idle) + Duration::from_millis(50))
}

/// ¿Hay que descartarlo? Un pedido de aprobación lo descarta siempre; la
/// entrada de usuario solo pasada la gracia inicial. `locked` (capturas) lo fija.
pub fn should_dismiss(since_active: Duration, input_seen: bool, approval_open: bool, locked: bool) -> bool {
    !locked && (approval_open || (input_seen && since_active >= GRACE))
}

/// Eventos que cuentan como actividad del usuario.
fn is_input(ev: &Event) -> bool {
    matches!(
        ev,
        Event::Key { .. }
            | Event::Text(_)
            | Event::PointerButton { .. }
            | Event::PointerMoved(_)
            | Event::MouseMoved(_)
            | Event::MouseWheel { .. }
            | Event::Touch { .. }
            | Event::Paste(_)
            | Event::Copy
            | Event::Cut
            | Event::Ime(_)
    )
}

// ------------------------------------------------------------------- estado

pub struct State {
    pub active: bool,
    /// Capturas: no se descarta con la entrada.
    pub locked: bool,
    last_input: Instant,
    since: Instant,
    last_frame: Instant,
    input_seen: bool,
    last_ptr: Option<Pos2>,
    // La tecla/botón que lo descartó: sus repeticiones y su suelta tampoco llegan al shell.
    held_key: Option<Key>,
    held_button: Option<PointerButton>,
    scene: Scene,
}

impl State {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            active: false,
            locked: false,
            last_input: now,
            since: now,
            last_frame: now,
            input_seen: false,
            last_ptr: None,
            held_key: None,
            held_button: None,
            scene: Scene::new(seed()),
        }
    }

    pub fn idle(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.last_input)
    }

    pub fn since_active(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.since)
    }

    pub fn input_seen(&self) -> bool {
        self.input_seen
    }

    /// Muestra el protector con la animación en t = 0.
    pub fn activate(&mut self, now: Instant) {
        self.active = true;
        self.since = now;
        self.last_frame = now;
        self.input_seen = false;
        self.scene = Scene::new(seed());
    }

    pub fn deactivate(&mut self, now: Instant) {
        self.active = false;
        self.input_seen = false;
        self.last_input = now;
    }

    /// Quita de `events` la entrada que el protector consume y registra la
    /// actividad. Con el protector activo nada de esto llega a la interfaz ni al shell.
    pub fn filter(&mut self, events: &mut Vec<Event>, now: Instant) {
        let mut swallow_text = false;
        events.retain(|ev| {
            // Restos de la tecla o botón que descartó el protector.
            match ev {
                Event::Key { key, pressed, .. } if Some(*key) == self.held_key => {
                    if !*pressed {
                        self.held_key = None;
                    }
                    swallow_text = *pressed;
                    return false;
                }
                Event::Text(_) if swallow_text => return false,
                Event::PointerButton { button, pressed: false, .. } if Some(*button) == self.held_button => {
                    self.held_button = None;
                    return false;
                }
                _ => {}
            }
            if !is_input(ev) {
                return true;
            }
            let moved = match ev {
                Event::PointerMoved(p) => {
                    let moved = self.last_ptr != Some(*p);
                    self.last_ptr = Some(*p);
                    moved
                }
                _ => true,
            };
            if !self.active {
                if moved {
                    self.last_input = now;
                }
                return true;
            }
            // Activo: se consume y, pasada la gracia, descarta el protector.
            let release = matches!(ev, Event::Key { pressed: false, .. } | Event::PointerButton { pressed: false, .. });
            if moved && !release && self.since_active(now) >= GRACE {
                self.input_seen = true;
                match ev {
                    Event::Key { key, pressed: true, .. } => self.held_key = Some(*key),
                    Event::PointerButton { button, pressed: true, .. } => self.held_button = Some(*button),
                    _ => {}
                }
            }
            false
        });
    }

    /// Dibuja un cuadro. `vel` multiplica el giro y el parpadeo.
    pub fn paint(&mut self, ctx: &Context, now: Instant, vel: f32, fugaces: bool, reloj: bool) {
        let dt = now.saturating_duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;
        let t = self.since_active(now).as_secs_f32();
        let rect = ctx.content_rect();
        let p = ctx.layer_painter(LayerId::new(Order::Debug, egui::Id::new("protector_pantalla")));
        let (w, h) = (rect.width(), rect.height());
        let sc = &mut self.scene;
        sc.ts += dt * vel;
        p.rect_filled(rect, 0.0, rgba(C_BG, 1.0));
        sc.stars(&p, w, h, t);
        if fugaces {
            sc.comet(&p, w, h, t, dt);
        }
        sc.singularidad(&p, w, h, dt * vel);
        if reloj {
            let hora = chrono::Local::now().format("%H:%M").to_string();
            let x = rect.center().x;
            let hint_y = rect.bottom() - 28.0 - 8.4;
            p.text(pos2(x, hint_y), Align2::CENTER_CENTER, "Void · pulsa cualquier tecla para volver", FontId::proportional(12.0), rgba(C_MUTED, 0.6));
            p.text(pos2(x, hint_y - 8.4 - 6.0 - 10.5), Align2::CENTER_CENTER, hora, FontId::proportional(15.0), rgba(C_FG, 0.55));
        }
    }
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9E37_79B9, |d| d.as_nanos() as u64)
}

// ------------------------------------------------------------------ dibujo

type Rgb = [u8; 3];
const C_BG: Rgb = [7, 4, 12];
const C_FG: Rgb = [228, 222, 242];
const C_MUTED: Rgb = [138, 128, 166];
const C_ACCENT: Rgb = [157, 123, 255];
const C_VIOLET: Rgb = [184, 140, 255];
const C_PALE: Rgb = [210, 182, 255];
const C_WHITE: Rgb = [244, 240, 252];

const TILT: f32 = -0.244_346_1; // −14°, como el ícono
const FLAT: f32 = 0.235;
const BAND_TONES: [Rgb; 5] = [[84, 46, 164], [104, 60, 192], [122, 76, 214], [140, 94, 232], [156, 112, 245]];
const PER_ROW: usize = 5;
const ROWS: usize = 17;
const DISK: usize = 1300;
const STARS: usize = 180;

fn rgba(c: Rgb, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn lerp4(a: [f32; 4], b: [f32; 4], k: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

fn col4(c: [f32; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8, c[3].round() as u8)
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        // xorshift64*: suficiente para dispersar partículas.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + self.next() * (b - a)
    }
}

struct Star {
    x: f32,
    y: f32,
    r: f32,
    p: f32,
    s: f32,
    base: f32,
    flare_at: f32,
    flare_len: f32,
}

struct Particle {
    r: f32,
    a: f32,
    w: f32,
    c: Rgb,
}

struct Comet {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    sp: f32,
    age: f32,
    life: f32,
    len: f32,
}

struct Band {
    lat: f32,
    lon: f32,
    c: Rgb,
}

struct Scene {
    rng: Rng,
    /// Reloj de la animación escalado por la velocidad (parpadeo y giro de bandas).
    ts: f32,
    stars: Vec<Star>,
    disk: Vec<Particle>,
    bands: Vec<Band>,
    comet: Option<Comet>,
    next_comet: f32,
}

impl Scene {
    fn new(seed: u64) -> Self {
        let mut r = Rng(seed | 1);
        let stars = (0..STARS)
            .map(|_| Star {
                x: r.next(),
                y: r.next(),
                r: r.range(0.4, 1.2),
                p: r.range(0.0, 6.28),
                s: r.range(0.08, 0.25),
                base: r.range(0.08, 0.24),
                flare_at: r.range(2.0, 60.0),
                flare_len: 0.0,
            })
            .collect();
        let disk = (0..DISK)
            .map(|_| {
                let rr = r.next().powf(0.9);
                let a = r.range(0.0, 6.283);
                let w = r.range(0.85, 1.15);
                let c = if r.next() < 0.18 { C_WHITE } else if r.next() < 0.55 { C_PALE } else { C_VIOLET };
                Particle { r: rr, a, w, c }
            })
            .collect();
        // Grilla regular: 17 alturas × 5 trazos, filas alternas desplazadas medio paso.
        let step = TAU / PER_ROW as f32;
        let bands = (0..ROWS * PER_ROW)
            .map(|i| {
                let (row, k) = (i / PER_ROW, i % PER_ROW);
                Band {
                    lat: (-80.0 + row as f32 * 10.0).to_radians(),
                    lon: k as f32 * step + (row % 2) as f32 * step / 2.0,
                    c: BAND_TONES[(row * 2 + k * 3) % BAND_TONES.len()],
                }
            })
            .collect();
        let next_comet = r.range(25.0, 50.0);
        Self { rng: r, ts: 0.0, stars, disk, bands, comet: None, next_comet }
    }

    /// Estrellas: parpadeo propio y, cada tanto, un destello lento de una sola.
    fn stars(&mut self, p: &Painter, w: f32, h: f32, t: f32) {
        let ts = self.ts;
        for s in &mut self.stars {
            let mut a = s.base * (0.7 + 0.3 * (ts * s.s + s.p).sin());
            let mut boost = 0.0;
            if t >= s.flare_at {
                if s.flare_len == 0.0 {
                    s.flare_len = self.rng.range(6.0, 10.0);
                }
                let k = (t - s.flare_at) / s.flare_len;
                if k >= 1.0 {
                    s.flare_at = t + self.rng.range(30.0, 90.0);
                    s.flare_len = 0.0;
                } else {
                    boost = (PI * k).sin();
                }
            }
            a = (a + boost * 0.22).min(1.0);
            let (x, y, r) = (s.x * w, s.y * h, s.r * (1.0 + boost * 0.3));
            if boost > 0.05 {
                glow(p, pos2(x, y), r * 4.0, C_PALE, boost * 0.08);
            }
            p.circle_filled(pos2(x, y), r, rgba(C_WHITE, a));
        }
    }

    /// Estrella fugaz en diagonal con estela que se afina.
    fn comet(&mut self, p: &Painter, w: f32, h: f32, t: f32, dt: f32) {
        if self.comet.is_none() && t >= self.next_comet {
            let r = &mut self.rng;
            let from_left = r.next() < 0.5;
            let ang = r.range(0.25, 0.6);
            let x = if from_left { r.range(-0.1, 0.5) * w } else { r.range(0.5, 1.1) * w };
            self.comet = Some(Comet {
                x,
                y: r.range(-0.05, 0.35) * h,
                vx: if from_left { ang.cos() } else { -ang.cos() },
                vy: ang.sin(),
                sp: r.range(650.0, 1000.0),
                age: 0.0,
                life: r.range(1.0, 1.7),
                len: r.range(200.0, 340.0),
            });
        }
        let Some(c) = self.comet.as_mut() else { return };
        c.age += dt;
        c.x += c.vx * c.sp * dt;
        c.y += c.vy * c.sp * dt;
        let k = c.age / c.life;
        if k >= 1.0 {
            self.comet = None;
            self.next_comet = t + self.rng.range(45.0, 120.0);
            return;
        }
        let fade = (PI * k).sin();
        const N: usize = 16;
        for i in 0..N {
            let (a0, a1) = (i as f32 / N as f32, (i + 1) as f32 / N as f32);
            let col = rgba(if i < 3 { C_WHITE } else { C_PALE }, fade * (1.0 - a0));
            p.line_segment(
                [pos2(c.x - c.vx * c.len * a0, c.y - c.vy * c.len * a0), pos2(c.x - c.vx * c.len * a1, c.y - c.vy * c.len * a1)],
                Stroke::new(2.8 * (1.0 - a0) + 0.4, col),
            );
        }
        glow(p, pos2(c.x, c.y), 16.0, C_WHITE, fade * 0.7);
    }

    /// Disco inclinado −14° (alto = 23 % del ancho), esfera con volumen y bandas que giran.
    /// `dv` es el dt ya escalado por la velocidad.
    fn singularidad(&mut self, p: &Painter, w: f32, h: f32, dv: f32) {
        let (cx, cy) = (w / 2.0, h / 2.0);
        let big_r = w.min(h) * 0.40;
        let s = big_r * 0.30;
        let r0 = s * 1.35;
        let (co, si) = (TILT.cos(), TILT.sin());
        let proj = |a: f32, rr: f32| {
            let (x, y) = (a.cos() * rr, a.sin() * rr * FLAT);
            pos2(cx + x * co - y * si, cy + x * si + y * co)
        };
        glow(p, pos2(cx, cy), big_r * 1.3, C_ACCENT, 0.10);
        let streak = |q: &Particle, alpha_k: f32| {
            let rr = r0 + q.r * (big_r - r0);
            let b = q.a.cos();
            let len = 0.05 + 0.10 * (1.0 - q.r);
            let a = (alpha_k * (0.18 + 0.55 * (1.0 - q.r)) * (0.55 + 0.45 * b)).max(0.0);
            p.line_segment([proj(q.a - len, rr), proj(q.a, rr)], Stroke::new(0.8 + 1.1 * (1.0 - q.r), rgba(q.c, a)));
        };
        for q in &mut self.disk {
            q.a += dv * q.w * 0.9 * ((r0 + q.r * (big_r - r0)) / r0).powf(-1.5);
        }
        // Mitad trasera (sin(a) < 0 queda arriba de la esfera) antes de la esfera.
        for q in self.disk.iter().filter(|q| q.a.sin() < 0.0) {
            streak(q, 0.6);
        }
        p.add(Shape::mesh(sphere_mesh(cx, cy, s)));
        self.bands(p, cx, cy, s);
        p.add(Shape::mesh(rim_mesh(cx, cy, s)));
        // Mitad delantera encima de la esfera.
        for q in self.disk.iter().filter(|q| q.a.sin() >= 0.0) {
            streak(q, 1.0);
        }
    }

    /// Trazos sobre paralelos del eje del disco que avanzan en longitud como un cuerpo rígido.
    fn bands(&self, p: &Painter, cx: f32, cy: f32, s: f32) {
        let lean = FLAT.acos();
        let axis = [TILT.sin() * lean.sin(), -TILT.cos() * lean.sin(), lean.cos()];
        let mut e1 = [-axis[2] * axis[0], -axis[2] * axis[1], 1.0 - axis[2] * axis[2]];
        let n1 = (e1[0] * e1[0] + e1[1] * e1[1] + e1[2] * e1[2]).sqrt();
        e1 = e1.map(|x| x / n1);
        let e2 = [axis[1] * e1[2] - axis[2] * e1[1], axis[2] * e1[0] - axis[0] * e1[2], axis[0] * e1[1] - axis[1] * e1[0]];
        let pt = |lat: f32, lon: f32| -> [f32; 3] {
            let (cl, sl, cs, sn) = (lat.cos(), lat.sin(), lon.cos(), lon.sin());
            std::array::from_fn(|i| axis[i] * sl + e1[i] * cl * cs + e2[i] * cl * sn)
        };
        let (len, w, steps) = (TAU / PER_ROW as f32 * 0.78, 0.03_f32, 28);
        let mut mesh = Mesh::default();
        for b in &self.bands {
            let l0 = b.lon + self.ts * 0.30; // giro rígido: la grilla no se deforma
            for i in 0..steps {
                let (fa, fb) = (i as f32 / steps as f32, (i + 1) as f32 / steps as f32);
                let (la, lb) = (l0 + len * fa, l0 + len * fb);
                let (ha, hb) = (w * (PI * fa).sin(), w * (PI * fb).sin());
                let q = [pt(b.lat - ha, la), pt(b.lat + ha, la), pt(b.lat + hb, lb), pt(b.lat - hb, lb)];
                let z = (q[0][2] + q[2][2]) / 2.0;
                if z <= 0.0 {
                    continue; // cara oculta
                }
                let col = rgba(b.c, 0.16 + 0.20 * z);
                let base = mesh.vertices.len() as u32;
                for v in q {
                    mesh.colored_vertex(pos2(cx + v[0] * s, cy + v[1] * s), col);
                }
                mesh.add_triangle(base, base + 1, base + 2);
                mesh.add_triangle(base, base + 2, base + 3);
            }
        }
        p.add(Shape::mesh(mesh));
    }
}

/// Degradado radial de `c` con alpha `a` en el centro a transparente en el borde.
fn glow(p: &Painter, c: Pos2, r: f32, col: Rgb, a: f32) {
    const N: u32 = 32;
    let mut m = Mesh::default();
    m.colored_vertex(c, rgba(col, a));
    for i in 0..N {
        let t = i as f32 / N as f32 * TAU;
        m.colored_vertex(c + vec2(t.cos(), t.sin()) * r, rgba(col, 0.0));
    }
    for i in 0..N {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    p.add(Shape::mesh(m));
}

/// Esfera iluminada desde arriba a la izquierda: el degradado de dos círculos del
/// prototipo (foco en (−.35S, −.45S), radio .05S → centro, radio S) como anillos.
fn sphere_mesh(cx: f32, cy: f32, s: f32) -> Mesh {
    const N: u32 = 64;
    const STOPS: [(f32, [f32; 4]); 3] = [(0.0, [43.0, 28.0, 85.0, 255.0]), (0.45, [12.0, 7.0, 24.0, 255.0]), (1.0, [2.0, 1.0, 4.0, 255.0])];
    let color = |u: f32| {
        let i = if u <= STOPS[1].0 { 0 } else { 1 };
        let ((u0, c0), (u1, c1)) = (STOPS[i], STOPS[i + 1]);
        col4(lerp4(c0, c1, (u - u0) / (u1 - u0)))
    };
    let (f, c) = (pos2(cx - s * 0.35, cy - s * 0.45), pos2(cx, cy));
    let us = [0.0, 0.08, 0.16, 0.25, 0.35, 0.45, 0.55, 0.65, 0.75, 0.85, 0.93, 1.0];
    let mut m = Mesh::default();
    m.colored_vertex(f, color(0.0));
    for &u in &us {
        let (center, rad, col) = (f + (c - f) * u, s * (0.05 + 0.95 * u), color(u));
        for i in 0..N {
            let a = i as f32 / N as f32 * TAU;
            m.colored_vertex(center + vec2(a.cos(), a.sin()) * rad, col);
        }
    }
    let ring = |k: u32, i: u32| 1 + k * N + i % N;
    for i in 0..N {
        m.add_triangle(0, ring(0, i), ring(0, i + 1));
    }
    for k in 0..us.len() as u32 - 1 {
        for i in 0..N {
            m.add_triangle(ring(k, i), ring(k + 1, i), ring(k + 1, i + 1));
            m.add_triangle(ring(k, i), ring(k + 1, i + 1), ring(k, i + 1));
        }
    }
    m
}

/// Borde iluminado arriba a la derecha: trazo de 2.2 px con degradado lineal
/// (blanco → violeta → acento) que va de (cx+S, cy−S) a (cx−S, cy+S).
fn rim_mesh(cx: f32, cy: f32, s: f32) -> Mesh {
    const N: u32 = 120;
    let stops: [(f32, [f32; 4]); 3] = [
        (0.0, [C_WHITE[0] as f32, C_WHITE[1] as f32, C_WHITE[2] as f32, 0.95 * 255.0]),
        (0.4, [C_VIOLET[0] as f32, C_VIOLET[1] as f32, C_VIOLET[2] as f32, 0.8 * 255.0]),
        (1.0, [C_ACCENT[0] as f32, C_ACCENT[1] as f32, C_ACCENT[2] as f32, 0.15 * 255.0]),
    ];
    let color = |q: Pos2| {
        // Proyección sobre el eje del degradado (0 en la punta clara, 1 en la opuesta).
        let u = (((q.x - (cx + s)) * -2.0 * s + (q.y - (cy - s)) * 2.0 * s) / (8.0 * s * s)).clamp(0.0, 1.0);
        let i = if u <= stops[1].0 { 0 } else { 1 };
        let ((u0, c0), (u1, c1)) = (stops[i], stops[i + 1]);
        col4(lerp4(c0, c1, (u - u0) / (u1 - u0)))
    };
    let mut m = Mesh::default();
    for i in 0..N {
        let a = i as f32 / N as f32 * TAU;
        let d = vec2(a.cos(), a.sin());
        for r in [s - 1.1, s + 1.1] {
            let q = pos2(cx, cy) + d * r;
            m.colored_vertex(q, color(pos2(cx, cy) + d * s));
        }
    }
    for i in 0..N {
        let (a, b) = (2 * i, 2 * ((i + 1) % N));
        m.add_triangle(a, a + 1, b);
        m.add_triangle(a + 1, b + 1, b);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    fn key(key: Key, pressed: bool, repeat: bool) -> Event {
        Event::Key { key, physical_key: None, pressed, repeat, modifiers: egui::Modifiers::NONE }
    }

    #[test]
    fn activa_solo_pasado_el_tiempo() {
        assert!(!should_activate(true, false, MIN * 4, 5, false));
        assert!(should_activate(true, false, MIN * 5, 5, false));
        assert!(should_activate(true, false, MIN * 9, 5, false));
    }

    #[test]
    fn no_activa_desactivado_ni_con_aprobacion_ni_ya_activo() {
        assert!(!should_activate(false, false, MIN * 99, 5, false));
        assert!(!should_activate(true, false, MIN * 99, 5, true));
        assert!(!should_activate(true, true, MIN * 99, 5, false));
        assert_eq!(time_until_activation(false, false, MIN, 5, false), None);
        assert_eq!(time_until_activation(true, false, MIN, 5, true), None);
    }

    #[test]
    fn cero_minutos_cuenta_como_uno() {
        assert!(should_activate(true, false, MIN, 0, false));
    }

    #[test]
    fn espera_restante() {
        let r = time_until_activation(true, false, MIN * 2, 5, false).unwrap();
        assert!(r >= MIN * 3 && r < MIN * 3 + Duration::from_secs(1));
        // Ya vencido: repinta enseguida.
        assert!(time_until_activation(true, false, MIN * 6, 5, false).unwrap() < Duration::from_secs(1));
    }

    #[test]
    fn descarta_con_entrada_tras_la_gracia() {
        assert!(!should_dismiss(Duration::from_millis(100), true, false, false));
        assert!(should_dismiss(GRACE, true, false, false));
        assert!(!should_dismiss(Duration::from_secs(5), false, false, false));
    }

    #[test]
    fn aprobacion_lo_descarta_y_el_bloqueo_no_deja_descartar() {
        assert!(should_dismiss(Duration::ZERO, false, true, false));
        assert!(!should_dismiss(Duration::from_secs(9), true, false, true));
    }

    #[test]
    fn inactivo_deja_pasar_la_entrada_y_reinicia_el_reloj() {
        let mut s = State::new();
        s.last_input = Instant::now() - MIN * 3;
        let mut evs = vec![Event::Text("a".into()), key(Key::A, true, false)];
        s.filter(&mut evs, Instant::now());
        assert_eq!(evs.len(), 2);
        assert!(s.idle(Instant::now()) < Duration::from_secs(1));
    }

    #[test]
    fn activo_consume_teclas_y_clics_y_pide_descartar() {
        let t0 = Instant::now();
        let mut s = State::new();
        s.activate(t0);
        let t1 = t0 + Duration::from_secs(2);
        let mut evs = vec![key(Key::A, true, false), Event::Text("a".into()), Event::PointerButton { pos: pos2(1.0, 1.0), button: PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }];
        s.filter(&mut evs, t1);
        assert!(evs.is_empty());
        assert!(s.input_seen());
    }

    #[test]
    fn la_gracia_ignora_la_entrada_sin_descartar() {
        let t0 = Instant::now();
        let mut s = State::new();
        s.activate(t0);
        let mut evs = vec![Event::PointerMoved(pos2(5.0, 5.0)), key(Key::Enter, true, false)];
        s.filter(&mut evs, t0 + Duration::from_millis(100));
        assert!(evs.is_empty());
        assert!(!s.input_seen());
    }

    #[test]
    fn repeticiones_y_suelta_de_la_tecla_que_descarto_no_llegan() {
        let t0 = Instant::now();
        let mut s = State::new();
        s.activate(t0);
        let t1 = t0 + Duration::from_secs(2);
        s.filter(&mut vec![key(Key::A, true, false)], t1);
        s.deactivate(t1);
        let mut evs = vec![key(Key::A, true, true), Event::Text("a".into()), key(Key::A, false, false), Event::Text("b".into())];
        s.filter(&mut evs, t1);
        // Solo sobrevive el texto posterior a la suelta.
        assert_eq!(evs.len(), 1);
        assert!(matches!(&evs[0], Event::Text(t) if t == "b"));
    }

    #[test]
    fn el_puntero_quieto_no_cuenta_como_movimiento() {
        let t0 = Instant::now();
        let mut s = State::new();
        s.last_input = t0 - MIN;
        s.filter(&mut vec![Event::PointerMoved(pos2(3.0, 3.0))], t0);
        let before = s.last_input;
        s.filter(&mut vec![Event::PointerMoved(pos2(3.0, 3.0))], t0 + Duration::from_secs(5));
        assert_eq!(s.last_input, before);
    }

    #[test]
    fn la_escena_arranca_en_t0_con_cometa_diferido() {
        let sc = Scene::new(42);
        assert_eq!(sc.stars.len(), STARS);
        assert_eq!(sc.disk.len(), DISK);
        assert_eq!(sc.bands.len(), ROWS * PER_ROW);
        assert!((25.0..50.0).contains(&sc.next_comet));
        assert!(sc.comet.is_none());
    }
}
