use serde_json::{json, Value};

pub struct StyleSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub blurb: &'static str,
    pub subject: &'static str,
    pub extra: &'static str,
}

pub const STYLES: &[StyleSpec] = &[
    StyleSpec { id: "character", name: "Character sprite", blurb: "Full-body game character, transparent", subject: "video game character sprite", extra: "full body, readable silhouette, chunky pixels" },
    StyleSpec { id: "creature", name: "Creature", blurb: "Monster / animal sprite for RPGs", subject: "video game creature sprite", extra: "full body, expressive pose, chunky pixels" },
    StyleSpec { id: "item", name: "Item / icon", blurb: "Inventory icon, single object, centred", subject: "video game inventory item icon", extra: "single object, centred, no background elements" },
    StyleSpec { id: "portrait", name: "Portrait", blurb: "Character bust for dialogue boxes", subject: "pixel art character portrait bust", extra: "head and shoulders, facing the viewer, expressive face" },
    StyleSpec { id: "prop", name: "Prop / object", blurb: "Chest, barrel, statue, furniture", subject: "video game prop sprite", extra: "single object, centred, three-quarter view" },
    StyleSpec { id: "weapon", name: "Weapon / gear", blurb: "Sword, staff, bow, shield, armour", subject: "video game weapon equipment sprite", extra: "single weapon, diagonal or upright presentation, crisp metallic highlights" },
    StyleSpec { id: "effect", name: "VFX / spell", blurb: "Explosion, slash arc, aura, projectile", subject: "pixel art game visual effect sprite", extra: "dynamic energy shape, bright core, crisp pixel clusters" },
    StyleSpec { id: "building", name: "Building", blurb: "House, tower, shop, dungeon gate", subject: "pixel art game building sprite", extra: "clean architectural silhouette, distinct roof and doorway" },
    StyleSpec { id: "vehicle", name: "Vehicle / mech", blurb: "Spaceship, car, airship, mecha", subject: "pixel art game vehicle sprite", extra: "solid mechanical silhouette, clean paneling" },
    StyleSpec { id: "scene", name: "Scene", blurb: "Landscape / room, keeps the background", subject: "pixel art scene illustration", extra: "wide composition, layered depth, detailed background" },
    StyleSpec { id: "tile", name: "Tile / texture", blurb: "Seamless tileable texture", subject: "seamless tileable pixel art texture", extra: "edges match on all sides, flat lighting, top-down view" },
    StyleSpec { id: "ui", name: "UI element", blurb: "Frame, button, bar, cursor", subject: "pixel art game UI element", extra: "centred, clean edges, distinct border" },
];

pub const VIEWS: &[(&str, &str)] = &[
    ("side", "side view"),
    ("front", "front view"),
    ("three_quarter", "three-quarter view"),
    ("top", "top-down view"),
    ("back", "back view"),
    ("iso", "isometric view"),
];

pub const FACINGS: &[(&str, &str, &str)] = &[
    ("auto", "Auto", ""),
    ("right", "Facing right", "facing right"),
    ("left", "Facing left", "facing left"),
    ("front", "Facing viewer", "facing forward"),
];

pub const ERAS: &[(&str, &str, &str)] = &[
    ("16bit", "16-bit SNES/GBA", "16-bit SNES pixel art style, rich colour ramps"),
    ("8bit", "8-bit NES", "8-bit retro NES pixel art style, bold minimal shapes"),
    ("32bit", "32-bit Arcade", "32-bit Neo Geo arcade pixel art style, detailed shading"),
    ("gb", "Game Boy 2-bit", "classic monochrome handheld 4-shade pixel art style"),
    ("1bit", "1-bit Monochrome", "1-bit black and white pixel art, high contrast silhouette"),
    ("indie", "Modern Indie", "modern indie pixel art style, clean clusters, expressive silhouette"),
    ("hd2d", "HD-2D", "HD-2D tactical RPG pixel art style, crisp silhouette"),
    ("chibi", "Chibi / SD", "chibi super-deformed pixel art proportions, big head, cute silhouette"),
    ("dark_fantasy", "Dark Fantasy", "gritty dark fantasy pixel art style, muted moody tones"),
    ("scifi", "Sci-Fi / Cyber", "retro-futuristic sci-fi pixel art style, crisp tech details"),
];

pub const SHADINGS: &[(&str, &str, &str)] = &[
    ("auto", "Auto", ""),
    ("flat", "Flat / Unshaded", "flat solid colours, minimal shading"),
    ("cel", "Cel-shaded", "crisp 2-tone cel shading, clean shadow shapes"),
    ("dithered", "Dithered", "classic checkerboard pixel dithering between tones"),
    ("hue_shifted", "Hue-shifted", "hue-shifted pixel art shading, cool shadows and warm highlights"),
    ("high_contrast", "High contrast", "strong high-contrast shading, deep shadows"),
];

