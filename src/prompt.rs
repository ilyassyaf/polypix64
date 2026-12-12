use serde_json::{json, Value};

pub struct StyleSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub blurb: &'static str,
    pub subject: &'static str,
    pub extra: &'static str,
}

pub const STYLES: &[StyleSpec] = &[
    StyleSpec { id: "character", name: "Character sprite", blurb: "Full-body game character, transparent", subject: "video game character sprite", extra: "full head-to-toe body completely inside frame with margin above head and below feet, consistent standing scale, readable silhouette, chunky pixels" },
    StyleSpec { id: "creature", name: "Creature", blurb: "Monster / animal sprite for RPGs", subject: "video game creature sprite", extra: "full body completely inside frame with margin on all sides, consistent scale, expressive pose, chunky pixels" },
    StyleSpec { id: "item", name: "Item / icon", blurb: "Inventory icon, single object, centred", subject: "video game inventory item icon", extra: "single object, centred, no background elements" },
    StyleSpec { id: "portrait", name: "Portrait", blurb: "Character bust for dialogue boxes", subject: "pixel art character portrait bust", extra: "head and shoulders, crisp readable details" },
    StyleSpec { id: "prop", name: "Prop / object", blurb: "Chest, barrel, statue, furniture", subject: "video game prop sprite", extra: "single object, centred, clean silhouette" },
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
    ("north", "North (N / Back)", "facing north away from the camera, seen strictly from behind, back of head and shoulders visible, turned 180 degrees away, no face or eyes visible"),
    ("northeast", "North-East (NE)", "facing right and away toward the top-right corner, three-quarter rear view turned right and away from the camera showing the back and right side, face not visible, facing northeast"),
    ("east", "East (E / Right)", "facing right directly toward the right side of the frame, head and torso oriented strictly right, facing east"),
    ("southeast", "South-East (SE)", "facing right and forward toward the bottom-right corner, head and torso turned to the right, looking toward the right, three-quarter front view facing southeast"),
    ("south", "South (S / Front)", "facing straight forward toward the viewer, symmetrical front-facing head and torso looking directly ahead, facing south"),
    ("southwest", "South-West (SW)", "facing left and forward toward the bottom-left corner, head and torso turned to the left, looking toward the left side of the frame, three-quarter front view facing southwest"),
    ("west", "West (W / Left)", "facing left directly toward the left side of the frame, head and torso oriented strictly left, facing west"),
    ("northwest", "North-West (NW)", "facing left and away toward the top-left corner, three-quarter rear view turned left and away from the camera showing the back and left side, face not visible, facing northwest"),
];

pub fn normalize_facing(facing: &str) -> &str {
    match facing.trim().to_ascii_lowercase().as_str() {
        "north" | "n" | "back" => "north",
        "northeast" | "ne" => "northeast",
        "east" | "e" | "right" => "east",
        "southeast" | "se" => "southeast",
        "south" | "s" | "front" => "south",
        "southwest" | "sw" => "southwest",
        "west" | "w" | "left" => "west",
        "northwest" | "nw" => "northwest",
        _ => "auto",
    }
}

fn is_rear_facing(nf: &str) -> bool {
    matches!(nf, "north" | "northeast" | "northwest")
}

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

pub const MOTION_PRESETS: &[(&str, &str, &str, u32, u32, &str)] = &[
    ("walk", "Walk", "continuous walking cycle: right step contact, passing stride, left step contact, passing stride back to start", 6, 10, "bottom_center"),
    ("idle", "Idle", "subtle breathing idle stance: neutral ready pose, slight inhale rise, gentle exhale settle back to start", 4, 6, "bottom_center"),
    ("run", "Run", "continuous sprinting cycle: forward lean drive, airborne stretch, opposite stride drive, smooth loop to start", 6, 12, "bottom_center"),
    ("jump", "Jump", "continuous jump sequence: crouch anticipation, upward launch, midair apex, crouched landing reaction, rise back to ready", 6, 10, "bottom_center"),
    ("slash", "Slash", "continuous melee slash: ready stance, coiled backswing anticipation, forward sword slash action, low lunge follow-through, weight shift reaction, recover to ready stance", 6, 12, "bottom_center"),
    ("cast", "Cast", "continuous spell casting: ready stance, crouched charge anticipation, forward cast thrust action, recoil follow-through, recover to ready stance", 6, 10, "bottom_center"),
    ("hurt", "Hurt", "continuous hit reaction: knockback impact flinch, staggered reaction, bracing follow-through, recover to ready stance", 4, 10, "bottom_center"),
    ("death", "Death", "sequential defeat collapse: hit recoil, buckling knees anticipation, falling mid-collapse, ground impact reaction, settled defeated pose", 6, 8, "bottom_center"),
    ("fly", "Fly / Hover", "continuous hovering flight cycle: neutral hover, wing upstroke anticipation, downstroke lift, apex follow-through, buoyant dip back to start", 6, 10, "center"),
    ("spin", "Spin", "continuous 360-degree rotation loop: evenly stepped turn through front, side, back, opposite side, returning to start", 8, 12, "center"),
];

pub const NEGATIVE_PRESETS: &[(&str, &str, &str)] = &[
    ("none", "None (Turbo fast)", ""),
    ("pixel_clean", "Clean Pixel Art", "blurry, anti-aliased, smooth gradient, 3d render, photograph, noisy, watermark, text, frame, border"),
    ("sprite_isolated", "Isolated Sprite", "blurry, anti-aliased, 3d render, scenery, ground, floor, cast shadow, background objects, watermark, text, frame, border"),
    ("tile_clean", "Clean Tile Texture", "vignette, border, frame, single centered object, character, perspective, uneven lighting, text, watermark"),
];

pub const TRANSPARENT_BACKDROP: &str = "isolated on a plain flat solid white background, the background is empty white #FFFFFF edge to edge, no scenery, no frame, no border, no ground, no shadow";

pub fn chroma_backdrop_clause(backdrop: &str, style: &str) -> String {
    let is_char = matches!(style, "character" | "creature");
    let is_ui = style == "ui";
    let (color_name, hex, spill_word) = if backdrop == "chroma_magenta" {
        ("magenta screen", "#FF00FF", "pink")
    } else {
        ("greenscreen", "#00FF00", "green")
    };
    let gap_note = if is_char {
        " including empty space between legs and arms"
    } else {
        ""
    };
    let target_word = if is_char { "character" } else { "subject" };
    let frame_note = if is_ui {
        "no scenery, no floor, no ground line, no drop shadow"
    } else {
        "no scenery, no frame, no border, no floor, no ground line, no drop shadow"
    };
    format!(
        "isolated on a flat shadowless studio chroma {color_name} {hex} background, completely shadowless, the entire background is flat solid {hex} edge to edge{gap_note}, even neutral studio lighting with no {spill_word} reflection on {target_word}, {frame_note}"
    )
}

