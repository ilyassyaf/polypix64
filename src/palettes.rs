use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaletteInfo {
    pub id: String,
    pub name: String,
    pub category: String,
    pub colors: Vec<String>,
    pub custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CustomPaletteEntry {
    name: String,
    category: String,
    colors: Vec<String>,
}

pub fn builtin_palettes() -> Vec<PaletteInfo> {
    let raw: &[(&str, &str, &str, &[&str])] = &[
        ("auto", "Auto (from image)", "auto", &[]),
        (
            "pico8",
            "PICO-8",
            "modern",
            &[
                "#000000", "#1D2B53", "#7E2553", "#008751", "#AB5236", "#5F574F",
                "#C2C3C7", "#FFF1E8", "#FF004D", "#FFA300", "#FFEC27", "#00E436",
                "#29ADFF", "#83769C", "#FF77A8", "#FFCCAA",
            ],
        ),
        (
            "gameboy",
            "Game Boy",
            "handheld",
            &["#0F380F", "#306230", "#8BAC0F", "#9BBC0F"],
        ),
        (
            "gameboy_pocket",
            "Game Boy Pocket",
            "handheld",
            &["#181818", "#4a4a4a", "#8b8b8b", "#c8c8c8"],
        ),
        (
            "sweetie16",
            "Sweetie 16",
            "modern",
            &[
                "#1a1c2c", "#5d275d", "#b13e53", "#ef7d57", "#ffcd75", "#a7f070",
                "#38b764", "#257179", "#29366f", "#3b5dc9", "#41a6f6", "#73eff7",
                "#f4f4f4", "#94b0c2", "#566c86", "#333c57",
            ],
        ),
        (
            "endesga32",
            "Endesga 32",
            "modern",
            &[
                "#be4a2f", "#d77643", "#ead4aa", "#e4a672", "#b86f50", "#733e39",
                "#3e2731", "#a22633", "#e43b44", "#f77622", "#feae34", "#fee761",
                "#63c74d", "#3e8948", "#265c42", "#193c3e", "#124e89", "#0099db",
                "#2ce8f5", "#ffffff", "#c0cbdc", "#8b9bb4", "#5a6988", "#3a4466",
                "#262b44", "#181425", "#ff0044", "#68386c", "#b55088", "#f6757a",
                "#e8b796", "#c28569",
            ],
        ),
        (
            "nes",
            "NES",
            "retro",
            &[
                "#000000", "#FCFCFC", "#F8F8F8", "#BCBCBC", "#7C7C7C", "#A4E4FC",
                "#3CBCFC", "#0078F8", "#0000FC", "#B8B8F8", "#6888FC", "#0058F8",
                "#D8B8F8", "#9878F8", "#6844FC", "#F8B8F8", "#F878F8", "#D800CC",
                "#F8A4C0", "#F85898", "#E40058", "#F0D0B0", "#F87858", "#F83800",
                "#FCE0A8", "#FCA044", "#E45C10", "#F8D878", "#F8B800", "#AC7C00",
                "#D8F878", "#B8F818", "#58D854", "#00B800", "#B8F8B8", "#58F898",
                "#00E8D8", "#00A800",
            ],
        ),
        ("cga", "CGA", "retro", &["#000000", "#55FFFF", "#FF55FF", "#FFFFFF"]),
        ("mono", "1-bit", "mood", &["#0b0b0f", "#f2f2e6"]),
        ("sepia4", "Sepia 4", "mood", &["#1b1108", "#5a3a1e", "#a9743d", "#e8c99b"]),
        (
            "cmyk8",
            "Ink 8",
            "mood",
            &["#10121b", "#2b2f45", "#4a5578", "#7d8bb5", "#c3cbe6", "#f6f7fb", "#e94f37", "#f5c542"],
        ),
        (
            "db16",
            "DawnBringer 16",
            "modern",
            &[
                "#140c1c", "#442434", "#30346d", "#4e4a4e", "#854c30", "#346524",
                "#d04648", "#757161", "#597dce", "#d27d2c", "#8595a1", "#6daa2c",
                "#d2aa99", "#6dc2ca", "#dad45e", "#deeed6",
            ],
        ),
        (
            "db32",
            "DawnBringer 32",
            "modern",
            &[
                "#000000", "#222034", "#45283c", "#663931", "#8f563b", "#df7126",
                "#d9a066", "#eec39a", "#fbf236", "#99e550", "#6abe30", "#37946e",
                "#4b692f", "#524b24", "#323c39", "#3f3f74", "#306082", "#5b6ee1",
                "#639bff", "#5fcde4", "#cbdbfc", "#ffffff", "#9badb7", "#847e87",
                "#696a6a", "#595652", "#76428a", "#ac3232", "#d95763", "#d77bba",
                "#8f974a", "#8a6f30",
            ],
        ),
        (
            "slso8",
            "SLSO8",
            "mood",
            &["#0d2b45", "#203c56", "#544e68", "#8d697a", "#d08159", "#ffaa5e", "#ffd4a3", "#ffecd6"],
        ),
        (
            "nyx8",
            "Nyx8",
            "mood",
            &["#08141e", "#0f2a3f", "#20394f", "#4e495f", "#816271", "#997577", "#c3a38a", "#f6d6bd"],
        ),
        (
            "oil6",
            "Oil 6",
            "mood",
            &["#fbf5ef", "#f2d3ab", "#c69fa5", "#8b6d9c", "#494d7e", "#272744"],
        ),
        (
            "famicube",
            "Famicube",
            "retro",
            &[
                "#000000", "#1c1c1c", "#444444", "#7c7c7c", "#bcbcbc", "#ffffff",
                "#a80020", "#e40058", "#f83800", "#f87858", "#fca044", "#f8b800",
                "#b8f818", "#00b800", "#00a844", "#00e8d8", "#0078f8", "#3cbcfc",
                "#6844fc", "#9878f8", "#d800cc", "#f878f8", "#503000", "#ac7c00",
            ],
        ),
        (
            "c64",
            "Commodore 64",
            "retro",
            &[
                "#000000", "#ffffff", "#880000", "#aaffee", "#cc44cc", "#00cc55",
                "#0000aa", "#eeee77", "#dd8855", "#664400", "#ff7777", "#333333",
                "#777777", "#aaff66", "#0088ff", "#bbbbbb",
            ],
        ),
        (
            "ega16",
            "EGA 16",
            "retro",
            &[
                "#000000", "#0000aa", "#00aa00", "#00aaaa", "#aa0000", "#aa00aa",
                "#aa5500", "#aaaaaa", "#555555", "#5555ff", "#55ff55", "#55ffff",
                "#ff5555", "#ff55ff", "#ffff55", "#ffffff",
            ],
        ),
        (
            "apollo",
            "Apollo",
            "modern",
            &[
                "#172038", "#253a5e", "#3c5e8b", "#4f8fba", "#73bed3", "#a4dddb",
                "#19332d", "#25562e", "#468232", "#75a743", "#a8ca58", "#d0da91",
                "#4d2b32", "#7a4841", "#ad7757", "#c09473", "#d7b594", "#e7d5b3",
                "#341c27", "#602c2c", "#884b2b", "#be772b", "#de9e41", "#e8c170",
                "#241527", "#411d31", "#752438", "#a53030", "#cf573c", "#da863e",
                "#1e1d39", "#402751", "#7a367b", "#a23e8c", "#c65197", "#df84a5",
                "#090a14", "#10141f", "#151d28", "#202e37", "#394a50", "#577277",
                "#819796", "#a8b5b2", "#c7cfcc", "#ebede9",
            ],
        ),
        (
            "zughy32",
            "Zughy 32",
            "modern",
            &[
                "#472d3c", "#5e3643", "#7a444a", "#a05b53", "#bf7958", "#eea160",
                "#f4cca1", "#b6d53c", "#71aa34", "#397b44", "#3c5956", "#302c2e",
                "#5a5353", "#7d7071", "#a0938e", "#cfc6b8", "#dff6f5", "#8aebf1",
                "#28ccdf", "#3978a8", "#394778", "#39314b", "#564064", "#8e478c",
                "#cd6093", "#ffaeb6", "#f4b41b", "#f47e1b", "#e6482e", "#a93b3b",
                "#827094", "#4f546b",
            ],
        ),
        (
            "resurrect64",
            "Resurrect 64",
            "modern",
            &[
                "#2e222f", "#3e3546", "#625565", "#966c6c", "#ab947a", "#694f62",
                "#7f708a", "#9babb2", "#c7dcd0", "#ffffff", "#6e2727", "#b33831",
                "#ea4f36", "#f57d4a", "#ae2334", "#e83b3b", "#fb6b1d", "#f79617",
                "#f9c22b", "#7a3045", "#9e4539", "#cd683d", "#e6904e", "#fbb954",
                "#4c3e24", "#676633", "#a2a947", "#d5e04b", "#fbff86", "#165a4c",
                "#239063", "#1ebc73", "#91db69", "#cddf6c", "#313638", "#374e4a",
                "#547e64", "#92a984", "#b2ba90", "#0b5e65", "#0b8a8f", "#0eaf9b",
                "#30e1b9", "#8ff8e2", "#323353", "#484a77", "#4d65b4", "#4d9be6",
                "#8fd3ff", "#45293f", "#6b3e75", "#905ea9", "#a884f3", "#eaaded",
                "#753c54", "#a24b6f", "#cf657f", "#ed8099", "#831c5d", "#c32454",
                "#f04f78", "#f68181", "#fca790", "#fdcbb0",
            ],
        ),
        (
            "pastel16",
            "Pastel 16",
            "mood",
            &[
                "#2b2838", "#4f4666", "#8c7aa8", "#c8b8db", "#f7e8f0", "#f4b6c2",
                "#f9d5a7", "#fef3b8", "#c5ebaa", "#93d9b5", "#8cd3e3", "#9fb4e8",
                "#d1a3e0", "#f294b4", "#e0857e", "#b89f8d",
            ],
        ),
        (
            "cyberpunk16",
            "Cyberpunk 16",
            "mood",
            &[
                "#090814", "#18142b", "#2d1f47", "#4e2a6b", "#ff2a85", "#ff6ac1",
                "#ff9e44", "#ffe66d", "#00f5d4", "#00bbf9", "#2a52be", "#7b2cbf",
                "#b8c0ff", "#f8f9fa", "#6c757d", "#343a40",
            ],
        ),
        (
            "dungeon16",
            "Dungeon 16",
            "mood",
            &[
                "#0c0a0d", "#1f1b24", "#38303d", "#5c5061", "#8c7d8f", "#c9bfc9",
                "#42261d", "#733e2b", "#a8643e", "#d99f5b", "#3d5428", "#658c38",
                "#223a5e", "#3c6e9e", "#8f2424", "#d9453b",
            ],
        ),
    ];

    raw.iter()
        .map(|(id, name, cat, cols)| PaletteInfo {
            id: (*id).to_string(),
            name: (*name).to_string(),
            category: (*cat).to_string(),
            colors: cols.iter().map(|c| (*c).to_string()).collect(),
            custom: false,
        })
        .collect()
}

fn custom_path(data_dir: &Path) -> PathBuf {
    data_dir.join("palettes.json")
}

fn load_custom(data_dir: &Path) -> BTreeMap<String, CustomPaletteEntry> {
    let p = custom_path(data_dir);
    if !p.exists() {
        return BTreeMap::new();
    }
    match std::fs::read_to_string(p) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => BTreeMap::new(),
    }
}

