#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Genera src/themes_extra.rs con temas de iTerm2-Color-Schemes (MIT).

Uso: python3 scripts/import-themes.py

Sólo stdlib. La red hace falta para regenerar el archivo; compilar no la necesita:
el Rust generado se guarda en src/themes_extra.rs y se versiona junto con este script.
"""

import json
import math
import pathlib
import sys
import urllib.parse
import urllib.request

REPO = "https://github.com/mbadolato/iTerm2-Color-Schemes"
API = "https://api.github.com/repos/mbadolato/iTerm2-Color-Schemes/contents/windowsterminal"
RAW = REPO + "/raw/master/windowsterminal/{}.json"
OUT = pathlib.Path(__file__).resolve().parent.parent / "src" / "themes_extra.rs"

# Nombres tal como aparecen en windowsterminal/. Si el primero no existe,
# se prueban los alias (variantes del mismo tema en la colección).
WANTED = [
    "Catppuccin Mocha", "Catppuccin Macchiato", "Catppuccin Frappe", "Catppuccin Latte",
    "TokyoNight", "TokyoNight Storm", "TokyoNight Day",
    "Nord", "Nord Light",
    "Atom One Dark", "Atom One Light",
    "Rose Pine", "Rose Pine Moon", "Rose Pine Dawn",
    "Kanagawa Wave",
    "Everforest Dark Hard", "Everforest Light Med",
    "Monokai Pro",
    "Ayu", "Ayu Mirage", "Ayu Light",
    "GitHub Dark", "GitHub",
    "Material", "Material Ocean",
    "Night Owl", "Tomorrow Night", "Tomorrow", "Synthwave",
    "Cobalt2", "Horizon", "Snazzy", "Oceanic Next", "Zenburn",
    "Iceberg Dark", "Iceberg Light",
    "Nightfox", "Dayfox", "Carbonfox", "Poimandres",
]

ALIASES = {
    "Atom One Dark": ["One Dark", "OneHalfDark", "One Half Dark"],
    "Atom One Light": ["One Light", "OneHalfLight", "One Half Light"],
    "Rose Pine": ["rose-pine"],
    "Rose Pine Moon": ["rose-pine-moon"],
    "Rose Pine Dawn": ["rose-pine-dawn"],
    "Kanagawa Wave": ["kanagawabones", "Kanagawa Dragon"],
    "Everforest Dark Hard": ["Everforest Dark"],
    "Everforest Light Med": ["Everforest Light", "Everforest Light Soft"],
    "Monokai Pro": ["Monokai Remastered"],
    "GitHub Dark": ["github-dark", "GitHub Dark Default"],
    "GitHub": ["GitHub Light", "github"],
    "Material Ocean": ["MaterialOcean"],
    "Night Owl": ["night-owl"],
    "Synthwave": ["Synthwave Alpha", "synthwave"],
    "Horizon": ["Horizon Bright"],
    "Snazzy": ["Hyper Snazzy"],
}

# No deben repetirse los nombres ya incluidos en theme.rs.
BUILTIN = {
    "Dark", "Light", "Dracula", "Solarized Dark", "Solarized Light",
    "Gruvbox Dark", "Gruvbox Light",
}

FIELDS = [
    "black", "red", "green", "yellow", "blue", "purple", "cyan", "white",
    "brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue",
    "brightPurple", "brightCyan", "brightWhite",
]


def fetch(url):
    req = urllib.request.Request(url, headers={"User-Agent": "promsole-themes-import/1.0"})
    with urllib.request.urlopen(req, timeout=30) as response:
        return response.read().decode("utf-8")


def remote_names():
    try:
        listing = json.loads(fetch(API))
        return {item["name"][:-5] for item in listing if item["name"].endswith(".json")}
    except Exception as exc:  # la API puede fallar; seguimos con descarga directa
        print(f"aviso: no se pudo listar la API ({exc}); probando nombres directamente", file=sys.stderr)
        return None


def resolve(name, available):
    candidates = [name] + ALIASES.get(name, [])
    for candidate in candidates:
        if available is None or candidate in available:
            return candidate
    if available is not None:
        lowered = {n.lower(): n for n in available}
        for candidate in candidates:
            if candidate.lower() in lowered:
                return lowered[candidate.lower()]
    return None


def luminance(hex_color):
    def channel(i):
        s = int(hex_color[i:i + 2], 16) / 255.0
        return s / 12.92 if s <= 0.03928 else ((s + 0.055) / 1.055) ** 2.4

    return 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)


def rgb(hex_color):
    return tuple(int(hex_color[i:i + 2], 16) for i in (1, 3, 5))


def distance(a, b):
    return math.sqrt(sum((x - y) ** 2 for x, y in zip(rgb(a), rgb(b))))


def parse_color(value):
    value = value.strip().lstrip("#")
    if len(value) != 6:
        raise ValueError(f"color inválido: {value!r}")
    return int(value, 16)


def make_theme(name, data):
    background = data["background"]
    foreground = data["foreground"]
    dark = luminance(background) < 0.5

    # Exigimos contraste razonable para que la UI no quede ilegible.
    if abs(luminance(foreground) - luminance(background)) <= 0.3:
        foreground = "#000000" if not dark else "#ffffff"

    cursor = data.get("cursorColor", "")
    accent = cursor
    if not cursor or distance(cursor, background) < 72 or distance(cursor, foreground) < 72:
        blue, bright_blue = data["blue"], data["brightBlue"]
        accent = blue if distance(blue, background) >= distance(bright_blue, background) else bright_blue

    palette = ", ".join(f"0x{parse_color(data[key]):06x}" for key in FIELDS)
    return (
        "        Theme {\n"
        f'            name: "{name}",\n'
        f"            dark: {'true' if dark else 'false'},\n"
        f"            background: c(0x{parse_color(background):06x}),\n"
        f"            foreground: c(0x{parse_color(foreground):06x}),\n"
        f"            accent: c(0x{parse_color(accent):06x}),\n"
        f"            ansi: ansi([{palette}]),\n"
        "        },"
    )


HEADER = '''//! Generado por scripts/import-themes.py desde iTerm2-Color-Schemes (MIT)
//! Fuente: https://github.com/mbadolato/iTerm2-Color-Schemes
//! No editar a mano: corré `python3 scripts/import-themes.py` para regenerarlo.

use egui::Color32;

use crate::theme::Theme;

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const fn ansi(a: [u32; 16]) -> [Color32; 16] {
    let mut out = [Color32::BLACK; 16];
    let mut i = 0;
    while i < 16 {
        out[i] = c(a[i]);
        i += 1;
    }
    out
}

pub fn extra_themes() -> Vec<Theme> {
    vec![
'''


def main():
    available = remote_names()
    themes = []
    missing = []
    seen = set(BUILTIN)
    for wanted in WANTED:
        actual = resolve(wanted, available)
        if actual is None:
            missing.append(wanted)
            continue
        url = RAW.format(urllib.parse.quote(actual))
        try:
            data = json.loads(fetch(url))
        except Exception as exc:
            print(f"aviso: falló {actual}: {exc}", file=sys.stderr)
            missing.append(wanted)
            continue
        try:
            for key in ["background", "foreground"] + FIELDS:
                parse_color(data[key])
        except (KeyError, ValueError) as exc:
            print(f"aviso: datos inválidos en {actual}: {exc}", file=sys.stderr)
            missing.append(wanted)
            continue
        name = data.get("name") or actual
        if name in seen:
            print(f"aviso: nombre repetido {name!r}, se omite", file=sys.stderr)
            missing.append(wanted)
            continue
        seen.add(name)
        themes.append(make_theme(name, data))

    OUT.write_text(HEADER + "\n".join(themes) + "\n    ]\n}\n", encoding="utf-8")

    print(f"Importados {len(themes)} temas desde {REPO} (MIT)")
    for wanted in WANTED:
        marker = "ok" if wanted not in missing else "FALTÓ"
        print(f"  [{marker}] {wanted}")
    if missing:
        print(f"Faltantes ({len(missing)}): {', '.join(missing)}")
    else:
        print("Faltantes: ninguno")
    print(f"Generado: {OUT.relative_to(OUT.parent.parent)}")


if __name__ == "__main__":
    main()
