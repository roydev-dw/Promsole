//! Iconos dibujados con `egui::Painter`, reutilizables en chips, popups,
//! barra lateral y barra superior. Todos usan trazo de 1.5 px y se dibujan
//! dentro de un cuadro de 14x14 centrado en el rectángulo que se les pasa,
//! así que no dependen de glifos que puedan faltar en la fuente.

use crate::widgets::TipExt;
use egui::{Color32, Rect, Stroke, pos2, vec2};

/// Trazo único de todos los iconos.
pub const STROKE: f32 = 1.5;
/// Caja de un icono: 16 px, con el dibujo dentro de `GLYPH` (14 px).
pub const ICON_SIZE: f32 = 16.0;
pub const GLYPH: f32 = 14.0;
/// Semi-extensión de la línea central del dibujo: con el trazo (±0.75)
/// el icono mide ~12.5 px de alto y ancho, igual para todos.
const R: f32 = 5.5;
/// Botón de icono: área clicable de 28x28, separación mínima y radio del hover.
pub const BTN: f32 = 28.0;
pub const BTN_GAP: f32 = 8.0;
pub const BTN_RADIUS: f32 = 6.0;

fn box14(r: Rect) -> Rect {
    Rect::from_center_size(r.center(), vec2(GLYPH, GLYPH))
}

/// Cuadro de 28x28 centrado en `center` para un botón de icono.
pub fn button_rect(center: egui::Pos2) -> Rect {
    Rect::from_center_size(center, vec2(BTN, BTN))
}

/// Botón de icono: hover con fondo redondeado del tamaño del botón; muted en
/// reposo y foreground en hover. Devuelve `true` al hacer clic.
pub fn button(
    ui: &mut egui::Ui,
    th: &crate::theme::Theme,
    id: egui::Id,
    rect: Rect,
    tooltip: &str,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> bool {
    let resp = ui.interact(rect, id, egui::Sense::click()).tip(tooltip);
    if resp.hovered() {
        ui.painter().rect_filled(rect, BTN_RADIUS, th.surface2());
    }
    let color = if resp.hovered() { th.foreground } else { th.muted() };
    draw(ui.painter(), rect, color);
    resp.clicked()
}

/// Panel con barra lateral: un solo contorno y un divisor vertical.
pub fn tabs(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let rect = Rect::from_center_size(c, vec2(2.0 * R, 2.0 * R));
    p.rect_stroke(rect, 2.0, s, egui::StrokeKind::Middle);
    line(p, pos2(c.x - 1.5, c.y - R), pos2(c.x - 1.5, c.y + R), s);
}

/// Como `tabs`, con la barra lateral a la derecha.
pub fn tabs_right(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let rect = Rect::from_center_size(c, vec2(2.0 * R, 2.0 * R));
    p.rect_stroke(rect, 2.0, s, egui::StrokeKind::Middle);
    line(p, pos2(c.x + 1.5, c.y - R), pos2(c.x + 1.5, c.y + R), s);
}

/// Panel dividido: un solo contorno (como `tabs`), una columna a la izquierda
/// y dos celdas a la derecha, con divisores en vez de tres cajas.
pub fn split(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let rect = Rect::from_center_size(c, vec2(2.0 * R, 2.0 * R));
    p.rect_stroke(rect, 2.0, s, egui::StrokeKind::Middle);
    line(p, pos2(c.x - 0.5, c.y - R), pos2(c.x - 0.5, c.y + R), s);
    line(p, pos2(c.x - 0.5, c.y), pos2(c.x + R, c.y), s);
}

/// Campanita de notificaciones, estilo contorno: cúpula, base abierta con
/// borde y badajo. Misma caja óptica y trazo que el resto.
pub fn bell(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let rad = 3.8_f32;
    let top = pos2(c.x, c.y - 0.6 - rad);
    let mut pts = Vec::new();
    // Semicírculo superior, de izquierda a derecha.
    for i in 0..=12 {
        let a = std::f32::consts::PI * (1.0 + i as f32 / 12.0);
        pts.push(pos2(c.x + rad * a.cos(), c.y - 0.6 + rad * a.sin()));
    }
    pts.push(pos2(c.x + rad, c.y + 2.2));
    pts.push(pos2(c.x + R, c.y + 3.6));
    pts.push(pos2(c.x - R, c.y + 3.6));
    pts.push(pos2(c.x - rad, c.y + 2.2));
    pts.push(pts[0]);
    p.add(egui::Shape::line(pts, s));
    line(p, pos2(top.x, top.y - 1.2), top, s);
    // Badajo.
    line(p, pos2(c.x - 1.4, c.y + 5.6), pos2(c.x + 1.4, c.y + 5.6), s);
}

/// Cruz de cierre (×), misma caja y trazo que el resto.
pub fn close(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let d = 4.5;
    line(p, pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d), s);
    line(p, pos2(c.x - d, c.y + d), pos2(c.x + d, c.y - d), s);
}

