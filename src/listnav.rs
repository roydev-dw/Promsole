//! Navegación con teclado compartida por todos los menús flotantes (selectores,
//! paleta, historial, autocompletado, temas). La lógica de movimiento es pura
//! y está probada; `read` / `read_extra` sólo traducen las teclas de egui.
//!
//! Teclas (iguales en todos los flotantes):
//! - ↑/↓ o Ctrl+P/Ctrl+N mueven con ciclo; Shift+Tab sube una fila.
//! - Re Pág / Av Pág saltan las filas visibles.
//! - Inicio/Fin van a la primera/última fila si el campo de texto está vacío;
//!   Cmd+↑ / Cmd+↓ lo hacen siempre.
//! - Enter y Tab eligen la fila; Esc cierra.

use egui::{Context, Id, Key, Modifiers};

/// Un movimiento de la selección.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

/// Nueva posición de la selección tras un movimiento. `Up`/`Down` dan la
/// vuelta (del primero al último y viceversa); las páginas y los extremos se
/// quedan en el borde. Con la lista vacía devuelve 0.
pub fn step_selection(sel: usize, len: usize, step: Step, page: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let sel = sel.min(len - 1);
    let page = page.max(1);
    match step {
        Step::Up => {
            if sel == 0 { len - 1 } else { sel - 1 }
        }
        Step::Down => {
            if sel + 1 >= len { 0 } else { sel + 1 }
        }
        Step::PageUp => sel.saturating_sub(page),
        Step::PageDown => (sel + page).min(len - 1),
        Step::First => 0,
        Step::Last => len - 1,
    }
}

/// Teclas de un cuadro, ya traducidas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NavKeys {
    pub step: Option<Step>,
    /// Enter o Tab: elegir la fila seleccionada.
    pub choose: bool,
    pub esc: bool,
}

impl NavKeys {
    /// Aplica el movimiento (si hay) a `sel`.
    pub fn apply(&self, sel: usize, len: usize, page: usize) -> usize {
        match self.step {
            Some(s) => step_selection(sel, len, s, page),
            None => sel.min(len.saturating_sub(1)),
        }
    }
}

/// Filas que caben en la lista visible: los paneles lo guardan al dibujarse
/// y Re Pág / Av Pág lo usan en el cuadro siguiente.
const PAGE_ID: &str = "float_page_rows";

pub fn set_page_rows(ctx: &Context, rows: usize) {
    ctx.data_mut(|d| d.insert_temp(Id::new(PAGE_ID), rows));
}

pub fn page_rows(ctx: &Context) -> usize {
    ctx.data(|d| d.get_temp::<usize>(Id::new(PAGE_ID))).unwrap_or(8).max(1)
}

/// Movimientos "extra" (todo menos ↑/↓/Enter/Tab/Esc): Shift+Tab, Ctrl+P/N,
/// Re Pág/Av Pág, Inicio/Fin (con el campo vacío) y Cmd+↑/↓. Los consume.
/// `text_empty`: el campo de texto no tiene nada, así Inicio/Fin no le roban
/// la tecla a quien edita.
pub fn read_extra(ctx: &Context, text_empty: bool) -> Option<Step> {
    ctx.input_mut(|i| {
        // Los patrones con modificador van antes que los simples.
        if i.consume_key(Modifiers::COMMAND, Key::ArrowUp) {
            return Some(Step::First);
        }
        if i.consume_key(Modifiers::COMMAND, Key::ArrowDown) {
            return Some(Step::Last);
        }
        if i.consume_key(Modifiers::SHIFT, Key::Tab) {
            return Some(Step::Up);
        }
        if i.consume_key(Modifiers::CTRL, Key::P) {
            return Some(Step::Up);
        }
        if i.consume_key(Modifiers::CTRL, Key::N) {
            return Some(Step::Down);
        }
        if i.consume_key(Modifiers::NONE, Key::PageUp) {
            return Some(Step::PageUp);
        }
        if i.consume_key(Modifiers::NONE, Key::PageDown) {
            return Some(Step::PageDown);
        }
        if text_empty {
            if i.consume_key(Modifiers::NONE, Key::Home) {
                return Some(Step::First);
            }
            if i.consume_key(Modifiers::NONE, Key::End) {
                return Some(Step::Last);
            }
        }
        None
    })
}

