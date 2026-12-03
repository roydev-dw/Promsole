//! Caracteres de recuadro (U+2500–U+257F) y bloques (U+2580–U+259F) dibujados
//! como geometría a celda completa, y partición de una fila de la grilla en
//! tramos con columna de inicio conocida.
//!
//! Las fuentes no llenan toda la altura de la celda (`line_height` > 1), así que
//! las líneas de las TUIs salían cortadas. Aquí cada brazo llega exactamente
//! hasta el borde de la celda, con trazos de 1 px físico (2 px el grueso).

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    None,
    Light,
    Heavy,
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arms {
    pub up: Weight,
    pub down: Weight,
    pub left: Weight,
    pub right: Weight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoxGlyph {
    /// Brazos desde el centro hasta el borde; `round` = esquina con arco.
    Lines { arms: Arms, round: bool },
    /// Rectángulos (fracciones x0, y0, x1, y1 de la celda) con opacidad.
    Blocks {
        rects: &'static [[f32; 4]],
        alpha: f32,
    },
}

/// Brazos por carácter de U+2500, en orden izquierda, derecha, arriba, abajo.
/// `-` ninguno, `l` fino, `h` grueso, `d` doble. Los guiones discontinuos se
/// dibujan como línea continua; las diagonales (U+2571–2573) se dejan a la fuente.
const TABLE: [&str; 128] = [
    "ll--", "hh--", "--ll", "--hh", "ll--", "hh--", "--ll", "--hh", // 2500
    "ll--", "hh--", "--ll", "--hh", "-l-l", "-h-l", "-l-h", "-h-h", // 2508
    "l--l", "h--l", "l--h", "h--h", "-ll-", "-hl-", "-lh-", "-hh-", // 2510
    "l-l-", "h-l-", "l-h-", "h-h-", "-lll", "-hll", "-lhl", "-llh", // 2518
    "-lhh", "-hhl", "-hlh", "-hhh", "l-ll", "h-ll", "l-hl", "l-lh", // 2520
    "l-hh", "h-hl", "h-lh", "h-hh", "ll-l", "hl-l", "lh-l", "hh-l", // 2528
    "ll-h", "hl-h", "lh-h", "hh-h", "lll-", "hll-", "lhl-", "hhl-", // 2530
    "llh-", "hlh-", "lhh-", "hhh-", "llll", "hlll", "lhll", "hhll", // 2538
    "llhl", "lllh", "llhh", "hlhl", "lhhl", "hllh", "lhlh", "hhhl", // 2540
    "hhlh", "hlhh", "lhhh", "hhhh", "ll--", "hh--", "--ll", "--hh", // 2548
    "dd--", "--dd", "-d-l", "-l-d", "-d-d", "d--l", "l--d", "d--d", // 2550
    "-dl-", "-ld-", "-dd-", "d-l-", "l-d-", "d-d-", "-dll", "-ldd", // 2558
    "-ddd", "d-ll", "l-dd", "d-dd", "dd-l", "ll-d", "dd-d", "ddl-", // 2560
    "lld-", "ddd-", "ddll", "lldd", "dddd", "-l-l", "l--l", "l-l-", // 2568
    "-ll-", "----", "----", "----", "l---", "--l-", "-l--", "---l", // 2570
    "h---", "--h-", "-h--", "---h", "lh--", "--lh", "hl--", "--hl", // 2578
];

fn w(c: u8) -> Weight {
    match c {
        b'l' => Weight::Light,
        b'h' => Weight::Heavy,
        b'd' => Weight::Double,
        _ => Weight::None,
    }
}

const fn full() -> [f32; 4] {
    [0.0, 0.0, 1.0, 1.0]
}

static R_FULL: [[f32; 4]; 1] = [full()];
static R_UPPER_HALF: [[f32; 4]; 1] = [[0.0, 0.0, 1.0, 0.5]];
static R_LOWER: [[[f32; 4]; 1]; 7] = [
    [[0.0, 0.875, 1.0, 1.0]],
    [[0.0, 0.75, 1.0, 1.0]],
    [[0.0, 0.625, 1.0, 1.0]],
    [[0.0, 0.5, 1.0, 1.0]],
    [[0.0, 0.375, 1.0, 1.0]],
    [[0.0, 0.25, 1.0, 1.0]],
    [[0.0, 0.125, 1.0, 1.0]],
];
static R_LEFT: [[[f32; 4]; 1]; 7] = [
    [[0.0, 0.0, 0.875, 1.0]],
    [[0.0, 0.0, 0.75, 1.0]],
    [[0.0, 0.0, 0.625, 1.0]],
    [[0.0, 0.0, 0.5, 1.0]],
    [[0.0, 0.0, 0.375, 1.0]],
    [[0.0, 0.0, 0.25, 1.0]],
    [[0.0, 0.0, 0.125, 1.0]],
];
static R_RIGHT_HALF: [[f32; 4]; 1] = [[0.5, 0.0, 1.0, 1.0]];
static R_UPPER_EIGHTH: [[f32; 4]; 1] = [[0.0, 0.0, 1.0, 0.125]];
static R_RIGHT_EIGHTH: [[f32; 4]; 1] = [[0.875, 0.0, 1.0, 1.0]];
const UL: [f32; 4] = [0.0, 0.0, 0.5, 0.5];
const UR: [f32; 4] = [0.5, 0.0, 1.0, 0.5];
const LL: [f32; 4] = [0.0, 0.5, 0.5, 1.0];
const LR: [f32; 4] = [0.5, 0.5, 1.0, 1.0];
static Q_LL: [[f32; 4]; 1] = [LL];
static Q_LR: [[f32; 4]; 1] = [LR];
static Q_UL: [[f32; 4]; 1] = [UL];
static Q_UL_LL_LR: [[f32; 4]; 3] = [UL, LL, LR];
static Q_UL_LR: [[f32; 4]; 2] = [UL, LR];
static Q_UL_UR_LL: [[f32; 4]; 3] = [UL, UR, LL];
static Q_UL_UR_LR: [[f32; 4]; 3] = [UL, UR, LR];
static Q_UR: [[f32; 4]; 1] = [UR];
static Q_UR_LL: [[f32; 4]; 2] = [UR, LL];
static Q_UR_LL_LR: [[f32; 4]; 3] = [UR, LL, LR];

fn blocks(rects: &'static [[f32; 4]], alpha: f32) -> Option<BoxGlyph> {
    Some(BoxGlyph::Blocks { rects, alpha })
}

/// Geometría de un carácter de recuadro o de bloque; `None` si lo debe pintar
/// la fuente (cualquier otro carácter, y las diagonales ╱ ╲ ╳).
pub fn box_segments(ch: char) -> Option<BoxGlyph> {
    let cp = ch as u32;
    match cp {
        0x2500..=0x257F => {
            let e = TABLE[(cp - 0x2500) as usize].as_bytes();
            let arms = Arms {
                left: w(e[0]),
                right: w(e[1]),
                up: w(e[2]),
                down: w(e[3]),
            };
            if arms.left == Weight::None
                && arms.right == Weight::None
                && arms.up == Weight::None
                && arms.down == Weight::None
            {
                return None;
            }
            let round = matches!(cp, 0x256D..=0x2570);
            Some(BoxGlyph::Lines { arms, round })
        }
        0x2580 => blocks(&R_UPPER_HALF, 1.0),
        0x2581..=0x2587 => blocks(&R_LOWER[(cp - 0x2581) as usize], 1.0),
        0x2588 => blocks(&R_FULL, 1.0),
        0x2589..=0x258F => blocks(&R_LEFT[(cp - 0x2589) as usize], 1.0),
        0x2590 => blocks(&R_RIGHT_HALF, 1.0),
        0x2591 => blocks(&R_FULL, 0.25),
        0x2592 => blocks(&R_FULL, 0.5),
        0x2593 => blocks(&R_FULL, 0.75),
        0x2594 => blocks(&R_UPPER_EIGHTH, 1.0),
        0x2595 => blocks(&R_RIGHT_EIGHTH, 1.0),
        0x2596 => blocks(&Q_LL, 1.0),
        0x2597 => blocks(&Q_LR, 1.0),
        0x2598 => blocks(&Q_UL, 1.0),
        0x2599 => blocks(&Q_UL_LL_LR, 1.0),
        0x259A => blocks(&Q_UL_LR, 1.0),
        0x259B => blocks(&Q_UL_UR_LL, 1.0),
        0x259C => blocks(&Q_UL_UR_LR, 1.0),
        0x259D => blocks(&Q_UR, 1.0),
        0x259E => blocks(&Q_UR_LL, 1.0),
        0x259F => blocks(&Q_UR_LL_LR, 1.0),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Geometría (en píxeles físicos)
// ---------------------------------------------------------------------------

/// Eje con su centro: `ci` entero (grueso/doble), `lo` = píxel fino más
/// cercano al centro; `nonlight` si algún trazo sobre ese eje no es fino.
#[derive(Clone, Copy)]
struct Ax {
    ci: f32,
    lo: f32,
    nonlight: bool,
}

fn ax(p0: f32, p1: f32, a: Weight, b: Weight) -> Ax {
    let c = (p0 + p1) * 0.5;
    let nl = |x: Weight| matches!(x, Weight::Heavy | Weight::Double);
    Ax {
        ci: c.round(),
        lo: (c - 0.5).round(),
        nonlight: nl(a) || nl(b),
    }
}

/// Franjas (inicio, fin) de un brazo sobre el eje `a`.
fn strips(wt: Weight, a: Ax) -> Vec<(f32, f32)> {
    match wt {
        Weight::None => vec![],
        Weight::Light => {
            let s = if a.nonlight { a.ci } else { a.lo };
            vec![(s, s + 1.0)]
        }
        Weight::Heavy => vec![(a.ci - 1.0, a.ci + 1.0)],
        Weight::Double => vec![(a.ci - 2.0, a.ci - 1.0), (a.ci + 1.0, a.ci + 2.0)],
    }
}

/// Rectángulos (u0, u1, v0, v1) de un brazo. `u` va a lo largo del brazo y `v`
/// es lateral; `positive` si el brazo apunta hacia +u. `pneg`/`ppos` son los
/// brazos perpendiculares (lado −v / +v).
#[allow(clippy::too_many_arguments)]
fn arm_strips(
    positive: bool,
    wt: Weight,
    opp: Weight,
    pneg: Weight,
    ppos: Weight,
    u: Ax,
    v: Ax,
    edge: f32,
) -> Vec<[f32; 4]> {
    let lat = strips(wt, v);
    let qn = strips(pneg, u);
    let qp = strips(ppos, u);
    let both = !qn.is_empty() && !qp.is_empty();
    let any = !qn.is_empty() || !qp.is_empty();
    let has_opp = opp != Weight::None;
    let heavy = wt == Weight::Heavy;
    // Límite hacia el centro: inicio (brazo +u) o fin (brazo −u).
    let through = if positive { u.ci - 1.0 } else { u.ci + 1.0 };
    let stub = match (positive, heavy) {
        (true, true) => u.ci - 1.0,
        (true, false) => u.lo,
        (false, true) => u.ci + 1.0,
        (false, false) => u.lo + 1.0,
    };
    let first_start = |q: &[(f32, f32)]| q[0].0;
    let last_start = |q: &[(f32, f32)]| q[q.len() - 1].0;
    let first_end = |q: &[(f32, f32)]| q[0].1;
    let last_end = |q: &[(f32, f32)]| q[q.len() - 1].1;
    let mut out = Vec::new();
    for (i, &(v0, v1)) in lat.iter().enumerate() {
        let bound = if has_opp && wt != Weight::Double {
            through
        } else if !any {
            if has_opp { through } else { stub }
        } else if both {
            if positive {
                last_start(&qn).max(last_start(&qp))
            } else {
                first_end(&qn).min(first_end(&qp))
            }
        } else {
            let (q, sigma_pos) = if qn.is_empty() { (&qp, true) } else { (&qn, false) };
            if wt == Weight::Double && q.len() == 2 {
                let side_pos = i == 1;
                if side_pos == sigma_pos {
                    // Esquina interior: se detiene en la franja del brazo perpendicular.
                    if positive { last_start(q) } else { first_end(q) }
                } else if has_opp {
                    through
                } else if positive {
                    first_start(q)
                } else {
                    last_end(q)
                }
            } else if has_opp {
                through
            } else if positive {
                first_start(q)
            } else {
                last_end(q)
            }
        };
        out.push(if positive {
            [bound, edge, v0, v1]
        } else {
            [edge, bound, v0, v1]
        });
    }
    out
}

/// Rectángulos [x0, y0, x1, y1] en píxeles físicos de los brazos rectos de un
/// carácter de recuadro dentro de la celda `cell` ([x0, y0, x1, y1] físicos,
/// ya redondeados).
pub fn line_rects(arms: Arms, cell: [f32; 4]) -> Vec<[f32; 4]> {
    let [px0, py0, px1, py1] = cell;
    let x_ax = ax(px0, px1, arms.up, arms.down);
    let y_ax = ax(py0, py1, arms.left, arms.right);
    let mut out = Vec::new();
    // Brazos verticales: u = y, v = x.
    for (positive, wt, opp, edge) in [
        (false, arms.up, arms.down, py0),
        (true, arms.down, arms.up, py1),
    ] {
        for [u0, u1, v0, v1] in arm_strips(
            positive, wt, opp, arms.left, arms.right, y_ax, x_ax, edge,
        ) {
            out.push([v0, u0, v1, u1]);
        }
    }
    // Brazos horizontales: u = x, v = y.
    for (positive, wt, opp, edge) in [
        (false, arms.left, arms.right, px0),
        (true, arms.right, arms.left, px1),
    ] {
        for [u0, u1, v0, v1] in arm_strips(
            positive, wt, opp, arms.up, arms.down, x_ax, y_ax, edge,
        ) {
            out.push([u0, v0, u1, v1]);
        }
    }
    out
}

fn snap(v: f32, ppp: f32) -> f32 {
    (v * ppp).round()
}

fn phys_rect(r: [f32; 4], ppp: f32) -> Rect {
    Rect::from_min_max(pos2(r[0] / ppp, r[1] / ppp), pos2(r[2] / ppp, r[3] / ppp))
}

/// Pinta un carácter de recuadro/bloque llenando exactamente `cell`.
pub fn paint_box(p: &Painter, cell: Rect, glyph: BoxGlyph, color: Color32, ppp: f32) {
    let ppp = ppp.max(0.5);
    let c = [
        snap(cell.left(), ppp),
        snap(cell.top(), ppp),
        snap(cell.right(), ppp),
        snap(cell.bottom(), ppp),
    ];
    match glyph {
        BoxGlyph::Blocks { rects, alpha } => {
            let col = if alpha < 1.0 {
                color.gamma_multiply(alpha)
            } else {
                color
            };
            let (w, h) = (c[2] - c[0], c[3] - c[1]);
            for r in rects {
                let rr = [
                    (c[0] + r[0] * w).round(),
                    (c[1] + r[1] * h).round(),
                    (c[0] + r[2] * w).round(),
                    (c[1] + r[3] * h).round(),
                ];
                p.rect_filled(phys_rect(rr, ppp), 0.0, col);
            }
        }
        BoxGlyph::Lines { arms, round: false } => {
            for r in line_rects(arms, c) {
                p.rect_filled(phys_rect(r, ppp), 0.0, color);
            }
        }
        BoxGlyph::Lines { arms, round: true } => {
            let x_ax = ax(c[0], c[2], Weight::Light, Weight::Light);
            let y_ax = ax(c[1], c[3], Weight::Light, Weight::Light);
            let sx = if arms.right != Weight::None { 1.0 } else { -1.0 };
            let sy = if arms.down != Weight::None { 1.0 } else { -1.0 };
            let (cxc, cyc) = (x_ax.lo + 0.5, y_ax.lo + 0.5);
            let r = ((c[2] - c[0]).min(c[3] - c[1]) * 0.5).max(1.0);
            // Tramos rectos hasta el borde de la celda.
            let v_edge = if sy > 0.0 { c[3] } else { c[1] };
            let h_edge = if sx > 0.0 { c[2] } else { c[0] };
            let (v_in, h_in) = (cyc + sy * r, cxc + sx * r);
            let vr = [x_ax.lo, v_in.min(v_edge), x_ax.lo + 1.0, v_in.max(v_edge)];
            let hr = [h_in.min(h_edge), y_ax.lo, h_in.max(h_edge), y_ax.lo + 1.0];
            p.rect_filled(phys_rect(vr, ppp), 0.0, color);
            p.rect_filled(phys_rect(hr, ppp), 0.0, color);
            // Cuarto de círculo entre ambos tramos.
            const N: usize = 10;
            let pts: Vec<Pos2> = (0..=N)
                .map(|i| {
                    let t = std::f32::consts::FRAC_PI_2 * i as f32 / N as f32;
                    pos2(
                        (cxc + sx * r * (1.0 - t.cos())) / ppp,
                        (cyc + sy * r * (1.0 - t.sin())) / ppp,
                    )
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(1.0 / ppp, color)));
        }
    }
}

// ---------------------------------------------------------------------------
// Tramos de una fila
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum RunKind {
    /// ASCII imprimible contiguo: se pinta como un solo texto desde `col`.
    Text,
    /// Carácter de recuadro/bloque dibujado como geometría.
    Box(BoxGlyph),
    /// Cualquier otro carácter (emoji, CJK, íconos): se centra en `cols` columnas.
    Glyph,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub col: u16,
    pub cols: u16,
    pub kind: RunKind,
    pub text: String,
}

/// Parte las celdas de un tramo de estilo en corridas. `cells` trae, por cada
/// celda que no es continuación de una ancha, su contenido y si es ancha;
/// `start_col` es la columna de la primera.
pub fn split_runs(start_col: u16, cells: &[(String, bool)]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut col = start_col;
    for (text, wide) in cells {
        let mut it = text.chars();
        let first = it.next();
        let single = first.filter(|_| it.next().is_none());
        let width = if *wide { 2 } else { 1 };
        let ascii = match (first, single) {
            (None, _) => Some(' '),
            (Some(c), Some(_)) if (' '..='~').contains(&c) => Some(c),
            _ => None,
        };
        if let Some(c) = ascii {
            match runs.last_mut() {
                Some(r) if r.kind == RunKind::Text => {
                    r.text.push(c);
                    r.cols += 1;
                }
                _ => runs.push(Run {
                    col,
                    cols: 1,
                    kind: RunKind::Text,
                    text: c.to_string(),
                }),
            }
        } else {
            let kind = single
                .and_then(box_segments)
                .map_or(RunKind::Glyph, RunKind::Box);
            runs.push(Run {
                col,
                cols: width,
                kind,
                text: text.clone(),
            });
        }
        col += width;
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arms(ch: char) -> Arms {
        match box_segments(ch) {
            Some(BoxGlyph::Lines { arms, .. }) => arms,
            other => panic!("{ch}: {other:?}"),
        }
    }

    fn a(l: Weight, r: Weight, u: Weight, d: Weight) -> Arms {
        Arms { up: u, down: d, left: l, right: r }
    }

    #[test]
    fn brazos_de_los_caracteres_comunes() {
        use Weight::*;
        assert_eq!(arms('─'), a(Light, Light, None, None));
        assert_eq!(arms('│'), a(None, None, Light, Light));
        assert_eq!(arms('┌'), a(None, Light, None, Light));
        assert_eq!(arms('┼'), a(Light, Light, Light, Light));
        assert_eq!(arms('╭'), a(None, Light, None, Light));
        assert_eq!(arms('╯'), a(Light, None, Light, None));
        assert_eq!(arms('═'), a(Double, Double, None, None));
        assert_eq!(arms('┃'), a(None, None, Heavy, Heavy));
        assert_eq!(arms('╔'), a(None, Double, None, Double));
        assert_eq!(arms('┏'), a(None, Heavy, None, Heavy));
        assert_eq!(arms('╼'), a(Light, Heavy, None, None));
    }

    #[test]
    fn redondeados_y_ajenos() {
        for ch in ['╭', '╮', '╯', '╰'] {
            assert!(matches!(box_segments(ch), Some(BoxGlyph::Lines { round: true, .. })));
        }
        assert!(matches!(box_segments('┌'), Some(BoxGlyph::Lines { round: false, .. })));
        assert_eq!(box_segments('a'), None);
        assert_eq!(box_segments('📁'), None);
        assert_eq!(box_segments('╱'), None);
    }

    #[test]
    fn todo_el_rango_de_recuadro_tiene_tabla() {
        for cp in 0x2500..=0x257Fu32 {
            let g = box_segments(char::from_u32(cp).unwrap());
            assert_eq!(g.is_none(), (0x2571..=0x2573).contains(&cp), "{cp:x}");
        }
    }

    #[test]
    fn bloques() {
        match box_segments('█') {
            Some(BoxGlyph::Blocks { rects, alpha }) => {
                assert_eq!(rects, &[[0.0, 0.0, 1.0, 1.0]]);
                assert_eq!(alpha, 1.0);
            }
            o => panic!("{o:?}"),
        }
        match box_segments('▄') {
            Some(BoxGlyph::Blocks { rects, .. }) => assert_eq!(rects, &[[0.0, 0.5, 1.0, 1.0]]),
            o => panic!("{o:?}"),
        }
        match box_segments('▌') {
            Some(BoxGlyph::Blocks { rects, .. }) => assert_eq!(rects, &[[0.0, 0.0, 0.5, 1.0]]),
            o => panic!("{o:?}"),
        }
        match box_segments('▒') {
            Some(BoxGlyph::Blocks { alpha, .. }) => assert_eq!(alpha, 0.5),
            o => panic!("{o:?}"),
        }
        assert!(matches!(box_segments('▟'), Some(BoxGlyph::Blocks { rects, .. }) if rects.len() == 3));
    }

    // Celda de 8×16 px físicos.
    const CELL: [f32; 4] = [0.0, 0.0, 8.0, 16.0];

    #[test]
    fn linea_fina_llega_al_borde_y_mide_un_pixel() {
        let h = line_rects(arms('─'), CELL);
        assert_eq!(h.len(), 2);
        for r in &h {
            assert_eq!(r[3] - r[1], 1.0);
        }
        let min_x = h.iter().map(|r| r[0]).fold(f32::MAX, f32::min);
        let max_x = h.iter().map(|r| r[2]).fold(f32::MIN, f32::max);
        assert_eq!((min_x, max_x), (0.0, 8.0));
        let v = line_rects(arms('│'), CELL);
        let min_y = v.iter().map(|r| r[1]).fold(f32::MAX, f32::min);
        let max_y = v.iter().map(|r| r[3]).fold(f32::MIN, f32::max);
        assert_eq!((min_y, max_y), (0.0, 16.0));
        assert!(v.iter().all(|r| r[2] - r[0] == 1.0));
    }

    #[test]
    fn grueso_son_dos_pixeles_y_doble_son_dos_lineas() {
        let g = line_rects(arms('┃'), CELL);
        assert!(g.iter().all(|r| r[2] - r[0] == 2.0));
        let d = line_rects(arms('║'), CELL);
        let mut xs: Vec<_> = d.iter().map(|r| r[0]).collect();
        xs.sort_by(f32::total_cmp);
        xs.dedup();
        assert_eq!(xs.len(), 2);
        assert!(d.iter().all(|r| r[2] - r[0] == 1.0));
        assert_eq!(xs[1] - xs[0] - 1.0, 2.0, "separación de 2 px entre trazos");
    }

    #[test]
    fn esquina_se_cierra_sin_huecos() {
        // ┌: el vertical empieza en la fila del horizontal y viceversa.
        let r = line_rects(arms('┌'), CELL);
        let v = r.iter().find(|r| r[3] == 16.0).unwrap();
        let h = r.iter().find(|r| r[2] == 8.0).unwrap();
        assert_eq!(v[1], h[1]);
        assert_eq!(h[0], v[0]);
    }

    fn celdas(s: &[&str]) -> Vec<(String, bool)> {
        s.iter()
            .map(|t| (t.to_string(), t.chars().next().is_some_and(|c| c == '📁')))
            .collect()
    }

    #[test]
    fn tramos_de_una_fila_con_ascii_emoji_y_recuadro() {
        // "ab📁c│d": a b [📁 ancho: cols 2-3] c │ d
        let runs = split_runs(0, &celdas(&["a", "b", "📁", "c", "│", "d"]));
        let got: Vec<_> = runs
            .iter()
            .map(|r| (r.col, r.cols, r.text.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![(0, 2, "ab"), (2, 2, "📁"), (4, 1, "c"), (5, 1, "│"), (6, 1, "d")]
        );
        assert_eq!(runs[0].kind, RunKind::Text);
        assert_eq!(runs[1].kind, RunKind::Glyph);
        assert!(matches!(runs[3].kind, RunKind::Box(_)));
    }

    #[test]
    fn tramos_respetan_columna_inicial_y_celdas_vacias() {
        let runs = split_runs(10, &celdas(&["", "x", "♦", "y"]));
        let got: Vec<_> = runs.iter().map(|r| (r.col, r.cols, r.text.as_str())).collect();
        assert_eq!(got, vec![(10, 2, " x"), (12, 1, "♦"), (13, 1, "y")]);
    }
}