fn line(p: &egui::Painter, a: egui::Pos2, b: egui::Pos2, s: Stroke) {
    p.line_segment([a, b], s);
}

/// Marca de verificación vectorial: se dibuja con trazo, no con un glifo,
/// para poder darle el grosor y el color exactos (✓ de fila activa).
pub fn check(p: &egui::Painter, r: Rect, color: Color32, width: f32) {
    let c = r.center();
    let s = Stroke::new(width, color);
    line(p, pos2(c.x - 3.5, c.y + 0.5), pos2(c.x - 0.8, c.y + 3.2), s);
    line(p, pos2(c.x - 0.8, c.y + 3.2), pos2(c.x + 4.0, c.y - 3.6), s);
}

/// Rama git: tallo con tres nodos. Misma caja óptica (~11 px de alto dentro
/// de 14) y mismo trazo que el resto de iconos.
pub fn branch(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let rad = 1.6_f32;
    line(p, pos2(c.x - 3.0, c.y + 3.9), pos2(c.x - 3.0, c.y - 3.9), s);
    line(p, pos2(c.x - 3.0, c.y - 0.8), pos2(c.x + 3.0, c.y - 3.9), s);
    p.circle_stroke(pos2(c.x - 3.0, c.y + 3.9), rad, s);
    p.circle_stroke(pos2(c.x - 3.0, c.y - 3.9), rad, s);
    p.circle_stroke(pos2(c.x + 3.0, c.y - 3.9), rad, s);
}

/// Carpeta, estilo contorno.
pub fn folder(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let (l, rt, t, bt) = (c.x - R, c.x + R, c.y - R, c.y + R);
    let pts = [
        pos2(l, t + 0.5),
        pos2(l + 4.5, t + 0.5),
        pos2(l + 6.5, t + 2.5),
        pos2(rt, t + 2.5),
        pos2(rt, bt),
        pos2(l, bt),
        pos2(l, t + 0.5),
    ];
    for w in pts.windows(2) {
        line(p, w[0], w[1], s);
    }
}

/// Archivo: hoja con la esquina doblada.
pub fn file(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let (x, y) = (c.x - 4.5, c.y - R);
    let (w, h, f) = (9.0, 2.0 * R, 3.0);
    let pts = [
        pos2(x, y),
        pos2(x + w - f, y),
        pos2(x + w, y + f),
        pos2(x + w, y + h),
        pos2(x, y + h),
        pos2(x, y),
    ];
    for q in pts.windows(2) {
        line(p, q[0], q[1], s);
    }
    line(p, pos2(x + w - f, y), pos2(x + w - f, y + f), s);
    line(p, pos2(x + w - f, y + f), pos2(x + w, y + f), s);
}

/// Reloj con dos agujas.
pub fn clock(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    p.circle_stroke(c, R, s);
    line(p, c, pos2(c.x, c.y - 3.5), s);
    line(p, c, pos2(c.x + 3.0, c.y + 1.5), s);
}

/// Hexágono con una muesca: símbolo de Node.
pub fn hexagon(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let rad = R;
    let pts: Vec<egui::Pos2> = (0..6)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 6.0 + std::f32::consts::FRAC_PI_6;
            pos2(c.x + rad * a.cos(), c.y + rad * a.sin())
        })
        .collect();
    for i in 0..6 {
        line(p, pts[i], pts[(i + 1) % 6], s);
    }
    line(
        p,
        pos2(c.x - rad * 0.40, c.y),
        pos2(c.x + rad * 0.40, c.y),
        s,
    );
    line(
        p,
        pos2(c.x + rad * 0.40, c.y),
        pos2(c.x + rad * 0.12, c.y - rad * 0.32),
        s,
    );
}

/// Lupa, con el mango hacia abajo a la derecha.
pub fn search(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    p.circle_stroke(pos2(c.x - 1.0, c.y - 1.0), 4.5, s);
    line(p, pos2(c.x + 2.0, c.y + 2.0), pos2(c.x + 5.5, c.y + 5.5), s);
}

/// Signo más.
pub fn plus(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    line(p, pos2(c.x - 5.5, c.y), pos2(c.x + 5.5, c.y), s);
    line(p, pos2(c.x, c.y - 5.5), pos2(c.x, c.y + 5.5), s);
}

/// Terminal (>_): chevron y guion bajo, misma caja óptica y trazo.
pub fn terminal(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    line(p, pos2(c.x - R, c.y - 3.5), pos2(c.x - 1.5, c.y), s);
    line(p, pos2(c.x - 1.5, c.y), pos2(c.x - R, c.y + 3.5), s);
    line(p, pos2(c.x + 0.5, c.y + 3.5), pos2(c.x + R, c.y + 3.5), s);
}

/// Flecha hacia arriba (fila "Directorio superior").
pub fn arrow_up(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    line(p, pos2(c.x, c.y + 5.5), pos2(c.x, c.y - 5.5), s);
    line(p, pos2(c.x, c.y - 5.5), pos2(c.x - 4.0, c.y - 1.0), s);
    line(p, pos2(c.x, c.y - 5.5), pos2(c.x + 4.0, c.y - 1.0), s);
}

