//! Skill de Void para Claude Code: la instala `void-rift ctl install-skill`
//! y el botón de Configuración → Funciones.

use std::path::{Path, PathBuf};

pub const SKILL: &str = include_str!("../../skills/void-rift/SKILL.md");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillStatus {
    /// No hay ningún archivo instalado.
    Missing,
    /// Hay uno, pero no coincide con el de esta versión de Void.
    Outdated,
    /// El instalado es igual al de esta versión.
    Installed,
}

/// `~/.claude/skills/void-rift/SKILL.md`.
pub fn skill_path(home: &Path) -> PathBuf {
    home.join(".claude").join("skills").join("void-rift").join("SKILL.md")
}

/// Ruta de la skill con el nombre anterior de la app (`promsole`).
fn old_skill_path(home: &Path) -> PathBuf {
    home.join(".claude").join("skills").join("promsole").join("SKILL.md")
}

/// La skill vieja es nuestra si su frontmatter declara `name: promsole`.
fn old_skill_is_ours(home: &Path) -> bool {
    std::fs::read_to_string(old_skill_path(home))
        .is_ok_and(|s| s.lines().take(5).any(|l| l.trim() == "name: promsole"))
}

pub fn status(home: &Path) -> SkillStatus {
    match std::fs::read_to_string(skill_path(home)) {
        Ok(s) if s == SKILL => SkillStatus::Installed,
        Ok(_) => SkillStatus::Outdated,
        Err(_) if skill_path(home).exists() => SkillStatus::Outdated,
        // Solo está la skill de la versión anterior: se ofrece actualizar.
        Err(_) if old_skill_is_ours(home) => SkillStatus::Outdated,
        Err(_) => SkillStatus::Missing,
    }
}

/// Escribe la skill (creando las carpetas) y devuelve la ruta. Si había una
/// skill `promsole` nuestra, borra esa carpeta (y solo esa).
pub fn install(home: &Path) -> std::io::Result<PathBuf> {
    let path = skill_path(home);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, SKILL)?;
    if old_skill_is_ours(home) {
        if let Some(old_dir) = old_skill_path(home).parent() {
            let _ = std::fs::remove_dir_all(old_dir);
        }
    }
    Ok(path)
}

/// La skill instalada es nuestra si su frontmatter declara `name: void-rift`.
fn skill_is_ours(home: &Path) -> bool {
    std::fs::read_to_string(skill_path(home))
        .is_ok_and(|s| s.lines().take(5).any(|l| l.trim() == "name: void-rift"))
}

/// Al arrancar: si hay una skill nuestra desactualizada (o solo la vieja
/// `promsole` nuestra), la reinstala. Nunca instala si no había nada ni toca
/// un archivo ajeno. Devuelve `true` si escribió.
pub fn update_if_outdated(home: &Path) -> std::io::Result<bool> {
    if status(home) != SkillStatus::Outdated {
        return Ok(false);
    }
    let ours = if skill_path(home).exists() { skill_is_ours(home) } else { old_skill_is_ours(home) };
    if !ours {
        return Ok(false);
    }
    install(home)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actualiza_solo_si_es_nuestra_y_esta_vieja() {
        let home = temp_home("auto");
        // Falta: no se instala sin pedirlo.
        assert!(!update_if_outdated(&home).unwrap());
        assert!(!skill_path(&home).exists());
        // Vieja y nuestra: se actualiza.
        let p = skill_path(&home);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "---\nname: void-rift\n---\nvieja").unwrap();
        assert!(update_if_outdated(&home).unwrap());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), SKILL);
        // Al día: nada.
        assert!(!update_if_outdated(&home).unwrap());
        // Ajena: intacta.
        std::fs::write(&p, "---\nname: otra\n---\n").unwrap();
        assert!(!update_if_outdated(&home).unwrap());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "---\nname: otra\n---\n");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn actualiza_la_skill_promsole_propia() {
        let home = temp_home("auto-old");
        let old = old_skill_path(&home);
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "---\nname: promsole\n---\n").unwrap();
        assert!(update_if_outdated(&home).unwrap());
        assert_eq!(status(&home), SkillStatus::Installed);
        let _ = std::fs::remove_dir_all(&home);
    }

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "void-rift-skill-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn instala_y_detecta_estado() {
        let home = temp_home("estado");
        assert_eq!(status(&home), SkillStatus::Missing);
        let path = install(&home).unwrap();
        assert_eq!(path, skill_path(&home));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), SKILL);
        assert_eq!(status(&home), SkillStatus::Installed);
        std::fs::write(&path, "vieja").unwrap();
        assert_eq!(status(&home), SkillStatus::Outdated);
        install(&home).unwrap();
        assert_eq!(status(&home), SkillStatus::Installed);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn migra_la_skill_promsole_propia() {
        let home = temp_home("migra");
        let old = old_skill_path(&home);
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "---\nname: promsole\ndescription: x\n---\n").unwrap();
        assert_eq!(status(&home), SkillStatus::Outdated);
        install(&home).unwrap();
        assert_eq!(status(&home), SkillStatus::Installed);
        assert!(!old.parent().unwrap().exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn no_toca_una_skill_promsole_ajena() {
        let home = temp_home("ajena");
        let old = old_skill_path(&home);
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "---\nname: otra-cosa\n---\n").unwrap();
        assert_eq!(status(&home), SkillStatus::Missing);
        install(&home).unwrap();
        assert!(old.exists());
        let _ = std::fs::remove_dir_all(&home);
    }
}
