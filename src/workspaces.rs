//! Lógica pura de los workspaces (grupos de pestañas): agrupar arrastrando,
//! desagrupar, sacar/cerrar pestañas, orden de la barra lateral y persistencia.
//! Ninguna función de este módulo toca egui, para poder probarlas a fondo.

use crate::model::{SavedWorkspace, Workspace};

/// Un item de la barra lateral: una pestaña suelta o un workspace.
/// `tab_ids` está en el orden en que deben mostrarse las pestañas; el primer
/// id decide la posición del workspace en la barra lateral.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub tab_ids: Vec<u64>,
    pub workspace: Option<usize>,
}

/// Índice del workspace que contiene `tab_id`, si hay alguno.
pub fn find_workspace(workspaces: &[Workspace], tab_id: u64) -> Option<usize> {
    workspaces.iter().position(|w| w.tabs.contains(&tab_id))
}

/// Pestaña activa de un workspace (por su índice dentro de `tabs`).
pub fn active_tab_id(workspaces: &[Workspace], wi: usize) -> Option<u64> {
    let w = workspaces.get(wi)?;
    w.tabs.get(w.active.min(w.tabs.len().saturating_sub(1))).copied()
}

/// Hace que la pestaña activa de su workspace sea `tab_id` (la que el panel
/// principal está mostrando). Devuelve `true` si cambió algo. Es la única
/// fuente de verdad: la marca de la fila de pestañas y la tarjeta de la barra
/// lateral leen `Workspace::active`, así que se sincroniza con la pestaña global.
pub fn mark_active(workspaces: &mut [Workspace], tab_id: u64) -> bool {
    let Some(wi) = find_workspace(workspaces, tab_id) else { return false };
    let w = &mut workspaces[wi];
    let Some(pos) = w.tabs.iter().position(|&t| t == tab_id) else { return false };
    let changed = w.active != pos;
    w.active = pos;
    changed
}

fn next_name(workspaces: &[Workspace]) -> String {
    let mut n = 1;
    loop {
        let name = format!("Espacio {n}");
        if !workspaces.iter().any(|w| w.name == name) {
            return name;
        }
        n += 1;
    }
}

/// Quita `tab_id` de su workspace. Un workspace puede tener una sola pestaña:
/// sólo se elimina cuando se queda con 0.
pub fn remove_tab(workspaces: &[Workspace], tab_id: u64) -> Vec<Workspace> {
    let mut out = workspaces.to_vec();
    let Some(i) = find_workspace(&out, tab_id) else { return out };
    out[i].tabs.retain(|&id| id != tab_id);
    if out[i].tabs.is_empty() {
        out.remove(i);
    } else if out[i].active >= out[i].tabs.len() {
        out[i].active = out[i].tabs.len() - 1;
    }
    out
}

/// Crea un workspace nuevo con una sola pestaña (ya existente en `tab_id`),
/// llamado "Espacio N" con el siguiente N libre, y lo agrega al final.
pub fn create_with_tab(workspaces: &[Workspace], tab_id: u64) -> Vec<Workspace> {
    let mut out = workspaces.to_vec();
    let id = out.iter().map(|w| w.id).max().unwrap_or(0) + 1;
    out.push(Workspace { id, name: next_name(&out), color: None, tabs: vec![tab_id], active: 0 });
    out
}

/// Disuelve un workspace; sus pestañas quedan sueltas.
pub fn ungroup(workspaces: &[Workspace], wi: usize) -> Vec<Workspace> {
    let mut out = workspaces.to_vec();
    if wi < out.len() {
        out.remove(wi);
    }
    out
}

/// Agrupa `dragged_id` con `target_id`.
///
/// - Si la destino está suelta, crea un workspace nuevo `[target, dragged]`.
/// - Si la destino pertenece a uno, agrega la arrastrada al final.
/// - Si la arrastrada venía de otro workspace que se queda vacío, ese
///   workspace se elimina.
pub fn group(
    tab_ids: &[u64],
    workspaces: &[Workspace],
    dragged_id: u64,
    target_id: u64,
) -> Vec<Workspace> {
    let mut out = workspaces.to_vec();
    if dragged_id == target_id
        || !tab_ids.contains(&dragged_id)
        || !tab_ids.contains(&target_id)
    {
        return out;
    }
    let dragged_ws = find_workspace(&out, dragged_id);
    let target_ws = find_workspace(&out, target_id);
    if dragged_ws.is_some() && dragged_ws == target_ws {
        return out; // ya están juntas
    }
    if let Some(dw) = dragged_ws {
        out[dw].tabs.retain(|&id| id != dragged_id);
        if out[dw].tabs.is_empty() {
            out.remove(dw);
        } else if out[dw].active >= out[dw].tabs.len() {
            out[dw].active = out[dw].tabs.len() - 1;
        }
    }
    match find_workspace(&out, target_id) {
        Some(tw) => {
            out[tw].tabs.push(dragged_id);
            out[tw].active = out[tw].tabs.len() - 1;
        }
        None => {
            let id = out.iter().map(|w| w.id).max().unwrap_or(0) + 1;
            out.push(Workspace {
                id,
                name: next_name(&out),
                color: None,
                tabs: vec![target_id, dragged_id],
                active: 1,
            });
        }
    }
    out
}

