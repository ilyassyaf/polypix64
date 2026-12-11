//! Zero-GPU procedural retro SFX synthesizer.
//!
//! A small, deterministic, sfxr-style synth: one oscillator (square / saw /
//! triangle / sine / noise) with pitch slide, vibrato, arpeggio, duty sweep,
//! a punchy attack/sustain/decay envelope, one-pole low/high-pass filters,
//! bit-crush and sample-rate reduction. Every sound is fully described by an
//! [`SfxParams`] value, so presets and seeds are reproducible across CLI, MCP
//! and REST.

use anyhow::{bail, Context, Result};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const MAX_DURATION_S: f32 = 5.0;
pub const MAX_VARIANTS: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wave {
    Square,
    Saw,
    Triangle,
    Sine,
    Noise,
}

/// Full description of one sound. All times are in seconds, frequencies in Hz.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SfxParams {
    pub wave: Wave,
    pub sample_rate: u32,
    /// Start pitch.
    pub base_freq: f32,
    /// Pitch slide in octaves per second (negative = falling).
    pub freq_slide: f32,
    /// Change of `freq_slide` per second (curves the slide).
    pub freq_accel: f32,
    /// Pitch floor; the sound stops when a falling slide passes it (0 = off).
    pub min_freq: f32,
    pub vibrato_depth: f32,
    pub vibrato_speed: f32,
    /// Pitch multiplier applied once after `arp_time` (1 = off).
    pub arp_mult: f32,
    pub arp_time: f32,
    /// Square-wave duty cycle (0.05..0.95).
    pub duty: f32,
    /// Duty change per second.
    pub duty_sweep: f32,
    pub attack: f32,
    pub sustain: f32,
    /// Extra loudness at the start of sustain (0..1).
    pub punch: f32,
    pub decay: f32,
    /// Restart pitch/arp every N seconds (0 = off).
    pub repeat: f32,
    /// Low-pass cutoff (0 = off).
    pub lpf: f32,
    /// High-pass cutoff (0 = off).
    pub hpf: f32,
    /// Bit depth for crush (0 = off, else 2..16).
    pub bitcrush: u32,
    /// Hold every Nth sample (1 = off).
    pub downsample: u32,
    /// Output gain before peak normalisation (0..1).
    pub volume: f32,
    /// Noise / internal randomness seed.
    pub seed: u64,
}

impl Default for SfxParams {
    fn default() -> Self {
        Self {
            wave: Wave::Square,
            sample_rate: 44_100,
            base_freq: 440.0,
            freq_slide: 0.0,
            freq_accel: 0.0,
            min_freq: 0.0,
            vibrato_depth: 0.0,
            vibrato_speed: 0.0,
            arp_mult: 1.0,
            arp_time: 0.0,
            duty: 0.5,
            duty_sweep: 0.0,
            attack: 0.0,
            sustain: 0.1,
            punch: 0.0,
            decay: 0.2,
            repeat: 0.0,
            lpf: 0.0,
            hpf: 0.0,
            bitcrush: 0,
            downsample: 1,
            volume: 0.8,
            seed: 0,
        }
    }
}

impl SfxParams {
    pub fn duration(&self) -> f32 {
        (self.attack + self.sustain + self.decay).min(MAX_DURATION_S)
    }

    /// Clamp everything into safe ranges so user/agent supplied params can't
    /// produce NaNs, silence-forever buffers or ear-splitting output.
    pub fn sanitized(&self) -> Self {
        let mut p = self.clone();
        let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
        p.sample_rate = match p.sample_rate {
            0..=11_025 => 11_025,
            11_026..=22_050 => 22_050,
            22_051..=32_000 => 32_000,
            32_001..=44_100 => 44_100,
            _ => 48_000,
        };
        let nyq = p.sample_rate as f32 * 0.45;
        p.base_freq = fin(p.base_freq, 440.0).clamp(20.0, nyq);
        p.freq_slide = fin(p.freq_slide, 0.0).clamp(-40.0, 40.0);
        p.freq_accel = fin(p.freq_accel, 0.0).clamp(-200.0, 200.0);
        p.min_freq = fin(p.min_freq, 0.0).clamp(0.0, nyq);
        p.vibrato_depth = fin(p.vibrato_depth, 0.0).clamp(0.0, 1.0);
        p.vibrato_speed = fin(p.vibrato_speed, 0.0).clamp(0.0, 60.0);
        p.arp_mult = fin(p.arp_mult, 1.0).clamp(0.25, 4.0);
        p.arp_time = fin(p.arp_time, 0.0).clamp(0.0, MAX_DURATION_S);
        p.duty = fin(p.duty, 0.5).clamp(0.05, 0.95);
        p.duty_sweep = fin(p.duty_sweep, 0.0).clamp(-4.0, 4.0);
        p.attack = fin(p.attack, 0.0).clamp(0.0, MAX_DURATION_S);
        p.sustain = fin(p.sustain, 0.1).clamp(0.0, MAX_DURATION_S);
        p.punch = fin(p.punch, 0.0).clamp(0.0, 1.0);
        p.decay = fin(p.decay, 0.2).clamp(0.0, MAX_DURATION_S);
        if p.attack + p.sustain + p.decay < 0.01 {
            p.sustain = 0.01;
        }
        p.repeat = fin(p.repeat, 0.0).clamp(0.0, MAX_DURATION_S);
        p.lpf = fin(p.lpf, 0.0).clamp(0.0, nyq);
        p.hpf = fin(p.hpf, 0.0).clamp(0.0, nyq);
        p.bitcrush = if p.bitcrush == 0 { 0 } else { p.bitcrush.clamp(2, 16) };
        p.downsample = p.downsample.clamp(1, 32);
        p.volume = fin(p.volume, 0.8).clamp(0.0, 1.0);
        p
    }
}

