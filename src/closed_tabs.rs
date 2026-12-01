//! Historial de pestañas cerradas: lógica pura (sin egui) y persistencia en
//! `closed_tabs.json`. El más reciente va primero.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Tope de entradas guardadas.
pub const MAX_CLOSED: usize = 30;
/// Entradas que muestra el submenú «Pestañas cerradas».
pub const MENU_ENTRIES: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedTab {
    pub title: String,
    pub cwd: String,
    /// Nombre del workspace en el que estaba, si estaba en uno.
    #[serde(default)]
    pub workspace: Option<String>,
    /// Segundos unix del cierre.
    pub closed_at: i64,
    /// `true` si el título lo puso el usuario (se conserva al reabrir).
    #[serde(default)]
    pub custom: bool,
    #[serde(default)]
    pub color: Option<usize>,
    /// Id de sesión para enlazar con el `SavedTab` completo en memoria
    /// (0 = sin enlace; no se guarda en disco).
    #[serde(skip)]
    pub id: u64,
}

/// Tope de pestañas completas (con divisiones) guardadas en memoria.
pub const MAX_FULL: usize = 20;

/// Cómo reabrir una entrada.
#[derive(Debug, PartialEq, Eq)]
pub enum Restore<'a, T> {
    /// Hay estado completo en memoria (cerrada en esta sesión).
    Full(&'a T),
    /// Solo carpeta + título + color (entradas de sesiones anteriores).
    Light,
}

/// Elige restauración completa si `id` (distinto de 0) tiene estado en `full`.
pub fn choose_restore<T>(id: u64, full: &[(u64, T)]) -> Restore<'_, T> {
    if id == 0 {
        return Restore::Light;
    }
    match full.iter().find(|(i, _)| *i == id) {
        Some((_, t)) => Restore::Full(t),
        None => Restore::Light,
    }
}

/// Deja en `full` solo entradas presentes en `list` y como mucho `MAX_FULL`
/// (se descartan las más antiguas, al frente del vector).
pub fn prune_full<T>(full: &mut Vec<(u64, T)>, list: &[ClosedTab]) {
    full.retain(|(i, _)| list.iter().any(|e| e.id == *i));
    if full.len() > MAX_FULL {
        let extra = full.len() - MAX_FULL;
        full.drain(..extra);
    }
}

pub fn path() -> PathBuf {
    crate::shell::data_dir().join("closed_tabs.json")
}

pub fn load() -> Vec<ClosedTab> {
    let mut v: Vec<ClosedTab> = crate::model::load_json(&path());
    v.truncate(MAX_CLOSED);
    v
}

pub fn save(list: &[ClosedTab]) {
    crate::model::save_json(&path(), &list);
}

/// Agrega `entry` al frente. No guarda entradas sin cwd, y descarta la nueva
/// si es idéntica (cwd + título) a la más reciente. Respeta `MAX_CLOSED`.
/// Devuelve `true` si cambió la lista.
pub fn push(list: &mut Vec<ClosedTab>, entry: ClosedTab) -> bool {
    if entry.cwd.trim().is_empty() {
        return false;
    }
    if list.first().is_some_and(|f| f.cwd == entry.cwd && f.title == entry.title) {
        return false;
    }
    list.insert(0, entry);
    list.truncate(MAX_CLOSED);
    true
}

