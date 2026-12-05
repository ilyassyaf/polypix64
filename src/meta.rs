use crate::palettes::list_palettes;
use crate::prompt;
use serde_json::{json, Value};
use std::path::Path;

pub fn config_metadata_json(
    data_dir: &Path,
    settings: Value,
    models: Value,
    engine: Value,
    provider: &str,
    configured: bool,
) -> Value {
    let palettes = list_palettes(data_dir);
    json!({
        "styles": prompt::styles_json(),
        "views": prompt::views_json(),
        "eras": prompt::eras_json(),
        "shadings": prompt::shadings_json(),
        "lightings": prompt::lightings_json(),
        "facings": prompt::facings_json(),
        "motion_presets": prompt::motion_presets_json(),
        "negative_presets": prompt::negative_presets_json(),
        "dither_methods": [
            {"id": "none", "name": "None"},
            {"id": "bayer2", "name": "Bayer 2×2"},
            {"id": "bayer4", "name": "Bayer 4×4"},
            {"id": "bayer8", "name": "Bayer 8×8"},
            {"id": "floyd", "name": "Floyd-Steinberg"},
            {"id": "atkinson", "name": "Atkinson"}
        ],
        "outline_modes": [
            {"id": "dark", "name": "Dark (#14121f)"},
            {"id": "selective", "name": "Selective (tinted)"},
            {"id": "custom", "name": "Custom colour"},
            {"id": "inline", "name": "Inline (inner)"},
            {"id": "none", "name": "None"}
        ],
        "snap_modes": [
            {"id": "auto", "name": "Auto grid"},
            {"id": "dominant", "name": "Dominant cell colour"},
            {"id": "center", "name": "Cell center"},
            {"id": "box", "name": "Box downsample"},
            {"id": "nearest", "name": "Nearest neighbour"},
            {"id": "manual", "name": "Manual cell size"}
        ],
        "tile_modes": [
            {"id": "mirror", "name": "Mirrored — crisp, symmetric"},
            {"id": "blend", "name": "Edge blend — no symmetry"},
            {"id": "offset_blend", "name": "Offset blend — center seam"},
            {"id": "none", "name": "Raw (unwrapped)"}
        ],
        "palettes": palettes,
        "settings": settings,
        "models": models,
        "engine": engine,
        "provider": provider,
        "configured": configured,
        "limits": {"size": [8, 256], "colors": [2, 64], "frames": [2, 12], "count": [1, 4]}
    })
}