// ---------------------------------------------------------------------------
// Synthesis
// ---------------------------------------------------------------------------

/// Render params to mono f32 samples in -1..1, peak-normalised to -1 dBFS.
pub fn render(params: &SfxParams) -> Vec<f32> {
    let p = params.sanitized();
    let sr = p.sample_rate as f32;
    let dt = 1.0 / sr;
    let total = (p.duration() * sr).ceil() as usize;
    let mut out = Vec::with_capacity(total);

    let mut rng = StdRng::seed_from_u64(p.seed ^ 0x5F3_7A1C);
    let mut noise_buf = [0f32; 32];
    for v in noise_buf.iter_mut() {
        *v = rng.gen_range(-1.0..1.0);
    }

    let mut phase = 0f32; // 0..1 within one period
    let mut freq = p.base_freq;
    let mut slide = p.freq_slide;
    let mut arp_done = false;
    let mut duty = p.duty;
    let mut since_repeat = 0f32;
    let mut lp_state = 0f32;
    let mut hp_prev_in = 0f32;
    let mut hp_state = 0f32;
    let lp_alpha = if p.lpf > 0.0 {
        let rc = 1.0 / (std::f32::consts::TAU * p.lpf);
        dt / (rc + dt)
    } else {
        1.0
    };
    let hp_alpha = if p.hpf > 0.0 {
        let rc = 1.0 / (std::f32::consts::TAU * p.hpf);
        rc / (rc + dt)
    } else {
        1.0
    };
    let mut held = 0f32;

    for i in 0..total {
        let t = i as f32 * dt;

        // Repeat: restart pitch-related state.
        if p.repeat > 0.0 {
            since_repeat += dt;
            if since_repeat >= p.repeat {
                since_repeat = 0.0;
                freq = p.base_freq;
                slide = p.freq_slide;
                arp_done = false;
            }
        }
        let local_t = if p.repeat > 0.0 { since_repeat } else { t };

        if !arp_done && p.arp_time > 0.0 && local_t >= p.arp_time {
            freq *= p.arp_mult;
            arp_done = true;
        }
        slide += p.freq_accel * dt;
        freq *= (slide * dt).exp2();
        if p.min_freq > 0.0 && freq < p.min_freq && slide < 0.0 {
            break;
        }
        freq = freq.clamp(10.0, sr * 0.45);

        let vib = if p.vibrato_depth > 0.0 {
            1.0 + p.vibrato_depth * 0.5 * (std::f32::consts::TAU * p.vibrato_speed * t).sin()
        } else {
            1.0
        };
        duty = (duty + p.duty_sweep * dt).clamp(0.05, 0.95);

        let step = freq * vib * dt;
        phase += step;
        if phase >= 1.0 {
            phase -= phase.floor();
            if p.wave == Wave::Noise {
                for v in noise_buf.iter_mut() {
                    *v = rng.gen_range(-1.0..1.0);
                }
            }
        }

        let raw = match p.wave {
            Wave::Square => {
                if phase < duty {
                    0.5
                } else {
                    -0.5
                }
            }
            Wave::Saw => 1.0 - 2.0 * phase,
            Wave::Triangle => {
                if phase < 0.5 {
                    4.0 * phase - 1.0
                } else {
                    3.0 - 4.0 * phase
                }
            }
            Wave::Sine => (std::f32::consts::TAU * phase).sin(),
            Wave::Noise => noise_buf[((phase * 32.0) as usize).min(31)],
        };

        // Filters.
        lp_state += lp_alpha * (raw - lp_state);
        let lp = if p.lpf > 0.0 { lp_state } else { raw };
        let hp = if p.hpf > 0.0 {
            hp_state = hp_alpha * (hp_state + lp - hp_prev_in);
            hp_prev_in = lp;
            hp_state
        } else {
            lp
        };

        // Envelope.
        let env = if t < p.attack {
            t / p.attack.max(1e-6)
        } else if t < p.attack + p.sustain {
            let s = (t - p.attack) / p.sustain.max(1e-6);
            1.0 + p.punch * 2.0 * (1.0 - s)
        } else {
            let d = (t - p.attack - p.sustain) / p.decay.max(1e-6);
            (1.0 - d).max(0.0)
        };

        let mut s = hp * env;

        // Sample-rate reduction.
        if p.downsample > 1 {
            if i % p.downsample as usize == 0 {
                held = s;
            }
            s = held;
        }
        // Bit-crush.
        if p.bitcrush > 0 {
            let levels = (1u32 << (p.bitcrush - 1)) as f32;
            s = (s * levels).round() / levels;
        }
        out.push(s);
    }

    normalize(&mut out, 0.891 * p.volume); // -1 dBFS * volume
    trim_tail(&mut out, p.sample_rate);
    out
}