/// «hace N min/h/d» (o «hace un momento»). Función pura.
pub fn ago_text(now: i64, then: i64) -> String {
    let mins = (now - then).max(0) / 60;
    if mins < 1 {
        "hace un momento".into()
    } else if mins < 60 {
        format!("hace {mins} min")
    } else if mins < 60 * 24 {
        format!("hace {} h", mins / 60)
    } else {
        format!("hace {} d", mins / (60 * 24))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(title: &str, cwd: &str, t: i64) -> ClosedTab {
        ClosedTab { title: title.into(), cwd: cwd.into(), workspace: None, closed_at: t, custom: false, color: None, id: 0 }
    }

    #[test]
    fn mas_reciente_primero() {
        let mut l = Vec::new();
        assert!(push(&mut l, e("a", "/a", 1)));
        assert!(push(&mut l, e("b", "/b", 2)));
        assert_eq!(l[0].title, "b");
        assert_eq!(l[1].title, "a");
    }

    #[test]
    fn sin_duplicados_consecutivos() {
        let mut l = Vec::new();
        push(&mut l, e("a", "/a", 1));
        assert!(!push(&mut l, e("a", "/a", 2)));
        assert_eq!(l.len(), 1);
        push(&mut l, e("b", "/b", 3));
        // No consecutivo: sí se agrega.
        assert!(push(&mut l, e("a", "/a", 4)));
        assert_eq!(l.len(), 3);
        // Mismo cwd, distinto título: no es duplicado.
        assert!(push(&mut l, e("otro", "/a", 5)));
    }

    #[test]
    fn tope_de_treinta() {
        let mut l = Vec::new();
        for i in 0..40 {
            push(&mut l, e(&format!("t{i}"), &format!("/d{i}"), i));
        }
        assert_eq!(l.len(), MAX_CLOSED);
        assert_eq!(l[0].title, "t39");
        assert_eq!(l.last().unwrap().title, "t10");
    }

    #[test]
    fn rechaza_sin_cwd() {
        let mut l = Vec::new();
        assert!(!push(&mut l, e("x", "", 1)));
        assert!(!push(&mut l, e("x", "   ", 1)));
        assert!(l.is_empty());
    }

    #[test]
    fn serializacion_ida_y_vuelta() {
        let mut a = e("api", "/home/u/api", 1700000000);
        a.workspace = Some("Espacio 1".into());
        a.custom = true;
        a.color = Some(3);
        let l = vec![a, e("web", "/w", 5)];
        let s = serde_json::to_string(&l).unwrap();
        let back: Vec<ClosedTab> = serde_json::from_str(&s).unwrap();
        assert_eq!(back, l);
        // Campos opcionales ausentes en archivos viejos o a mano.
        let m: Vec<ClosedTab> =
            serde_json::from_str(r#"[{"title":"t","cwd":"/c","closed_at":9}]"#).unwrap();
        assert_eq!(m[0].workspace, None);
        assert!(!m[0].custom);
    }

    #[test]
    fn elige_restauracion() {
        let full = vec![(7u64, "completa"), (9, "otra")];
        assert_eq!(choose_restore(7, &full), Restore::Full(&"completa"));
        assert_eq!(choose_restore(9, &full), Restore::Full(&"otra"));
        assert_eq!(choose_restore(8, &full), Restore::Light);
        assert_eq!(choose_restore(0, &full), Restore::Light);
        assert_eq!(choose_restore::<&str>(7, &[]), Restore::Light);
    }

    #[test]
    fn poda_completas() {
        let mut list = Vec::new();
        let mut full = Vec::new();
        for i in 1..=25u64 {
            let mut x = e(&format!("t{i}"), &format!("/d{i}"), i as i64);
            x.id = i;
            push(&mut list, x);
            full.push((i, i));
        }
        prune_full(&mut full, &list);
        assert_eq!(full.len(), MAX_FULL);
        assert_eq!(full[0].0, 6);
        // Una entrada que ya no está en la lista pierde su estado.
        list.retain(|x| x.id != 25);
        prune_full(&mut full, &list);
        assert!(full.iter().all(|(i, _)| *i != 25));
    }

    #[test]
    fn hace_n() {
        assert_eq!(ago_text(1000, 1000), "hace un momento");
        assert_eq!(ago_text(1000 + 5 * 60, 1000), "hace 5 min");
        assert_eq!(ago_text(1000 + 3 * 3600, 1000), "hace 3 h");
        assert_eq!(ago_text(1000 + 2 * 86400, 1000), "hace 2 d");
        assert_eq!(ago_text(10, 1000), "hace un momento");
    }
}
