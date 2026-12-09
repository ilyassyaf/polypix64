// Built-in procedural VFX catalog, palette ramps, and authoring templates.
export const VFX_CATEGORIES = [
  { id: 'all', label: 'All' },
  { id: 'fire', label: 'Fire' },
  { id: 'explosions', label: 'Explosions' },
  { id: 'melee', label: 'Melee' },
  { id: 'impacts', label: 'Impacts' },
  { id: 'ice', label: 'Ice' },
  { id: 'lightning', label: 'Lightning' },
  { id: 'water', label: 'Water' },
  { id: 'arcane', label: 'Arcane' },
  { id: 'holy', label: 'Holy' },
  { id: 'shadow', label: 'Shadow' },
  { id: 'status', label: 'Status' },
  { id: 'pickups', label: 'Pickups' },
  { id: 'weather', label: 'Weather' },
  { id: 'nature', label: 'Nature' },
  { id: 'custom', label: 'Custom' },
];

export const BUILTIN_VFX = [
  { id: 'fire/campfire', name: 'Campfire', category: 'fire', loop: true, desc: 'Crackling campfire with rising embers and warm ground glow.' },
  { id: 'fire/torch', name: 'Torch Flame', category: 'fire', loop: true, desc: 'Looping flickering torch flame with sparks.' },
  { id: 'fire/fireball', name: 'Fireball', category: 'fire', loop: false, desc: 'Blazing fireball projectile burst with smoke trail.' },
  { id: 'explosions/small-explosion', name: 'Small Explosion', category: 'explosions', loop: false, desc: 'Snappy pixel explosion with fire puffs, smoke column, and sparks.' },
  { id: 'explosions/smoke-bomb', name: 'Smoke Bomb', category: 'explosions', loop: false, desc: 'Puffing smoke cloud burst for stealth or vanish effects.' },
  { id: 'melee/sword-slash', name: 'Sword Slash', category: 'melee', loop: false, desc: 'Tilted crescent slash with trailing glint and sparks.' },
  { id: 'melee/spin-slash', name: 'Spin Slash', category: 'melee', loop: false, desc: '360-degree whirlwind melee arc.' },
  { id: 'impacts/hit-spark', name: 'Hit Spark', category: 'impacts', loop: false, desc: 'Crisp directional impact flash and flying sparks.' },
  { id: 'impacts/crit-hit', name: 'Crit Hit', category: 'impacts', loop: false, desc: 'High-impact critical strike flare with shock ring.' },
  { id: 'ice/frost-nova', name: 'Frost Nova', category: 'ice', loop: false, desc: 'Expanding frost ring with faceted ice crystals.' },
  { id: 'ice/ice-crystal', name: 'Ice Crystal', category: 'ice', loop: false, desc: 'Crystalline ice spike eruption with cold shimmer.' },
  { id: 'lightning/chain-lightning', name: 'Chain Lightning', category: 'lightning', loop: false, desc: 'Forking electric arc with bright core and ground flash.' },
  { id: 'lightning/lightning-strike', name: 'Lightning Strike', category: 'lightning', loop: false, desc: 'Vertical thunderbolt strike with shockwave sparks.' },
  { id: 'water/splash', name: 'Water Splash', category: 'water', loop: false, desc: 'Droplet spray and surface ripple splash.' },
  { id: 'water/bubbles', name: 'Bubbles', category: 'water', loop: true, desc: 'Rising pixel bubbles with specular highlights.' },
  { id: 'arcane/portal', name: 'Arcane Portal', category: 'arcane', loop: true, desc: 'Swirling dimensional vortex with floating runes.' },
  { id: 'arcane/rune-circle', name: 'Rune Circle', category: 'arcane', loop: true, desc: 'Rotating arcane sigil on the ground plane.' },
  { id: 'holy/heal', name: 'Holy Heal', category: 'holy', loop: false, desc: 'Rising golden sparkles and restorative halo.' },
  { id: 'shadow/shadow-flames', name: 'Shadow Flames', category: 'shadow', loop: true, desc: 'Dark violet cursed flames with glowing core.' },
  { id: 'status/burning', name: 'Status: Burning', category: 'status', loop: true, desc: 'Looping flame aura hugging the active sprite silhouette.' },
  { id: 'pickups/coin-spin', name: 'Coin Spin', category: 'pickups', loop: true, desc: 'Spinning pixel coin pickup with glint.' },
  { id: 'pickups/collect-burst', name: 'Collect Burst', category: 'pickups', loop: false, desc: 'Sparkling pickup burst when an item is collected.' },
  { id: 'weather/rain', name: 'Rain', category: 'weather', loop: true, desc: 'Looping diagonal rain streaks and ground splashes.' },
  { id: 'nature/poison-cloud', name: 'Poison Cloud', category: 'nature', loop: true, desc: 'Bubbling toxic mist cloud with rising spores.' },
];

