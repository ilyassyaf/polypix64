//! Key-pose templates for action animations (attack, cast, hurt).
//!
//! Each template is a short list of authored key poses (windup, contact,
//! follow-through, recover) on a tiny 3D stick rig, plus a hold count per key.
//! The rig is projected for the sprite's view and rendered as an OpenPose-style
//! skeleton image, which drives the Z-Image Fun ControlNet so the model draws
//! *these* poses instead of inventing the motion. Holds become per-frame
//! durations, which is where pixel-art attacks get their snap.

use image::{Rgba, RgbaImage};

/// One authored key pose. Angles in degrees.
///
/// Arm pitch: 0 = hanging down, 90 = pointing forward, 180 = straight up,
/// above 180 = raised behind the head. Abduction swings the arm out sideways.
/// Elbow / knee: bend amount (0 = straight). Hip pitch: + forward, - back.
#[derive(Debug, Clone, Copy)]
pub struct KeyPose {
    pub name: &'static str,
    pub lean: f32,
    pub twist: f32,
    pub r_arm: (f32, f32, f32), // (pitch, abduction, elbow)
    pub l_arm: (f32, f32, f32),
    pub r_leg: (f32, f32), // (hip pitch, knee bend)
    pub l_leg: (f32, f32),
    pub hold: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct PoseTemplate {
    pub id: &'static str,
    pub label: &'static str,
    pub motion: &'static str,
    /// Draw a held weapon line from the right hand (melee templates only).
    pub weapon: bool,
    pub keys: &'static [KeyPose],
}

const fn kp(
    name: &'static str,
    lean: f32,
    twist: f32,
    r_arm: (f32, f32, f32),
    l_arm: (f32, f32, f32),
    r_leg: (f32, f32),
    l_leg: (f32, f32),
    hold: u32,
) -> KeyPose {
    KeyPose { name, lean, twist, r_arm, l_arm, r_leg, l_leg, hold }
}

const SLASH: &[KeyPose] = &[
    kp("windup", -8.0, -30.0, (160.0, 20.0, 60.0), (60.0, 10.0, 40.0), (-15.0, 10.0), (20.0, 15.0), 2),
    kp("contact", 15.0, 20.0, (95.0, 10.0, 10.0), (-25.0, 15.0, 30.0), (-30.0, 10.0), (35.0, 35.0), 1),
    // Arm swung through and straight, wrist low and well forward, so the
    // blade continues down toward the ground. Arm pitch is relative to the
    // leaning torso, so 70 here is ~45 deg below horizontal in the world; the
    // old 25 left the arm hanging straight down, which the model read as
    // "sword raised" on both GPU seeds.
    kp("follow-through", 28.0, 40.0, (70.0, -10.0, 5.0), (-40.0, 20.0, 35.0), (-35.0, 15.0), (45.0, 55.0), 2),
    kp("recover", 5.0, 5.0, (60.0, 15.0, 60.0), (40.0, 10.0, 45.0), (-12.0, 8.0), (15.0, 12.0), 1),
];

const THRUST: &[KeyPose] = &[
    kp("windup", -6.0, -25.0, (60.0, 10.0, 115.0), (70.0, 10.0, 40.0), (-15.0, 10.0), (15.0, 15.0), 2),
    kp("lunge", 20.0, 15.0, (92.0, 5.0, 0.0), (-30.0, 15.0, 25.0), (-35.0, 5.0), (48.0, 50.0), 1),
    kp("extend", 18.0, 15.0, (90.0, 5.0, 0.0), (-25.0, 15.0, 25.0), (-35.0, 5.0), (48.0, 50.0), 2),
    kp("recover", 4.0, 0.0, (65.0, 10.0, 70.0), (45.0, 10.0, 40.0), (-12.0, 8.0), (15.0, 12.0), 1),
];

const OVERHEAD: &[KeyPose] = &[
    kp("windup", -12.0, -5.0, (195.0, 5.0, 45.0), (195.0, 5.0, 45.0), (-10.0, 8.0), (15.0, 12.0), 3),
    kp("smash", 25.0, 5.0, (75.0, 5.0, 5.0), (75.0, 5.0, 5.0), (-25.0, 20.0), (35.0, 45.0), 1),
    kp("impact", 32.0, 5.0, (80.0, 5.0, 5.0), (80.0, 5.0, 5.0), (-25.0, 30.0), (40.0, 60.0), 2),
    kp("recover", 6.0, 0.0, (70.0, 10.0, 50.0), (70.0, 10.0, 50.0), (-10.0, 8.0), (15.0, 12.0), 1),
];

const CAST: &[KeyPose] = &[
    kp("gather", -6.0, -10.0, (40.0, 15.0, 100.0), (40.0, 15.0, 100.0), (-10.0, 10.0), (12.0, 12.0), 2),
    kp("release", 12.0, 5.0, (100.0, 8.0, 0.0), (100.0, 8.0, 0.0), (-20.0, 8.0), (25.0, 25.0), 1),
    kp("hold", 10.0, 5.0, (105.0, 10.0, 5.0), (105.0, 10.0, 5.0), (-20.0, 8.0), (25.0, 25.0), 3),
    kp("recover", 3.0, 0.0, (30.0, 10.0, 40.0), (30.0, 10.0, 40.0), (-8.0, 6.0), (10.0, 8.0), 1),
];

const HURT: &[KeyPose] = &[
    kp("hit", -22.0, -10.0, (45.0, 35.0, 50.0), (45.0, 35.0, 50.0), (10.0, 25.0), (-15.0, 20.0), 1),
    kp("recoil", -14.0, -5.0, (30.0, 25.0, 40.0), (30.0, 25.0, 40.0), (5.0, 20.0), (-10.0, 15.0), 2),
    kp("recover", 0.0, 0.0, (15.0, 10.0, 25.0), (15.0, 10.0, 25.0), (-5.0, 5.0), (8.0, 6.0), 1),
];

pub const TEMPLATES: &[PoseTemplate] = &[
    PoseTemplate { id: "slash", label: "Sword slash", motion: "horizontal sword slash attack", weapon: true, keys: SLASH },
    PoseTemplate { id: "thrust", label: "Thrust / stab", motion: "forward thrusting stab attack", weapon: true, keys: THRUST },
    PoseTemplate { id: "overhead", label: "Overhead smash", motion: "two-handed overhead smash attack", weapon: true, keys: OVERHEAD },
    PoseTemplate { id: "cast", label: "Spell cast", motion: "casting a spell with both hands", weapon: false, keys: CAST },
    PoseTemplate { id: "hurt", label: "Hurt / knockback", motion: "recoiling from a hit", weapon: false, keys: HURT },
];

/// Plain-words description of a key pose for the prompt. The ControlNet only
/// sees the body skeleton (OpenPose has no weapon limb), so the prompt has to
/// say where the weapon is.
/// Single posed stills that a Wan clip starts or ends on, for moves Wan
/// plays too small on chibi characters from a standing anchor (crouch only
/// reached 82-88% of standing height, run stayed an upright jog; a
/// long-legged character did both, GPU round 9).
const POSE_STILLS: &[(&str, KeyPose, &str)] = &[
    (
        "crouch",
        kp("deep crouch", 30.0, 0.0, (55.0, 10.0, 35.0), (35.0, 10.0, 40.0), (85.0, 125.0), (55.0, 120.0), 1),
        "deep crouch, knees fully bent, thighs level with the ground, back bent forward and head low, weapon held close",
    ),
    (
        "run",
        // Front knee driven up, back leg extended pushing off: the first
        // version (both knees bent) was drawn as the same squat as the crouch
        // (GPU round 12).
        kp("mid-stride", 20.0, 0.0, (-40.0, 10.0, 70.0), (65.0, 10.0, 85.0), (70.0, 90.0), (-30.0, 25.0), 1),
        "running mid-stride, torso leaning forward, front knee raised high, back leg pushing off far behind, arms swinging",
    ),
];

/// Head of a pose in body units, as drawn (x right, y up-negative from the
/// ground): the nose's x and the head top's y.
pub fn pose_head_top(k: &KeyPose, view: PoseView) -> (f32, f32) {
    let (pts, _) = project_pose(k, view, false);
    let top = pts.iter().flatten().map(|p| p.1).fold(f32::MAX, f32::min) - 0.08;
    let x = pts[0].or(pts[1]).map(|p| p.0).unwrap_or(0.0);
    (x, top)
}

/// The standing reference pose (arms down, legs straight).
pub fn standing_pose() -> KeyPose {
    kp("stand", 0.0, 0.0, (0.0, 5.0, 0.0), (0.0, 5.0, 0.0), (0.0, 0.0), (0.0, 0.0), 1)
}

/// Height of a pose (feet to head top) over a standing pose's, as drawn.
pub fn pose_height_ratio(k: &KeyPose, view: PoseView) -> f32 {
    let top = |k: &KeyPose| {
        let (pts, _) = project_pose(k, view, false);
        // y is up-negative from the ground; the head top sits ~0.08 above the face.
        -pts.iter().flatten().map(|p| p.1).fold(f32::MAX, f32::min) + 0.08
    };
    let stand = kp("stand", 0.0, 0.0, (0.0, 5.0, 0.0), (0.0, 5.0, 0.0), (0.0, 0.0), (0.0, 0.0), 1);
    (top(k) / top(&stand).max(1e-3)).clamp(0.3, 1.2)
}

/// Posed still for `id` ("crouch" or "run"): the key pose and its prompt cue.
pub fn pose_still(id: &str) -> Option<(KeyPose, &'static str)> {
    let id = id.trim().to_ascii_lowercase();
    POSE_STILLS.iter().find(|(k, _, _)| *k == id).map(|(_, p, c)| (*p, *c))
}

pub fn key_cue(template_id: &str, key: &str) -> &'static str {
    match (template_id, key) {
        ("slash", "windup") => "sword raised high behind the head, body coiled back",
        ("slash", "contact") => "sword swung level straight forward at chest height, sword arm fully extended",
        ("slash", "follow-through") => "sword swung through and down low in front, blade pointing at the ground ahead, deep forward lunge",
        ("slash", "recover") => "sword held ready in front at waist height, guard stance",
        ("thrust", "windup") => "sword pulled back beside the hip, point aimed forward",
        ("thrust", "lunge") => "sword arm and blade thrust straight forward, deep lunge",
        ("thrust", "extend") => "sword arm fully extended forward with the blade level, holding the lunge",
        ("thrust", "recover") => "sword pulled back to a guard stance",
        ("overhead", "windup") => "weapon raised high above the head with both hands",
        ("overhead", "smash") => "weapon swinging down in front with both hands",
        ("overhead", "impact") => "weapon slammed into the ground in front, body bent forward",
        ("overhead", "recover") => "weapon lifted back to a ready stance",
        ("cast", "gather") => "hands drawn together at the chest gathering energy",
        ("cast", "release") => "both arms thrust forward with palms open",
        ("cast", "hold") => "both arms held forward, palms out",
        ("cast", "recover") => "arms lowered back to a relaxed stance",
        ("hurt", "hit") => "flinching backward, head snapped back, arms flung out",
        ("hurt", "recoil") => "staggering back, off balance",
        ("hurt", "recover") => "regaining balance, upright stance",
        _ => "",
    }
}

