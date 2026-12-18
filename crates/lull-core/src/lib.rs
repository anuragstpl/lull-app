//! Lull's sound engine: nine sleep sounds generated on the fly, a mixer and a sleep timer.

pub mod dsp;
pub mod mixer;
pub mod sounds;

pub use mixer::{Command, Mixer, Status, FADE_OUT_SECS};
pub use sounds::SoundId;

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48_000;

    fn rms_of(id: SoundId, secs: f32) -> (f32, f32) {
        let mut m = Mixer::new(SR);
        m.apply(Command::SetMaster(1.0));
        m.apply(Command::SetVolume(id, 1.0));
        let mut buf = vec![0.0f32; 2 * 4800];
        // skip the fade-in
        for _ in 0..10 {
            m.render(&mut buf, 2);
        }
        let blocks = (secs * SR as f32 / 4800.0) as usize;
        let (mut sum, mut peak, mut n) = (0.0f64, 0.0f32, 0usize);
        for _ in 0..blocks {
            m.render(&mut buf, 2);
            for &s in &buf {
                assert!(s.is_finite(), "{id:?} produced a non-finite sample");
                sum += (s as f64) * (s as f64);
                peak = peak.max(s.abs());
                n += 1;
            }
        }
        (((sum / n as f64).sqrt()) as f32, peak)
    }

    #[test]
    fn every_sound_is_audible_and_never_clips() {
        for id in SoundId::ALL {
            let (rms, peak) = rms_of(id, 40.0);
            println!("{id:?}: rms {rms:.3} peak {peak:.3}");
            assert!(rms > 0.05 && rms < 0.32, "{id:?} rms {rms}");
            assert!(peak <= 1.0, "{id:?} peak {peak}");
        }
    }

    #[test]
    fn sounds_share_a_similar_loudness() {
        let levels: Vec<f32> = SoundId::ALL.iter().map(|&id| rms_of(id, 30.0).0).collect();
        let lo = levels.iter().cloned().fold(f32::MAX, f32::min);
        let hi = levels.iter().cloned().fold(0.0, f32::max);
        assert!(hi / lo < 2.6, "loudness spread {lo}..{hi}: {levels:?}");
    }

    #[test]
    fn timer_fades_out_then_stops() {
        let mut m = Mixer::new(SR);
        m.apply(Command::SetVolume(SoundId::Pink, 1.0));
        m.apply(Command::SetTimer(Some(FADE_OUT_SECS + 2.0)));
        let mut buf = vec![0.0f32; 2 * SR as usize];
        m.render(&mut buf, 2); // 1 s in: full level
        let early: f32 = buf[SR as usize..].iter().map(|s| s.abs()).sum();
        for _ in 0..(FADE_OUT_SECS as usize - 1) {
            m.render(&mut buf, 2);
        }
        let late: f32 = buf.iter().map(|s| s.abs()).sum();
        assert!(late < early * 0.2, "should be nearly silent near the end: {late} vs {early}");
        assert!(!m.status().finished);
        m.render(&mut buf, 2);
        m.render(&mut buf, 2);
        assert!(m.status().finished);
        m.render(&mut buf, 2);
        assert!(buf.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn removing_a_sound_fades_and_frees_it() {
        let mut m = Mixer::new(SR);
        m.apply(Command::SetVolume(SoundId::Rain, 0.7));
        let mut buf = vec![0.0f32; 2 * 4800];
        m.render(&mut buf, 2);
        assert!(m.status().active);
        m.apply(Command::SetVolume(SoundId::Rain, 0.0));
        for _ in 0..60 {
            m.render(&mut buf, 2);
        }
        assert!(!m.status().active);
        assert!(buf.iter().all(|s| s.abs() < 1e-3));
    }

    #[test]
    fn pause_goes_quiet_and_resume_comes_back() {
        let mut m = Mixer::new(SR);
        m.apply(Command::SetVolume(SoundId::Brown, 1.0));
        let mut buf = vec![0.0f32; 2 * SR as usize];
        m.render(&mut buf, 2);
        m.apply(Command::Pause);
        m.render(&mut buf, 2);
        m.render(&mut buf, 2);
        m.render(&mut buf, 2);
        assert!(buf.iter().all(|&s| s == 0.0));
        m.apply(Command::Resume);
        m.render(&mut buf, 2);
        assert!(buf.iter().any(|s| s.abs() > 0.01));
    }

    #[test]
    fn mono_output_works() {
        let mut m = Mixer::new(44_100);
        m.apply(Command::SetVolume(SoundId::Ocean, 1.0));
        let mut buf = vec![0.0f32; 44_100];
        m.render(&mut buf, 1);
        assert!(buf.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn whole_mix_stays_cheap() {
        // All nine at once, one minute of audio, must render far faster than real time.
        let mut m = Mixer::new(SR);
        for id in SoundId::ALL {
            m.apply(Command::SetVolume(id, 0.8));
        }
        let mut buf = vec![0.0f32; 2 * 4800];
        let start = std::time::Instant::now();
        for _ in 0..600 {
            m.render(&mut buf, 2);
        }
        let took = start.elapsed().as_secs_f32();
        println!("60 s of 9 sounds rendered in {took:.3} s");
        assert!(took < 20.0);
    }
}