export const VFX_PALETTE_PRESETS = [
  { id: 'default', name: 'Effect Default', colors: null },
  { id: 'fire', name: 'Ember Fire', colors: ['#4a1712', '#c9281f', '#f2561d', '#ff8a2a', '#ffc23d', '#ffe26b', '#ffffff'] },
  { id: 'ice', name: 'Glacier Ice', colors: ['#182d5e', '#265c9c', '#3c99d9', '#77d5f7', '#bcefff', '#e8f9ff', '#ffffff'] },
  { id: 'arcane', name: 'Arcane Violet', colors: ['#28134d', '#542399', '#8a3ee6', '#bc6eff', '#e2abff', '#f7e0ff', '#ffffff'] },
  { id: 'poison', name: 'Venom Acid', colors: ['#143018', '#225e27', '#3ba133', '#7de042', '#bdf76c', '#e9ffb8', '#ffffff'] },
  { id: 'holy', name: 'Solar Holy', colors: ['#523210', '#9c6619', '#d99e26', '#ffd24d', '#ffec8f', '#fff8cc', '#ffffff'] },
  { id: 'shadow', name: 'Void Shadow', colors: ['#0e0814', '#261436', '#4c216e', '#7f35ab', '#b868e0', '#e3b5ff', '#ffffff'] },
  { id: 'electric', name: 'Volt Cyan', colors: ['#12264f', '#1c4d96', '#268bd2', '#47d5ff', '#a8f2ff', '#e5fcff', '#ffffff'] },
  { id: 'gold', name: 'Treasure Gold', colors: ['#4a2d0b', '#875512', '#c9891d', '#f5c238', '#ffe478', '#fff5bd', '#ffffff'] },
  { id: 'blood', name: 'Crimson', colors: ['#2b080d', '#63101d', '#9e192a', '#d62d3c', '#f56767', '#ffb5b5', '#ffffff'] },
  { id: 'cyber', name: 'Cyber Neon', colors: ['#1b1140', '#541a75', '#b82599', '#ff3bd1', '#45e6ff', '#b8f7ff', '#ffffff'] },
];

export const VFX_TEMPLATES = {
  pure_loop: `import { fit, clamp, smooth, TAU, Rng, sparkle } from "pixelfx";

export const meta = {
  name: "Custom Mana Pulse",
  desc: "Seamless looping arcane pulse with orbiting pixel sparks.",
  tags: ["arcane", "loop"],
  size: [64, 64],
  origin: [32, 48],
  duration: 1.0,
  loop: true,
  fps: 15,
  options: {
    palette: ["#28134d", "#542399", "#8a3ee6", "#bc6eff", "#e2abff", "#ffffff"],
    seed: 1,
  },
};

export function draw(p, t, o) {
  const C = fit(o.palette, 6);
  const u = (t % meta.duration) / meta.duration;
  const pulse = Math.sin(u * TAU) * 2.5;

  // Soft floor glow
  p.glow(0, -4, 22 + pulse, C[3], 0.45);
  p.ellipse(0, 0, 14 + pulse * 0.5, 5, C[2], 0.65);
  p.ring(0, 0, 11 + pulse * 0.4, 1.2, C[4], 0.8);

  // Orbiting sparks (seeded & deterministic across the loop)
  const R = new Rng(o.seed);
  for (let i = 0; i < 6; i++) {
    const phase = u + i / 6 + R.range(0, 0.05);
    const a = phase * TAU;
    const rx = 13, ry = 5;
    const x = Math.cos(a) * rx;
    const y = Math.sin(a) * ry - 12 - Math.sin(phase * TAU * 2) * 3;
    p.px(x, y, C[5]);
    p.glow(x, y, 6, C[3], 0.55);
  }

  // Center core glint
  const glint = 4 + Math.sin(u * TAU * 2) * 2;
  sparkle(p, 0, -14, clamp(glint, 2, 7), C[5], C[3]);
}
`,
  sim_burst: `import { Particles, Lights, P, Rng, fit, sparkle, clamp } from "pixelfx";

export const meta = {
  name: "Custom Spark Burst",
  desc: "Snappy one-shot pixel burst with bouncing sparks and flash.",
  tags: ["impact", "one-shot"],
  size: [64, 64],
  origin: [32, 48],
  duration: 0.9,
  loop: false,
  fps: 20,
  options: {
    palette: ["#4a1712", "#c9281f", "#f2561d", "#ff8a2a", "#ffc23d", "#ffffff"],
    seed: 7,
  },
};

export function create(o) {
  const C = fit(o.palette, 6);
  const R = new Rng(o.seed);
  const ps = new Particles({ rng: R, ground: () => 0 });
  const lights = new Lights();

  lights.add(0, -12, 28, C[3], 0.85, 0.35);
  for (let i = 0; i < 24; i++) {
    const a = R.range(0, Math.PI * 2);
    const sp = R.range(50, 150);
    ps.spawn(P.SPARK, 0, -12, Math.cos(a) * sp, Math.sin(a) * sp - 45, R.range(0.25, 0.65));
  }

  let t = 0;
  return {
    update(dt) {
      t += dt;
      ps.update(dt);
      lights.update(dt);
    },
    draw(p) {
      if (t < 0.14) {
        sparkle(p, 0, -12, clamp(10 * (1 - t / 0.14), 1, 10), C[5], C[3]);
      }
      ps.draw(p);
      lights.draw(p);
    },
  };
}
`,
};