fn save_custom_map(data_dir: &Path, map: &BTreeMap<String, CustomPaletteEntry>) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let raw = serde_json::to_string_pretty(map)?;
    std::fs::write(custom_path(data_dir), raw)?;
    Ok(())
}

pub fn norm_colors(colors: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for c in colors {
        let mut s = c.trim().to_ascii_lowercase();
        if !s.starts_with('#') {
            s.insert(0, '#');
        }
        if s.len() == 7 && s[1..].chars().all(|ch| ch.is_ascii_hexdigit()) && seen.insert(s.clone()) {
            out.push(s);
        }
    }
    out
}

pub fn list_palettes(data_dir: &Path) -> Vec<PaletteInfo> {
    let mut out = builtin_palettes();
    for (id, entry) in load_custom(data_dir) {
        out.push(PaletteInfo {
            id,
            name: entry.name,
            category: "custom".to_string(),
            colors: entry.colors,
            custom: true,
        });
    }
    out
}

pub fn get_palette(data_dir: &Path, name: Option<&str>) -> Option<Vec<String>> {
    let id = name?.trim();
    if id.is_empty() || id == "auto" {
        return None;
    }
    if let Some(b) = builtin_palettes().into_iter().find(|p| p.id == id) {
        return if b.colors.is_empty() { None } else { Some(b.colors) };
    }
    load_custom(data_dir)
        .get(id)
        .map(|e| e.colors.clone())
        .filter(|c| !c.is_empty())
}