pub fn find_template(id: &str) -> Option<&'static PoseTemplate> {
    let id = id.trim().to_ascii_lowercase();
    TEMPLATES.iter().find(|t| t.id == id)
}

/// Pick a template from an action name and its free-text prompt.
pub fn template_for_action(action: &str, attack_prompt: &str) -> &'static PoseTemplate {
    let a = action.trim().to_ascii_lowercase();
    let p = attack_prompt.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| p.contains(w));
    let id = if a == "cast" || has(&["cast", "spell", "magic", "fireball"]) {
        "cast"
    } else if a == "hurt" || a == "hit" {
        "hurt"
    } else if has(&["thrust", "stab", "spear", "lance", "rapier", "lunge"]) {
        "thrust"
    } else if has(&["overhead", "smash", "hammer", "axe", "slam", "cleave"]) {
        "overhead"
    } else {
        "slash"
    };
    find_template(id).unwrap_or(&TEMPLATES[0])
}

pub fn templates_json() -> serde_json::Value {
    serde_json::Value::Array(
        TEMPLATES
            .iter()
            .map(|t| {
                serde_json::json!({
                    "id": t.id,
                    "label": t.label,
                    "weapon": t.weapon,
                    "keys": t.keys.iter().map(|k| k.name).collect::<Vec<_>>(),
                    "holds": t.keys.iter().map(|k| k.hold).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

/// Per-key frame durations in ms: `hold x (1000 / fps)`.
pub fn hold_durations(keys: &[KeyPose], fps: u32) -> Vec<u32> {
    let base = (1000.0 / fps.clamp(1, 60) as f32).round().max(20.0) as u32;
    keys.iter().map(|k| k.hold.max(1) * base).collect()
}

// ---------------------------------------------------------------------------
// Rig
// ---------------------------------------------------------------------------

type V3 = [f32; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
/// Rotate about the lateral (x) axis so +angle swings "down" toward "forward".
fn pitch(v: V3, deg: f32) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    [v[0], v[1] * c + v[2] * s, -v[1] * s + v[2] * c]
}
/// Rotate about the vertical (y) axis.
fn yaw(v: V3, deg: f32) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}
/// Limb direction: start hanging down, swing out sideways (`side` = +1 right,
/// -1 left) by `abd`, then forward by `pitch_deg`.
fn limb_dir(pitch_deg: f32, abd: f32, side: f32) -> V3 {
    let (sb, cb) = abd.to_radians().sin_cos();
    pitch([side * sb, -cb, 0.0], pitch_deg)
}

/// OpenPose / COCO-18 joint order.
pub const N_JOINTS: usize = 18;

/// 3D joints in body units (standing height ~1.0). x = character's right,
/// y = up, z = forward. Also returns the weapon tip (from the right hand).
pub fn rig_joints(k: &KeyPose) -> ([V3; N_JOINTS], V3) {
    let body = |v: V3| yaw(pitch(v, -k.lean), k.twist);
    let hips_rot = |v: V3| yaw(v, k.twist * 0.4);
    let pelvis: V3 = [0.0, 0.50, 0.0];
    let neck = add(pelvis, body([0.0, 0.33, 0.0]));
    let r_sh = add(neck, body([0.11, -0.02, 0.0]));
    let l_sh = add(neck, body([-0.11, -0.02, 0.0]));
    let arm = |sh: V3, (p, a, e): (f32, f32, f32), side: f32| {
        let el = add(sh, scale(body(limb_dir(p, a, side)), 0.17));
        let wr = add(el, scale(body(limb_dir(p + e, a, side)), 0.15));
        (el, wr)
    };
    let (r_el, r_wr) = arm(r_sh, k.r_arm, 1.0);
    let (l_el, l_wr) = arm(l_sh, k.l_arm, -1.0);
    let r_hip = add(pelvis, hips_rot([0.06, 0.0, 0.0]));
    let l_hip = add(pelvis, hips_rot([-0.06, 0.0, 0.0]));
    let leg = |hip: V3, (h, kn): (f32, f32)| {
        let knee = add(hip, scale(hips_rot(limb_dir(h, 0.0, 1.0)), 0.23));
        let ankle = add(knee, scale(hips_rot(limb_dir(h - kn, 0.0, 1.0)), 0.24));
        (knee, ankle)
    };
    let (r_kn, r_an) = leg(r_hip, k.r_leg);
    let (l_kn, l_an) = leg(l_hip, k.l_leg);
    let head = add(neck, body([0.0, 0.08, 0.0]));
    let face = |v: V3| add(head, body(v));
    let nose = face([0.0, 0.0, 0.05]);
    let r_eye = face([0.025, 0.02, 0.045]);
    let l_eye = face([-0.025, 0.02, 0.045]);
    let r_ear = face([0.055, 0.0, 0.0]);
    let l_ear = face([-0.055, 0.0, 0.0]);
    let fore = add(r_wr, scale(r_el, -1.0));
    let len = (fore[0] * fore[0] + fore[1] * fore[1] + fore[2] * fore[2]).sqrt().max(1e-4);
    let tip = add(r_wr, scale(fore, 0.36 / len));
    let mut j = [
        nose, neck, r_sh, r_el, r_wr, l_sh, l_el, l_wr, r_hip, r_kn, r_an, l_hip, l_kn, l_an, r_eye, l_eye, r_ear, l_ear,
    ];
    // Ground the figure: lowest ankle sits at y = 0.03.
    let low = r_an[1].min(l_an[1]);
    let dy = 0.03 - low;
    for p in j.iter_mut() {
        p[1] += dy;
    }
    (j, [tip[0], tip[1] + dy, tip[2]])
}

/// Camera for a sprite view: `side` looks at the character's right flank
/// (facing screen-right); anything else is a 3/4 front view facing the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PoseView {
    Side,
    Front,
}

impl PoseView {
    pub fn from_view(view: &str) -> Self {
        if view.trim().eq_ignore_ascii_case("side") {
            PoseView::Side
        } else {
            PoseView::Front
        }
    }
}

/// Project to 2D screen units (x right, y down) plus depth (larger = nearer).
fn project(p: V3, view: PoseView) -> (f32, f32, f32) {
    match view {
        PoseView::Side => (p[2], -p[1], p[0]),
        PoseView::Front => {
            let r = yaw(p, -35.0);
            (-r[0], -r[1], r[2])
        }
    }
}

/// 2D keypoints for a key pose in body units; hidden face points are `None`.
pub fn project_pose(k: &KeyPose, view: PoseView, mirror: bool) -> ([Option<(f32, f32)>; N_JOINTS], (f32, f32)) {
    let (j, tip) = rig_joints(k);
    // Head centre = midpoint of the ears; face points behind it are hidden.
    let head_depth = (project(j[16], view).2 + project(j[17], view).2) * 0.5;
    let mut out = [None; N_JOINTS];
    for (i, p) in j.iter().enumerate() {
        let (x, y, d) = project(*p, view);
        let hidden = (14..N_JOINTS).contains(&i) && d < head_depth - 0.005;
        if !hidden {
            out[i] = Some((if mirror { -x } else { x }, y));
        }
    }
    let (tx, ty, _) = project(tip, view);
    (out, (if mirror { -tx } else { tx }, ty))
}

// ---------------------------------------------------------------------------
// OpenPose-style rendering
// ---------------------------------------------------------------------------

const COLORS: [[u8; 3]; 18] = [
    [255, 0, 0], [255, 85, 0], [255, 170, 0], [255, 255, 0], [170, 255, 0], [85, 255, 0],
    [0, 255, 0], [0, 255, 85], [0, 255, 170], [0, 255, 255], [0, 170, 255], [0, 85, 255],
    [0, 0, 255], [85, 0, 255], [170, 0, 255], [255, 0, 255], [255, 0, 170], [255, 0, 85],
];

/// OpenPose limb pairs (0-based) in drawing order; limb i uses COLORS[i].
const LIMBS: [(usize, usize); 17] = [
    (1, 2), (1, 5), (2, 3), (3, 4), (5, 6), (6, 7), (1, 8), (8, 9), (9, 10),
    (1, 11), (11, 12), (12, 13), (1, 0), (0, 14), (14, 16), (0, 15), (15, 17),
];

/// Pixel clip rectangle `(x0, y0, x1, y1)`, exclusive max, so a pose never
/// bleeds into the neighbouring cell (which would confuse the figure cutter).
type Clip = (u32, u32, u32, u32);

fn stamp_disc(img: &mut RgbaImage, clip: Clip, cx: f32, cy: f32, r: f32, col: [u8; 3]) {
    let (w, h) = img.dimensions();
    let (cx0, cy0, cx1, cy1) = (clip.0 as f32, clip.1 as f32, clip.2.min(w) as f32, clip.3.min(h) as f32);
    let x0 = (cx - r).floor().max(cx0) as i64;
    let x1 = (cx + r).ceil().min(cx1 - 1.0) as i64;
    let y0 = (cy - r).floor().max(cy0) as i64;
    let y1 = (cy + r).ceil().min(cy1 - 1.0) as i64;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            if dx * dx + dy * dy <= r * r {
                img.put_pixel(x as u32, y as u32, Rgba([col[0], col[1], col[2], 255]));
            }
        }
    }
}

fn stroke(img: &mut RgbaImage, clip: Clip, a: (f32, f32), b: (f32, f32), r: f32, col: [u8; 3]) {
    let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let steps = (len / (r * 0.5).max(0.5)).ceil().max(1.0) as usize;
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        stamp_disc(img, clip, a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, r, col);
    }
}

/// Draw one key pose into the `cell_w x cell_h` slot at (`ox`, `oy`).
/// The figure is scaled so a standing body is ~70% of the cell height and its
/// feet rest near the bottom, matching `place_sprite_in_slot(.., "bottom_center")`.
#[allow(clippy::too_many_arguments)]
pub fn draw_pose(
    img: &mut RgbaImage,
    k: &KeyPose,
    view: PoseView,
    mirror: bool,
    ox: u32,
    oy: u32,
    cell_w: u32,
    cell_h: u32,
    weapon: bool,
) {
    let clip = (ox, oy, ox + cell_w, oy + cell_h);
    let s = cell_h as f32 * 0.70;
    let cx = ox as f32 + cell_w as f32 * 0.5;
    let ground = oy as f32 + cell_h as f32 * 0.95;
    let stick = (cell_h as f32 / 128.0).max(2.0);
    draw_pose_at(img, k, view, mirror, clip, cx, ground, s, stick, weapon);
}

/// Draw one key pose with its feet centred at (`cx`, `ground`) and `s` px per
/// body unit (a standing body is ~1.0 unit tall), clipped to `clip`.
#[allow(clippy::too_many_arguments)]
pub fn draw_pose_at(
    img: &mut RgbaImage,
    k: &KeyPose,
    view: PoseView,
    mirror: bool,
    clip: (u32, u32, u32, u32),
    cx: f32,
    ground: f32,
    s: f32,
    stick: f32,
    weapon: bool,
) {
    let (pts, tip) = project_pose(k, view, mirror);
    let to_px = |(x, y): (f32, f32)| (cx + x * s, ground + y * s);
    for (i, (a, b)) in LIMBS.iter().enumerate() {
        if let (Some(pa), Some(pb)) = (pts[*a], pts[*b]) {
            let c = COLORS[i];
            let dim = [(c[0] as f32 * 0.6) as u8, (c[1] as f32 * 0.6) as u8, (c[2] as f32 * 0.6) as u8];
            stroke(img, clip, to_px(pa), to_px(pb), stick, dim);
        }
    }
    if weapon {
        if let Some(wr) = pts[4] {
            stroke(img, clip, to_px(wr), to_px(tip), (stick * 0.6).max(1.5), [235, 235, 235]);
        }
    }
    for (i, p) in pts.iter().enumerate() {
        if let Some(p) = p {
            let (x, y) = to_px(*p);
            stamp_disc(img, clip, x, y, stick * 1.1, COLORS[i]);
        }
    }
}

/// Render a whole template as a `cols x rows` grid of OpenPose skeletons on black.
pub fn render_pose_sheet(
    keys: &[KeyPose],
    view: PoseView,
    mirror: bool,
    cols: u32,
    rows: u32,
    cell_w: u32,
    cell_h: u32,
    weapon: bool,
) -> RgbaImage {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let mut img = RgbaImage::from_pixel(cols * cell_w, rows * cell_h, Rgba([0, 0, 0, 255]));
    for (i, k) in keys.iter().enumerate().take((cols * rows) as usize) {
        let c = i as u32 % cols;
        let r = i as u32 / cols;
        draw_pose(&mut img, k, view, mirror, c * cell_w, r * cell_h, cell_w, cell_h, weapon);
    }
    img
}

/// Grid used for a strip of `n` key poses: up to 4 per row.
pub fn key_grid(n: usize) -> (u32, u32) {
    let n = n.max(1) as u32;
    let cols = n.min(4);
    (cols, n.div_ceil(cols))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(img: &RgbaImage, x0: u32, x1: u32) -> usize {
        img.enumerate_pixels()
            .filter(|(x, _, p)| *x >= x0 && *x < x1 && (p[0] > 0 || p[1] > 0 || p[2] > 0))
            .count()
    }

    #[test]
    fn every_template_has_named_keys_and_holds() {
        for t in TEMPLATES {
            assert!(t.keys.len() >= 3, "{} needs at least 3 keys", t.id);
            assert!(t.keys.iter().all(|k| k.hold >= 1 && !k.name.is_empty()));
        }
        assert_eq!(find_template("SLASH").unwrap().id, "slash");
        assert!(find_template("nope").is_none());
    }

    #[test]
    fn action_and_prompt_pick_a_template() {
        assert_eq!(template_for_action("attack", "").id, "slash");
        assert_eq!(template_for_action("attack", "stabs with a spear").id, "thrust");
        assert_eq!(template_for_action("attack", "giant hammer smash").id, "overhead");
        assert_eq!(template_for_action("cast", "").id, "cast");
        assert_eq!(template_for_action("hurt", "").id, "hurt");
    }

    #[test]
    fn holds_become_durations() {
        let d = hold_durations(SLASH, 10);
        assert_eq!(d, vec![200, 100, 200, 100]);
    }

    #[test]
    fn rig_is_grounded_and_upright() {
        for t in TEMPLATES {
            for k in t.keys {
                let (j, _) = rig_joints(k);
                let low = j[10][1].min(j[13][1]);
                assert!((low - 0.03).abs() < 1e-4, "{} {} not grounded", t.id, k.name);
                // Neck above hips, head above neck.
                assert!(j[1][1] > j[8][1] && j[0][1] > j[1][1] - 0.05, "{} {}", t.id, k.name);
            }
        }
    }

    #[test]
    fn slash_windup_raises_the_weapon_arm_and_contact_extends_it() {
        let (wind, _) = rig_joints(&SLASH[0]);
        let (hit, _) = rig_joints(&SLASH[1]);
        // Windup: right wrist above the head.
        assert!(wind[4][1] > wind[0][1]);
        // Contact: right wrist reaches forward of the neck.
        assert!(hit[4][2] > hit[1][2] + 0.15);
        // Follow-through: wrist forward of the body and the blade tip below
        // the wrist (sword low, not raised).
        let (fol, tip) = rig_joints(&SLASH[2]);
        assert!(fol[4][2] > fol[1][2] + 0.1);
        assert!(tip[1] < fol[4][1]);
        assert!(fol[4][1] < fol[8][1] + 0.15);
    }

    #[test]
    fn every_key_has_a_prompt_cue() {
        for t in TEMPLATES {
            for k in t.keys {
                assert!(!key_cue(t.id, k.name).is_empty(), "{} / {}", t.id, k.name);
            }
        }
    }

    #[test]
    fn side_view_hides_far_face_points_and_mirror_flips_x() {
        let (pts, _) = project_pose(&SLASH[3], PoseView::Side, false);
        let visible_eyes = [pts[14], pts[15]].iter().filter(|p| p.is_some()).count();
        assert_eq!(visible_eyes, 1);
        let (m, _) = project_pose(&SLASH[3], PoseView::Side, true);
        let (a, b) = (pts[4].unwrap(), m[4].unwrap());
        assert!((a.0 + b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5);
    }

    #[test]
    fn pose_stills_are_low_crouch_and_leaning_stride() {
        let height = |k: &KeyPose| {
            let (j, _) = rig_joints(k);
            j.iter().map(|p| p[1]).fold(f32::MIN, f32::max)
        };
        let stand = kp("stand", 0.0, 0.0, (0.0, 5.0, 0.0), (0.0, 5.0, 0.0), (0.0, 0.0), (0.0, 0.0), 1);
        let (crouch, cue) = pose_still("crouch").unwrap();
        assert!(cue.contains("deep crouch"));
        assert!(height(&crouch) < height(&stand) * 0.75, "{} vs {}", height(&crouch), height(&stand));
        let (run, _) = pose_still("Run").unwrap();
        let (pts, _) = project_pose(&run, PoseView::Side, false);
        // Side view: neck ahead of the hips (leaning toward +x), feet apart.
        let (neck, hip) = (pts[1].unwrap(), pts[8].unwrap());
        assert!(neck.0 > hip.0 + 0.05);
        assert!((pts[10].unwrap().0 - pts[13].unwrap().0).abs() > 0.2);
        assert!(pose_still("slash").is_none());
        let rc = pose_height_ratio(&crouch, PoseView::Side);
        let rr = pose_height_ratio(&run, PoseView::Side);
        assert!((0.5..0.8).contains(&rc), "crouch {rc}");
        assert!((0.8..1.0).contains(&rr), "run {rr}");
        // The crouch's head drops and moves forward of the standing head.
        let (sx, sy) = pose_head_top(&standing_pose(), PoseView::Side);
        let (hx, hy) = pose_head_top(&crouch, PoseView::Side);
        assert!(hy > sy + 0.2 && hx > sx, "{hx},{hy} vs {sx},{sy}");
        // draw_pose_at puts the feet at the given ground line.
        let mut img = RgbaImage::from_pixel(200, 200, Rgba([0, 0, 0, 255]));
        draw_pose_at(&mut img, &stand, PoseView::Side, false, (0, 0, 200, 200), 100.0, 180.0, 150.0, 2.0, false);
        let lowest = (0..200).rev().find(|&y| (0..200).any(|x| img.get_pixel(x, y)[0] > 0 || img.get_pixel(x, y)[1] > 0 || img.get_pixel(x, y)[2] > 0)).unwrap();
        assert!((174..=182).contains(&lowest), "{lowest}");
    }

    #[test]
    fn pose_sheet_draws_each_key_in_its_own_cell() {
        let (cols, rows) = key_grid(SLASH.len());
        assert_eq!((cols, rows), (4, 1));
        let img = render_pose_sheet(SLASH, PoseView::Side, false, cols, rows, 96, 128, true);
        assert_eq!(img.dimensions(), (384, 128));
        for c in 0..4 {
            assert!(lit(&img, c * 96, (c + 1) * 96) > 150, "cell {c} is empty");
        }
        assert_eq!(key_grid(6), (4, 2));
    }
}