fn normalize(buf: &mut [f32], target: f32) {
    let peak = buf.iter().fold(0f32, |m, v| m.max(v.abs()));
    if peak > 1e-6 {
        let g = target / peak;
        for v in buf.iter_mut() {
            *v = (*v * g).clamp(-1.0, 1.0);
        }
    }
}

/// Drop trailing near-silence and add a 5 ms fade so there are no clicks.
fn trim_tail(buf: &mut Vec<f32>, sr: u32) {
    let thresh = 0.002;
    if let Some(last) = buf.iter().rposition(|v| v.abs() > thresh) {
        buf.truncate(last + 1);
    } else {
        buf.clear();
        return;
    }
    let fade = ((sr as f32 * 0.005) as usize).min(buf.len());
    let n = buf.len();
    for k in 0..fade {
        buf[n - fade + k] *= 1.0 - (k as f32 + 1.0) / fade as f32;
    }
}

/// Encode mono f32 samples as a 16-bit PCM WAV file.
pub fn encode_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&sample_rate.to_le_bytes());
    w.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        w.extend_from_slice(&v.to_le_bytes());
    }
    w
}

// ---------------------------------------------------------------------------
// Presets
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct SfxPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub desc: &'static str,
    /// Prompt keywords that select this preset.
    pub keywords: &'static [&'static str],
}

pub const PRESETS: &[SfxPreset] = &[
    SfxPreset { id: "coin", name: "Coin", category: "pickups", desc: "Bright two-note coin chime.", keywords: &["coin", "money", "gold", "gem", "rupee", "chime", "ding"] },
    SfxPreset { id: "pickup", name: "Item Pickup", category: "pickups", desc: "Quick rising item collect blip.", keywords: &["pickup", "pick up", "collect", "item", "grab", "loot"] },
    SfxPreset { id: "powerup", name: "Power-Up", category: "pickups", desc: "Rising arpeggiated power-up sweep.", keywords: &["powerup", "power up", "power-up", "upgrade", "level up", "levelup", "buff"] },
    SfxPreset { id: "jump", name: "Jump", category: "movement", desc: "Springy rising square jump.", keywords: &["jump", "hop", "bounce", "spring"] },
    SfxPreset { id: "footstep", name: "Footstep", category: "movement", desc: "Short soft filtered-noise step.", keywords: &["footstep", "step", "walk", "run", "foot"] },
    SfxPreset { id: "swing", name: "Swing / Whoosh", category: "combat", desc: "Filtered noise whoosh for melee swings.", keywords: &["swing", "whoosh", "swoosh", "slash", "swipe", "dash"] },
    SfxPreset { id: "hit", name: "Hit", category: "combat", desc: "Punchy noise impact.", keywords: &["hit", "impact", "punch", "strike", "smack", "thud"] },
    SfxPreset { id: "crit", name: "Critical Hit", category: "combat", desc: "Heavier impact with a bright crack on top.", keywords: &["crit", "critical", "heavy hit", "smash"] },
    SfxPreset { id: "hurt", name: "Hurt", category: "combat", desc: "Falling buzzy player-damage sound.", keywords: &["hurt", "damage", "ouch", "pain", "injur"] },
    SfxPreset { id: "death", name: "Death", category: "combat", desc: "Long falling wobble for defeat.", keywords: &["death", "die", "dead", "defeat", "game over", "gameover", "ko"] },
    SfxPreset { id: "explosion", name: "Explosion", category: "explosions", desc: "Rumbling noise burst with falling pitch.", keywords: &["explosion", "explode", "boom", "blast", "bomb", "kaboom"] },
    SfxPreset { id: "laser", name: "Laser Shot", category: "projectiles", desc: "Classic falling-pitch zap shot.", keywords: &["laser", "shoot", "shot", "pew", "blaster", "gun", "fire bullet", "projectile"] },
    SfxPreset { id: "fireball", name: "Fireball", category: "magic", desc: "Roaring low noise whoosh with crackle.", keywords: &["fireball", "fire", "flame", "burn", "ignite", "torch"] },
    SfxPreset { id: "freeze", name: "Freeze", category: "magic", desc: "Glassy high shimmer for ice spells.", keywords: &["freeze", "ice", "frost", "frozen", "cold", "crystal", "shatter"] },
    SfxPreset { id: "zap", name: "Zap", category: "magic", desc: "Crackling electric buzz.", keywords: &["zap", "lightning", "electric", "shock", "thunder", "spark", "bolt"] },
    SfxPreset { id: "heal", name: "Heal", category: "magic", desc: "Soft rising sine sparkle.", keywords: &["heal", "cure", "restore", "holy", "regen", "potion", "sparkle"] },
    SfxPreset { id: "splash", name: "Splash", category: "nature", desc: "Watery filtered noise splash.", keywords: &["splash", "water", "drop", "swim", "bubble", "liquid"] },
    SfxPreset { id: "blip", name: "Menu Blip", category: "ui", desc: "Tiny cursor-move blip.", keywords: &["blip", "menu", "cursor", "select", "hover", "tick", "beep", "click", "ui"] },
    SfxPreset { id: "confirm", name: "Confirm", category: "ui", desc: "Two-step rising confirm tone.", keywords: &["confirm", "accept", "ok", "start", "yes", "success"] },
    SfxPreset { id: "cancel", name: "Cancel", category: "ui", desc: "Two-step falling back/cancel tone.", keywords: &["cancel", "back", "no", "deny", "error", "wrong", "fail"] },
];