/// Agrupa `new_id` en el workspace llamado `name` (flujo de `void-rift ctl`).
///
/// - Si ya existe un workspace con ese nombre, agrega la pestaña al final sin
///   cambiar la pestaña activa.
/// - Si no, y hay una pestaña pendiente con ese nombre que sigue abierta y
///   suelta, crea el workspace `[pendiente, new_id]` y lo nombra.
/// - Si no, deja `new_id` en espera en `pending` (un workspace necesita >= 2).
pub fn attach_named(
    tab_ids: &[u64],
    workspaces: &[Workspace],
    pending: &mut std::collections::HashMap<String, u64>,
    name: &str,
    new_id: u64,
) -> Vec<Workspace> {
    if let Some(wi) = workspaces.iter().position(|w| w.name == name) {
        let mut out = workspaces.to_vec();
        if !out[wi].tabs.contains(&new_id) {
            out[wi].tabs.push(new_id);
        }
        return out;
    }
    if let Some(&first) = pending.get(name) {
        if first != new_id
            && tab_ids.contains(&first)
            && find_workspace(workspaces, first).is_none()
        {
            let mut out = group(tab_ids, workspaces, new_id, first);
            if let Some(wi) = find_workspace(&out, new_id) {
                out[wi].name = name.to_string();
                pending.remove(name);
                return out;
            }
        }
    }
    pending.insert(name.to_string(), new_id);
    workspaces.to_vec()
}

/// Mueve una pestaña al workspace `to` (`None` = la saca y queda suelta).
pub fn move_to_workspace(
    workspaces: &[Workspace],
    tab_id: u64,
    to: Option<usize>,
) -> Vec<Workspace> {
    if to == find_workspace(workspaces, tab_id) {
        return workspaces.to_vec();
    }
    // Recordamos el destino por id: al disolverse el workspace de origen los
    // índices posteriores se desplazan.
    let target_id = to.and_then(|i| workspaces.get(i)).map(|w| w.id);
    let mut out = remove_tab(workspaces, tab_id);
    if let Some(tid) = target_id {
        if let Some(wi) = out.iter().position(|w| w.id == tid) {
            out[wi].tabs.push(tab_id);
            out[wi].active = out[wi].tabs.len() - 1;
        }
    }
    out
}

/// Mueve una pestaña dentro de su workspace. `insert_at` es un índice de
/// inserción en el orden ORIGINAL (0..=len) y sigue la convención del
/// sidebar: insertar en `from` o en `from + 1` no cambia nada. `active` sigue
/// apuntando a la misma pestaña.
pub fn move_in_workspace(workspaces: &[Workspace], wi: usize, tab_id: u64, insert_at: usize) -> Vec<Workspace> {
    let mut out = workspaces.to_vec();
    let Some(w) = out.get_mut(wi) else { return out };
    let Some(from) = w.tabs.iter().position(|&id| id == tab_id) else { return out };
    // Después de quitar una pestaña el máximo índice de inserción baja en uno.
    let to = insert_at.min(w.tabs.len().saturating_sub(1));
    if from == to || from + 1 == to {
        return out;
    }
    let active_id = w.tabs.get(w.active).copied();
    let tab = w.tabs.remove(from);
    w.tabs.insert(to, tab);
    if let Some(active_id) = active_id {
        w.active = w.tabs.iter().position(|&id| id == active_id).unwrap_or(w.active.min(w.tabs.len().saturating_sub(1)));
    }
    out
}

/// Recorre las pestañas del workspace de la activa (con vuelta al principio).
/// Devuelve los workspaces con el `active` actualizado y el nuevo id activo;
/// si la pestaña activa está suelta devuelve `None` para que la app use el
/// recorrido global de siempre.
pub fn cycle(workspaces: &[Workspace], active_id: u64, delta: isize) -> Option<(Vec<Workspace>, u64)> {
    let wi = find_workspace(workspaces, active_id)?;
    let mut out = workspaces.to_vec();
    let len = out[wi].tabs.len() as isize;
    let from = out[wi].tabs.iter().position(|&id| id == active_id)? as isize;
    let to = (from + delta).rem_euclid(len) as usize;
    out[wi].active = to;
    let new_id = out[wi].tabs[to];
    Some((out, new_id))
}