pub const LIGHTINGS: &[(&str, &str, &str)] = &[
    ("auto", "Auto", ""),
    ("top_left", "Top-left (classic)", "top-left directional lighting"),
    ("front", "Front / Flat", "even front lighting"),
    ("rim", "Rim lit", "crisp rim lighting along the silhouette edge"),
    ("dramatic", "Dramatic", "dramatic chiaroscuro lighting"),
    ("emissive", "Glowing / Emissive", "glowing magical emissive highlights"),
    ("even", "Even / Diffuse", "soft even ambient lighting, no harsh cast shadows"),
];

pub const MOTION_PRESETS: &[(&str, &str, &str, u32, u32)] = &[
    ("walk", "Walk", "walking cycle, smooth loop", 6, 10),
    ("idle", "Idle", "subtle breathing idle stance, gentle bob, smooth loop", 4, 6),
    ("run", "Run", "fast running sprint cycle, leaning forward, smooth loop", 6, 12),
    ("jump", "Jump", "jump sequence: crouch anticipation, leap up, midair, landing", 6, 10),
    ("slash", "Slash", "melee weapon slash: wind up, wide swing arc, follow through, recover", 6, 12),
    ("cast", "Cast", "spell casting: raise arms, gather glowing energy, release burst", 6, 10),
    ("hurt", "Hurt", "hit reaction recoil, stagger back, recover stance", 4, 10),
    ("death", "Death", "defeat collapse, fall to the ground, fade", 6, 8),
    ("fly", "Fly / Hover", "wing flap or hovering bob in place, smooth loop", 6, 10),
    ("spin", "Spin", "360-degree spinning rotation loop", 8, 12),
];

pub const NEGATIVE_PRESETS: &[(&str, &str, &str)] = &[
    ("none", "None (Turbo fast)", ""),
    ("pixel_clean", "Clean Pixel Art", "blurry, anti-aliased, smooth gradient, 3d render, photograph, noisy, watermark, text, frame, border"),
    ("sprite_isolated", "Isolated Sprite", "blurry, anti-aliased, 3d render, scenery, ground, floor, cast shadow, background objects, watermark, text, frame, border"),
    ("tile_clean", "Clean Tile Texture", "vignette, border, frame, single centered object, character, perspective, uneven lighting, text, watermark"),
];

pub const TRANSPARENT_BACKDROP: &str = "isolated on a plain flat solid white background, the background is empty white #FFFFFF edge to edge, no scenery, no frame, no border, no ground, no shadow";

fn lookup_triple<'a>(table: &'a [(&str, &str, &str)], id: &str) -> &'a str {
    table
        .iter()
        .find(|(k, _, _)| *k == id)
        .map(|(_, _, p)| *p)
        .unwrap_or("")
}

fn era_clause(era: &str) -> &'static str {
    ERAS.iter()
        .find(|(k, _, _)| *k == era)
        .map(|(_, _, p)| *p)
        .unwrap_or(ERAS[0].2)
}

fn style_spec(style: &str) -> &'static StyleSpec {
    STYLES.iter().find(|s| s.id == style).unwrap_or(&STYLES[0])
}

fn view_clause(view: &str, facing: &str, style: &str) -> String {
    let v = VIEWS.iter().find(|(k, _)| *k == view).map(|(_, n)| *n).unwrap_or("");
    if style == "scene" || style == "tile" {
        return v.to_string();
    }
    let v_or_side = if v.is_empty() { "side view" } else { v };
    let mut f = lookup_triple(FACINGS, facing);
    if f.is_empty() && view == "side" {
        f = "facing right";
    }
    if f.is_empty() {
        v_or_side.to_string()
    } else {
        format!("{v_or_side}, {f}")
    }
}

