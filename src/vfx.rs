use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::Path;
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Copy)]
pub struct BuiltinVfx {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub loop_fx: bool,
    pub desc: &'static str,
}

pub const BUILTIN_VFX: &[BuiltinVfx] = &[
    BuiltinVfx { id: "fire/campfire", name: "Campfire", category: "fire", loop_fx: true, desc: "Crackling campfire with rising embers and warm ground glow." },
    BuiltinVfx { id: "fire/torch", name: "Torch Flame", category: "fire", loop_fx: true, desc: "Looping flickering torch flame with sparks." },
    BuiltinVfx { id: "fire/fireball", name: "Fireball", category: "fire", loop_fx: false, desc: "Blazing fireball projectile burst with smoke trail." },
    BuiltinVfx { id: "explosions/small-explosion", name: "Small Explosion", category: "explosions", loop_fx: false, desc: "Snappy pixel explosion with fire puffs, smoke column, and sparks." },
    BuiltinVfx { id: "explosions/smoke-bomb", name: "Smoke Bomb", category: "explosions", loop_fx: false, desc: "Puffing smoke cloud burst for stealth or vanish effects." },
    BuiltinVfx { id: "melee/sword-slash", name: "Sword Slash", category: "melee", loop_fx: false, desc: "Tilted crescent slash with trailing glint and sparks." },
    BuiltinVfx { id: "melee/spin-slash", name: "Spin Slash", category: "melee", loop_fx: false, desc: "360-degree whirlwind melee arc." },
    BuiltinVfx { id: "impacts/hit-spark", name: "Hit Spark", category: "impacts", loop_fx: false, desc: "Crisp directional impact flash and flying sparks." },
    BuiltinVfx { id: "impacts/crit-hit", name: "Crit Hit", category: "impacts", loop_fx: false, desc: "High-impact critical strike flare with shock ring." },
    BuiltinVfx { id: "ice/frost-nova", name: "Frost Nova", category: "ice", loop_fx: false, desc: "Expanding frost ring with faceted ice crystals." },
    BuiltinVfx { id: "ice/ice-crystal", name: "Ice Crystal", category: "ice", loop_fx: false, desc: "Crystalline ice spike eruption with cold shimmer." },
    BuiltinVfx { id: "lightning/chain-lightning", name: "Chain Lightning", category: "lightning", loop_fx: false, desc: "Forking electric arc with bright core and ground flash." },
    BuiltinVfx { id: "lightning/lightning-strike", name: "Lightning Strike", category: "lightning", loop_fx: false, desc: "Vertical thunderbolt strike with shockwave sparks." },
    BuiltinVfx { id: "water/splash", name: "Water Splash", category: "water", loop_fx: false, desc: "Droplet spray and surface ripple splash." },
    BuiltinVfx { id: "water/bubbles", name: "Bubbles", category: "water", loop_fx: true, desc: "Rising pixel bubbles with specular highlights." },
    BuiltinVfx { id: "arcane/portal", name: "Arcane Portal", category: "arcane", loop_fx: true, desc: "Swirling dimensional vortex with floating runes." },
    BuiltinVfx { id: "arcane/rune-circle", name: "Rune Circle", category: "arcane", loop_fx: true, desc: "Rotating arcane sigil on the ground plane." },
    BuiltinVfx { id: "holy/heal", name: "Holy Heal", category: "holy", loop_fx: false, desc: "Rising golden sparkles and restorative halo." },
    BuiltinVfx { id: "shadow/shadow-flames", name: "Shadow Flames", category: "shadow", loop_fx: true, desc: "Dark violet cursed flames with glowing core." },
    BuiltinVfx { id: "status/burning", name: "Status: Burning", category: "status", loop_fx: true, desc: "Looping flame aura hugging the active sprite silhouette." },
    BuiltinVfx { id: "pickups/coin-spin", name: "Coin Spin", category: "pickups", loop_fx: true, desc: "Spinning pixel coin pickup with glint." },
    BuiltinVfx { id: "pickups/collect-burst", name: "Collect Burst", category: "pickups", loop_fx: false, desc: "Sparkling pickup burst when an item is collected." },
    BuiltinVfx { id: "weather/rain", name: "Rain", category: "weather", loop_fx: true, desc: "Looping diagonal rain streaks and ground splashes." },
    BuiltinVfx { id: "nature/poison-cloud", name: "Poison Cloud", category: "nature", loop_fx: true, desc: "Bubbling toxic mist cloud with rising spores." },
];