pub fn preset_catalog_json() -> Vec<Value> {
    PRESETS
        .iter()
        .map(|p| json!({ "id": p.id, "name": p.name, "category": p.category, "desc": p.desc }))
        .collect()
}

fn find_preset(id: &str) -> Option<&'static SfxPreset> {
    let id = id.trim().to_ascii_lowercase();
    PRESETS.iter().find(|p| p.id == id)
}

/// Base params for a preset with seeded variation (`variation` 0..1).
pub fn preset_params(id: &str, seed: u64, variation: f32) -> Result<SfxParams> {
    let preset = find_preset(id).with_context(|| {
        format!(
            "unknown SFX preset '{id}'. Available: {}",
            PRESETS.iter().map(|p| p.id).collect::<Vec<_>>().join(", ")
        )
    })?;
    let mut r = StdRng::seed_from_u64(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA5A5);
    let v = variation.clamp(0.0, 1.0);
    // Jitter helper: multiply by a factor in [1-amt*v, 1+amt*v].
    let mut j = |x: f32, amt: f32| x * (1.0 + r.gen_range(-1.0f32..1.0) * amt * v);
    let base = SfxParams { seed, ..SfxParams::default() };
    let p = match preset.id {
        "coin" => SfxParams { wave: Wave::Square, base_freq: j(990.0, 0.15), duty: j(0.5, 0.3), sustain: j(0.06, 0.3), punch: 0.4, decay: j(0.3, 0.3), arp_mult: j(1.33, 0.1), arp_time: j(0.06, 0.3), ..base },
        "pickup" => SfxParams { wave: Wave::Square, base_freq: j(620.0, 0.2), freq_slide: j(4.0, 0.4), duty: j(0.25, 0.4), sustain: j(0.05, 0.3), punch: 0.3, decay: j(0.12, 0.3), ..base },
        "powerup" => SfxParams { wave: Wave::Square, base_freq: j(300.0, 0.2), freq_slide: j(3.0, 0.3), duty: 0.35, duty_sweep: j(-0.6, 0.4), sustain: j(0.25, 0.3), decay: j(0.25, 0.3), repeat: j(0.1, 0.25), vibrato_depth: 0.05, vibrato_speed: 18.0, ..base },
        "jump" => SfxParams { wave: Wave::Square, base_freq: j(260.0, 0.2), freq_slide: j(5.0, 0.3), duty: j(0.3, 0.4), sustain: j(0.08, 0.3), decay: j(0.14, 0.3), lpf: 6000.0, ..base },
        "footstep" => SfxParams { wave: Wave::Noise, base_freq: j(900.0, 0.3), sustain: j(0.015, 0.3), decay: j(0.06, 0.3), lpf: j(1800.0, 0.3), hpf: 120.0, volume: 0.6, ..base },
        "swing" => SfxParams { wave: Wave::Noise, base_freq: j(2400.0, 0.2), freq_slide: j(-3.0, 0.3), attack: j(0.03, 0.3), sustain: j(0.06, 0.3), decay: j(0.12, 0.3), lpf: j(3500.0, 0.3), hpf: 400.0, ..base },
        "hit" => SfxParams { wave: Wave::Noise, base_freq: j(1400.0, 0.3), freq_slide: j(-4.0, 0.3), sustain: j(0.03, 0.3), punch: j(0.6, 0.3), decay: j(0.15, 0.3), lpf: 5000.0, ..base },
        "crit" => SfxParams { wave: Wave::Noise, base_freq: j(2200.0, 0.2), freq_slide: j(-5.0, 0.3), sustain: j(0.05, 0.3), punch: 0.9, decay: j(0.25, 0.3), arp_mult: 0.5, arp_time: j(0.03, 0.3), bitcrush: 8, ..base },
        "hurt" => SfxParams { wave: Wave::Saw, base_freq: j(520.0, 0.2), freq_slide: j(-5.0, 0.3), sustain: j(0.05, 0.3), punch: 0.4, decay: j(0.18, 0.3), lpf: 4000.0, ..base },
        "death" => SfxParams { wave: Wave::Square, base_freq: j(440.0, 0.2), freq_slide: j(-1.4, 0.3), duty: 0.4, sustain: j(0.4, 0.2), decay: j(0.6, 0.2), vibrato_depth: j(0.25, 0.3), vibrato_speed: j(10.0, 0.3), ..base },
        "explosion" => SfxParams { wave: Wave::Noise, base_freq: j(500.0, 0.3), freq_slide: j(-1.5, 0.3), sustain: j(0.15, 0.3), punch: j(0.7, 0.3), decay: j(0.7, 0.3), lpf: j(2500.0, 0.3), ..base },
        "laser" => SfxParams { wave: Wave::Square, base_freq: j(1500.0, 0.25), freq_slide: j(-9.0, 0.3), duty: j(0.25, 0.4), duty_sweep: 0.8, sustain: j(0.06, 0.3), decay: j(0.12, 0.3), ..base },
        "fireball" => SfxParams { wave: Wave::Noise, base_freq: j(300.0, 0.3), freq_slide: j(0.8, 0.5), attack: j(0.04, 0.3), sustain: j(0.2, 0.3), punch: 0.3, decay: j(0.35, 0.3), lpf: j(1600.0, 0.3), vibrato_depth: 0.3, vibrato_speed: 22.0, ..base },
        "freeze" => SfxParams { wave: Wave::Triangle, base_freq: j(1800.0, 0.2), freq_slide: j(-0.5, 0.5), sustain: j(0.12, 0.3), decay: j(0.4, 0.3), vibrato_depth: j(0.08, 0.3), vibrato_speed: j(30.0, 0.3), arp_mult: 1.5, arp_time: j(0.05, 0.3), hpf: 600.0, ..base },
        "zap" => SfxParams { wave: Wave::Saw, base_freq: j(180.0, 0.3), freq_slide: j(-0.5, 0.5), sustain: j(0.12, 0.3), punch: 0.5, decay: j(0.15, 0.3), vibrato_depth: j(0.7, 0.2), vibrato_speed: j(45.0, 0.2), bitcrush: 6, ..base },
        "heal" => SfxParams { wave: Wave::Sine, base_freq: j(520.0, 0.2), freq_slide: j(1.6, 0.3), attack: j(0.05, 0.3), sustain: j(0.2, 0.3), decay: j(0.35, 0.3), vibrato_depth: 0.06, vibrato_speed: 14.0, repeat: j(0.16, 0.2), ..base },
        "splash" => SfxParams { wave: Wave::Noise, base_freq: j(1100.0, 0.3), freq_slide: j(-1.0, 0.4), attack: 0.01, sustain: j(0.05, 0.3), punch: 0.3, decay: j(0.3, 0.3), lpf: j(2600.0, 0.3), hpf: 300.0, ..base },
        "blip" => SfxParams { wave: Wave::Square, base_freq: j(1200.0, 0.15), duty: 0.5, sustain: j(0.025, 0.3), decay: j(0.03, 0.3), volume: 0.6, ..base },
        "confirm" => SfxParams { wave: Wave::Square, base_freq: j(660.0, 0.1), duty: 0.5, sustain: j(0.09, 0.2), decay: j(0.12, 0.2), arp_mult: 1.5, arp_time: j(0.06, 0.2), ..base },
        "cancel" => SfxParams { wave: Wave::Square, base_freq: j(500.0, 0.1), duty: 0.5, sustain: j(0.09, 0.2), decay: j(0.12, 0.2), arp_mult: 0.7, arp_time: j(0.06, 0.2), ..base },
        _ => unreachable!(),
    };
    Ok(p.sanitized())
}