fn pixel_rules(colors: u32) -> String {
    format!(
        "pixel art, crisp square pixels of one size, hard edges, no anti-aliasing, no gradients, no blur, flat colours, limited palette of about {} colours, clean readable silhouette, centred with a small margin",
        colors.max(2)
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_sprite_prompt(
    subject: &str,
    style: &str,
    view: &str,
    colors: u32,
    size: u32,
    extra: &str,
    backdrop: &str,
    era: &str,
    shading: &str,
    lighting: &str,
    facing: &str,
    height: Option<u32>,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let st = style_spec(style);
    let h = height.unwrap_or(size);
    let sh = lookup_triple(SHADINGS, shading);
    let lt = lookup_triple(LIGHTINGS, lighting);
    let bd = if backdrop == "scene" {
        "detailed pixel art background"
    } else {
        TRANSPARENT_BACKDROP
    };
    let mut parts: Vec<String> = vec![
        "Pixel art style.".into(),
        format!("{}, {}", subject.trim().trim_end_matches('.'), st.subject),
        era_clause(era).into(),
        view_clause(view, facing, style),
        st.extra.into(),
        sh.into(),
        lt.into(),
        pixel_rules(colors),
        format!("designed for a {size}x{h} sprite, bold shapes that read at small size"),
        bd.into(),
        "no text, no watermark, no signature".into(),
    ];
    if !extra.trim().is_empty() {
        parts.insert(1, extra.trim().to_string());
    }
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

#[allow(clippy::too_many_arguments)]
pub fn build_sheet_prompt(
    subject: &str,
    motion: &str,
    frames: u32,
    style: &str,
    view: &str,
    colors: u32,
    size: u32,
    era: &str,
    shading: &str,
    facing: &str,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let st = style_spec(style);
    let sh = lookup_triple(SHADINGS, shading);
    let parts = [
        "Pixel art style.".to_string(),
        format!("pixel art sprite sheet of {}, {}", subject.trim().trim_end_matches('.'), st.subject),
        era_clause(era).to_string(),
        format!(
            "single horizontal row only, never two rows, {frames} completely separated full-body poses side by side with wide empty white space between each pose, generous empty white margin on the left and right edges, no character cut off or touching any edge, same character in every frame showing {} as a smooth loop",
            motion.trim().trim_end_matches('.')
        ),
        view_clause(view, facing, style),
        "full body, identical palette and size across all frames, feet on the same ground line".to_string(),
        sh.to_string(),
        pixel_rules(colors),
        format!("each frame about {size}x{size} pixels"),
        TRANSPARENT_BACKDROP.to_string(),
        "no text, no numbers, no grid lines, no borders, no watermark".to_string(),
    ];
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileRole {
    FlatGround,
    PathTransition,
    ScatterProp,
    RaisedTerrain,
}

impl TileRole {
    #[allow(dead_code)]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "path" | "path_transition" | "pathtransition" => Self::PathTransition,
            "prop" | "scatter" | "scatter_prop" | "scatterprop" => Self::ScatterProp,
            "raised" | "raised_terrain" | "raised_ledge" | "ledge" | "wall" => Self::RaisedTerrain,
            _ => Self::FlatGround,
        }
    }
}

pub fn build_tile_prompt(
    subject: &str,
    colors: u32,
    size: u32,
    extra: &str,
    era: &str,
    lighting: &str,
    custom_prompt: &str,
) -> String {
    build_tile_role_prompt(
        subject,
        TileRole::FlatGround,
        colors,
        size,
        extra,
        era,
        lighting,
        custom_prompt,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_tile_role_prompt(
    subject: &str,
    role: TileRole,
    colors: u32,
    _size: u32,
    extra: &str,
    era: &str,
    lighting: &str,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let lt = lookup_triple(LIGHTINGS, if lighting.is_empty() { "even" } else { lighting });
    let clean_subj = subject.trim().trim_end_matches('.');
    let (lead, detail, avoid) = match role {
        TileRole::FlatGround => (
            format!("close-up top-down flat ground game terrain texture of {clean_subj}"),
            "seamless repeating flat ground surface filling the entire frame edge to edge, even top-down overhead view, subtle natural surface variation",
            "no raised edges, no ledges, no walls, no cliff faces, no drop shadows, no borders, no frames, no vignette, no grid lines, no tile grid, no centered object, no character, no text, no watermark",
        ),
        TileRole::PathTransition => (
            format!("close-up top-down walkable path and terrain surface texture of {clean_subj}"),
            "seamless repeating top-down ground path texture designed to blend smoothly with adjacent terrain, flat overhead lighting, edge to edge",
            "no raised walls, no steep cliffs, no borders, no frames, no vignette, no grid lines, no text, no watermark",
        ),
        TileRole::ScatterProp => (
            format!("top-down RPG environment scatter props: {clean_subj}"),
            "multiple small distinct top-down ground props arranged in a clean non-overlapping grid with generous empty white space between each prop, crisp silhouettes",
            TRANSPARENT_BACKDROP,
        ),
        TileRole::RaisedTerrain => (
            format!("close-up top-down game terrain texture of {clean_subj}"),
            "chunky hand-drawn pixel art surface details with clear shapes and rich colour contrast, filling the entire frame edge to edge, flat overhead lighting",
            "no grid lines, no tile grid, no object, no character, no text, no border, no frame, no vignette, no watermark, no signature",
        ),
    };
    let mut parts = vec![
        "Pixel art style.".to_string(),
        lead,
        era_clause(era).to_string(),
        detail.to_string(),
        lt.to_string(),
        format!(
            "crisp square pixels, hard edges, no anti-aliasing, no blur, limited palette of about {} colours",
            colors.max(2)
        ),
        avoid.to_string(),
    ];
    if !extra.trim().is_empty() {
        parts.insert(2, extra.trim().to_string());
    }
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

#[allow(clippy::too_many_arguments)]
pub fn build_turnaround_prompt(
    subject: &str,
    directions: u32,
    style: &str,
    colors: u32,
    size: u32,
    era: &str,
    shading: &str,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let st = style_spec(style);
    let sh = lookup_triple(SHADINGS, shading);
    let dir_clause = if directions >= 8 {
        "8 completely separated full-body turnaround views in a single horizontal row (front, front-right, right side, back-right, back, back-left, left side, front-left)"
    } else {
        "4 completely separated full-body turnaround views in a single horizontal row (front view, right side view, back view, left side view)"
    };
    let parts = [
        "Pixel art style.".to_string(),
        format!("pixel art character turnaround reference sheet of {}, {}", subject.trim().trim_end_matches('.'), st.subject),
        era_clause(era).to_string(),
        format!(
            "{dir_clause}, never two rows, wide empty white space between each pose, generous empty white margin on the left and right edges, consistent character proportions, identical outfit and palette across every direction, feet on the same ground line"
        ),
        sh.to_string(),
        pixel_rules(colors),
        format!("each frame about {size}x{size} pixels"),
        TRANSPARENT_BACKDROP.to_string(),
        "no text, no labels, no numbers, no grid lines, no borders, no watermark".to_string(),
    ];
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

pub fn build_video_prompt(
    subject: &str,
    motion: &str,
    colors: u32,
    era: &str,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let trimmed = motion.trim().trim_end_matches('.');
    let action = if trimmed.is_empty() { "walking" } else { trimmed };
    let subj = strip_backdrop(subject);
    [
        "Pixel art style.",
        &format!("a pixel art game character: {subj}, {action}"),
        era_clause(era),
        "side view, full body, centred in frame, the character stays the same size",
        "smooth loopable motion, no camera movement, static camera",
        "crisp square pixels, hard edges, flat colours, no gradients, no blur",
        &format!("limited palette of about {} colours", colors.max(2)),
        "in front of a plain flat solid white background, empty white edge to edge, no scenery, no ground, no shadow, no text, no watermark",
    ]
    .join(", ")
}

pub fn build_edit_prompt(
    instruction: &str,
    colors: u32,
    size: u32,
    era: &str,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let inst = instruction.trim().trim_end_matches('.');
    [
        "Pixel art style.",
        inst,
        &format!("clearly redesigned to match: {inst}"),
        "matching the reference sprite's pose and silhouette",
        era_clause(era),
        &pixel_rules(colors),
        &format!("designed for a {size}x{size} sprite"),
        TRANSPARENT_BACKDROP,
        "no text, no watermark, no signature",
    ]
    .join(", ")
}

pub fn strip_backdrop(subject: &str) -> String {
    const BACKDROP_WORDS: &[&str] = &[
        "background", "backdrop", "back drop", "scenery", "watermark",
        "pixel art", "pixelated", "no dither", "sharp pixel", "crisp outline", "cel shading",
    ];
    let normalized = subject.replace(';', ",");
    let mut keep = Vec::new();
    for raw in normalized.split(',') {
        let p = raw.trim_matches(|c: char| c.is_whitespace() || c == '.');
        if p.is_empty() {
            continue;
        }
        let low = p.to_ascii_lowercase();
        if BACKDROP_WORDS.iter().any(|w| low.contains(w)) {
            continue;
        }
        keep.push(p);
    }
    let out = keep.join(", ");
    if out.len() > 8 { out } else { subject.trim().to_string() }
}

pub fn apply_prompt_template(compiled: String, prefix: &str, suffix: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let pre = prefix.trim().trim_end_matches(',');
    let body = compiled.trim();
    let suf = suffix.trim().trim_start_matches(',');
    if !pre.is_empty() {
        parts.push(pre);
    }
    if !body.is_empty() {
        parts.push(body);
    }
    if !suf.is_empty() {
        parts.push(suf);
    }
    parts.join(", ")
}

pub fn styles_json() -> Value {
    Value::Array(
        STYLES
            .iter()
            .map(|s| json!({"id": s.id, "name": s.name, "blurb": s.blurb, "subject": s.subject, "extra": s.extra}))
            .collect(),
    )
}

pub fn views_json() -> Value {
    Value::Array(VIEWS.iter().map(|(id, name)| json!({"id": id, "name": name})).collect())
}

pub fn eras_json() -> Value {
    Value::Array(ERAS.iter().map(|(id, name, p)| json!({"id": id, "name": name, "prompt": p})).collect())
}

pub fn shadings_json() -> Value {
    Value::Array(SHADINGS.iter().map(|(id, name, p)| json!({"id": id, "name": name, "prompt": p})).collect())
}

pub fn lightings_json() -> Value {
    Value::Array(LIGHTINGS.iter().map(|(id, name, p)| json!({"id": id, "name": name, "prompt": p})).collect())
}

pub fn facings_json() -> Value {
    Value::Array(FACINGS.iter().map(|(id, name, p)| json!({"id": id, "name": name, "prompt": p})).collect())
}

pub fn motion_presets_json() -> Value {
    Value::Array(
        MOTION_PRESETS
            .iter()
            .map(|(id, name, motion, frames, fps)| json!({"id": id, "name": name, "motion": motion, "frames": frames, "fps": fps}))
            .collect(),
    )
}

pub fn negative_presets_json() -> Value {
    Value::Array(NEGATIVE_PRESETS.iter().map(|(id, name, p)| json!({"id": id, "name": name, "prompt": p})).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_builders_emit_expected_clauses() {
        let sp = build_sprite_prompt("a blue wizard", "character", "side", 16, 64, "", "transparent", "16bit", "auto", "auto", "auto", None, "");
        assert!(sp.contains("Pixel art style."));
        assert!(sp.contains("64x64 sprite"));
        assert!(sp.contains("#FFFFFF"));

        let sh = build_sheet_prompt("a knight", "walking", 6, "character", "side", 24, 64, "16bit", "auto", "auto", "");
        assert!(sh.contains("single horizontal row only, never two rows, 6 completely separated"));

        let tl = build_tile_prompt("mossy stone", 16, 32, "", "16bit", "even", "");
        assert!(tl.contains("no grid lines, no tile grid"));
    }

    #[test]
    fn prompt_template_and_raw_override() {
        let base = build_sprite_prompt("a slime", "creature", "front", 16, 32, "", "transparent", "16bit", "auto", "auto", "auto", None, "");
        let wrapped = apply_prompt_template(base.clone(), "masterpiece", "sharp edges");
        assert!(wrapped.starts_with("masterpiece, "));
        assert!(wrapped.ends_with(", sharp edges"));
        assert_eq!(apply_prompt_template(base.clone(), "", "  "), base);
        let custom = build_sprite_prompt("a slime", "creature", "front", 16, 32, "", "transparent", "16bit", "auto", "auto", "auto", None, "verbatim raw prompt");
        assert_eq!(custom, "verbatim raw prompt");
    }

    #[test]
    fn turnaround_prompt_4dir_and_8dir() {
        let p4 = build_turnaround_prompt("a knight", 4, "character", 24, 64, "16bit", "auto", "");
        assert!(p4.contains("4 completely separated full-body turnaround views"));
        let p8 = build_turnaround_prompt("a knight", 8, "character", 24, 64, "16bit", "auto", "");
        assert!(p8.contains("8 completely separated full-body turnaround views"));
    }

    #[test]
    fn tile_role_prompts_cover_all_roles() {
        let fg = build_tile_role_prompt("plains grass", TileRole::FlatGround, 16, 32, "", "16bit", "even", "");
        assert!(fg.contains("no raised edges"));
        let pt = build_tile_role_prompt("dirt path", TileRole::PathTransition, 16, 32, "", "16bit", "even", "");
        assert!(pt.contains("walkable path"));
        let sp = build_tile_role_prompt("wildflowers, pebbles", TileRole::ScatterProp, 16, 32, "", "16bit", "even", "");
        assert!(sp.contains("#FFFFFF"));
        let rt = build_tile_role_prompt("stone wall", TileRole::RaisedTerrain, 16, 32, "", "16bit", "even", "");
        assert!(rt.contains("chunky hand-drawn"));
        let ov = build_tile_role_prompt("grass", TileRole::FlatGround, 16, 32, "", "16bit", "even", "verbatim");
        assert_eq!(ov, "verbatim");
    }
}