pub fn builtin_catalog_json() -> Vec<Value> {
    BUILTIN_VFX
        .iter()
        .map(|fx| {
            json!({
                "id": fx.id,
                "name": fx.name,
                "category": fx.category,
                "loop": fx.loop_fx,
                "desc": fx.desc,
                "builtin": true,
            })
        })
        .collect()
}

pub fn validate_vfx_id(id: &str) -> Result<String> {
    let s = id.trim();
    if s.is_empty() || s.len() > 64 {
        bail!("VFX script id must be 1..=64 characters");
    }
    let mut chars = s.chars();
    let first = chars.next().unwrap();
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        bail!("VFX script id must start with a lowercase letter or digit");
    }
    if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') {
        bail!("VFX script id may only contain lowercase letters, digits, '-' or '_'");
    }
    Ok(s.to_string())
}

/// Lightweight parser for `export const meta = { ... }` fields in JS VFX modules.
pub fn extract_js_meta(code: &str) -> Value {
    let block = extract_meta_block(code).unwrap_or(code);
    let name = extract_js_string(block, "name");
    let desc = extract_js_string(block, "desc");
    let loop_fx = extract_js_bool(block, "loop").unwrap_or(false);
    let fps = extract_js_number(block, "fps").map(|n| n.round() as u32);
    let duration = extract_js_number(block, "duration");
    json!({
        "name": name,
        "desc": desc,
        "loop": loop_fx,
        "fps": fps,
        "duration": duration,
    })
}