// ---------------------------------------------------------------------------
// Prompt -> params
// ---------------------------------------------------------------------------

/// Normalise a prompt to " word word " so keywords can match on word boundaries.
fn normalize_prompt(prompt: &str) -> String {
    let mut out = String::from(" ");
    for c in prompt.to_ascii_lowercase().chars() {
        out.push(if c.is_ascii_alphanumeric() || c == '-' { c } else { ' ' });
    }
    out.push(' ');
    out
}

/// Position of `kw` in a normalised prompt. Keywords must start on a word
/// boundary; keywords of 3 letters or fewer must also end on one, so "ui"
/// doesn't fire inside "quick" while "explode" still matches "exploded".
fn find_word(text: &str, kw: &str) -> Option<usize> {
    let needle = if kw.len() <= 3 { format!(" {kw} ") } else { format!(" {kw}") };
    text.find(&needle)
}

/// Pick the preset whose keywords best match a free-text prompt.
pub fn match_preset(prompt: &str) -> &'static SfxPreset {
    let text = normalize_prompt(prompt);
    // Score: most keyword hits, then the earliest mention, then the longest keyword.
    let mut best: Option<(&SfxPreset, (usize, i64, usize))> = None;
    for p in PRESETS {
        let hits: Vec<(usize, usize)> = p
            .keywords
            .iter()
            .filter_map(|k| find_word(&text, k).map(|pos| (pos, k.len())))
            .collect();
        if hits.is_empty() {
            continue;
        }
        let first = hits.iter().map(|h| h.0).min().unwrap_or(0) as i64;
        let longest = hits.iter().map(|h| h.1).max().unwrap_or(0);
        let score = (hits.len(), -first, longest);
        if best.map(|(_, s)| score > s).unwrap_or(true) {
            best = Some((p, score));
        }
    }
    best.map(|(p, _)| p).unwrap_or(&PRESETS[17]) // blip
}