/// Lee todas las teclas de un flotante de lista y las consume.
pub fn read(ctx: &Context, text_empty: bool) -> NavKeys {
    let extra = read_extra(ctx, text_empty);
    ctx.input_mut(|i| {
        let up = i.consume_key(Modifiers::NONE, Key::ArrowUp);
        let down = i.consume_key(Modifiers::NONE, Key::ArrowDown);
        let step = extra.or(if up {
            Some(Step::Up)
        } else if down {
            Some(Step::Down)
        } else {
            None
        });
        NavKeys {
            step,
            choose: i.consume_key(Modifiers::NONE, Key::Enter)
                || i.consume_key(Modifiers::NONE, Key::Tab),
            esc: i.consume_key(Modifiers::NONE, Key::Escape),
        }
    })
}

// ------------------------------------------------------------------ puntero

const HOVER_ARMED: &str = "float_hover_armed";
const LAST_KIND: &str = "float_last_overlay";

/// Se llama una vez por cuadro con una clave que identifica al flotante
/// abierto (0 = ninguno). Al abrir uno nuevo, el resaltado por puntero queda
/// desarmado hasta que el mouse se MUEVA; un menú que aparece bajo el puntero
/// quieto no resalta nada.
pub fn track_pointer(ctx: &Context, overlay_key: u64) {
    let last: Option<u64> = ctx.data(|d| d.get_temp(Id::new(LAST_KIND)));
    if last != Some(overlay_key) {
        ctx.data_mut(|d| {
            d.insert_temp(Id::new(LAST_KIND), overlay_key);
            d.insert_temp(Id::new(HOVER_ARMED), false);
        });
    }
    if ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
        ctx.data_mut(|d| d.insert_temp(Id::new(HOVER_ARMED), true));
    }
}

/// Un movimiento de teclado desarma el resaltado por puntero.
pub fn disarm_hover(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(Id::new(HOVER_ARMED), false));
}

/// `true` si el puntero se movió desde que se abrió el flotante.
pub fn hover_armed(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::new(HOVER_ARMED))).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flechas_dan_la_vuelta() {
        assert_eq!(step_selection(0, 5, Step::Up, 3), 4);
        assert_eq!(step_selection(4, 5, Step::Down, 3), 0);
        assert_eq!(step_selection(2, 5, Step::Up, 3), 1);
        assert_eq!(step_selection(2, 5, Step::Down, 3), 3);
    }

    #[test]
    fn paginas_se_quedan_en_el_borde() {
        assert_eq!(step_selection(1, 20, Step::PageUp, 8), 0);
        assert_eq!(step_selection(10, 20, Step::PageUp, 8), 2);
        assert_eq!(step_selection(15, 20, Step::PageDown, 8), 19);
        assert_eq!(step_selection(0, 20, Step::PageDown, 8), 8);
        // Una página de 0 filas se trata como 1.
        assert_eq!(step_selection(3, 20, Step::PageDown, 0), 4);
    }

    #[test]
    fn extremos() {
        assert_eq!(step_selection(7, 10, Step::First, 4), 0);
        assert_eq!(step_selection(3, 10, Step::Last, 4), 9);
    }

    #[test]
    fn lista_vacia_siempre_devuelve_cero() {
        for s in [Step::Up, Step::Down, Step::PageUp, Step::PageDown, Step::First, Step::Last] {
            assert_eq!(step_selection(0, 0, s, 5), 0);
            assert_eq!(step_selection(9, 0, s, 5), 0);
        }
    }

    #[test]
    fn seleccion_fuera_de_rango_se_corrige() {
        assert_eq!(step_selection(50, 3, Step::Down, 2), 0);
        assert_eq!(step_selection(50, 3, Step::Up, 2), 1);
    }

    #[test]
    fn un_elemento_siempre_es_el_mismo() {
        assert_eq!(step_selection(0, 1, Step::Up, 3), 0);
        assert_eq!(step_selection(0, 1, Step::Down, 3), 0);
    }

    #[test]
    fn apply_sin_movimiento_solo_recorta() {
        let k = NavKeys::default();
        assert_eq!(k.apply(9, 4, 3), 3);
        assert_eq!(k.apply(0, 0, 3), 0);
        let k = NavKeys { step: Some(Step::Down), ..Default::default() };
        assert_eq!(k.apply(3, 4, 3), 0);
    }
}
