//! Skill de Promsole para Claude Code: la instala `promsole ctl install-skill`
//! y el botón de Configuración → Funciones.

use std::path::{Path, PathBuf};

pub const SKILL: &str = include_str!("../../skills/promsole/SKILL.md");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillStatus {
    /// No hay ningún archivo instalado.
    Missing,
    /// Hay uno, pero no coincide con el de esta versión de Promsole.
    Outdated,
    /// El instalado es igual al de esta versión.
    Installed,
}

/// `~/.claude/skills/promsole/SKILL.md`.
pub fn skill_path(home: &Path) -> PathBuf {
    home.join(".claude").join("skills").join("promsole").join("SKILL.md")
}

pub fn status(home: &Path) -> SkillStatus {
    match std::fs::read_to_string(skill_path(home)) {
        Ok(s) if s == SKILL => SkillStatus::Installed,
        Ok(_) => SkillStatus::Outdated,
        Err(_) if skill_path(home).exists() => SkillStatus::Outdated,
        Err(_) => SkillStatus::Missing,
    }
}

/// Escribe la skill (creando las carpetas) y devuelve la ruta.
pub fn install(home: &Path) -> std::io::Result<PathBuf> {
    let path = skill_path(home);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, SKILL)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "promsole-skill-{name}-{}",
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
}