/// Apply descriptive modifiers from the prompt (pitch, length, texture).
pub fn apply_modifiers(p: &mut SfxParams, prompt: &str) -> Vec<&'static str> {
    let t = normalize_prompt(prompt);
    let has = |words: &[&str]| words.iter().any(|w| find_word(&t, w).is_some());
    let mut applied = Vec::new();
    if has(&["deep", "low", "big", "heavy", "huge", "giant", "boss", "bass"]) {
        p.base_freq *= 0.55;
        p.min_freq *= 0.55;
        p.decay *= 1.3;
        applied.push("lower");
    }
    if has(&["high", "small", "tiny", "little", "squeak"]) {
        p.base_freq *= 1.6;
        p.decay *= 0.8;
        applied.push("higher");
    }
    if has(&["long", "slow", "lingering", "echo"]) {
        p.sustain *= 1.6;
        p.decay *= 1.8;
        applied.push("longer");
    }
    if has(&["short", "quick", "fast", "snappy", "tight"]) {
        p.sustain *= 0.6;
        p.decay *= 0.6;
        applied.push("shorter");
    }
    if has(&["8-bit", "8bit", "nes", "chiptune", "crunchy", "lofi", "lo-fi", "gritty"]) {
        p.bitcrush = 6;
        p.downsample = p.downsample.max(2);
        applied.push("crunchy");
    }
    if has(&["soft", "muffled", "gentle", "distant", "quiet"]) {
        p.lpf = if p.lpf > 0.0 { p.lpf.min(1500.0) } else { 1500.0 };
        p.volume *= 0.8;
        applied.push("softer");
    }
    if has(&["wobble", "warble", "shaky"]) {
        p.vibrato_depth = p.vibrato_depth.max(0.3);
        p.vibrato_speed = p.vibrato_speed.max(12.0);
        applied.push("wobble");
    }
    applied
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SfxRequest {
    pub prompt: Option<String>,
    pub preset: Option<String>,
    pub seed: Option<u64>,
    pub variants: Option<u32>,
    /// 0..1, default 0.5.
    pub variation: Option<f32>,
    pub sample_rate: Option<u32>,
    /// Full or partial SfxParams JSON merged over the preset (fields win).
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SfxResult {
    pub preset: String,
    pub modifiers: Vec<String>,
    pub params: SfxParams,
    pub duration_s: f32,
    #[serde(skip)]
    pub wav: Vec<u8>,
}

/// Resolve a request into one or more rendered sounds.
pub fn generate(req: &SfxRequest) -> Result<Vec<SfxResult>> {
    let prompt = req.prompt.clone().unwrap_or_default();
    let preset_id = match req.preset.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) => {
            find_preset(id).with_context(|| format!("unknown SFX preset '{id}'"))?;
            id.to_ascii_lowercase()
        }
        None if !prompt.trim().is_empty() => match_preset(&prompt).id.to_string(),
        None if req.params.is_some() => String::from("custom"),
        None => bail!("provide a prompt, a preset, or params"),
    };
    let variants = req.variants.unwrap_or(1).clamp(1, MAX_VARIANTS);
    let base_seed = req.seed.unwrap_or_else(|| rand::random::<u32>() as u64);
    let variation = req.variation.unwrap_or(0.5);

    let mut results = Vec::with_capacity(variants as usize);
    for k in 0..variants as u64 {
        let seed = base_seed.wrapping_add(k);
        let mut p = if preset_id == "custom" {
            SfxParams { seed, ..SfxParams::default() }
        } else {
            preset_params(&preset_id, seed, variation)?
        };
        let modifiers = apply_modifiers(&mut p, &prompt);
        if let Some(sr) = req.sample_rate {
            p.sample_rate = sr;
        }
        if let Some(over) = &req.params {
            p = merge_params(&p, over)?;
        }
        let p = p.sanitized();
        let samples = render(&p);
        let duration_s = samples.len() as f32 / p.sample_rate as f32;
        results.push(SfxResult {
            preset: preset_id.clone(),
            modifiers: modifiers.into_iter().map(String::from).collect(),
            wav: encode_wav(&samples, p.sample_rate),
            params: p,
            duration_s,
        });
    }
    Ok(results)
}