pub fn save_custom_palette(
    data_dir: &Path,
    name: &str,
    colors: &[String],
    pid: Option<&str>,
) -> Result<PaletteInfo> {
    let clean = norm_colors(colors);
    if clean.len() < 2 {
        bail!("palette needs at least 2 valid #rrggbb colours");
    }
    let mut slug = pid
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let s: String = name
                .trim()
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                .collect();
            let trimmed = s.trim_matches('_').to_string();
            if trimmed.is_empty() { "custom".to_string() } else { trimmed }
        });

    if builtin_palettes().iter().any(|b| b.id == slug) {
        slug = format!("custom_{slug}");
    }

    let display = if name.trim().is_empty() {
        slug.clone()
    } else {
        name.trim().to_string()
    };

    let mut map = load_custom(data_dir);
    map.insert(
        slug.clone(),
        CustomPaletteEntry {
            name: display.clone(),
            category: "custom".to_string(),
            colors: clean.clone(),
        },
    );
    save_custom_map(data_dir, &map)?;
    Ok(PaletteInfo {
        id: slug,
        name: display,
        category: "custom".to_string(),
        colors: clean,
        custom: true,
    })
}

pub fn delete_custom_palette(data_dir: &Path, pid: &str) -> bool {
    let mut map = load_custom(data_dir);
    if map.remove(pid).is_none() {
        return false;
    }
    let _ = save_custom_map(data_dir, &map);
    true
}

