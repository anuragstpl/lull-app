//! The nine sounds. Every one is generated live from noise and simple oscillators,
//! so nothing loops and the app carries no audio files.
//!
//! Each sound renders stereo frames at roughly the same loudness, so the mixer's
//! volume sliders mean the same thing for all of them.

use crate::dsp::{Biquad, Brown, Drift, Kind, OnePole, Pink, Rng};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SoundId {
    Rain,
    Fan,
    Brown,
    Ocean,
    Thunder,
    Fire,
    Train,
    Forest,
    Pink,
}

impl SoundId {
    pub const ALL: [SoundId; 9] = [
        SoundId::Rain,
        SoundId::Fan,
        SoundId::Brown,
        SoundId::Ocean,
        SoundId::Thunder,
        SoundId::Fire,
        SoundId::Train,
        SoundId::Forest,
        SoundId::Pink,
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

pub enum Sound {
    Rain(Rain),
    Fan(Fan),
    Brown(BrownNoise),
    Ocean(Ocean),
    Thunder(Thunder),
    Fire(Fire),
    Train(Train),
    Forest(Forest),
    Pink(PinkNoise),
}

impl Sound {
    pub fn new(id: SoundId, sr: f32, seed: u64) -> Sound {
        match id {
            SoundId::Rain => Sound::Rain(Rain::new(sr, seed)),
            SoundId::Fan => Sound::Fan(Fan::new(sr, seed)),
            SoundId::Brown => Sound::Brown(BrownNoise::new(sr, seed)),
            SoundId::Ocean => Sound::Ocean(Ocean::new(sr, seed)),
            SoundId::Thunder => Sound::Thunder(Thunder::new(sr, seed)),
            SoundId::Fire => Sound::Fire(Fire::new(sr, seed)),
            SoundId::Train => Sound::Train(Train::new(sr, seed)),
            SoundId::Forest => Sound::Forest(Forest::new(sr, seed)),
            SoundId::Pink => Sound::Pink(PinkNoise::new(seed)),
        }
    }

    #[inline]
    pub fn next(&mut self) -> (f32, f32) {
        match self {
            Sound::Rain(s) => s.next(),
            Sound::Fan(s) => s.next(),
            Sound::Brown(s) => s.next(),
            Sound::Ocean(s) => s.next(),
            Sound::Thunder(s) => s.next(),
            Sound::Fire(s) => s.next(),
            Sound::Train(s) => s.next(),
            Sound::Forest(s) => s.next(),
            Sound::Pink(s) => s.next(),
        }
    }
}

/// A short burst whose level falls away exponentially: raindrops, crackles, clicks.
#[derive(Clone, Copy)]
struct Burst {
    env: f32,
    decay: f32,
    gain: f32,
    pan: f32,
}

impl Burst {
    fn new(tau_s: f32, gain: f32, pan: f32, sr: f32) -> Self {
        Burst { env: 1.0, decay: (-1.0 / (tau_s * sr)).exp(), gain, pan }
    }
}

/// A fixed-size pool of bursts, mixed into one stereo pair of noise.
struct Bursts {
    pool: Vec<Burst>,
    cap: usize,
}

impl Bursts {
    fn new(cap: usize) -> Self {
        Bursts { pool: Vec::with_capacity(cap), cap }
    }

    fn add(&mut self, b: Burst) {
        if self.pool.len() < self.cap {
            self.pool.push(b);
        }
    }

    /// Noise shaped by every live burst, panned, as (left, right).
    #[inline]
    fn next(&mut self, rng: &mut Rng) -> (f32, f32) {
        let (mut l, mut r) = (0.0, 0.0);
        let mut i = 0;
        while i < self.pool.len() {
            let b = &mut self.pool[i];
            let s = rng.bipolar() * b.env * b.gain;
            l += s * (1.0 - b.pan);
            r += s * b.pan;
            b.env *= b.decay;
            if b.env < 1e-3 {
                self.pool.swap_remove(i);
            } else {
                i += 1;
            }
        }
        (l, r)
    }
}

// -------------------------------------------------------------------- noise

pub struct PinkNoise {
    rng: Rng,
    p: [Pink; 2],
}

impl PinkNoise {
    fn new(seed: u64) -> Self {
        PinkNoise { rng: Rng::new(seed), p: Default::default() }
    }

    #[inline]
    fn next(&mut self) -> (f32, f32) {
        const G: f32 = 0.62;
        let l = self.p[0].next(self.rng.bipolar());
        let r = self.p[1].next(self.rng.bipolar());
        (l * G, r * G)
    }
}

pub struct BrownNoise {
    rng: Rng,
    b: [Brown; 2],
    lp: [OnePole; 2],
}

impl BrownNoise {
    fn new(sr: f32, seed: u64) -> Self {
        BrownNoise {
            rng: Rng::new(seed),
            b: Default::default(),
            lp: [OnePole::new(1400.0, sr), OnePole::new(1400.0, sr)],
        }
    }

    #[inline]
    fn next(&mut self) -> (f32, f32) {
        const G: f32 = 0.62;
        let l = self.lp[0].lp(self.b[0].next(self.rng.bipolar()));
        let r = self.lp[1].lp(self.b[1].next(self.rng.bipolar()));
        (l * G, r * G)
    }
}

// --------------------------------------------------------------------- rain

pub struct Rain {
    rng: Rng,
    pink: [Pink; 2],
    hp: [Biquad; 2],
    lp: [Biquad; 2],
    gust: Drift,
    drops: Bursts,
    drop_bp: [Biquad; 2],
    near: Bursts,
    near_bp: [Biquad; 2],
    sr: f32,
}

impl Rain {
    fn new(sr: f32, seed: u64) -> Self {
        Rain {
            rng: Rng::new(seed),
            pink: Default::default(),
            hp: [Biquad::new(Kind::HighPass, 450.0, 0.7, sr), Biquad::new(Kind::HighPass, 450.0, 0.7, sr)],
            lp: [Biquad::new(Kind::LowPass, 7000.0, 0.7, sr), Biquad::new(Kind::LowPass, 7000.0, 0.7, sr)],
            gust: Drift::new(6.0, sr, 0.5),
            drops: Bursts::new(64),
            drop_bp: [Biquad::new(Kind::BandPass, 3200.0, 0.8, sr), Biquad::new(Kind::BandPass, 3200.0, 0.8, sr)],
            near: Bursts::new(8),
            near_bp: [Biquad::new(Kind::BandPass, 1500.0, 2.0, sr), Biquad::new(Kind::BandPass, 1500.0, 2.0, sr)],
            sr,
        }
    }

    #[inline]
    fn next(&mut self) -> (f32, f32) {
        let gust = self.gust.next(&mut self.rng);
        // Many distant drops: ~90 a second, a few milliseconds each.
        if self.rng.chance((60.0 + 60.0 * gust) / self.sr) {
            let tau = self.rng.range(0.0015, 0.006);
            let g = self.rng.range(0.15, 0.6);
            let pan = self.rng.uniform();
            self.drops.add(Burst::new(tau, g, pan, self.sr));
        }
        // A few close drops on a leaf or sill.
        if self.rng.chance(2.5 / self.sr) {
            let pan = self.rng.uniform();
            let g = self.rng.range(0.3, 0.8);
            self.near.add(Burst::new(0.012, g, pan, self.sr));
        }
        let (dl, dr) = self.drops.next(&mut self.rng);
        let (nl, nr) = self.near.next(&mut self.rng);
        let level = 0.75 + 0.25 * gust;
        let mut out = [0.0f32; 2];
        let drops = [dl, dr];
        let near = [nl, nr];
        for c in 0..2 {
            let w = self.rng.bipolar();
            let hiss = self.lp[c].run(self.hp[c].run(self.pink[c].next(w)));
            out[c] = hiss * level * 1.1 + self.drop_bp[c].run(drops[c]) * 0.9 + self.near_bp[c].run(near[c]) * 0.6;
        }
        const G: f32 = 1.24;
        (out[0] * G, out[1] * G)
    }
}

// ---------------------------------------------------------------------- fan

pub struct Fan {
    rng: Rng,
    pink: [Pink; 2],
    brown: [Brown; 2],
    air: [Biquad; 2],
    body: [OnePole; 2],
    hum_phase: f32,
    hum_inc: f32,
    blade_phase: f32,
    blade_inc: f32,
    wobble: Drift,
}

impl Fan {
    fn new(sr: f32, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let hum = rng.range(95.0, 120.0);
        let blade = rng.range(14.0, 20.0);
        Fan {
            rng,
            pink: Default::default(),
            brown: Default::default(),
            air: [Biquad::new(Kind::LowPass, 1300.0, 0.6, sr), Biquad::new(Kind::LowPass, 1300.0, 0.6, sr)],
            body: [OnePole::new(380.0, sr), OnePole::new(380.0, sr)],
            hum_phase: 0.0,
            hum_inc: hum / sr,
            blade_phase: 0.0,
            blade_inc: blade / sr,
            wobble: Drift::new(9.0, sr, 0.5),
        }
    }

    #[inline]
    fn next(&mut self) -> (f32, f32) {
        let wob = self.wobble.next(&mut self.rng);
        self.blade_phase = (self.blade_phase + self.blade_inc) % 1.0;
        self.hum_phase = (self.hum_phase + self.hum_inc) % 1.0;
        let blade = 1.0 + 0.04 * (TAU * self.blade_phase).sin();
        let hum = (TAU * self.hum_phase).sin() * 0.035 + (2.0 * TAU * self.hum_phase).sin() * 0.012;
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let w = self.rng.bipolar();
            let air = self.air[c].run(self.pink[c].next(w));
            let body = self.body[c].lp(self.brown[c].next(self.rng.bipolar()));
            out[c] = (air * 1.3 + body * 0.55) * blade * (0.92 + 0.08 * wob) + hum;
        }
        const G: f32 = 0.56;
        (out[0] * G, out[1] * G)
    }
}

// -------------------------------------------------------------------- ocean

struct Wave {
    phase: f32,
    inc: f32,
    env: OnePole,
}

impl Wave {
    fn new(rng: &mut Rng, sr: f32, phase: f32) -> Self {
        Wave { phase, inc: 1.0 / (rng.range(7.0, 12.0) * sr), env: OnePole::new(3.0, sr) }
    }