fn merge_params(base: &SfxParams, over: &Value) -> Result<SfxParams> {
    let Value::Object(over) = over else { bail!("params must be a JSON object") };
    let mut v = serde_json::to_value(base)?;
    if let Value::Object(m) = &mut v {
        for (k, val) in over {
            if !m.contains_key(k) {
                bail!("unknown SFX param '{k}'");
            }
            m.insert(k.clone(), val.clone());
        }
    }
    Ok(serde_json::from_value(v).context("invalid SFX params")?)
}

// ---------------------------------------------------------------------------
// Storage: data/sfx/<id>.wav + <id>.json
// ---------------------------------------------------------------------------

pub fn validate_sfx_id(id: &str) -> Result<String> {
    let s = id.trim();
    if s.is_empty() || s.len() > 64 {
        bail!("SFX id must be 1-64 characters");
    }
    if !s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') {
        bail!("SFX id may only contain lowercase letters, digits, '-' and '_'");
    }
    Ok(s.to_string())
}

/// Build and validate all variant save IDs upfront so invalid suffixed IDs fail before any file is written.
pub fn validate_variant_ids(base: &str, count: usize) -> Result<Vec<String>> {
    if count <= 1 {
        return Ok(vec![validate_sfx_id(base)?]);
    }
    let clean = validate_sfx_id(base)?;
    (1..=count)
        .map(|i| validate_sfx_id(&format!("{clean}-{i}")))
        .collect()
}

pub fn save_sfx(dir: &Path, id: &str, res: &SfxResult, prompt: Option<&str>) -> Result<Value> {
    let id = validate_sfx_id(id)?;
    std::fs::create_dir_all(dir)?;
    let wav_path = dir.join(format!("{id}.wav"));
    let json_path = dir.join(format!("{id}.json"));
    std::fs::write(&wav_path, &res.wav)?;
    let meta = json!({
        "id": id,
        "prompt": prompt,
        "preset": res.preset,
        "modifiers": res.modifiers,
        "duration_s": res.duration_s,
        "params": res.params,
    });
    std::fs::write(&json_path, serde_json::to_vec_pretty(&meta)?)?;
    Ok(json!({ "id": id, "wav": wav_path, "meta": json_path, "duration_s": res.duration_s, "preset": res.preset }))
}

pub fn list_saved(dir: &Path) -> Vec<Value> {
    let mut items: Vec<(String, Value)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let path: PathBuf = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    let id = v["id"].as_str().unwrap_or_default().to_string();
                    items.push((id, json!({
                        "id": v["id"], "preset": v["preset"], "prompt": v["prompt"], "duration_s": v["duration_s"],
                    })));
                }
            }
        }
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items.into_iter().map(|(_, v)| v).collect()
}

