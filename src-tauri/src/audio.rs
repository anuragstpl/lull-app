//! Sound output through cpal (AAudio on Android, Core Audio on iOS).
//!
//! cpal streams must stay on the thread that made them, so one control thread owns
//! the stream. The rest of the app talks to it through [`Audio`]. The mixer lives in
//! the audio callback and receives its commands over a lock-free channel; it reports
//! back through a few atomics that the control thread reads once a second.
//!
//! The control thread also remembers the mix (volumes, master, pause, timer
//! deadline), so when the output device changes (headphones in or out) it can open
//! a new stream and carry on where it was.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use crossbeam_channel::{bounded, unbounded, Receiver, RecvTimeoutError, Sender};
use lull_core::{Command, Mixer, SoundId};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Runtime};

type Reply = Sender<Result<(), String>>;

enum Ctl {
    Volume(SoundId, f32),
    Master(f32),
    Pause,
    Resume,
    Timer(Option<f64>),
    Stop,
    Ensure(Reply),
    Rebuild,
    Status(Sender<Snapshot>),
}

/// What the screens see, also sent as the `lull-status` event every second while playing.
#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub playing: bool,
    pub paused: bool,
    pub elapsed_secs: f64,
    pub remaining_secs: Option<f64>,
}

pub struct Audio {
    tx: Sender<Ctl>,
}

impl Audio {
    pub fn spawn<R: Runtime>(app: AppHandle<R>) -> Self {
        let (tx, rx) = unbounded();
        let me = tx.clone();
        std::thread::Builder::new()
            .name("lull-audio".into())
            .spawn(move || control_loop(app, rx, me))
            .expect("audio thread");
        Audio { tx }
    }

    pub fn set_volume(&self, id: SoundId, volume: f32) -> Result<(), String> {
        let _ = self.tx.send(Ctl::Volume(id, volume));
        if volume > 0.0 {
            self.ensure()
        } else {
            Ok(())
        }
    }

    fn ensure(&self) -> Result<(), String> {
        let (reply, answer) = bounded(1);
        self.tx.send(Ctl::Ensure(reply)).map_err(|e| e.to_string())?;
        answer.recv_timeout(Duration::from_secs(5)).map_err(|_| "The sound did not start".to_string())?
    }

    pub fn set_master(&self, v: f32) {
        let _ = self.tx.send(Ctl::Master(v));
    }

    pub fn pause(&self) {
        let _ = self.tx.send(Ctl::Pause);
    }

    pub fn resume(&self) -> Result<(), String> {
        let _ = self.tx.send(Ctl::Resume);
        self.ensure()
    }

    pub fn set_timer(&self, secs: Option<f64>) {
        let _ = self.tx.send(Ctl::Timer(secs));
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Ctl::Stop);
    }

    pub fn status(&self) -> Snapshot {
        let (reply, answer) = bounded(1);
        if self.tx.send(Ctl::Status(reply)).is_err() {
            return Snapshot::default();
        }
        answer.recv_timeout(Duration::from_secs(2)).unwrap_or_default()
    }
}

/// The mix as the app last asked for it.
struct Wanted {
    volumes: BTreeMap<SoundId, f32>,
    master: f32,
    paused: bool,
    deadline: Option<Instant>,
}

impl Wanted {
    fn audible(&self) -> bool {
        self.volumes.values().any(|&v| v > 0.0)
    }
}

/// Shared between the callback and the control thread.
#[derive(Default)]
struct Shared {
    elapsed_bits: AtomicU64,
    finished: AtomicBool,
}

struct Output {
    stream: Stream,
    cmds: Sender<Command>,
    shared: Arc<Shared>,
    started: Instant,
    stream_paused: bool,
}