/// Items de la barra lateral, en el orden de `tab_ids`. Un workspace aparece
/// una sola vez, en la posición de su primera pestaña; sus otras pestañas no
/// se muestran como tarjetas sueltas.
pub fn sidebar_items(tab_ids: &[u64], workspaces: &[Workspace]) -> Vec<Item> {
    let mut items = Vec::new();
    let mut seen = Vec::new();
    for &id in tab_ids {
        if seen.contains(&id) {
            continue;
        }
        if let Some(wi) = find_workspace(workspaces, id) {
            let w = &workspaces[wi];
            let ids: Vec<u64> = w.tabs.iter().copied().filter(|t| tab_ids.contains(t)).collect();
            if !ids.is_empty() {
                seen.extend(ids.iter().copied());
                items.push(Item { tab_ids: ids, workspace: Some(wi) });
            } else {
                seen.push(id);
                items.push(Item { tab_ids: vec![id], workspace: None });
            }
        } else {
            seen.push(id);
            items.push(Item { tab_ids: vec![id], workspace: None });
        }
    }
    items
}

/// Workspaces en forma persistible: ids de pestaña → índices en `tab_ids`.
pub fn to_saved(tab_ids: &[u64], workspaces: &[Workspace]) -> Vec<SavedWorkspace> {
    workspaces
        .iter()
        .filter_map(|w| {
            let tab_indices: Vec<usize> = w
                .tabs
                .iter()
                .filter_map(|id| tab_ids.iter().position(|t| t == id))
                .collect();
            if tab_indices.is_empty() {
                return None;
            }
            let active = w.active.min(tab_indices.len() - 1);
            Some(SavedWorkspace {
                name: w.name.clone(),
                color: w.color,
                tab_indices,
                active,
            })
        })
        .collect()
}