    /// Swell, break, wash back.
    #[inline]
    fn next(&mut self, rng: &mut Rng, sr: f32) -> f32 {
        self.phase += self.inc;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.inc = 1.0 / (rng.range(7.0, 12.0) * sr);
        }
        let p = self.phase;
        let raw = if p < 0.6 { 0.5 - 0.5 * (PI * p / 0.6).cos() } else { (-(p - 0.6) * 7.0).exp() };
        self.env.lp(raw)
    }
}

pub struct Ocean {
    rng: Rng,
    brown: [Brown; 2],
    pink: [Pink; 2],
    lp: [Biquad; 2],
    waves: [Wave; 2],
    count: u32,
    cut: [f32; 2],
    sr: f32,
}

impl Ocean {
    fn new(sr: f32, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let w0 = Wave::new(&mut rng, sr, 0.1);
        let w1 = Wave::new(&mut rng, sr, 0.45);
        Ocean {
            rng,
            brown: Default::default(),
            pink: Default::default(),
            lp: [Biquad::new(Kind::LowPass, 400.0, 0.7, sr), Biquad::new(Kind::LowPass, 400.0, 0.7, sr)],
            waves: [w0, w1],
            count: 0,
            cut: [400.0, 400.0],
            sr,
        }
    }

    #[inline]
    fn next(&mut self) -> (f32, f32) {
        let mut out = [0.0f32; 2];
        let retune = self.count % 32 == 0;
        self.count = self.count.wrapping_add(1);
        for c in 0..2 {
            let env = self.waves[c].next(&mut self.rng, self.sr);
            if retune {
                self.cut[c] = 260.0 + 3200.0 * env * env.sqrt();
                self.lp[c].set(Kind::LowPass, self.cut[c], 0.7, self.sr);
            }
            let n = 0.6 * self.brown[c].next(self.rng.bipolar()) + 0.5 * self.pink[c].next(self.rng.bipolar());
            out[c] = self.lp[c].run(n) * (0.3 + 1.0 * env);
        }
        // Each ear hears mostly its own wave, a little of the other.
        let (l, r) = (out[0] * 0.8 + out[1] * 0.2, out[1] * 0.8 + out[0] * 0.2);
        const G: f32 = 1.28;
        (l * G, r * G)
    }
}