pub fn parse_palette_text(text: &str) -> Vec<String> {
    let mut colors = Vec::new();
    for line in text.lines() {
        let s = line.trim();
        if s.is_empty()
            || s.starts_with("GIMP Palette")
            || s.starts_with("Name:")
            || s.starts_with("Columns:")
            || s.starts_with("//")
        {
            continue;
        }
        if s.starts_with('#') && (s.len() < 7 || !s[1..7].chars().all(|c| c.is_ascii_hexdigit())) {
            continue;
        }
        // .gpl RGB triplets: R G B [optional name]
        let parts: Vec<&str> = s.split_whitespace().collect();
        if parts.len() >= 3 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                parts[0].parse::<i32>(),
                parts[1].parse::<i32>(),
                parts[2].parse::<i32>(),
            ) {
                if (0..=255).contains(&r) && (0..=255).contains(&g) && (0..=255).contains(&b) {
                    colors.push(format!("#{r:02x}{g:02x}{b:02x}"));
                    continue;
                }
            }
        }
        // Extract 6-char hex codes
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'#' && i + 7 <= bytes.len() {
                if let Ok(sub) = std::str::from_utf8(&bytes[i + 1..i + 7]) {
                    if sub.chars().all(|c| c.is_ascii_hexdigit()) {
                        colors.push(format!("#{sub}"));
                        i += 7;
                        continue;
                    }
                }
            } else if bytes[i].is_ascii_hexdigit() && i + 6 <= bytes.len() {
                let prev_ok = i == 0 || !bytes[i - 1].is_ascii_hexdigit();
                let next_ok = i + 6 == bytes.len() || !bytes[i + 6].is_ascii_hexdigit();
                if prev_ok && next_ok {
                    if let Ok(sub) = std::str::from_utf8(&bytes[i..i + 6]) {
                        if sub.chars().all(|c| c.is_ascii_hexdigit()) {
                            colors.push(format!("#{sub}"));
                            i += 6;
                            continue;
                        }
                    }
                }
            }
            i += 1;
        }
    }
    norm_colors(&colors)
}

pub fn export_gpl(name: &str, colors: &[String]) -> String {
    let mut lines = vec![
        "GIMP Palette".to_string(),
        format!("Name: {name}"),
        "Columns: 8".to_string(),
        "#".to_string(),
    ];
    for (i, hx) in colors.iter().enumerate() {
        let h = hx.trim().trim_start_matches('#');
        if h.len() != 6 {
            continue;
        }
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            lines.push(format!("{r:3} {g:3} {b:3}\tColor {i}"));
        }
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn builtins_and_gpl_roundtrip() {
        let pals = builtin_palettes();
        assert!(pals.len() >= 25);
        let pico = pals.iter().find(|p| p.id == "pico8").unwrap();
        let gpl = export_gpl("PICO-8", &pico.colors);
        let parsed = parse_palette_text(&gpl);
        assert_eq!(parsed.len(), 16);
        assert_eq!(parsed[0], "#000000");
    }

    #[test]
    fn custom_palette_save_and_delete() {
        let dir = tempdir().unwrap();
        let saved = save_custom_palette(
            dir.path(),
            "My Neon",
            &["#112233".into(), "#44ff88".into()],
            None,
        )
        .unwrap();
        assert_eq!(saved.id, "my_neon");
        assert!(get_palette(dir.path(), Some("my_neon")).is_some());
        assert!(delete_custom_palette(dir.path(), "my_neon"));
        assert!(get_palette(dir.path(), Some("my_neon")).is_none());
    }
}