/// Workspaces leídos de `session.json`. Índices inválidos o grupos sin
/// pestañas se descartan para no romper sesiones anteriores.
pub fn from_saved(saved: &[SavedWorkspace], tab_ids: &[u64]) -> Vec<Workspace> {
    saved
        .iter()
        .filter_map(|s| {
            let tabs: Vec<u64> = s
                .tab_indices
                .iter()
                .filter_map(|&i| tab_ids.get(i).copied())
                .collect();
            if tabs.is_empty() {
                return None;
            }
            let active = s.active.min(tabs.len() - 1);
            Some(Workspace {
                id: 0,
                name: if s.name.trim().is_empty() { "Espacio".into() } else { s.name.clone() },
                color: s.color.filter(|c| *c >= 1 && *c <= crate::model::TAB_COLORS),
                tabs,
                active,
            })
        })
        .enumerate()
        .map(|(i, mut w)| {
            w.id = i as u64 + 1;
            w
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Workspace;
    use std::collections::HashMap;

    fn ws(id: u64, tabs: &[u64]) -> Workspace {
        Workspace { id, name: format!("Espacio {id}"), color: None, tabs: tabs.to_vec(), active: 0 }
    }

    #[test]
    fn mark_active_sigue_a_la_pestana_seleccionada() {
        let mut w = vec![ws(1, &[10, 11, 12]), ws(2, &[20, 21])];
        assert_eq!(active_tab_id(&w, 0), Some(10));
        assert!(mark_active(&mut w, 12));
        assert_eq!(active_tab_id(&w, 0), Some(12));
        assert_eq!(active_tab_id(&w, 1), Some(20)); // el otro workspace no cambia
        assert!(!mark_active(&mut w, 12)); // sin cambios
        assert!(mark_active(&mut w, 11));
        assert_eq!(active_tab_id(&w, 0), Some(11));
        assert!(!mark_active(&mut w, 99)); // pestaña suelta: nada
    }

    #[test]
    fn agrupar_dos_pestanas_sueltas() {
        let ids = [1, 2, 3];
        let out = group(&ids, &[], 3, 2);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].tabs, vec![2, 3]);
        assert_eq!(out[0].active, 1);
        assert_eq!(out[0].name, "Espacio 1");
        assert_eq!(active_tab_id(&out, 0), Some(3));
    }

    #[test]
    fn agrupar_agrega_al_workspace_destino_y_conserva_el_origen_con_una() {
        let ids = [1, 2, 3, 4, 5];
        let mut out = group(&ids, &[], 2, 1); // [1,2]
        out = group(&ids, &out, 4, 3); // [3,4]
        out = group(&ids, &out, 4, 1); // 4 sale de [3,4] (queda [3]) y entra en [1,2]
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].tabs, vec![1, 2, 4]);
        assert_eq!(out[0].active, 2);
        assert_eq!(out[1].tabs, vec![3]);
        // Si el origen queda vacío, sí se elimina.
        let out = group(&ids, &out, 3, 5);
        assert!(out.iter().all(|w| !w.tabs.is_empty()));
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn agrupar_dentro_del_mismo_workspace_no_hace_nada() {
        let ids = [1, 2];
        let w = vec![ws(1, &[1, 2])];
        assert_eq!(group(&ids, &w, 2, 1), w);
        assert_eq!(group(&ids, &w, 1, 1), w); // arrastrar sobre sí misma
    }

    #[test]
    fn cerrar_o_sacar_pestana_solo_elimina_workspaces_vacios() {
        let w = vec![ws(1, &[1, 2]), ws(2, &[3, 4, 5])];
        let out = remove_tab(&w, 1);
        assert_eq!(out.len(), 2); // queda 1 en el grupo → se conserva
        assert_eq!(out[0].tabs, vec![2]);
        let out = remove_tab(&out, 2);
        assert_eq!(out.len(), 1); // queda con 0 → se elimina
        assert_eq!(out[0].tabs, vec![3, 4, 5]);
        let out = remove_tab(&w, 3);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].tabs, vec![4, 5]);
        assert_eq!(out[1].active, 0);
        assert!(ungroup(&w, 0).iter().all(|x| x.id != 1));
    }

    #[test]
    fn sacar_y_mover_entre_workspaces() {
        let w = vec![ws(1, &[1, 2]), ws(2, &[3, 4])];
        let out = move_to_workspace(&w, 2, Some(1));
        assert_eq!(out.len(), 2); // el workspace 1 se queda con 1 pestaña
        assert_eq!(out[0].tabs, vec![1]);
        assert_eq!(out[1].tabs, vec![3, 4, 2]);
        assert_eq!(out[1].active, 2);
        let out = move_to_workspace(&w, 2, None);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].tabs, vec![1]);
        assert_eq!(out[1].tabs, vec![3, 4]);
    }

    #[test]
    fn sidebar_items_oculta_pestanas_agrupadas_y_mantiene_el_orden() {
        let ids = [1, 2, 3, 4, 5];
        let w = vec![ws(1, &[2, 4]), ws(2, &[5, 1])];
        let items = sidebar_items(&ids, &w);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].tab_ids, vec![5, 1]);
        assert_eq!(items[0].workspace, Some(1));
        assert_eq!(items[1].tab_ids, vec![2, 4]);
        assert_eq!(items[1].workspace, Some(0));
        assert_eq!(items[2].tab_ids, vec![3]);
        assert_eq!(items[2].workspace, None);
    }

    #[test]
    fn recorrer_dentro_del_workspace() {
        let w = vec![ws(1, &[1, 2, 3])];
        let (next, id) = cycle(&w, 3, 1).unwrap();
        assert_eq!(id, 1);
        assert_eq!(next[0].active, 0);
        let (prev, id) = cycle(&w, 1, -1).unwrap();
        assert_eq!(id, 3);
        assert_eq!(prev[0].active, 2);
        assert!(cycle(&w, 9, 1).is_none()); // pestaña suelta
    }

    #[test]
    fn mover_en_workspace_mueve_en_ambas_direcciones() {
        let w = vec![ws(1, &[1, 2, 3])];
        let out = move_in_workspace(&w, 0, 1, 3);
        assert_eq!(out[0].tabs, vec![2, 3, 1]);
        let out = move_in_workspace(&w, 0, 3, 0);
        assert_eq!(out[0].tabs, vec![3, 1, 2]);
    }

    #[test]
    fn mover_en_workspace_a_la_misma_posicion_o_a_la_siguiente_no_hace_nada() {
        let w = vec![ws(1, &[1, 2, 3])];
        assert_eq!(move_in_workspace(&w, 0, 2, 1), w);
        assert_eq!(move_in_workspace(&w, 0, 2, 2), w);
    }

    #[test]
    fn mover_en_workspace_mantiene_la_pestana_activa() {
        let mut w = vec![ws(1, &[10, 11, 12, 13])];
        w[0].active = 0;
        let out = move_in_workspace(&w, 0, 10, 3);
        assert_eq!(out[0].tabs, vec![11, 12, 13, 10]);
        assert_eq!(out[0].active, 3); // la activa se movió

        // Otra pestaña cruza a la activa: el índice sigue apuntando al mismo id.
        let out = move_in_workspace(&out, 0, 12, 3);
        assert_eq!(out[0].tabs, vec![11, 13, 10, 12]);
        assert_eq!(out[0].active, 2); // sigue siendo la 10

        // La activa también puede volver al principio.
        let out = move_in_workspace(&out, 0, 10, 0);
        assert_eq!(out[0].tabs, vec![10, 11, 13, 12]);
        assert_eq!(out[0].active, 0);
    }

    #[test]
    fn mover_en_workspace_con_destino_fuera_de_rango_inserta_al_final() {
        let w = vec![ws(1, &[1, 2, 3])];
        let out = move_in_workspace(&w, 0, 1, 99);
        assert_eq!(out[0].tabs, vec![2, 3, 1]);
    }

    #[test]
    fn mover_en_workspace_con_indices_invalidos_no_cambia_nada() {
        let w = vec![ws(1, &[1, 2, 3])];
        assert_eq!(move_in_workspace(&w, 7, 1, 0), w);
        assert_eq!(move_in_workspace(&w, 0, 9, 0), w);
    }

    #[test]
    fn persistencia_roundtrip_y_sesion_antigua() {
        let ids = [10, 20, 30];
        let mut w = group(&ids, &[], 20, 10);
        w[0].name = "Proyecto".into();
        w[0].color = Some(3);
        let saved = to_saved(&ids, &w);
        assert_eq!(saved[0].tab_indices, vec![0, 1]);
        let restored = from_saved(&saved, &ids);
        assert_eq!(restored[0].name, "Proyecto");
        assert_eq!(restored[0].tabs, vec![10, 20]);
        assert_eq!(restored[0].color, Some(3));
        // Un session.json sin el campo workspaces equivale a una lista vacía.
        assert!(from_saved(&[], &ids).is_empty());
        // Índices fuera de rango se descartan.
        assert!(from_saved(&[SavedWorkspace { tab_indices: vec![99], ..Default::default() }], &ids).is_empty());
        // Un workspace de una sola pestaña sobrevive al roundtrip.
        let single = create_with_tab(&[], 20);
        let back = from_saved(&to_saved(&ids, &single), &ids);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].tabs, vec![20]);
    }

    #[test]
    fn crear_workspace_con_una_pestana_usa_el_siguiente_nombre_libre() {
        let w = create_with_tab(&[], 7);
        assert_eq!(w[0].name, "Espacio 1");
        assert_eq!(w[0].tabs, vec![7]);
        let w = create_with_tab(&w, 8);
        assert_eq!(w[1].name, "Espacio 2");
        assert_ne!(w[0].id, w[1].id);
        let mut w2 = w.clone();
        w2.remove(0);
        assert_eq!(create_with_tab(&w2, 9)[1].name, "Espacio 1");
    }

    #[test]
    fn sidebar_items_muestra_workspace_de_una_pestana() {
        let items = sidebar_items(&[1, 2], &[ws(1, &[2])]);
        assert_eq!(items[1].workspace, Some(0));
        assert_eq!(items[1].tab_ids, vec![2]);
    }

    #[test]
    fn attach_named_first_tab_waits_second_creates() {
        let mut p = HashMap::new();
        let w = attach_named(&[1, 2, 3], &[], &mut p, "nav", 2);
        assert!(w.is_empty());
        assert_eq!(p.get("nav"), Some(&2));
        let w = attach_named(&[1, 2, 3], &w, &mut p, "nav", 3);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].name, "nav");
        assert_eq!(w[0].tabs, vec![2, 3]);
        assert!(p.is_empty());
    }

    #[test]
    fn attach_named_existing_appends_without_activating() {
        let mut base = ws(1, &[5, 6]);
        base.name = "nav".into();
        base.active = 0;
        let w = attach_named(&[5, 6, 7], &[base], &mut HashMap::new(), "nav", 7);
        assert_eq!(w[0].tabs, vec![5, 6, 7]);
        assert_eq!(w[0].active, 0);
    }

    #[test]
    fn attach_named_pending_tab_closed_starts_over() {
        let mut p = HashMap::from([("nav".to_string(), 9)]);
        let w = attach_named(&[1, 2], &[], &mut p, "nav", 2);
        assert!(w.is_empty());
        assert_eq!(p.get("nav"), Some(&2));
    }
}
