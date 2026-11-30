//! Detección pura de los mensajes del usuario impresos por programas como
//! Claude Code: renglones con `>`/`❯` y espacio, sobre fondo explícito.
//! Sin crates externos y sin tocar el texto.

use std::ops::Range;

/// Filas que forman un mensaje del usuario de Claude Code: empieza con `>` o
/// `❯` y espacio, sobre fondo explícito del programa, y sigue mientras las
/// filas conserven ese mismo fondo (sin incluir el prompt siguiente).
pub fn detect_user_prompts(rows_text: &[String], rows_have_bg: &[bool]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < rows_text.len() {
        if !rows_have_bg.get(i).copied().unwrap_or(false) || !is_prompt_head(&rows_text[i]) {
            i += 1;
            continue;
        }
        let start = i;
        let mut end = i + 1;
        while end < rows_text.len()
            && rows_have_bg.get(end).copied().unwrap_or(false)
            && !rows_text[end].trim().is_empty()
            && !is_prompt_head(&rows_text[end])
        {
            end += 1;
        }
        out.push(start..end);
        i = end;
    }
    out
}

fn is_prompt_head(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("> ") || t.starts_with("❯ ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn detecta_mensajes_del_usuario_con_fondo() {
        let ls = lines(concat!(
            "❯ explica el cambio\n",
            "  y también el segundo renglón\n",
            "\n",
            "● Update(src/x.ts)\n",
            "\n",
            "> otra pregunta\n",
            "texto sin fondo\n",
        ));
        let bg = vec![true, true, false, false, false, true, false];
        assert_eq!(
            detect_user_prompts(&ls, &bg),
            vec![0..2, 5..6],
            "sólo se detectan las filas con fondo del programa"
        );
        assert!(detect_user_prompts(&ls, &[false; 7]).is_empty());
    }
}