// ------------------------------------------------------------------ thunder

pub struct Thunder {
    rng: Rng,
    bed: [Brown; 2],
    bed_lp: [OnePole; 2],
    hiss: [Pink; 2],
    hiss_bp: [Biquad; 2],
    roll_noise: [Brown; 2],
    roll_lp: [Biquad; 2],
    target: f32,
    env: OnePole,
    decay: f32,
    countdown: u32,
    peaks: Vec<(u32, f32)>,
    t: u32,
    crack: f32,
    crack_decay: f32,
    crack_hp: [Biquad; 2],
    pan: f32,
    count: u32,
    sr: f32,
}

impl Thunder {
    fn new(sr: f32, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let first = (rng.range(4.0, 10.0) * sr) as u32;
        Thunder {
            rng,
            bed: Default::default(),
            bed_lp: [OnePole::new(160.0, sr), OnePole::new(160.0, sr)],
            hiss: Default::default(),
            hiss_bp: [Biquad::new(Kind::BandPass, 2500.0, 0.5, sr), Biquad::new(Kind::BandPass, 2500.0, 0.5, sr)],
            roll_noise: Default::default(),
            roll_lp: [Biquad::new(Kind::LowPass, 200.0, 0.8, sr), Biquad::new(Kind::LowPass, 200.0, 0.8, sr)],
            target: 0.0,
            env: OnePole::new(5.0, sr),
            decay: (-1.0 / (1.4 * sr)).exp(),
            countdown: first,
            peaks: Vec::with_capacity(8),
            t: 0,
            crack: 0.0,
            crack_decay: (-1.0 / (0.25 * sr)).exp(),
            crack_hp: [Biquad::new(Kind::HighPass, 900.0, 0.7, sr), Biquad::new(Kind::HighPass, 900.0, 0.7, sr)],
            pan: 0.5,
            count: 0,
            sr,
        }
    }

