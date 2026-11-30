//! Iconos dibujados con `egui::Painter`, reutilizables en chips, popups,
//! barra lateral y barra superior. Todos usan trazo de 1.5 px y se dibujan
//! dentro de un cuadro de 14x14 centrado en el rectángulo que se les pasa,
//! así que no dependen de glifos que puedan faltar en la fuente.

use egui::{Color32, Rect, Stroke, Vec2, pos2, vec2};

const STROKE: f32 = 1.5;

fn box14(r: Rect) -> Rect {
    Rect::from_center_size(r.center(), vec2(14.0, 14.0))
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
    let b = box14(r);
    let s = Stroke::new(STROKE, color);
    let (x, y) = (b.left(), b.top());
    let pts = [
        pos2(x, y + 1.5),
        pos2(x + 5.0, y + 1.5),
        pos2(x + 7.0, y + 3.5),
        pos2(x + 14.0, y + 3.5),
        pos2(x + 14.0, y + 12.5),
        pos2(x, y + 12.5),
        pos2(x, y + 1.5),
    ];
    for w in pts.windows(2) {
        line(p, w[0], w[1], s);
    }
}

/// Archivo: hoja con la esquina doblada.
pub fn file(p: &egui::Painter, r: Rect, color: Color32) {
    let b = box14(r);
    let s = Stroke::new(STROKE, color);
    let (x, y) = (b.left() + 1.0, b.top() + 1.0);
    let pts = [
        pos2(x, y),
        pos2(x + 9.0, y),
        pos2(x + 12.0, y + 3.0),
        pos2(x + 12.0, y + 11.0),
        pos2(x, y + 11.0),
        pos2(x, y),
    ];
    for w in pts.windows(2) {
        line(p, w[0], w[1], s);
    }
    line(p, pos2(x + 9.0, y), pos2(x + 9.0, y + 3.0), s);
    line(p, pos2(x + 9.0, y + 3.0), pos2(x + 12.0, y + 3.0), s);
}

/// Reloj con dos agujas.
pub fn clock(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    p.circle_stroke(c, 5.5, s);
    line(p, c, pos2(c.x, c.y - 3.5), s);
    line(p, c, pos2(c.x + 3.0, c.y + 1.5), s);
}

/// Hexágono con una muesca: símbolo de Node.
pub fn hexagon(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let rad = 5.5_f32;
    let pts: Vec<egui::Pos2> = (0..6)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 6.0 + std::f32::consts::FRAC_PI_6;
            pos2(c.x + rad * a.cos(), c.y + rad * a.sin())
        })
        .collect();
    for i in 0..6 {
        line(p, pts[i], pts[(i + 1) % 6], s);
    }
    line(p, pos2(c.x - rad * 0.40, c.y), pos2(c.x + rad * 0.40, c.y), s);
    line(p, pos2(c.x + rad * 0.40, c.y), pos2(c.x + rad * 0.12, c.y - rad * 0.32), s);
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

/// Flecha hacia arriba (fila "Directorio superior").
pub fn arrow_up(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    line(p, pos2(c.x, c.y + 5.5), pos2(c.x, c.y - 5.5), s);
    line(p, pos2(c.x, c.y - 5.5), pos2(c.x - 4.0, c.y - 1.0), s);
    line(p, pos2(c.x, c.y - 5.5), pos2(c.x + 4.0, c.y - 1.0), s);
}

/// Engranaje con ocho dientes bien definidos (no un "sol" de rayos).
pub fn gear(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    p.circle_stroke(c, 4.2, s);
    p.circle_stroke(c, 1.6, s);
    for i in 0..8 {
        let a = std::f32::consts::TAU * i as f32 / 8.0;
        let (sin, cos) = a.sin_cos();
        let from = pos2(c.x + cos * 4.8, c.y + sin * 4.8);
        let to = pos2(c.x + cos * 6.3, c.y + sin * 6.3);
        line(p, from, to, s);
        let cap: Vec2 = vec2(-sin, cos) * 1.5;
        line(p, to - cap, to + cap, s);
    }
}

/// Capas: dos rectángulos redondeados del mismo tamaño, desplazados en
/// diagonal. El de atrás es sólo contorno; el de delante lleva relleno tenue.
/// Se lee como "capas apiladas", no como un auto/sofá.
pub fn layers(p: &egui::Painter, r: Rect, color: Color32) {
    let c = box14(r).center();
    let s = Stroke::new(STROKE, color);
    let size = vec2(10.0, 8.0);
    let back = Rect::from_center_size(pos2(c.x - 2.0, c.y - 2.0), size);
    let front = Rect::from_center_size(pos2(c.x + 2.0, c.y + 2.0), size);
    p.rect_stroke(back, 2.0, s, egui::StrokeKind::Inside);
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 48);
    p.rect_filled(front, 2.0, fill);
    p.rect_stroke(front, 2.0, s, egui::StrokeKind::Inside);
}

/// Llave inglesa: cabeza abierta y mango.
pub fn wrench(p: &egui::Painter, r: Rect, color: Color32) {
    // Dibujado directamente en la caja que se pasa (16 px en la barra superior)
    // para que tenga el mismo peso óptico que el icono de pestañas.
    let c = r.center();
    let s = Stroke::new(STROKE, color);
    let head = pos2(c.x + 3.2, c.y - 3.4);
    let rad = 4.8_f32;
    // Arco abierto por la derecha: de 40° a 320°.
    let steps = 14;
    let point = |deg: f32| {
        let a = deg.to_radians();
        pos2(head.x + rad * a.cos(), head.y + rad * a.sin())
    };
    for i in 0..steps {
        let a0 = 40.0 + i as f32 * 280.0 / steps as f32;
        let a1 = 40.0 + (i + 1) as f32 * 280.0 / steps as f32;
        line(p, point(a0), point(a1), s);
    }
    line(p, pos2(head.x - 3.0, head.y + 3.0), pos2(c.x - 7.0, c.y + 7.6), s);
}