pub fn pick_prompt_chroma_backdrop(subject: &str) -> &'static str {
    let low = subject.to_ascii_lowercase();
    const GREEN_WORDS: &[&str] = &[
        "green", "emerald", "forest", "slime", "goblin", "orc", "leaf", "leaves", "plant", "tree",
        "frog", "moss", "jade", "toxic", "poison", "ranger", "elf", "druid", "cactus", "turtle",
        "lizard", "vine", "grass",
    ];
    if has_word(&low, GREEN_WORDS) {
        "chroma_magenta"
    } else {
        "chroma_green"
    }
}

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
    let nf = normalize_facing(facing);
    let f = lookup_triple(FACINGS, nf);
    if matches!(style, "item" | "weapon" | "effect" | "ui") {
        let base = match view {
            "front" => "straight-on orthographic front view, centered presentation",
            "top" => "top-down overhead view",
            "iso" => "true 2:1 isometric projection view",
            "three_quarter" => "three-quarter 45-degree angled view",
            "back" => "rear back view",
            _ => "straight-on side view",
        };
        return if nf == "auto" || f.is_empty() {
            base.to_string()
        } else {
            format!("{base}, {f}")
        };
    }
    match view {
        "back" => match nf {
            "northeast" | "northwest" => format!("strict rear back view from behind, {f}"),
            "auto" | "north" => "strict rear back view from behind, seen completely from behind showing the back of the head, shoulders, cape and back, turned 180 degrees away from the camera, face and eyes completely hidden".to_string(),
            _ => format!("rear back view from behind, {f}"),
        },
        "front" => match nf {
            "auto" | "south" => "strict straight-on front view, symmetrical forward-facing pose looking directly at the camera".to_string(),
            _ if is_rear_facing(nf) => format!("straight-on view, {f}"),
            _ => format!("strict straight-on front view, {f}"),
        },
        "top" => {
            let dir = match nf {
                "north" => "oriented upward (north) showing back of head and shoulders",
                "northeast" => "oriented diagonally top-right (northeast)",
                "east" => "oriented right (east)",
                "southeast" => "oriented diagonally bottom-right (southeast)",
                "south" => "oriented downward (south)",
                "southwest" => "oriented diagonally bottom-left (southwest)",
                "west" => "oriented left (west)",
                "northwest" => "oriented diagonally top-left (northwest)",
                _ => "overhead perspective",
            };
            format!("high-angle 75-degree overhead top-down 2D RPG view, camera high above looking straight down at the crown of the head and top of the shoulders, foreshortened body seen from above, {dir}")
        }
        "iso" => {
            let dir = if f.is_empty() {
                "facing southeast diagonally toward the bottom-right, three-quarter front view turned toward bottom-right"
            } else {
                f
            };
            format!("true 2:1 isometric projection game sprite, elevated 30-degree orthographic camera from above at an isometric diamond angle, {dir}")
        }
        "three_quarter" => {
            let dir = if f.is_empty() {
                "facing southeast diagonally toward the bottom-right"
            } else {
                f
            };
            format!("three-quarter 45-degree angled view, {dir}")
        }
        _ => {
            // "side" or fallback
            let dir = if f.is_empty() {
                "facing east directly to the right, oriented right"
            } else {
                f
            };
            format!("strict 90-degree side profile view, full lateral silhouette, {dir}")
        }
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
    let resolved_backdrop = if backdrop == "chroma_auto" {
        pick_prompt_chroma_backdrop(subject)
    } else {
        backdrop
    };
    let bd = if style == "scene" {
        "detailed full-bleed pixel art background filling the entire frame edge to edge, no border, no frame".to_string()
    } else if style == "tile" {
        "seamless full-bleed repeating texture filling the entire frame edge to edge, no isolated object, no border, no frame, no grid lines".to_string()
    } else {
        match resolved_backdrop {
            "scene" => "detailed pixel art background".to_string(),
            "chroma_green" | "chroma_magenta" => chroma_backdrop_clause(resolved_backdrop, style),
            _ => TRANSPARENT_BACKDROP.to_string(),
        }
    };
    let nf = normalize_facing(facing);
    let rear_reinforce = if style != "scene" && style != "tile" && (view == "back" || is_rear_facing(nf)) {
        "strictly from behind, back turned toward the viewer, no face visible"
    } else {
        ""
    };
    let mut parts: Vec<String> = vec![
        "Pixel art style.".into(),
        format!("{}, {}", subject.trim().trim_end_matches('.'), st.subject),
        view_clause(view, facing, style),
        era_clause(era).into(),
        st.extra.into(),
        sh.into(),
        lt.into(),
        pixel_rules(colors),
        format!("designed for a {size}x{h} sprite, bold shapes that read at small size"),
        rear_reinforce.into(),
        bd.into(),
        "no text, no watermark, no signature".into(),
    ];
    if !extra.trim().is_empty() {
        parts.insert(1, extra.trim().to_string());
    }
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

pub const NEUTRAL_POSE_CLAUSE: &str = "neutral relaxed standing idle pose, arms comfortably at sides, no swinging weapons, no active spell effects, no fireballs, no magic particles, clean uncluttered silhouette ready for animation";
pub const PIXEL_GRID_GUIDE_CLAUSE: &str = "strictly aligned to the reference pixel grid, uniform crisp pixel blocks, no mixels, clean pixel boundaries";

pub fn append_anchor_guides(prompt: &str, neutral_pose: bool, grid_guide: bool) -> String {
    let mut out = prompt.trim().to_string();
    if neutral_pose {
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(NEUTRAL_POSE_CLAUSE);
    }
    if grid_guide {
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(PIXEL_GRID_GUIDE_CLAUSE);
    }
    out
}

pub fn build_layout_sheet_prompt(base_prompt: &str, cols: u32, rows: u32, frames: u32) -> String {
    let replaced = base_prompt
        .replace("single horizontal row only, never two rows", &format!("{cols}x{rows} evenly spaced cell grid matching the canvas layout guide"))
        .replace("reading strictly left to right", "reading left-to-right top-to-bottom across the grid cells");
    if replaced == base_prompt {
        format!(
            "{base_prompt}, {cols}x{rows} evenly spaced cell grid matching the canvas layout guide, {frames} sequential full-body poses reading left-to-right top-to-bottom, centered cleanly inside each cell"
        )
    } else {
        format!("{replaced}, centered cleanly inside each of the {frames} cells")
    }
}

pub fn resolve_anim_anchor(anchor: &str, style: &str, motion: &str) -> &'static str {
    match anchor.trim().to_ascii_lowercase().as_str() {
        "center" | "centered" => "center",
        "bottom_center" | "grounded" | "bottom" => "bottom_center",
        "top_center" | "top" => "top_center",
        _ => {
            if matches!(style, "effect" | "item" | "weapon" | "ui") {
                return "center";
            }
            let m = motion.to_ascii_lowercase();
            let words: Vec<&str> = m
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            const FLOATING_WORDS: &[&str] = &[
                "fly", "flying", "hover", "hovering", "float", "floating",
                "spin", "spinning", "rotate", "rotating", "orb", "orbs",
                "fireball", "ghost", "wing", "wings", "winged", "spell",
                "vfx", "aura", "projectile",
            ];
            // A character casting a spell or channeling an orb stays on the
            // ground (GPU test: cast frames floated ~10 px above the baseline).
            const EFFECT_ONLY: &[&str] = &["orb", "orbs", "fireball", "spell", "aura", "projectile", "vfx"];
            let grounded_actor = matches!(style, "character" | "creature" | "");
            if words
                .iter()
                .any(|w| FLOATING_WORDS.contains(w) && !(grounded_actor && EFFECT_ONLY.contains(w)))
            {
                "center"
            } else {
                "bottom_center"
            }
        }
    }
}

pub fn compute_beat_durations(motion: &str, frames: usize, fps: u32, impact: bool) -> Vec<u32> {
    if frames == 0 {
        return vec![];
    }
    let base_ms = (1000.0 / fps.clamp(1, 60) as f32).round().max(20.0) as u32;
    if !impact || frames < 3 {
        return vec![base_ms; frames];
    }
    let m = motion.to_ascii_lowercase();
    let curve: &[f32] = if ["slash", "attack", "swing", "strike", "punch", "kick", "shoot"]
        .iter()
        .any(|k| m.contains(k))
    {
        &[0.75, 1.40, 0.55, 1.45, 0.75, 0.80]
    } else if ["jump", "leap", "hop", "bounce"].iter().any(|k| m.contains(k)) {
        &[0.95, 1.30, 0.70, 1.25, 1.30, 0.95]
    } else if ["cast", "spell", "magic", "charge", "beam", "burst"]
        .iter()
        .any(|k| m.contains(k))
    {
        &[0.95, 1.30, 0.60, 1.40, 0.90, 1.00]
    } else if ["hurt", "hit", "recoil", "stagger", "damage"]
        .iter()
        .any(|k| m.contains(k))
    {
        &[1.55, 0.65, 0.95, 1.15]
    } else if ["death", "die", "defeat", "collapse", "fall"]
        .iter()
        .any(|k| m.contains(k))
    {
        &[1.25, 0.75, 0.70, 1.15, 1.35, 1.80]
    } else if ["explode", "explosion", "blast", "shatter", "crumble", "destroy"]
        .iter()
        .any(|k| m.contains(k))
    {
        &[1.10, 0.55, 0.55, 0.90, 1.25, 1.65]
    } else {
        return vec![base_ms; frames];
    };

    (0..frames)
        .map(|i| {
            let t = (i as f32 / (frames - 1) as f32) * (curve.len() - 1) as f32;
            let i0 = (t.floor() as usize).min(curve.len() - 1);
            let i1 = (i0 + 1).min(curve.len() - 1);
            let frac = t - i0 as f32;
            let mult = curve[i0] * (1.0 - frac) + curve[i1] * frac;
            ((base_ms as f32 * mult).round() as u32).clamp(35, 2000)
        })
        .collect()
}

/// One-shot moves that should end back on the start frame: Wan's
/// first-last-frame mode keeps the weapon and stance (dodge, cast).
pub fn is_return_move(m_low: &str) -> bool {
    has_word(m_low, &["dodge", "dodging", "evade", "evading", "backstep", "sidestep", "cast", "casting", "spell", "fireball", "conjure"])
        && !has_word(m_low, &["channel", "channeling", "channelling"])
}

fn has_word(haystack: &str, words: &[&str]) -> bool {
    haystack
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .any(|w| words.contains(&w))
}

