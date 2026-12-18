//! Mixes the active sounds, applies master volume, pause and the sleep timer.
//!
//! The mixer runs inside the audio callback. It never allocates after a layer is
//! created and never blocks; the app sends it [`Command`]s and reads [`Status`].

use crate::dsp::soft_clip;
use crate::sounds::{Sound, SoundId};
use std::f32::consts::PI;

/// How long the sleep timer takes to fade the sound out at the end.
pub const FADE_OUT_SECS: f64 = 90.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// 0.0 removes the sound (after a short fade), anything above adds or adjusts it.
    SetVolume(SoundId, f32),
    /// 0.0 to 1.0.
    SetMaster(f32),
    Pause,
    Resume,
    /// Stop after this many seconds (fading out over the last [`FADE_OUT_SECS`]); `None` plays on.
    SetTimer(Option<f64>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    pub elapsed_secs: f64,
    pub remaining_secs: Option<f64>,
    pub paused: bool,
    /// The timer ran out and the fade-out has finished.
    pub finished: bool,
    /// At least one sound is in the mix.
    pub active: bool,
}

/// A value that glides to its target, so volume changes never click.
#[derive(Clone, Copy)]
struct Glide {
    now: f32,
    target: f32,
    k: f32,
}

impl Glide {
    fn new(v: f32, seconds: f32, sr: f32) -> Self {
        Glide { now: v, target: v, k: 1.0 - (-1.0 / (seconds * sr)).exp() }
    }

    #[inline]
    fn step(&mut self) -> f32 {
        self.now += (self.target - self.now) * self.k;
        self.now
    }
}

struct Layer {
    sound: Sound,
    gain: Glide,
}

pub struct Mixer {
    sr: f32,
    layers: Vec<Option<Layer>>,
    master: Glide,
    pause: Glide,
    paused: bool,
    timer_left: Option<u64>,
    fade_len: u64,
    elapsed: u64,
    finished: bool,
    seed: u64,
}

impl Mixer {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate as f32;
        Mixer {
            sr,
            layers: (0..SoundId::ALL.len()).map(|_| None).collect(),
            master: Glide::new(0.8, 0.15, sr),
            pause: Glide::new(1.0, 0.25, sr),
            paused: false,
            timer_left: None,
            fade_len: (FADE_OUT_SECS * sample_rate as f64) as u64,
            elapsed: 0,
            finished: false,
            seed: 0x5eed,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sr as u32
    }

    pub fn apply(&mut self, cmd: Command) {
        match cmd {
            Command::SetVolume(id, v) => {
                let v = perceptual(v.clamp(0.0, 1.0));
                let slot = &mut self.layers[id.index()];
                match slot {
                    Some(layer) => layer.gain.target = v,
                    None if v > 0.0 => {
                        self.seed = self.seed.wrapping_add(0x9E37_79B9);
                        let mut gain = Glide::new(0.0, 0.6, self.sr);
                        gain.target = v;
                        *slot = Some(Layer { sound: Sound::new(id, self.sr, self.seed), gain });
                    }
                    None => {}
                }
            }
            Command::SetMaster(v) => self.master.target = perceptual(v.clamp(0.0, 1.0)),
            Command::Pause => {
                self.paused = true;
                self.pause.target = 0.0;
            }
            Command::Resume => {
                self.paused = false;
                self.finished = false;
                self.pause.target = 1.0;
            }
            Command::SetTimer(secs) => {
                self.finished = false;
                self.timer_left = secs.map(|s| (s.max(0.0) * self.sr as f64) as u64);
            }
        }
    }

    pub fn status(&self) -> Status {
        Status {
            elapsed_secs: self.elapsed as f64 / self.sr as f64,
            remaining_secs: self.timer_left.map(|s| s as f64 / self.sr as f64),
            paused: self.paused,
            finished: self.finished,
            active: self.layers.iter().any(|l| l.as_ref().is_some_and(|l| l.gain.target > 0.0)),
        }
    }

    /// Fill an interleaved buffer. Mono buffers get the average of both sides.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        for frame in out.chunks_mut(channels) {
            let (l, r) = self.next_frame();
            match frame.len() {
                1 => frame[0] = 0.5 * (l + r),
                _ => {
                    frame[0] = l;
                    frame[1] = r;
                    for s in frame.iter_mut().skip(2) {
                        *s = 0.0;
                    }
                }
            }
        }
    }

    #[inline]
    fn next_frame(&mut self) -> (f32, f32) {
        self.elapsed += 1;
        let fade = match self.timer_left {
            Some(0) => {
                self.finished = true;
                0.0
            }
            Some(left) => {
                self.timer_left = Some(left - 1);
                if left == 1 {
                    self.finished = true;
                }
                if left < self.fade_len {
                    let x = left as f32 / self.fade_len as f32;
                    0.5 - 0.5 * (PI * x).cos()
                } else {
                    1.0
                }
            }
            None => 1.0,
        };
        let pause = self.pause.step();
        let master = self.master.step();
        if self.finished || (self.paused && pause < 1e-3) {
            return (0.0, 0.0);
        }
        let (mut l, mut r) = (0.0f32, 0.0f32);
        for slot in self.layers.iter_mut() {
            if let Some(layer) = slot {
                let g = layer.gain.step();
                let (a, b) = layer.sound.next();
                l += a * g;
                r += b * g;
                if layer.gain.target == 0.0 && g < 1e-4 {
                    *slot = None;
                }
            }
        }
        let k = master * pause * fade;
        (soft_clip(l * k), soft_clip(r * k))
    }
}

/// Sliders feel even when volume follows a curve rather than a straight line.
fn perceptual(v: f32) -> f32 {
    v * v
}