    fn schedule_roll(&mut self) {
        let len = self.rng.range(4.0, 9.0) * self.sr;
        let n = 4 + (self.rng.uniform() * 4.0) as usize;
        self.peaks.clear();
        for i in 0..n {
            let at = if i == 0 { 0.0 } else { self.rng.range(0.0, 0.6) * len };
            let a = if i == 0 { self.rng.range(0.6, 1.0) } else { self.rng.range(0.2, 0.7) };
            self.peaks.push((at as u32, a));
        }
        self.t = 0;
        self.pan = self.rng.range(0.2, 0.8);
        // A quiet crack now and then: the storm stays in the distance.
        self.crack = if self.rng.chance(0.35) { self.rng.range(0.15, 0.35) } else { 0.0 };
        self.countdown = (self.rng.range(15.0, 45.0) * self.sr) as u32;
    }

    #[inline]
    fn next(&mut self) -> (f32, f32) {
        if self.countdown == 0 {
            self.schedule_roll();
        }
        self.countdown -= 1;
        let t = self.t;
        for &(at, a) in &self.peaks {
            if at == t {
                self.target += a;
            }
        }
        self.t = self.t.saturating_add(1);
        self.target *= self.decay;
        let env = self.env.lp(self.target.min(1.6));
        if self.count % 64 == 0 {
            let cut = 110.0 + 320.0 * env.min(1.0);
            for c in 0..2 {
                self.roll_lp[c].set(Kind::LowPass, cut, 0.8, self.sr);
            }
        }
        self.count = self.count.wrapping_add(1);
        let crack = self.crack;
        self.crack *= self.crack_decay;
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let bed = self.bed_lp[c].lp(self.bed[c].next(self.rng.bipolar())) * 0.35;
            let hiss = self.hiss_bp[c].run(self.hiss[c].next(self.rng.bipolar())) * 0.35;
            let roll = self.roll_lp[c].run(self.roll_noise[c].next(self.rng.bipolar())) * env * 2.6;
            let cr = self.crack_hp[c].run(self.rng.bipolar()) * crack;
            let side = if c == 0 { 1.0 - self.pan } else { self.pan };
            out[c] = bed + hiss + (roll + cr) * (0.5 + side);
        }
        const G: f32 = 0.76;
        (out[0] * G, out[1] * G)
    }
}

// --------------------------------------------------------------- fireplace

pub struct Fire {
    rng: Rng,
    roar: [Brown; 2],
    roar_lp: [OnePole; 2],
    flicker: Drift,
    busy: Drift,
    crackles: Bursts,
    crackle_hp: [Biquad; 2],
    pops: Bursts,
    pop_bp: [Biquad; 2],
    sr: f32,
}