fn format_beats(beats: &[&str], target_frames: u32) -> String {
    let n = target_frames.max(2) as usize;
    if n == beats.len() {
        return beats
            .iter()
            .enumerate()
            .map(|(i, b)| format!("frame {}: {b}", i + 1))
            .collect::<Vec<_>>()
            .join("; ");
    }
    (0..n)
        .map(|i| {
            let bi = if n == 1 {
                0
            } else {
                ((i as f32 * (beats.len() - 1) as f32) / (n - 1) as f32).round() as usize
            };
            format!("frame {}: {}", i + 1, beats[bi.min(beats.len() - 1)])
        })
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn build_keyframe_sequence(motion: &str, frames: u32, facing: &str, impact: bool) -> String {
    let dir_lbl = match normalize_facing(facing) {
        "west" => "facing left",
        "south" => "facing forward",
        "north" => "facing away (back view)",
        "northeast" => "facing northeast",
        "southeast" => "facing southeast",
        "southwest" => "facing southwest",
        "northwest" => "facing northwest",
        _ => "facing right",
    };
    if !impact {
        return format!(
            "continuous {frames}-frame sequence reading left to right ({dir_lbl}), subtle smooth transitions ending back at frame 1 pose"
        );
    }
    let m = motion.to_ascii_lowercase();
    if has_word(&m, &["slash", "attack", "swing", "strike", "punch", "kick", "sword", "blade"]) {
        if frames <= 4 {
            return format_beats(
                &[
                    "(anticipation) coiled backswing pulling weapon behind shoulder",
                    "(action) explosive forward slash arc",
                    "(follow-through) full forward lunge momentum with weapon extended low",
                    "(recovery) pulling weapon back up to balanced ready stance",
                ],
                frames,
            );
        }
        if frames <= 6 {
            let ready = format!("(ready) balanced combat stance {dir_lbl} holding weapon ready");
            let beats5: Vec<&str> = vec![
                &ready,
                "(anticipation) coiled backswing, torso twisted back, weapon raised behind shoulder",
                "(action) explosive forward lunge slicing weapon in a clean wide arc",
                "(follow-through) full forward momentum overshoot, weapon extended low ahead",
                "(recovery) shifting weight back and returning smoothly to balanced ready stance matching frame 1",
            ];
            let beats6: Vec<&str> = vec![
                &ready,
                "(anticipation) coiled backswing, torso twisted back, weapon raised behind shoulder",
                "(action) explosive forward lunge slicing weapon in a clean wide arc",
                "(follow-through) full forward momentum overshoot, weapon extended low ahead",
                "(reaction) shifting weight back, lifting weapon from low follow-through",
                "(recovery) returning smoothly to balanced ready stance matching frame 1",
            ];
            return format_beats(if frames == 5 { &beats5 } else { &beats6 }, frames);
        }
        let ready = format!("(ready) balanced combat stance {dir_lbl} holding weapon ready");
        let beats8: Vec<&str> = vec![
            &ready,
            "(anticipation) starting backswing, pulling weapon back",
            "(anticipation peak) full coiled backswing behind shoulder",
            "(action) explosive forward slash swing",
            "(action peak) wide extended strike impact",
            "(follow-through) low forward lunge momentum overshoot",
            "(reaction) pulling weight back and raising weapon",
            "(recovery) returning smoothly to balanced ready stance matching frame 1",
        ];
        return format_beats(&beats8, frames);
    }
    if has_word(&m, &["jump", "leap", "hop", "bounce"]) {
        return format_beats(
            &[
                "(ready) balanced standing pose",
                "(anticipation) deep crouch squash preparing to spring",
                "(action) explosive upward launch stretch",
                "(apex) tucked midair peak",
                "(reaction) heavy crouched landing absorbing impact",
                "(recovery) rising smoothly back to standing pose matching frame 1",
            ],
            frames,
        );
    }
    if has_word(&m, &["cast", "spell", "magic", "charge", "beam", "burst"]) {
        return format_beats(
            &[
                "(ready) balanced stance",
                "(anticipation) crouched charge gathering glowing magic",
                "(action) explosive forward thrust unleashing spell burst",
                "(follow-through) recoil extension with fading sparks",
                "(reaction) lowering arms and regaining balance",
                "(recovery) returning smoothly to ready stance matching frame 1",
            ],
            frames,
        );
    }
    if has_word(&m, &["hurt", "hit", "recoil", "stagger", "damage"]) {
        return format_beats(
            &[
                "(action) sudden impact flinch knocked backward",
                "(reaction) deep staggered pose off-balance",
                "(follow-through) bracing footwork catching balance",
                "(recovery) returning smoothly to ready stance",
            ],
            frames,
        );
    }
    if has_word(&m, &["death", "die", "defeat", "collapse"]) {
        return format_beats(
            &[
                "(action) sudden impact hit recoil",
                "(anticipation) buckling knees losing balance",
                "(fall) collapsing downward mid-fall",
                "(reaction) heavy ground impact bounce",
                "(follow-through) limbs settling on ground",
                "(settled) motionless defeated pose",
            ],
            frames,
        );
    }
    if has_word(&m, &["walk", "walking", "stride"]) {
        return format_beats(
            &[
                "(contact) right foot heel strike forward, left arm forward",
                "(down) weight settling over front leg",
                "(passing) rear leg swinging past center",
                "(contact) left foot heel strike forward, right arm forward",
                "(down) weight settling over left leg",
                "(passing) rear leg swinging smoothly back toward frame 1",
            ],
            frames,
        );
    }
    if has_word(&m, &["run", "running", "sprint", "sprinting"]) {
        return format_beats(
            &[
                "(drive) deep forward lean pushing off right leg",
                "(stretch) airborne mid-stride extension",
                "(switch) tucked leg crossover",
                "(drive) forward lean pushing off left leg",
                "(stretch) airborne opposite extension",
                "(recovery) tucked stride returning smoothly toward frame 1",
            ],
            frames,
        );
    }
    if has_word(&m, &["idle", "breathing", "stance"]) {
        return format_beats(
            &[
                "(ready) neutral balanced stance",
                "(anticipation) subtle inhale chest lift",
                "(reaction) gentle exhale knee dip",
                "(recovery) smooth settle back to frame 1",
            ],
            frames,
        );
    }
    if has_word(&m, &["fly", "flying", "hover", "hovering", "float", "floating"]) {
        return format_beats(
            &[
                "(ready) neutral hovering pose",
                "(anticipation) high wing upstroke",
                "(action) strong wing downstroke lift",
                "(follow-through) high buoyant apex",
                "(reaction) gentle downward dip",
                "(recovery) smooth return to frame 1",
            ],
            frames,
        );
    }
    if has_word(&m, &["spin", "spinning", "rotate", "rotating"]) {
        return format!(
            "continuous {frames}-frame 360-degree rotation ({dir_lbl}) turning evenly step by step and returning cleanly to frame 1"
        );
    }
    let clean_m = motion.trim().trim_end_matches('.');
    format!(
        "frame 1 (ready): starting stance ({dir_lbl}); frame 2 (anticipation): coiled wind-up preparing {clean_m}; middle frame (action): peak execution of {clean_m}; next frame (follow-through): momentum overshoot and reaction; frame {frames} (recovery): returning smoothly to frame 1"
    )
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
    impact: bool,
    anchor: &str,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let st = style_spec(style);
    let sh = lookup_triple(SHADINGS, shading);
    let eff_anchor = resolve_anim_anchor(anchor, style, motion);
    let anchor_clause = if eff_anchor == "center" {
        "consistent scale and centred vertical alignment across all frames, floating cleanly in mid-frame on pure empty white space, no floor line, no ground shadow"
    } else {
        "full body, consistent scale, feet aligned at the same vertical level on pure empty white space, no drawn floor line, no ground shadow"
    };
    let seq = build_keyframe_sequence(motion, frames, facing, impact);
    let parts = [
        "Pixel art style.".to_string(),
        format!("pixel art sprite sheet of {}, {}", subject.trim().trim_end_matches('.'), st.subject),
        era_clause(era).to_string(),
        format!(
            "single horizontal row only, never two rows, {frames} completely separated full-body poses side by side with wide empty white space between each pose, generous empty white margin on the left and right edges, no character cut off or touching any edge"
        ),
        format!(
            "continuous sequential animation reading strictly left to right, strictly identical single character, single weapon, colours, and facing direction in every frame, never add extra weapons or flip direction, follow the 12 principles of animation with continuous pose flow from left to right: {seq}"
        ),
        view_clause(view, facing, style),
        anchor_clause.to_string(),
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

#[allow(dead_code, clippy::too_many_arguments)]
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
    build_turnaround_prompt_ex(
        subject,
        directions,
        style,
        colors,
        size,
        era,
        shading,
        custom_prompt,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_turnaround_prompt_ex(
    subject: &str,
    directions: u32,
    style: &str,
    colors: u32,
    size: u32,
    era: &str,
    shading: &str,
    custom_prompt: &str,
    iso_diagonals: bool,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let st = style_spec(style);
    let sh = lookup_triple(SHADINGS, shading);
    let dir_clause = if directions >= 8 {
        "4x2 grid sprite sheet layout (4 columns, 2 rows), 8 completely separated full-body views of the exact same character evenly spaced in cells, NO grid lines or boxes: top row left-to-right shows (1) front south facing camera, (2) 3/4 front-right south-east, (3) right side profile east, (4) 3/4 back-right north-east seen from behind; bottom row left-to-right shows (5) pure rear back view north facing away from camera showing ONLY the back of the head, hood, cape, and back armor with NO face or eyes visible, (6) 3/4 back-left north-west seen from behind with NO face visible, (7) left side profile west, (8) 3/4 front-left south-west"
    } else if iso_diagonals {
        "true 2:1 isometric orthographic projection, 2x2 grid sprite sheet layout (2 columns, 2 rows), 4 completely separated full-body isometric diagonal views evenly spaced in cells, NO grid lines or boxes: top-left shows south-east 3/4 front-right facing camera, top-right shows south-west 3/4 front-left facing camera, bottom-left shows north-west 3/4 back-left seen from behind facing away showing ONLY the back of the head/hood/cape with NO face or eyes visible, bottom-right shows north-east 3/4 back-right seen from behind facing away with NO face or eyes visible"
    } else {
        "orthographic 2x2 grid sprite sheet layout (2 columns, 2 rows), 4 completely separated full-body turnaround views evenly spaced in cells, NO grid lines or boxes: top-left shows front view facing camera, top-right shows right side profile, bottom-left shows pure rear back view seen from behind facing away showing ONLY the back of the head/hood/cape with NO face or eyes visible, bottom-right shows left side profile"
    };
    let parts = [
        "Pixel art style.".to_string(),
        format!("2D pixel art character turnaround sprite sheet of {}, {}", subject.trim().trim_end_matches('.'), st.subject),
        era_clause(era).to_string(),
        format!(
            "{dir_clause}, consistent character height and proportions in every cell, identical outfit, colors, and asymmetric equipment kept on the same anatomical left/right hand across every rotation, centered inside each grid cell"
        ),
        sh.to_string(),
        pixel_rules(colors),
        format!("each character about {size}x{size} pixels"),
        "isolated on a solid bright magenta (#FF00FF) chroma-key background, flat uniform magenta backdrop".to_string(),
        "no text, no labels, no numbers, no grid lines, no divider lines, no boxes, no borders, no watermark".to_string(),
    ];
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

#[allow(clippy::too_many_arguments)]
pub fn build_grid_directional_video_prompt(
    subject: &str,
    motion: &str,
    cols: u32,
    _rows: u32,
    iso_diagonals: bool,
    era: &str,
    style: &str,
    impact: bool,
    anchor: &str,
    non_humanoid: bool,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let subj = strip_backdrop(subject);
    let trimmed = motion.trim().trim_end_matches('.');
    let eff_anchor = resolve_anim_anchor(anchor, style, motion);
    let layout = if cols >= 4 {
        "fixed 4x2 sprite sheet grid of 8 directional views"
    } else if iso_diagonals {
        "fixed 2x2 isometric sprite sheet grid of 4 diagonal views (SE, SW, NW back, NE back)"
    } else {
        "fixed 2x2 sprite sheet grid of 4 directional views (front, right, back, left)"
    };
    let mut parts = vec![
        "Pixel art style.".to_string(),
        format!("{layout} of {subj}"),
        era_clause(era).to_string(),
        format!("every character performs {trimmed} simultaneously in place inside its own grid cell"),
        "locked static camera, characters never cross cell boundaries, preserve every character's exact facing direction across all frames (rear/back views stay facing away with no face visible)".to_string(),
        "identical outfit, palette, and asymmetric weapons kept consistent per cell".to_string(),
    ];
    let (nh_pos, _) = non_humanoid_clause(non_humanoid, style);
    if !nh_pos.is_empty() {
        parts.push(nh_pos.to_string());
    }
    if impact {
        parts.push("clear expressive silhouettes with crisp readable poses".to_string());
    }
    if eff_anchor == "center" {
        parts.push("each sprite centered in its cell".to_string());
    } else {
        parts.push("feet planted cleanly near the bottom of each cell".to_string());
    }
    parts.push("solid uniform bright chroma key background, no grid lines, quantized stepped sprite animation cadence, crisp square pixels, zero motion blur".to_string());
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

pub fn build_turntable_video_prompt(
    subject: &str,
    style: &str,
    era: &str,
    iso_diagonals: bool,
    non_humanoid: bool,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let subj = strip_backdrop(subject);
    let is_obj = matches!(style, "building" | "vehicle" | "prop" | "item" | "weapon" | "effect");
    let subject_kind = match style {
        "building" => "miniature 3D building diorama model",
        "vehicle" => "miniature 3D vehicle / mech model",
        "prop" => "miniature 3D tabletop prop model",
        "item" => "miniature 3D RPG item / equipment model",
        "weapon" => "miniature 3D weapon / gear model",
        "creature" => "creature / monster",
        "effect" => "miniature 3D crystal / effect model",
        _ => "character",
    };
    let back_detail = match style {
        "building" => "showing the front facade, right side wall, complete rear back wall and roof overhang at the midpoint, and left side wall",
        "vehicle" => "showing the front, right flank, full rear exhaust/back at the midpoint, and left flank",
        "prop" | "item" | "weapon" | "effect" => "showing the front, right side, complete rear back side at the midpoint, and left side",
        _ => "showing the front, right profile, full rear back view of the back/cloak/head at the midpoint with no face visible, and left profile",
    };
    let spin_clause = if is_obj {
        format!(
            "camera locked stationary, rapid fast 360-degree clockwise full circular spin on a high-speed rotating turntable completing a full 360-degree revolution rapidly in 2 seconds around its vertical axis, {back_detail}, finishing back at the starting angle"
        )
    } else {
        format!(
            "camera locked stationary, subject holds a steady neutral pose while smoothly rotating one full 360-degree turn in a single continuous direction around its vertical axis, {back_detail}, finishing back at the starting angle"
        )
    };
    let mut parts = vec![
        "Pixel art style.".to_string(),
        format!("continuous 360-degree clockwise {subject_kind} turntable rotation in place of {subj}"),
        era_clause(era).to_string(),
        spin_clause,
        "consistent silhouette, proportions, palette, and asymmetric details kept on the same anatomical side throughout the entire 360-degree rotation".to_string(),
    ];
    if iso_diagonals {
        parts.push("true 2:1 orthographic isometric elevated camera angle maintained throughout the entire 360-degree turntable spin".to_string());
    }
    let (nh_pos, _) = non_humanoid_clause(non_humanoid, style);
    if !nh_pos.is_empty() {
        parts.push(nh_pos.to_string());
    }
    parts.push("solid flat uniform bright chroma-key background, crisp square pixels, zero motion blur".to_string());
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

/// Step-by-step action text for character video prompts, or `None` to use
/// the older wording (fly, spin, shoot, death, explode, generic).
pub fn character_motion_steps(m_low: &str, view: &str) -> Option<String> {
    let side = view == "side";
    let toward = if side { "toward the right" } else { "forward" };
    let away = if side { "to the left" } else { "backward" };
    let w = |ws: &[&str]| has_word(m_low, ws);
    let steps = if w(&["walk", "walking", "stride", "striding"]) {
        "walks in place with a steady stride: one leg steps forward while the other pushes back, then the legs pass each other and the other leg steps forward, arms swinging opposite to the legs, body bobbing slightly, returning to the starting pose. Same outfit throughout. Seamless loop.".to_string()
    } else if w(&["run", "running", "sprint", "sprinting", "dash"]) {
        "runs fast in place like on a treadmill: body leaning well forward, one knee driven high in front while the other leg kicks far back behind, both feet off the ground between strides, arms pumping hard; the legs switch quickly and the stride repeats. Same outfit throughout. Seamless loop.".to_string()
    } else if w(&["idle", "breathing", "breathe", "stance"]) && !w(&["attack", "slash", "cast", "jump"]) {
        "stands in a relaxed ready stance, breathing gently: the chest rises and falls slowly, a slight sway of the head and weapon, feet planted in place. Same outfit throughout. Seamless loop.".to_string()
    } else if w(&["channel", "channeling", "channelling", "concentrate", "concentrating", "meditate", "meditating"]) {
        // GPU test: "both hands ... orb" lit the whole armour orange; this
        // keeps the outfit's colours and a small orb.
        "stands with feet planted and channels magic: a small glowing orb floats in front of the chest and pulses brighter and dimmer while hair and clothes stir in a magic wind. Lighting and colours of the outfit stay unchanged. Same outfit throughout. Seamless loop.".to_string()
    } else if w(&["cast", "casting", "spell", "magic", "fireball", "conjure"]) {
        format!("performs one spell cast with an empty open hand: first they hold any weapon down at their side and raise their free hand to the chest, a small flame of magic gathering in the palm; then they thrust that open palm forward {toward} and a bright glowing ball of magic bursts out of the palm and flies away {toward}; finally they lower the hand back to a ready stance. The weapon is never swung or thrust. Both feet stay planted, same outfit throughout.")
    } else if w(&["jump", "jumping", "leap", "leaping", "hop"]) {
        "performs one jump in place: first they bend their knees into a deep crouch; then they spring straight up off the ground, knees tucked at the top of the jump; then they fall back down and land on both feet, knees bending to absorb the landing; finally they stand back up in the starting stance. Same outfit throughout.".to_string()
    } else if w(&["land", "landing", "lands"]) {
        "lands from a high jump: first they are just above the ground with legs bent and arms raised for balance; then their feet hit the ground and they drop into a deep crouch absorbing the impact, a small puff of dust at the feet; finally they straighten back up to the starting stance. Same outfit throughout.".to_string()
    } else if w(&["dodge", "dodging", "evade", "evading", "backstep", "sidestep"]) {
        // GPU tests: the first wording made the knight swing and lunge,
        // "held upright ... never swung" still swung it overhead, and "hop"
        // or "slide back" made the elf lift and kick its front leg (round 18,
        // 4 of 6). Ducking back in place keeps both feet down; the packer
        // deepens the dip and the backward lean.
        format!("performs one quick duck-back dodge in place: they bend both knees into a low crouch while leaning the upper body and head far back {away}, as if dodging a blow aimed at the face; both feet stay flat on the ground and never step, lift or kick; the sword stays lowered at their side with the tip pointing at the ground; they hold the lean for a moment; then they straighten back up into the starting stance. Still facing right the whole time, same outfit throughout.")
    } else if w(&["crouch", "crouching", "duck", "ducking", "kneel", "kneeling"]) {
        "crouches down: first they drop into a deep low crouch, knees fully bent and thighs level with the ground, back hunched and head ducked so the whole body is only about half its standing height, weapon held close to the body; they hold the deep crouch for a moment; finally they rise back up to the starting stance. Same outfit throughout.".to_string()
    } else if w(&["hurt", "hit", "recoil", "stagger", "damage", "damaged"]) {
        "reacts to a hit: first their body jolts backward, head snapping back and arms flung out; then they stagger half a step back, off balance; finally they recover to a ready stance. Same outfit throughout.".to_string()
    } else if w(&["slash", "sword", "blade", "swing", "strike", "cleave", "melee"])
        || (w(&["attack", "attacking"]) && !w(&["bow", "arrow", "shoot", "shoots", "fire", "fires", "gun", "punch", "kick", "spell", "magic"]))
    {
        // Windup "above the head": "behind the head" hid a short sword
        // behind the body for a few frames (elf ranger test).
        format!("performs one fast horizontal sword slash: first they raise the sword high above their head, the whole blade clearly visible above them and angled back, body coiled; then they swing it forward in a fast wide level arc at chest height with the sword arm fully extended {toward}; then the blade follows through down low in front of them, pointing at the ground ahead; finally they raise the sword back to a ready guard stance in front of the chest. Both feet stay planted, single sword, same outfit and armor throughout.")
    } else {
        return None;
    };
    Some(steps)
}

/// Video prompt for a clip that starts or ends on a posed still (see
/// `poses::pose_still`). Crouch: Wan goes from the standing anchor down into
/// the posed end frame and holds it (the packer plays it back up). Run: the
/// clip starts and ends on the mid-stride pose, so only the stride is asked.
pub fn pose_video_prompt(subject: &str, motion: &str, view: &str, pose: &str) -> Option<String> {
    let steps = match pose.trim().to_ascii_lowercase().as_str() {
        "crouch" => "lowers smoothly from the standing stance into a deep low crouch, knees fully bent and thighs level with the ground, back bent forward and head low, then holds the crouch. Same outfit throughout.".to_string(),
        "run" => character_motion_steps("run", view)?,
        _ => return None,
    };
    let _ = motion;
    let subj = strip_backdrop(subject);
    let view_lbl = VIEWS.iter().find(|(k, _)| *k == view).map(|(_, n)| *n).filter(|s| !s.is_empty()).unwrap_or("side view");
    let facing = if view == "side" { format!("{view_lbl} facing right") } else { view_lbl.to_string() };
    Some(format!(
        "2D pixel art sprite animation of {subj}, {facing}. The character {steps} Fixed camera, no zoom, full body, plain solid pure white #FFFFFF background"
    ))
}

pub fn build_video_prompt(
    subject: &str,
    motion: &str,
    colors: u32,
    era: &str,
    impact: bool,
    anchor: &str,
    custom_prompt: &str,
) -> String {
    build_video_prompt_ex(subject, motion, colors, era, "character", "side", impact, anchor, custom_prompt)
}

#[allow(clippy::too_many_arguments)]
pub fn build_video_prompt_ex(
    subject: &str,
    motion: &str,
    _colors: u32,
    era: &str,
    style: &str,
    view: &str,
    impact: bool,
    anchor: &str,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let trimmed = motion.trim().trim_end_matches('.');
    let m_low = trimmed.to_ascii_lowercase();
    let subj = strip_backdrop(subject);
    let eff_anchor = resolve_anim_anchor(anchor, style, motion);
    let view_lbl = VIEWS
        .iter()
        .find(|(k, _)| *k == view)
        .map(|(_, n)| *n)
        .filter(|s| !s.is_empty())
        .unwrap_or("side view");
    let is_non_char = matches!(style, "building" | "prop" | "vehicle" | "effect" | "item" | "ui");
    let noun = match style {
        "building" => "structure",
        "vehicle" => "vehicle",
        "prop" => "object",
        "creature" => "creature",
        "effect" => "visual effect",
        _ => "character",
    };
    let subj_prefix = if is_non_char {
        format!("subject: {subj}")
    } else {
        format!("character: {subj}")
    };
    let base_align = if is_non_char {
        "base aligned at the same vertical level"
    } else {
        "feet aligned at the same vertical level"
    };
    let framing = if eff_anchor == "center" {
        format!("{view_lbl}, full body, floating centred in frame, consistent scale, no floor line, no ground shadow")
    } else {
        format!("{view_lbl}, full body, centred in frame, {base_align}, consistent scale, no floor line, no ground shadow")
    };

    if !is_non_char {
        if let Some(steps) = character_motion_steps(&m_low, view) {
            // Short "timed steps" prompts, tuned on Wan 2.2 I2V (RTX 4060
            // tests on Krea anchors): the action leads and the long style
            // tail is dropped. The old long prompt buried the steps and the
            // slash chopped once and stalled.
            let facing = if view == "side" { format!("{view_lbl} facing right") } else { view_lbl.to_string() };
            return format!(
                "2D pixel art sprite animation of {subj}, {facing}. The {noun} {steps} Fixed camera, no zoom, full body, plain solid pure white #FFFFFF background"
            );
        }
    }

    let temporal_action = if has_word(&m_low, &["explode", "explosion", "blast", "destroy", "crumble", "shatter"]) {
        format!(
            "A 2D pixel art {noun} exploding dramatically in {view_lbl}: first brief crack and bright flash at the core, then an explosive fiery orange-yellow blast and billowing smoke cloud with flying pixel debris outward, then smoke clearing into smoldering rubble. Intact perspective, no camera pan or zoom"
        )
    } else if has_word(&m_low, &["walk", "walking", "stride"]) {
        format!(
            "A 2D pixel art {noun} performing a single smooth {view_lbl} two-step walking cycle in place at a steady unhurried pace, left leg and right leg alternating cleanly from contact stride through passing pose to opposite stride and smoothly back to the exact starting pose, upright torso, weapon held steadily, seamless loop"
        )
    } else if has_word(&m_low, &["run", "running", "sprint", "sprinting"]) {
        format!(
            "A 2D pixel art {noun} performing a single smooth {view_lbl} two-step running cycle in place, leaning slightly forward with pumping arms and striding legs returning smoothly to the starting pose, intact proportions, seamless loop"
        )
    } else if has_word(&m_low, &["idle", "breathing", "stance"]) {
        format!(
            "A 2D pixel art {noun} in a subtle breathing idle stance in {view_lbl}, gentle chest rise and slight weapon sway, feet planted steadily, seamless loop"
        )
    } else if has_word(&m_low, &["fly", "flying", "hover", "hovering", "float", "floating"]) {
        format!(
            "A 2D pixel art {noun} flying smoothly in place in {view_lbl}, rhythmic full wing beats and gentle buoyant up-and-down bob, intact silhouette and wings throughout, seamless loop"
        )
    } else if has_word(&m_low, &["spin", "spinning", "rotate", "rotating"]) {
        format!(
            "A 2D pixel art {noun} turning smoothly 360 degrees in place in {view_lbl} while staying upright and centered, seamless loop"
        )
    } else if !impact {
        let act = if trimmed.is_empty() { "moving smoothly" } else { trimmed };
        format!("fluid continuous {act} in {view_lbl}, natural posture and smooth loopable motion")
    } else if has_word(&m_low, &["slash", "attack", "swing", "strike", "punch", "kick", "sword", "blade"]) {
        format!(
            "A 2D pixel art {noun} performing a clean sword slash attack in {view_lbl} while standing firmly on the ground. First the character bends their knees slightly and raises the sword high overhead behind their shoulder; then they step forward slightly and swing the sword cleanly downward and across in front of them in a smooth arc; then they lower the sword in follow-through and bring it smoothly back to ready stance. Both feet stay planted on the ground, body stays upright, intact armor and single sword throughout"
        )
    } else if has_word(&m_low, &["shoot", "fire", "laser", "cannon", "beam"]) {
        format!(
            "A 2D pixel art {noun} firing a bright energy shot in {view_lbl}: first brief charge glow at the muzzle, then a crisp bright muzzle flash and energetic recoil kickback, then smooth recovery back to ready aim. Intact silhouette throughout"
        )
    } else if has_word(&m_low, &["jump", "leap", "hop", "bounce"]) {
        format!(
            "A 2D pixel art {noun} performing a clean vertical jump in place in {view_lbl}. First bending knees into a crouch; then leaping straight upward off the ground with knees tucked at the airborne peak; then landing cleanly back on both feet in a brief crouch and standing back upright. Body stays upright and intact throughout"
        )
    } else if has_word(&m_low, &["cast", "spell", "magic", "charge", "burst"]) {
        format!(
            "A 2D pixel art mage casting a spell in {view_lbl} while standing firmly upright. First the mage raises their staff and free hand upward with a small bright glow at the staff tip; then they extend their arm and staff forward releasing a crisp focused spark of magic; then they lower their arm and staff smoothly back to their standing stance. Body stays upright and intact, robes and staff clearly visible throughout"
        )
    } else if has_word(&m_low, &["hurt", "hit", "recoil", "stagger", "damage"]) {
        format!(
            "A 2D pixel art {noun} reacting to a hit in {view_lbl} while staying upright, briefly recoiling backward and bracing before returning to ready stance"
        )
    } else if has_word(&m_low, &["death", "die", "defeat", "collapse"]) {
        format!(
            "A 2D pixel art {noun} defeated in {view_lbl}, knees buckling smoothly as they kneel and fall forward onto the ground"
        )
    } else {
        let act = if trimmed.is_empty() { "performing a dynamic action" } else { trimmed };
        format!("A 2D pixel art {noun} performing {act} smoothly in {view_lbl} while keeping intact proportions and clear readable motion, returning smoothly to ready stance")
    };

    let cam = format!(
        "fixed locked {view_lbl} camera, crisp nearest-neighbor pixel art blocks, quantized stepped sprite animation cadence, zero motion blur, zero anti-aliasing, strictly locked sprite scale and camera framing, plain solid pure white #FFFFFF background, no scenery, no floor line, no ground shadow, no text, no watermark"
    );
    [
        "2D pixel art sprite animation,".to_string(),
        subj_prefix,
        temporal_action,
        era_clause(era).to_string(),
        framing,
        cam,
    ]
    .join(", ")
}

/// Returns `(positive_clause, negative_clause)` to lock non-humanoid anatomy
/// so creatures, animals, vehicles, and props do not morph into bipedal humans.
pub fn non_humanoid_clause(non_humanoid: bool, _style: &str) -> (&'static str, &'static str) {
    if non_humanoid {
        (
            "preserve exact non-humanoid anatomy and body structure, natural creature or object silhouette, no bipedal human posture",
            "human body, human legs, human arms, humanoid anatomy, standing upright like a human",
        )
    } else {
        ("", "")
    }
}

/// Builds a directional video prompt for a specific compass direction (`south`, `east`, `north`, `west`, etc.)
/// without East/West mirroring so weapon and accessory handedness stay accurate.
#[allow(clippy::too_many_arguments)]
pub fn build_directional_video_prompt(
    subject: &str,
    motion: &str,
    dir_label: &str,
    colors: u32,
    era: &str,
    style: &str,
    impact: bool,
    anchor: &str,
    non_humanoid: bool,
    custom_prompt: &str,
) -> String {
    if !custom_prompt.trim().is_empty() {
        return custom_prompt.trim().to_string();
    }
    let (view, dir_clause) = match dir_label {
        "south" | "front" => ("front", "facing straight forward toward the viewer (south)"),
        "north" | "back" => ("back", "strict rear back view facing away from the viewer (north), no face visible"),
        "east" | "right" => ("side", "strict side profile facing right (east), preserve exact weapon and accessory handedness without horizontal mirroring"),
        "west" | "left" => ("side", "strict side profile facing left (west), preserve exact weapon and accessory handedness without horizontal mirroring"),
        "south_east" => ("three_quarter", "3/4 front-right view facing southeast, preserve exact weapon and accessory handedness"),
        "south_west" => ("three_quarter", "3/4 front-left view facing southwest, preserve exact weapon and accessory handedness"),
        "north_east" => ("three_quarter", "3/4 rear-right view facing northeast, preserve exact weapon and accessory handedness"),
        "north_west" => ("three_quarter", "3/4 rear-left view facing northwest, preserve exact weapon and accessory handedness"),
        _ => ("side", "preserve exact facing direction and weapon handedness without horizontal mirroring"),
    };
    let mut base = build_video_prompt_ex(subject, motion, colors, era, style, view, impact, anchor, "");
    base.push_str(", ");
    base.push_str(dir_clause);
    let (nh_pos, _) = non_humanoid_clause(non_humanoid, style);
    if !nh_pos.is_empty() {
        base.push_str(", ");
        base.push_str(nh_pos);
    }
    base
}

/// Deterministically expands a short motion cue into detailed biomechanics,
/// secondary follow-through, stepped sprite timing, and loop return phrasing.
pub fn expand_motion_description(
    subject: &str,
    motion: &str,
    style: &str,
    view: &str,
    loop_anim: bool,
) -> String {
    let trimmed = motion.trim().trim_end_matches('.');
    let m_low = trimmed.to_ascii_lowercase();
    let is_destroy = has_word(
        &m_low,
        &[
            "death", "die", "defeat", "collapse", "explode", "explosion", "blast",
            "destroy", "crumble", "shatter",
        ],
    );
    let is_non_char = matches!(style, "building" | "prop" | "vehicle" | "effect" | "item" | "ui");
    let view_lbl = VIEWS
        .iter()
        .find(|(k, _)| *k == view)
        .map(|(_, n)| *n)
        .filter(|s| !s.is_empty())
        .unwrap_or("side view");

    let secondary = if is_non_char {
        "with subtle surface detail recoil, crisp silhouette readability, and locked pivot alignment"
    } else {
        "with subtle secondary follow-through on cloak, hair, or gear and crisp silhouette readability"
    };

    if trimmed.len() > 140 && trimmed.contains(',') {
        let mut out = trimmed.to_string();
        if !m_low.contains("secondary") && !m_low.contains("follow-through") {
            out.push_str(", ");
            out.push_str(secondary);
        }
        if !m_low.contains("stepped") && !m_low.contains("sprite") {
            out.push_str(", quantized stepped 2D sprite timing");
        }
        if loop_anim && !is_destroy && !m_low.contains("loop") && !m_low.contains("return") {
            out.push_str(", returning cleanly to the exact starting pose for a seamless loop");
        }
        return out;
    }

    let subj_hint = strip_backdrop(subject);
    let has_subj = !subj_hint.is_empty() && trimmed.len() < 48;
    let body = if is_destroy && has_word(&m_low, &["explode", "explosion", "blast", "destroy", "crumble", "shatter"]) {
        format!(
            "anticipation crack and bright core flash in {view_lbl}, explosive outward burst with flying pixel debris and billowing smoke, then settling into smoldering rubble, quantized stepped 2D sprite timing, no loop"
        )
    } else if is_destroy {
        format!(
            "sudden impact flinch and weight collapse in {view_lbl}, knees buckling downward into a crisp defeated sprawl {secondary}, quantized stepped 2D sprite timing, final pose held"
        )
    } else if has_word(&m_low, &["walk", "walking", "stride", "march"]) {
        format!(
            "steady two-step walking cycle in place in {view_lbl}, crisp contact-passing-stride footwork, subtle vertical torso bob, counter-swinging arms {secondary}"
        )
    } else if has_word(&m_low, &["run", "running", "sprint", "sprinting", "dash"]) {
        format!(
            "energetic forward-leaning running cycle in {view_lbl}, high knee drive, pumping arms, brisk weight shift {secondary}"
        )
    } else if has_word(&m_low, &["idle", "breathing", "stance", "breathe", "stand"]) {
        format!(
            "calm breathing idle stance in {view_lbl}, gentle chest rise and shoulder settle, slight weapon or hand sway, planted feet {secondary}"
        )
    } else if has_word(&m_low, &["slash", "attack", "swing", "strike", "punch", "kick", "sword", "blade"]) {
        format!(
            "crisp wind-up anticipation pulling weapon back in {view_lbl}, fast decisive forward strike arc with clear smear silhouette, brief impact settle {secondary}"
        )
    } else if has_word(&m_low, &["jump", "leap", "hop", "bounce"]) {
        format!(
            "deep knee crouch anticipation in {view_lbl}, explosive upward spring with tucked limbs at apex, clean cushioned landing compression {secondary}"
        )
    } else if has_word(&m_low, &["cast", "spell", "magic", "charge", "burst"]) {
        format!(
            "focused stance gathering energy in {view_lbl}, raising staff or hands with bright spark buildup, crisp forward spell release and recoil {secondary}"
        )
    } else if has_word(&m_low, &["shoot", "fire", "bow", "arrow", "laser", "cannon", "beam"]) {
        format!(
            "steady aim lock in {view_lbl}, crisp muzzle or bowstring release with bright flash and sharp kickback recoil {secondary}"
        )
    } else if has_word(&m_low, &["fly", "flying", "hover", "hovering", "float", "floating", "flap"]) {
        format!(
            "buoyant hovering motion in {view_lbl}, rhythmic wing or thruster beats with gentle vertical bob {secondary}"
        )
    } else if has_word(&m_low, &["hurt", "hit", "recoil", "stagger", "damage"]) {
        format!(
            "sharp knockback flinch in {view_lbl}, torso snapping backward briefly on impact before bracing upright {secondary}"
        )
    } else if has_word(&m_low, &["spin", "spinning", "rotate", "rotating", "roll", "dodge"]) {
        format!(
            "tight centered 360-degree turn or evasive roll in {view_lbl}, readable key silhouettes through every quarter turn {secondary}"
        )
    } else if trimmed.is_empty() {
        format!(
            "readable key-pose action in {view_lbl}, clear anticipation, decisive main beat, and crisp silhouette {secondary}"
        )
    } else {
        format!(
            "{trimmed} in {view_lbl} with clear anticipation wind-up, decisive action arc, and {secondary}"
        )
    };

    let mut result = if has_subj && !m_low.contains(&subj_hint.to_ascii_lowercase()) {
        format!("{body}, tailored to {subj_hint}")
    } else {
        body
    };
    if loop_anim && !is_destroy {
        result.push_str(", quantized stepped 2D sprite timing, returning cleanly to the exact starting pose for a seamless loop");
    }
    result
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
            .map(|(id, name, motion, frames, fps, anchor)| {
                json!({"id": id, "name": name, "motion": motion, "frames": frames, "fps": fps, "anchor": anchor})
            })
            .collect(),
    )
}

pub fn negative_presets_json() -> Value {
    Value::Array(NEGATIVE_PRESETS.iter().map(|(id, name, p)| json!({"id": id, "name": name, "prompt": p})).collect())
}

#[cfg(test)]
mod tests {

    #[test]
    fn slash_video_prompt_is_short_timed_steps_on_white() {
        let p = build_video_prompt_ex("ember knight in red plate armor", "sword slash attack", 24, "16bit", "character", "side", true, "auto", "");
        assert!(p.starts_with("2D pixel art sprite animation of ember knight in red plate armor"), "{p}");
        let first = p.find("first they raise the sword high above their head").unwrap();
        let level = p.find("fast wide level arc").unwrap();
        let low = p.find("follows through down low").unwrap();
        let ready = p.find("ready guard stance").unwrap();
        assert!(first < level && level < low && low < ready);
        assert!(p.contains("facing right") && p.ends_with("plain solid pure white #FFFFFF background"));
        assert!(p.len() < 900, "{}", p.len());
        // Walks keep their own wording.
        let w = build_video_prompt_ex("knight", "walking with sword", 24, "16bit", "character", "side", true, "auto", "");
        assert!(w.contains("walks in place") && w.contains("Seamless loop"));
        let pc = pose_video_prompt("knight", "crouch", "side", "crouch").unwrap();
        assert!(pc.contains("into a deep low crouch") && pc.contains("holds the crouch") && pc.ends_with("#FFFFFF background"));
        assert!(pose_video_prompt("knight", "run", "side", "run").unwrap().contains("runs fast in place"));
        assert!(pose_video_prompt("knight", "slash", "side", "slash").is_none());
        for (m, want) in [
            ("jump", "spring straight up"), ("landing", "feet hit the ground"), ("dodge", "leaning the upper body and head far back to the left"),
            ("crouch", "low crouch"), ("channeling", "small glowing orb"), ("casting a fireball", "thrust that open palm forward toward the right"),
            ("hurt", "jolts backward"), ("idle", "breathing gently"), ("attacking: fires glowing emerald arrow", ""),
        ] {
            let p = build_video_prompt_ex("ranger", m, 24, "16bit", "character", "side", true, "auto", "");
            if want.is_empty() {
                assert!(!p.contains("sword slash"), "{m}: {p}");
            } else {
                assert!(p.contains(want), "{m}: {p}");
            }
        }
    }

    use super::*;

    #[test]
    fn prompt_builders_emit_expected_clauses() {
        let sp = build_sprite_prompt("a blue wizard", "character", "side", 16, 64, "", "transparent", "16bit", "auto", "auto", "auto", None, "");
        assert!(sp.contains("Pixel art style."));
        assert!(sp.contains("64x64 sprite"));
        assert!(sp.contains("#FFFFFF"));

        let sh = build_sheet_prompt("a knight", "walking", 6, "character", "side", 24, 64, "16bit", "auto", "auto", true, "auto", "");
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
        assert!(p4.contains("2x2 grid sprite sheet layout"));
        assert!(p4.contains("NO face or eyes visible"));
        assert!(p4.contains("#FF00FF"));
        let p8 = build_turnaround_prompt("a knight", 8, "character", 24, 64, "16bit", "auto", "");
        assert!(p8.contains("4x2 grid sprite sheet layout"));
        assert!(p8.contains("NO face or eyes visible"));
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

    #[test]
    fn sheet_prompt_impact_and_anchor() {
        let grounded = build_sheet_prompt("a knight", "slash", 6, "character", "side", 24, 64, "16bit", "auto", "auto", true, "auto", "");
        assert!(grounded.contains("feet aligned at the same vertical level"));
        assert!(grounded.contains("frame 1"));
        assert!(grounded.contains("anticipation"));
        assert!(grounded.contains("follow-through"));
        assert!(grounded.contains("recovery"));
        assert!(!grounded.contains("ground line"));

        let floating = build_sheet_prompt("a ghost", "fly", 6, "creature", "side", 24, 64, "16bit", "auto", "auto", true, "auto", "");
        assert!(!floating.contains("feet aligned"));
        assert!(floating.contains("floating cleanly"));

        let subtle = build_sheet_prompt("a knight", "idle", 4, "character", "side", 24, 64, "16bit", "auto", "auto", false, "center", "");
        assert!(subtle.contains("subtle smooth transitions"));
        assert!(!subtle.contains("feet aligned"));

        assert_eq!(resolve_anim_anchor("auto", "character", "wide blade swing arc with glowing trail"), "bottom_center");
        assert_eq!(resolve_anim_anchor("auto", "character", "hovering wing beat"), "center");
    }

    #[test]
    fn keyframe_sequence_covers_anticipation_action_followthrough_recovery() {
        for motion in ["slash", "jump", "cast", "hurt"] {
            let seq = build_keyframe_sequence(motion, 6, "right", true);
            assert!(seq.contains("frame 1"), "{motion}: {seq}");
            assert!(seq.contains("action"), "{motion}: {seq}");
            assert!(seq.contains("follow-through") || seq.contains("reaction"), "{motion}: {seq}");
            assert!(seq.contains("recovery"), "{motion}: {seq}");
        }
        let custom = build_keyframe_sequence("cartwheel", 6, "left", true);
        assert!(custom.contains("facing left"));
        assert!(custom.contains("anticipation"));
        assert!(custom.contains("follow-through"));
        assert!(custom.contains("recovery"));
    }

    #[test]
    fn compute_beat_durations_curves() {
        let slash = compute_beat_durations("high-impact melee slash", 6, 12, true);
        assert_eq!(slash.len(), 6);
        assert!(slash.iter().min() < slash.iter().max());

        let walk = compute_beat_durations("walking cycle", 6, 10, true);
        assert!(walk.iter().all(|&d| d == 100));

        let vp = build_video_prompt("a knight", "walk", 24, "16bit", false, "auto", "");
        assert!(vp.contains("walks in place with a steady stride"));

        assert_eq!(pick_prompt_chroma_backdrop("a green slime"), "chroma_magenta");
        assert_eq!(pick_prompt_chroma_backdrop("a knight in silver armour"), "chroma_green");
        let cg = build_sprite_prompt("a knight", "character", "side", 24, 64, "", "chroma_green", "16bit", "auto", "auto", "auto", None, "");
        assert!(cg.contains("#00FF00"));
        let cm = build_sprite_prompt("a green slime", "creature", "side", 24, 64, "", "chroma_magenta", "16bit", "auto", "auto", "auto", None, "");
        assert!(cm.contains("#FF00FF"));

        let ca_white = build_sprite_prompt("a white snow knight", "character", "side", 24, 64, "", "chroma_auto", "16bit", "auto", "auto", "auto", None, "");
        assert!(ca_white.contains("#00FF00"));
        let ca_green = build_sprite_prompt("a green goblin", "creature", "side", 24, 64, "", "chroma_auto", "16bit", "auto", "auto", "auto", None, "");
        assert!(ca_green.contains("#FF00FF"));

        let exp = build_video_prompt_ex("a stone tower", "explode", 24, "16bit", "building", "iso", true, "auto", "");
        assert!(exp.contains("subject: a stone tower"));
        assert!(exp.contains("isometric view"));
        assert!(exp.contains("exploding dramatically"));
        assert!(!exp.contains("feet aligned"));

        let top_w = build_video_prompt_ex("an RPG hero", "walk", 24, "16bit", "character", "top", false, "auto", "");
        assert!(top_w.contains("top-down view"));
        assert!(top_w.contains("walks in place"));

        let fly = build_video_prompt_ex("a red dragon", "fly", 24, "16bit", "creature", "side", false, "auto", "");
        assert!(fly.contains("flying smoothly"));
        assert!(fly.contains("floating centred"));

        let shoot = build_video_prompt_ex("a battle mech", "shoot", 24, "scifi", "vehicle", "iso", true, "auto", "");
        assert!(shoot.contains("subject: a battle mech"));
        assert!(shoot.contains("firing a bright energy shot"));

        let no_imp = compute_beat_durations("slash", 6, 10, false);
        assert!(no_imp.iter().all(|&d| d == 100));
    }

    #[test]
    fn views_and_compass_facings_emit_unambiguous_clauses() {
        let back = build_sprite_prompt("a knight", "character", "back", 24, 64, "", "chroma_auto", "16bit", "auto", "auto", "auto", None, "");
        assert!(back.contains("strict rear back view from behind"));
        assert!(back.contains("no face visible"));
        assert!(!back.contains("facing the viewer"));

        let top = build_sprite_prompt("a knight", "character", "top", 24, 64, "", "chroma_auto", "16bit", "auto", "auto", "north", None, "");
        assert!(top.contains("overhead top-down"));
        assert!(top.contains("oriented upward (north)"));

        let iso = build_sprite_prompt("a knight", "character", "iso", 24, 64, "", "chroma_auto", "16bit", "auto", "auto", "northwest", None, "");
        assert!(iso.contains("2:1 isometric projection"));
        assert!(iso.contains("facing northwest"));
        assert!(iso.contains("no face visible"));

        let sw = build_sprite_prompt("a knight", "character", "three_quarter", 24, 64, "", "chroma_auto", "16bit", "auto", "auto", "southwest", None, "");
        assert!(sw.contains("facing left"));
        assert!(sw.contains("facing southwest"));

        for (alias, expected) in [
            ("right", "east"),
            ("e", "east"),
            ("left", "west"),
            ("w", "west"),
            ("front", "south"),
            ("s", "south"),
            ("back", "north"),
            ("n", "north"),
            ("ne", "northeast"),
            ("se", "southeast"),
            ("sw", "southwest"),
            ("nw", "northwest"),
        ] {
            assert_eq!(normalize_facing(alias), expected);
        }
    }

    #[test]
    fn scene_and_tile_ignore_chroma_backdrop() {
        let sc = build_sprite_prompt("a sunset castle", "scene", "front", 24, 128, "", "chroma_auto", "16bit", "auto", "auto", "auto", None, "");
        assert!(sc.contains("full-bleed pixel art background"));
        assert!(!sc.contains("#00FF00"));
        assert!(!sc.contains("#FF00FF"));
        assert!(!sc.contains("#FFFFFF"));

        let tl = build_sprite_prompt("cobblestone floor", "tile", "top", 24, 64, "", "chroma_auto", "16bit", "auto", "auto", "auto", None, "");
        assert!(tl.contains("seamless full-bleed repeating texture"));
        assert!(!tl.contains("#00FF00"));
        assert!(!tl.contains("#FF00FF"));
        assert!(!tl.contains("#FFFFFF"));

        let fx = build_sprite_prompt("fire burst", "effect", "front", 24, 64, "", "chroma_auto", "16bit", "auto", "auto", "auto", None, "");
        assert!(!fx.contains("legs and arms"));
        assert!(!fx.contains("on character"));

        let ui = build_sprite_prompt("dialogue box", "ui", "front", 24, 64, "", "chroma_auto", "16bit", "auto", "auto", "auto", None, "");
        assert!(!ui.contains("legs and arms"));
        assert!(!ui.contains("no frame, no border"));
        assert!(!ui.contains("pose looking"));
    }

    #[test]
    fn test_expand_motion_description_covers_common_and_custom_motions() {
        let walk = expand_motion_description("silver knight", "walk", "character", "side", true);
        assert!(walk.contains("two-step walking cycle"));
        assert!(walk.contains("seamless loop"));
        assert!(walk.contains("silver knight"));

        let slash = expand_motion_description("samurai", "sword slash", "character", "side", true);
        assert!(slash.contains("wind-up anticipation"));
        assert!(slash.contains("seamless loop"));

        let death = expand_motion_description("goblin", "death", "creature", "side", true);
        assert!(death.contains("final pose held"));
        assert!(!death.contains("seamless loop"));

        let custom = expand_motion_description("jester", "juggling fireballs", "character", "front", true);
        assert!(custom.contains("juggling fireballs"));
        assert!(custom.contains("anticipation"));
        assert!(custom.contains("seamless loop"));
    }

    #[test]
    fn test_video_prompt_includes_stepped_pixel_cadence() {
        // Character moves with step prompts use the short ending; other
        // subjects keep the stepped-cadence tail.
        let vp = build_video_prompt_ex("a knight", "walk", 24, "16bit", "character", "side", true, "auto", "");
        assert!(vp.ends_with("Fixed camera, no zoom, full body, plain solid pure white #FFFFFF background"));
        let vp = build_video_prompt_ex("a dragon", "flying", 24, "16bit", "character", "side", true, "auto", "");
        assert!(vp.contains("quantized stepped sprite animation cadence"));
        assert!(vp.contains("zero motion blur"));
    }

    #[test]
    fn test_non_humanoid_and_directional_video_prompt() {
        let (pos, neg) = non_humanoid_clause(true, "creature");
        assert!(pos.contains("non-humanoid anatomy"));
        assert!(neg.contains("humanoid anatomy"));

        let east = build_directional_video_prompt("a bear", "walk", "east", 24, "16bit", "creature", true, "auto", true, "");
        assert!(east.contains("facing right (east)"));
        assert!(east.contains("without horizontal mirroring"));
        assert!(east.contains("non-humanoid anatomy"));

        let north = build_directional_video_prompt("a knight", "walk", "north", 24, "16bit", "character", true, "auto", false, "");
        assert!(north.contains("no face visible"));
        assert!(!north.contains("non-humanoid anatomy"));

        let iso_t = build_turnaround_prompt_ex("an isometric knight", 4, "character", 32, 128, "32bit", "auto", "", true);
        assert!(iso_t.contains("2:1 isometric orthographic projection"));
        assert!(iso_t.contains("2x2 grid sprite sheet layout"));
        assert!(iso_t.contains("south-east 3/4 front-right"));

        let gv = build_grid_directional_video_prompt("a ranger", "walking cycle", 4, 2, false, "32bit", "character", true, "auto", false, "");
        assert!(gv.contains("fixed 4x2 sprite sheet grid"));
        assert!(gv.contains("rear/back views stay facing away"));
    }

    #[test]
    fn turntable_video_prompt_covers_all_categories() {
        for (st, expected) in [
            ("character", "no face visible"),
            ("creature", "no face visible"),
            ("building", "rear back wall"),
            ("vehicle", "rear exhaust/back"),
            ("prop", "rear back side"),
            ("item", "rear back side"),
            ("weapon", "rear back side"),
        ] {
            let p = build_turntable_video_prompt("test subject", st, "32bit", true, st == "creature", "");
            assert!(p.contains("360-degree clockwise"), "style {st}");
            assert!(p.contains(expected), "style {st} missing {expected}: {p}");
            assert!(p.contains("2:1 orthographic isometric"), "style {st}");
        }
    }

    #[test]
    fn anchor_and_layout_sheet_guides_emit_clauses() {
        let p = append_anchor_guides("blue wizard", true, true);
        assert!(p.contains("neutral relaxed standing idle pose"));
        assert!(p.contains("no mixels"));

        let s = build_sheet_prompt("blue wizard", "idle", 6, "character", "front", 24, 64, "16bit", "auto", "auto", false, "bottom_center", "");
        let layout = build_layout_sheet_prompt(&s, 3, 2, 6);
        assert!(layout.contains("3x2 evenly spaced cell grid"));
        assert!(layout.contains("left-to-right top-to-bottom"));
    }
}