/// Engranaje en contorno: un solo perfil cerrado con seis dientes y un
/// círculo central hueco.
pub fn gear(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let (root, tip) = (4.3_f32, R + 0.2);
    let (base_half, tip_half) = (13.0_f32.to_radians(), 8.5_f32.to_radians());
    let n = 6;
    let mut pts = Vec::with_capacity(n * 4);
    for i in 0..n {
        let a = std::f32::consts::TAU * i as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
        for (rad, da) in [(root, -base_half), (tip, -tip_half), (tip, tip_half), (root, base_half)] {
            let t = a + da;
            pts.push(pos2(c.x + rad * t.cos(), c.y + rad * t.sin()));
        }
    }
    p.add(egui::Shape::closed_line(pts, s));
    p.circle_stroke(c, 1.5, s);
}

/// Capas: dos rectángulos redondeados del mismo tamaño, desplazados en
/// diagonal. El de atrás es sólo contorno; el de delante lleva relleno tenue.
/// Se lee como "capas apiladas", no como un auto/sofá.
pub fn layers(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let size = vec2(8.5, 7.5);
    let back = Rect::from_center_size(pos2(c.x - 1.5, c.y - 1.5), size);
    let front = Rect::from_center_size(pos2(c.x + 1.5, c.y + 1.5), size);
    p.rect_stroke(back, 2.0, s, egui::StrokeKind::Inside);
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 48);
    p.rect_filled(front, 2.0, fill);
    p.rect_stroke(front, 2.0, s, egui::StrokeKind::Inside);
}

/// Sesión de terminal: chevron › grueso dentro de un cuadrado redondeado oscuro.
/// - Cuadrado 16x16 centrado en `center`, radio 4.0, relleno `bg`, sin borde.
/// - Chevron › centrado (corrido +0.5 px a la derecha): ancho 4.5 px, alto 8 px,
///   trazo 2.0 px, color `fg`. Path de 3 puntos para unión limpia.
pub fn session_badge(p: &egui::Painter, center: egui::Pos2, bg: Color32, fg: Color32) {
    let size = 16.0;
    let rect = Rect::from_center_size(center, vec2(size, size));
    p.rect_filled(rect, 4.0, bg);
    // Chevron: (cx-2.0, cy-4.0) → (cx+2.5, cy) → (cx-2.0, cy+4.0)
    let cx = center.x + 0.5;
    let cy = center.y;
    let s = Stroke::new(2.0, fg);
    p.add(egui::Shape::line(
        vec![
            pos2(cx - 2.0, cy - 4.0),
            pos2(cx + 2.5, cy),
            pos2(cx - 2.0, cy + 4.0),
        ],
        s,
    ));
}

/// Llave inglesa en contorno: cabeza redonda con boca en U (que la distingue
/// de una lupa) y mango con punta redondeada, en diagonal.
/// Aporte de @jonathanleivag (PR #1). La barra superior usa `gear`.
#[allow(dead_code)]
pub fn wrench(p: &egui::Painter, r: Rect, color: Color32) {
    // Dibujado directamente en la caja que se pasa (16 px en la barra superior)
    // para que tenga el mismo peso óptico que el icono de pestañas.
    let c = r.center();
    let head = pos2(c.x + 3.0, c.y - 3.0);
    let rad = 4.0_f32;
    let half = 1.5_f32; // media anchura de la boca y del mango
    let len = 12.0_f32; // de centro de cabeza a centro de la punta del mango
    let d = vec2(1.0, -1.0).normalized(); // eje hacia la boca (arriba-derecha)
    let n = vec2(1.0, 1.0).normalized(); // perpendicular al eje
    let off = (half / rad).asin().to_degrees();
    let arc = |out: &mut Vec<egui::Pos2>, center: egui::Pos2, rad: f32, from: f32, to: f32| {
        let steps = (((to - from).abs() / 12.0).ceil() as usize).max(2);
        for i in 0..=steps {
            let a = (from + (to - from) * i as f32 / steps as f32).to_radians();
            out.push(center + vec2(a.cos(), a.sin()) * rad);
        }
    };
    let mut pts = Vec::new();
    // Cabeza, desde el borde de la boca hasta el mango (lado n).
    arc(&mut pts, head, rad, -45.0 + off, 135.0 - off);
    // Mango: lado n, punta semicircular y lado -n.
    let tip = head - d * len;
    arc(&mut pts, tip, half, 45.0, 225.0);
    // Resto de la cabeza, del mango hasta el otro borde de la boca.
    arc(&mut pts, head, rad, 135.0 + off, 315.0 - off);
    // Boca en U hacia dentro de la cabeza.
    pts.push(head - n * half + d * 0.5);
    pts.push(head + n * half + d * 0.5);
    p.add(egui::Shape::closed_line(pts, Stroke::new(STROKE, color)));
}