impl Fire {
    fn new(sr: f32, seed: u64) -> Self {
        Fire {
            rng: Rng::new(seed),
            roar: Default::default(),
            roar_lp: [OnePole::new(500.0, sr), OnePole::new(500.0, sr)],
            flicker: Drift::new(0.7, sr, 0.5),
            busy: Drift::new(3.0, sr, 0.5),
            crackles: Bursts::new(32),
            crackle_hp: [Biquad::new(Kind::HighPass, 1800.0, 0.7, sr), Biquad::new(Kind::HighPass, 1800.0, 0.7, sr)],
            pops: Bursts::new(4),
            pop_bp: [Biquad::new(Kind::BandPass, 900.0, 1.6, sr), Biquad::new(Kind::BandPass, 900.0, 1.6, sr)],
            sr,
        }
    }

    #[inline]
    fn next(&mut self) -> (f32, f32) {
        let flicker = self.flicker.next(&mut self.rng);
        let busy = self.busy.next(&mut self.rng);
        // Crackles come in clusters: the rate follows a slow random "busyness".
        if self.rng.chance((2.0 + 22.0 * busy * busy) / self.sr) {
            let g = self.rng.uniform();
            let tau = self.rng.range(0.0004, 0.0025);
            self.crackles.add(Burst::new(tau, 0.2 + 1.6 * g * g * g, self.rng.uniform(), self.sr));
        }
        if self.rng.chance(0.35 / self.sr) {
            self.pops.add(Burst::new(0.018, self.rng.range(0.5, 1.0), self.rng.uniform(), self.sr));
        }
        let (cl, cr) = self.crackles.next(&mut self.rng);
        let (pl, pr) = self.pops.next(&mut self.rng);
        let crack = [cl, cr];
        let pop = [pl, pr];
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let roar = self.roar_lp[c].lp(self.roar[c].next(self.rng.bipolar())) * (0.45 + 0.35 * flicker);
            out[c] = roar + self.crackle_hp[c].run(crack[c]) * 0.7 + self.pop_bp[c].run(pop[c]) * 0.9;
        }
        const G: f32 = 1.05;
        (out[0] * G, out[1] * G)
    }
}

// --------------------------------------------------------------- night train

struct Hit {
    thump_env: f32,
    click_env: f32,
    phase: f32,
}

pub struct Train {
    rng: Rng,
    rumble: [Brown; 2],
    rumble_lp: [Biquad; 2],
    rattle: [Pink; 2],
    rattle_lp: [OnePole; 2],
    sway: Drift,
    period: f32,
    t: f32,
    next_hit: usize,
    offsets: [f32; 4],
    hit: Hit,
    thump_decay: f32,
    click_decay: f32,
    click_bp: [Biquad; 2],
    thump_inc: f32,
    sr: f32,
}

impl Train {
    fn new(sr: f32, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let period = rng.range(1.5, 1.7);
        Train {
            rng,
            rumble: Default::default(),
            rumble_lp: [Biquad::new(Kind::LowPass, 150.0, 0.7, sr), Biquad::new(Kind::LowPass, 150.0, 0.7, sr)],
            rattle: Default::default(),
            rattle_lp: [OnePole::new(700.0, sr), OnePole::new(700.0, sr)],
            sway: Drift::new(5.0, sr, 0.5),
            period,
            t: 0.0,
            next_hit: 0,
            offsets: [0.0, 0.11, 0.62, 0.73],
            hit: Hit { thump_env: 0.0, click_env: 0.0, phase: 0.0 },
            thump_decay: (-1.0 / (0.07 * sr)).exp(),
            click_decay: (-1.0 / (0.012 * sr)).exp(),
            click_bp: [Biquad::new(Kind::BandPass, 2300.0, 1.5, sr), Biquad::new(Kind::BandPass, 2100.0, 1.5, sr)],
            thump_inc: 72.0 / sr,
            sr,
        }
    }

