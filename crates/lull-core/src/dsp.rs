//! Small building blocks: random numbers, coloured noise, filters, soft clipping.

use std::f32::consts::PI;

/// xorshift64* generator. Fast, deterministic, good enough for audio noise.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        // splitmix64 the seed so nearby seeds give unrelated streams
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng((z ^ (z >> 31)) | 1)
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in [0, 1).
    #[inline]
    pub fn uniform(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform in [-1, 1).
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        self.uniform() * 2.0 - 1.0
    }

    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.uniform()
    }

    /// True with probability `p`.
    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.uniform() < p
    }
}

/// Pink noise (Paul Kellet's refined filter), roughly unit RMS around 0.3.
#[derive(Clone, Default)]
pub struct Pink {
    b: [f32; 7],
}

impl Pink {
    #[inline]
    pub fn next(&mut self, w: f32) -> f32 {
        let b = &mut self.b;
        b[0] = 0.99886 * b[0] + w * 0.055_517_9;
        b[1] = 0.99332 * b[1] + w * 0.075_075_9;
        b[2] = 0.96900 * b[2] + w * 0.153_852;
        b[3] = 0.86650 * b[3] + w * 0.310_485_6;
        b[4] = 0.55000 * b[4] + w * 0.532_952_2;
        b[5] = -0.7616 * b[5] - w * 0.016_898;
        let out = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.5362;
        b[6] = w * 0.115_926;
        out * 0.11
    }
}

/// Brown (red) noise: leaky integrated white noise.
#[derive(Clone, Default)]
pub struct Brown {
    y: f32,
}

impl Brown {
    #[inline]
    pub fn next(&mut self, w: f32) -> f32 {
        self.y = (self.y + 0.02 * w) / 1.02;
        self.y * 3.5
    }
}

/// One-pole low-pass.
#[derive(Clone)]
pub struct OnePole {
    a: f32,
    y: f32,
}

impl OnePole {
    pub fn new(cutoff: f32, sr: f32) -> Self {
        let mut f = OnePole { a: 0.0, y: 0.0 };
        f.set(cutoff, sr);
        f
    }

    pub fn set(&mut self, cutoff: f32, sr: f32) {
        self.a = 1.0 - (-2.0 * PI * cutoff / sr).exp();
    }

    #[inline]
    pub fn lp(&mut self, x: f32) -> f32 {
        self.y += self.a * (x - self.y);
        self.y
    }

    /// High-pass made from the same state: input minus its low-passed copy.
    #[inline]
    pub fn hp(&mut self, x: f32) -> f32 {
        x - self.lp(x)
    }
}

#[derive(Clone, Copy)]
pub enum Kind {
    LowPass,
    HighPass,
    BandPass,
}

/// RBJ biquad (transposed direct form II).
#[derive(Clone)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn new(kind: Kind, freq: f32, q: f32, sr: f32) -> Self {
        let mut f = Biquad { b0: 0.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 };
        f.set(kind, freq, q, sr);
        f
    }

    pub fn set(&mut self, kind: Kind, freq: f32, q: f32, sr: f32) {
        let freq = freq.clamp(10.0, sr * 0.45);
        let w = 2.0 * PI * freq / sr;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        let (b0, b1, b2) = match kind {
            Kind::LowPass => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0),
            Kind::HighPass => ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0),
            Kind::BandPass => (alpha, 0.0, -alpha),
        };
        let a0 = 1.0 + alpha;
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = -2.0 * c / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// Slowly wandering value in [0, 1]: a random walk smoothed twice, for gusts and swells.
#[derive(Clone)]
pub struct Drift {
    target: f32,
    value: f32,
    slow: f32,
    timer: u32,
    period: u32,
    rate: f32,
}

impl Drift {
    /// `seconds`: roughly how long one change takes.
    pub fn new(seconds: f32, sr: f32, start: f32) -> Self {
        let period = (seconds * sr).max(1.0) as u32;
        Drift { target: start, value: start, slow: start, timer: 0, period, rate: 1.0 / period as f32 }
    }

    #[inline]
    pub fn next(&mut self, rng: &mut Rng) -> f32 {
        if self.timer == 0 {
            self.target = rng.uniform();
            self.timer = self.period;
        }
        self.timer -= 1;
        self.value += (self.target - self.value) * self.rate * 2.0;
        self.slow += (self.value - self.slow) * self.rate * 2.0;
        self.slow
    }
}

/// Soft clip that leaves quiet signals untouched and never exceeds ±1.
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}