/// Make a file-safe id from a prompt, e.g. "Big coin pickup!" -> "big-coin-pickup".
pub fn slug_from(text: &str) -> String {
    let mut s = String::new();
    for c in text.to_ascii_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-');
    let s: String = s.chars().take(48).collect();
    if s.is_empty() { "sfx".into() } else { s.trim_end_matches('-').to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_renders_audible_bounded_audio() {
        for p in PRESETS {
            for seed in 0..3 {
                let params = preset_params(p.id, seed, 1.0).unwrap();
                let s = render(&params);
                assert!(!s.is_empty(), "{} rendered silence", p.id);
                assert!(s.len() as f32 / params.sample_rate as f32 <= MAX_DURATION_S + 0.01);
                let peak = s.iter().fold(0f32, |m, v| m.max(v.abs()));
                assert!(peak > 0.5 && peak <= 1.0, "{} peak {peak}", p.id);
                assert!(s.iter().all(|v| v.is_finite()));
            }
        }
    }

    #[test]
    fn same_seed_is_deterministic_and_seeds_differ() {
        let a = render(&preset_params("explosion", 7, 0.5).unwrap());
        let b = render(&preset_params("explosion", 7, 0.5).unwrap());
        let c = render(&preset_params("explosion", 8, 0.5).unwrap());
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn prompt_matching_and_modifiers() {
        assert_eq!(match_preset("big heavy explosion").id, "explosion");
        assert_eq!(match_preset("Coin pickup").id, "coin");
        assert_eq!(match_preset("critical heavy hit").id, "crit");
        assert_eq!(match_preset("ice spell").id, "freeze");
        assert_eq!(match_preset("qwerty").id, "blip");
        assert_eq!(match_preset("sword hit").id, "hit");
        assert_eq!(match_preset("quick coin pickup").id, "coin");
        assert_eq!(match_preset("Explosions!").id, "explosion");
        let mut q = preset_params("coin", 1, 0.0).unwrap();
        assert!(!apply_modifiers(&mut q, "slow glowing darkness").contains(&"lower"));
        assert_eq!(match_preset("sword slash").id, "swing");
        let mut p = preset_params("coin", 1, 0.0).unwrap();
        let f0 = p.base_freq;
        let mods = apply_modifiers(&mut p, "deep 8-bit coin");
        assert!(mods.contains(&"lower") && mods.contains(&"crunchy"));
        assert!(p.base_freq < f0 && p.bitcrush == 6);
    }

    #[test]
    fn wav_header_is_valid() {
        let wav = encode_wav(&[0.0, 0.5, -0.5], 22_050);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 22_050);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 6);
        assert_eq!(wav.len(), 44 + 6);
    }

    #[test]
    fn generate_variants_params_override_and_errors() {
        let req = SfxRequest {
            prompt: Some("laser".into()),
            seed: Some(10),
            variants: Some(3),
            params: Some(json!({ "sample_rate": 22050, "bitcrush": 4 })),
            ..Default::default()
        };
        let out = generate(&req).unwrap();
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|r| r.preset == "laser" && r.params.sample_rate == 22_050 && r.params.bitcrush == 4));
        assert_ne!(out[0].wav, out[1].wav);

        let bad = SfxRequest { preset: Some("nope".into()), ..Default::default() };
        assert!(generate(&bad).is_err());
        let bad = SfxRequest { prompt: Some("coin".into()), params: Some(json!({ "bogus": 1 })), ..Default::default() };
        assert!(generate(&bad).is_err());
        assert!(generate(&SfxRequest::default()).is_err());
    }

    #[test]
    fn sanitize_rejects_nonsense() {
        let p = SfxParams { base_freq: f32::NAN, sustain: 99.0, decay: 99.0, attack: 99.0, bitcrush: 1, ..Default::default() }.sanitized();
        assert_eq!(p.base_freq, 440.0);
        assert!(p.duration() <= MAX_DURATION_S);
        assert_eq!(p.bitcrush, 2);
    }

    #[test]
    fn save_and_list_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let r = generate(&SfxRequest { preset: Some("coin".into()), seed: Some(1), ..Default::default() }).unwrap();
        save_sfx(dir.path(), "my-coin", &r[0], Some("coin")).unwrap();
        assert!(dir.path().join("my-coin.wav").exists());
        let list = list_saved(dir.path());
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["preset"], "coin");
        assert!(save_sfx(dir.path(), "../evil", &r[0], None).is_err());
        assert_eq!(slug_from("Big coin pickup!"), "big-coin-pickup");
    }

    #[test]
    fn volume_and_soft_modifier_scale_output_peak() {
        let mut loud = preset_params("coin", 1, 0.0).unwrap();
        loud.volume = 1.0;
        let mut quiet = loud.clone();
        quiet.volume = 0.4;
        let peak = |buf: &[f32]| buf.iter().fold(0f32, |m, v| m.max(v.abs()));
        let p_loud = peak(&render(&loud));
        let p_quiet = peak(&render(&quiet));
        assert!(p_quiet < p_loud * 0.5, "expected volume 0.4 peak ({p_quiet}) < 0.5 * {p_loud}");

        let normal = generate(&SfxRequest {
            prompt: Some("coin".into()),
            seed: Some(1),
            variation: Some(0.0),
            ..Default::default()
        })
        .unwrap();
        let soft = generate(&SfxRequest {
            prompt: Some("soft coin".into()),
            seed: Some(1),
            variation: Some(0.0),
            ..Default::default()
        })
        .unwrap();
        let s_normal = SfxParams { seed: normal[0].params.seed, ..normal[0].params.clone() };
        let s_soft = soft[0].params.clone();
        assert!(peak(&render(&s_soft)) < peak(&render(&s_normal)));
    }

    #[test]
    fn min_freq_stops_downward_freq_accel() {
        let p = SfxParams {
            base_freq: 600.0,
            freq_slide: 0.0,
            freq_accel: -30.0,
            min_freq: 200.0,
            sustain: 2.0,
            decay: 0.5,
            ..Default::default()
        };
        let samples = render(&p);
        let dur_s = samples.len() as f32 / p.sample_rate as f32;
        assert!(dur_s < 1.0, "expected downward freq_accel to hit min_freq early, got {dur_s}s");
    }

    #[test]
    fn validate_variant_ids_checks_suffixed_length_upfront() {
        let max64 = "a".repeat(64);
        assert_eq!(validate_variant_ids(&max64, 1).unwrap(), vec![max64.clone()]);
        assert!(validate_variant_ids(&max64, 2).is_err());
    }
}