    #[inline]
    fn next(&mut self) -> (f32, f32) {
        let sway = self.sway.next(&mut self.rng);
        self.t += 1.0 / self.sr;
        let scale = self.period / 1.6;
        if self.next_hit < 4 && self.t >= self.offsets[self.next_hit] * scale {
            let a = self.rng.range(0.7, 1.0);
            self.hit.thump_env = a;
            self.hit.click_env = a * self.rng.range(0.5, 1.0);
            self.hit.phase = 0.0;
            self.next_hit += 1;
        }
        if self.t >= self.period {
            self.t -= self.period;
            self.next_hit = 0;
            self.period = (self.period + self.rng.range(-0.02, 0.02)).clamp(1.45, 1.75);
        }
        self.hit.phase = (self.hit.phase + self.thump_inc) % 1.0;
        let thump = (TAU * self.hit.phase).sin() * self.hit.thump_env * 0.55;
        self.hit.thump_env *= self.thump_decay;
        let click_env = self.hit.click_env;
        self.hit.click_env *= self.click_decay;
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let rumble = self.rumble_lp[c].run(self.rumble[c].next(self.rng.bipolar())) * (0.8 + 0.3 * sway);
            let rattle = self.rattle_lp[c].lp(self.rattle[c].next(self.rng.bipolar())) * 0.25;
            let click = self.click_bp[c].run(self.rng.bipolar() * click_env) * 0.5;
            out[c] = rumble + rattle + thump + click;
        }
        const G: f32 = 0.72;
        (out[0] * G, out[1] * G)
    }
}

// ------------------------------------------------------------------- forest

struct Cricket {
    phase: f32,
    inc: f32,
    period: u32,
    t: u32,
    pulses: u32,
    pulse_on: u32,
    pulse_len: u32,
    gain: f32,
    pan: f32,
    env: OnePole,
}

impl Cricket {
    fn new(rng: &mut Rng, sr: f32) -> Self {
        Cricket {
            phase: 0.0,
            inc: rng.range(3900.0, 4800.0) / sr,
            period: (rng.range(0.6, 1.1) * sr) as u32,
            t: (rng.uniform() * sr) as u32,
            pulses: 3 + (rng.uniform() * 2.0) as u32,
            pulse_on: (0.012 * sr) as u32,
            pulse_len: (0.034 * sr) as u32,
            gain: rng.range(0.03, 0.06),
            pan: rng.uniform(),
            env: OnePole::new(400.0, sr),
        }
    }

    #[inline]
    fn next(&mut self) -> f32 {
        self.t = (self.t + 1) % self.period;
        let gate = self.t < self.pulses * self.pulse_len && (self.t % self.pulse_len) < self.pulse_on;
        let env = self.env.lp(if gate { 1.0 } else { 0.0 });
        self.phase = (self.phase + self.inc) % 1.0;
        (TAU * self.phase).sin() * env * self.gain
    }
}

pub struct Forest {
    rng: Rng,
    wind: [Pink; 2],
    wind_bp: [Biquad; 2],
    leaves_hp: [Biquad; 2],
    gust: Drift,
    rustle: Drift,
    crickets: Vec<Cricket>,
}

impl Forest {
    fn new(sr: f32, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let crickets = (0..3).map(|_| Cricket::new(&mut rng, sr)).collect();
        Forest {
            rng,
            wind: Default::default(),
            wind_bp: [Biquad::new(Kind::BandPass, 650.0, 0.5, sr), Biquad::new(Kind::BandPass, 750.0, 0.5, sr)],
            leaves_hp: [Biquad::new(Kind::HighPass, 3500.0, 0.7, sr), Biquad::new(Kind::HighPass, 3500.0, 0.7, sr)],
            gust: Drift::new(12.0, sr, 0.4),
            rustle: Drift::new(3.0, sr, 0.3),
            crickets,
        }
    }

    #[inline]
    fn next(&mut self) -> (f32, f32) {
        let gust = self.gust.next(&mut self.rng);
        let rustle = self.rustle.next(&mut self.rng) * gust;
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let wind = self.wind_bp[c].run(self.wind[c].next(self.rng.bipolar())) * (0.25 + 1.1 * gust);
            let leaves = self.leaves_hp[c].run(self.rng.bipolar()) * 0.06 * rustle;
            out[c] = wind * 1.4 + leaves;
        }
        for k in &mut self.crickets {
            let s = k.next();
            out[0] += s * (1.0 - k.pan);
            out[1] += s * k.pan;
        }
        const G: f32 = 1.15;
        (out[0] * G, out[1] * G)
    }
}