fn extract_meta_block(code: &str) -> Option<&str> {
    let idx = code.find("meta")?;
    let rest = &code[idx..];
    let brace_start = rest.find('{')?;
    let mut depth = 0i32;
    let mut in_str: Option<char> = None;
    let mut escaped = false;
    for (offset, ch) in rest[brace_start..].char_indices() {
        if let Some(q) = in_str {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
            } else if ch == q {
                in_str = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' | '`' => in_str = Some(ch),
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[brace_start..=brace_start + offset]);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_key_colon<'a>(block: &'a str, key: &str) -> Option<&'a str> {
    let mut pos = 0usize;
    while let Some(found) = block[pos..].find(key) {
        let abs = pos + found;
        let prev_ok = abs == 0
            || !block[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let after = &block[abs + key.len()..];
        let trimmed = after.trim_start();
        if prev_ok && trimmed.starts_with(':') {
            return Some(trimmed[1..].trim_start());
        }
        pos = abs + key.len();
    }
    None
}

fn extract_js_string(block: &str, key: &str) -> Option<String> {
    let val = find_key_colon(block, key)?;
    let quote = val.chars().next()?;
    if quote != '"' && quote != '\'' && quote != '`' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in val[quote.len_utf8()..].chars() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == quote {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn extract_js_bool(block: &str, key: &str) -> Option<bool> {
    let val = find_key_colon(block, key)?;
    if val.starts_with("true") {
        Some(true)
    } else if val.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn extract_js_number(block: &str, key: &str) -> Option<f64> {
    let val = find_key_colon(block, key)?;
    let num: String = val
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if num.is_empty() {
        None
    } else {
        num.parse::<f64>().ok()
    }
}

pub fn list_custom_scripts(dir: &Path) -> Vec<Value> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() || p.extension().and_then(|e| e.to_str()) != Some("js") {
            continue;
        }
        let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(id) = validate_vfx_id(stem) else {
            continue;
        };
        let code = std::fs::read_to_string(&p).unwrap_or_default();
        let meta = extract_js_meta(&code);
        let updated_at = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        items.push(json!({
            "id": id,
            "name": meta["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(&id),
            "desc": meta["desc"].as_str().unwrap_or(""),
            "category": "custom",
            "loop": meta["loop"].as_bool().unwrap_or(false),
            "fps": meta["fps"],
            "duration": meta["duration"],
            "builtin": false,
            "updated_at": updated_at,
        }));
    }
    items.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    items
}

pub fn get_custom_script(dir: &Path, id: &str) -> Result<Value> {
    let clean_id = validate_vfx_id(id)?;
    let path = dir.join(format!("{clean_id}.js"));
    if !path.is_file() {
        bail!("Custom VFX script '{clean_id}' not found");
    }
    let code = std::fs::read_to_string(&path).with_context(|| format!("read {clean_id}.js"))?;
    let meta = extract_js_meta(&code);
    Ok(json!({
        "id": clean_id,
        "code": code,
        "meta": meta,
        "builtin": false,
    }))
}

pub fn save_custom_script(dir: &Path, id: &str, code: &str) -> Result<Value> {
    let clean_id = validate_vfx_id(id)?;
    if code.trim().is_empty() {
        bail!("VFX script code cannot be empty");
    }
    if code.len() > 256 * 1024 {
        bail!("VFX script exceeds 256 KB limit");
    }
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{clean_id}.js"));
    std::fs::write(&path, code).with_context(|| format!("write {clean_id}.js"))?;
    let meta = extract_js_meta(code);
    Ok(json!({
        "id": clean_id,
        "name": meta["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(&clean_id),
        "meta": meta,
        "path": path.display().to_string(),
        "builtin": false,
    }))
}

pub fn delete_custom_script(dir: &Path, id: &str) -> Result<bool> {
    let clean_id = validate_vfx_id(id)?;
    let path = dir.join(format!("{clean_id}.js"));
    if !path.is_file() {
        return Ok(false);
    }
    std::fs::remove_file(&path)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn slug_validation_rejects_bad_ids() {
        assert_eq!(validate_vfx_id("my-spark_1").unwrap(), "my-spark_1");
        assert_eq!(validate_vfx_id("  aura01 ").unwrap(), "aura01");
        assert!(validate_vfx_id("").is_err());
        assert!(validate_vfx_id("../etc").is_err());
        assert!(validate_vfx_id("fire/campfire").is_err());
        assert!(validate_vfx_id("MySpark").is_err());
        assert!(validate_vfx_id("-leading").is_err());
        assert!(validate_vfx_id(&"a".repeat(65)).is_err());
    }

    #[test]
    fn extract_meta_reads_fields() {
        let code = r#"
        import { fit } from "pixelfx";
        export const meta = {
          name: "Neon Spark",
          desc: "Sharp cyan burst",
          duration: 0.9,
          loop: true,
          fps: 24,
        };
        export function draw(p, t, o) {}
        "#;
        let m = extract_js_meta(code);
        assert_eq!(m["name"], "Neon Spark");
        assert_eq!(m["desc"], "Sharp cyan burst");
        assert_eq!(m["loop"], true);
        assert_eq!(m["fps"], 24);
        assert_eq!(m["duration"], 0.9);
    }

    #[test]
    fn custom_script_crud_roundtrip() {
        let dir = tempdir().unwrap();
        let vfx_dir = dir.path().join("vfx");
        assert!(list_custom_scripts(&vfx_dir).is_empty());

        let saved = save_custom_script(
            &vfx_dir,
            "test-spark",
            "export const meta = { name: \"Test Spark\", loop: false, fps: 20, duration: 0.8 };\nexport function draw(p,t,o){}",
        )
        .unwrap();
        assert_eq!(saved["id"], "test-spark");
        assert_eq!(saved["name"], "Test Spark");

        let listed = list_custom_scripts(&vfx_dir);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0]["id"], "test-spark");
        assert_eq!(listed[0]["category"], "custom");

        let fetched = get_custom_script(&vfx_dir, "test-spark").unwrap();
        assert!(fetched["code"].as_str().unwrap().contains("Test Spark"));

        assert!(delete_custom_script(&vfx_dir, "test-spark").unwrap());
        assert!(!delete_custom_script(&vfx_dir, "test-spark").unwrap());
        assert!(list_custom_scripts(&vfx_dir).is_empty());
    }
}