fn control_loop<R: Runtime>(app: AppHandle<R>, rx: Receiver<Ctl>, me: Sender<Ctl>) {
    let mut wanted = Wanted { volumes: BTreeMap::new(), master: 0.8, paused: false, deadline: None };
    let mut out: Option<Output> = None;
    let mut last_emit = Instant::now();
    // When paused, the stream itself is paused a moment later, after the fade.
    let mut pause_stream_at: Option<Instant> = None;

    loop {
        let wait = match pause_stream_at {
            Some(t) => t.saturating_duration_since(Instant::now()).min(Duration::from_secs(1)),
            None => Duration::from_secs(1),
        };
        match rx.recv_timeout(wait) {
            Ok(Ctl::Volume(id, v)) => {
                if v > 0.0 {
                    wanted.volumes.insert(id, v);
                } else {
                    wanted.volumes.remove(&id);
                }
                if let Some(o) = &out {
                    let _ = o.cmds.send(Command::SetVolume(id, v));
                }
                if !wanted.audible() {
                    // Let the last sound fade before closing the stream.
                    std::thread::sleep(Duration::from_millis(700));
                    out = None;
                    wanted.paused = false;
                    emit(&app, &wanted, &out);
                }
            }
            Ok(Ctl::Master(v)) => {
                wanted.master = v;
                if let Some(o) = &out {
                    let _ = o.cmds.send(Command::SetMaster(v));
                }
            }
            Ok(Ctl::Pause) => {
                wanted.paused = true;
                if let Some(o) = &out {
                    let _ = o.cmds.send(Command::Pause);
                    pause_stream_at = Some(Instant::now() + Duration::from_millis(1800));
                }
                emit(&app, &wanted, &out);
            }
            Ok(Ctl::Resume) => {
                wanted.paused = false;
                pause_stream_at = None;
                if let Some(o) = &mut out {
                    if o.stream_paused {
                        let _ = o.stream.play();
                        o.stream_paused = false;
                    }
                    let _ = o.cmds.send(Command::Resume);
                }
                emit(&app, &wanted, &out);
            }
            Ok(Ctl::Timer(secs)) => {
                wanted.deadline = secs.map(|s| Instant::now() + Duration::from_secs_f64(s.max(0.0)));
                if let Some(o) = &out {
                    let _ = o.cmds.send(Command::SetTimer(secs));
                }
                emit(&app, &wanted, &out);
            }
            Ok(Ctl::Stop) => {
                wanted.volumes.clear();
                wanted.paused = false;
                wanted.deadline = None;
                pause_stream_at = None;
                out = None;
                emit(&app, &wanted, &out);
            }
            Ok(Ctl::Ensure(reply)) => {
                let result = if out.is_none() && wanted.audible() {
                    match open(&app, &wanted, me.clone()) {
                        Ok(o) => {
                            out = Some(o);
                            Ok(())
                        }
                        Err(e) => Err(e),
                    }
                } else {
                    Ok(())
                };
                let _ = reply.send(result);
                emit(&app, &wanted, &out);
            }
            Ok(Ctl::Rebuild) => {
                if out.is_some() {
                    out = None;
                    std::thread::sleep(Duration::from_millis(300));
                    if wanted.audible() {
                        match open(&app, &wanted, me.clone()) {
                            Ok(o) => out = Some(o),
                            Err(e) => {
                                let _ = app.emit("lull-error", e);
                            }
                        }
                    }
                }
            }
            Ok(Ctl::Status(reply)) => {
                let _ = reply.send(snapshot(&wanted, &out));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        if let Some(t) = pause_stream_at {
            if Instant::now() >= t {
                pause_stream_at = None;
                if let Some(o) = &mut out {
                    if wanted.paused && o.stream.pause().is_ok() {
                        o.stream_paused = true;
                    }
                }
            }
        }

        // The timer ran out: the mixer has faded to silence, so close everything.
        let finished = out.as_ref().is_some_and(|o| o.shared.finished.load(Ordering::Relaxed))
            || (out.is_some() && wanted.deadline.is_some_and(|d| Instant::now() > d + Duration::from_secs(5)));
        if finished {
            out = None;
            wanted.volumes.clear();
            wanted.paused = false;
            wanted.deadline = None;
            let _ = app.emit("lull-finished", ());
            emit(&app, &wanted, &out);
        }

        if out.is_some() && last_emit.elapsed() >= Duration::from_millis(950) {
            last_emit = Instant::now();
            // Stop pressed in the notification while the app is in the background.
            if tauri_plugin_mobilekit::stop_requested(&app) {
                out = None;
                wanted.volumes.clear();
                wanted.paused = false;
                wanted.deadline = None;
                pause_stream_at = None;
            }
            emit(&app, &wanted, &out);
        }
    }
}

fn snapshot(wanted: &Wanted, out: &Option<Output>) -> Snapshot {
    match out {
        Some(o) => {
            let elapsed = f64::from_bits(o.shared.elapsed_bits.load(Ordering::Relaxed));
            let elapsed = if elapsed > 0.0 { elapsed } else { o.started.elapsed().as_secs_f64() };
            Snapshot {
                playing: true,
                paused: wanted.paused,
                elapsed_secs: elapsed,
                remaining_secs: wanted
                    .deadline
                    .map(|d| d.saturating_duration_since(Instant::now()).as_secs_f64()),
            }
        }
        None => Snapshot::default(),
    }
}

fn emit<R: Runtime>(app: &AppHandle<R>, wanted: &Wanted, out: &Option<Output>) {
    let _ = app.emit("lull-status", snapshot(wanted, out));
}

fn open<R: Runtime>(app: &AppHandle<R>, wanted: &Wanted, me: Sender<Ctl>) -> Result<Output, String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("No speaker found")?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Could not read the speaker settings: {e}"))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let channels = config.channels as usize;
    let sample_rate = config.sample_rate;

    let mut mixer = Mixer::new(sample_rate);
    mixer.apply(Command::SetMaster(wanted.master));
    for (&id, &v) in &wanted.volumes {
        mixer.apply(Command::SetVolume(id, v));
    }
    if let Some(d) = wanted.deadline {
        mixer.apply(Command::SetTimer(Some(d.saturating_duration_since(Instant::now()).as_secs_f64())));
    }
    if wanted.paused {
        mixer.apply(Command::Pause);
    }

    let (cmds, inbox) = unbounded::<Command>();
    let shared = Arc::new(Shared::default());
    let cb_shared = shared.clone();
    let mut fill = move |data: &mut [f32]| {
        while let Ok(c) = inbox.try_recv() {
            mixer.apply(c);
        }
        mixer.render(data, channels);
        let s = mixer.status();
        cb_shared.elapsed_bits.store(s.elapsed_secs.to_bits(), Ordering::Relaxed);
        if s.finished {
            cb_shared.finished.store(true, Ordering::Relaxed);
        }
    };

    let err_app = app.clone();
    let on_error = move |e: cpal::Error| {
        let _ = err_app.emit("lull-error", e.to_string());
        // Usually the device went away (headphones unplugged): open the new default one.
        let _ = me.send(Ctl::Rebuild);
    };

    let stream = match format {
        SampleFormat::F32 => device.build_output_stream::<f32, _, _>(config, move |data, _| fill(data), on_error, None),
        SampleFormat::I16 => {
            let mut scratch: Vec<f32> = Vec::with_capacity(16_384);
            device.build_output_stream::<i16, _, _>(
                config,
                move |data, _| {
                    scratch.resize(data.len(), 0.0);
                    fill(&mut scratch);
                    for (o, s) in data.iter_mut().zip(scratch.iter()) {
                        *o = (s * i16::MAX as f32) as i16;
                    }
                },
                on_error,
                None,
            )
        }
        other => return Err(format!("Unsupported speaker format {other:?}")),
    }
    .map_err(|e| format!("Could not open the speaker: {e}"))?;
    stream.play().map_err(|e| format!("Could not start sound: {e}"))?;
    Ok(Output { stream, cmds, shared, started: Instant::now(), stream_paused: false })
}
