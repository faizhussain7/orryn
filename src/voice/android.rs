use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Instant;

use ndk::audio::{
    AudioCallbackResult, AudioContentType, AudioDirection, AudioFormat, AudioInputPreset,
    AudioPerformanceMode, AudioStream, AudioStreamBuilder, AudioUsage, SessionId,
};
use parking_lot::Mutex;
use sherpa_onnx::LinearResampler;

use super::audio::{Kind, Levels, Queue, RATE, play};
use super::listen::Input;

pub struct Sound {
    streams: Vec<AudioStream>,
    kind: Kind,
    rate: i32,
    lost: Arc<AtomicBool>,
}

impl Drop for Sound {
    fn drop(&mut self) {
        for stream in &self.streams {
            let _ = stream.request_stop();
        }
        if self.kind == Kind::Both {
            crate::platform::voice::remove_echo(0);
        }
    }
}

fn fail(what: &'static str) -> impl Fn(ndk::audio::AudioError) -> String {
    move |e| format!("{what}: {e}")
}

const SPEAKER: i32 = 48_000;

fn builder(
    direction: AudioDirection,
    performance: AudioPerformanceMode,
    lost: &Arc<AtomicBool>,
) -> Result<AudioStreamBuilder, String> {
    let lost = lost.clone();
    Ok(AudioStreamBuilder::new()
        .map_err(fail("Sound could not be started"))?
        .direction(direction)
        .format(AudioFormat::PCM_Float)
        .channel_count(1)
        .sample_rate(SPEAKER)
        .performance_mode(performance)
        .error_callback(Box::new(move |_, _| lost.store(true, Ordering::Release))))
}

fn microphone(kind: Kind, heard: &Sender<Input>, lost: &Arc<AtomicBool>) -> Result<AudioStream, String> {
    let call = kind == Kind::Both;
    let open = |effects: bool| -> Result<AudioStream, String> {
        let lower = LinearResampler::create(SPEAKER, RATE).ok_or("The microphone rate is unusual")?;
        let heard = heard.clone();
        let speed = if call { AudioPerformanceMode::None } else { AudioPerformanceMode::LowLatency };
        let stream = builder(AudioDirection::Input, speed, lost)?
            .input_preset(if call { AudioInputPreset::VoiceCommunication } else { AudioInputPreset::VoiceRecognition })
            .data_callback(Box::new(move |_, samples, count| {
                let samples =
                    unsafe { std::slice::from_raw_parts(samples.cast::<f32>(), count.max(0) as usize) };
                let _ = heard.send(Input::Sound(lower.resample(samples, false), Instant::now()));
                AudioCallbackResult::Continue
            }));
        let stream = if effects { stream.session_id(None) } else { stream };
        stream.open_stream().map_err(fail("The microphone could not be opened"))
    };
    if call && let Ok(stream) = open(true) {
        if let SessionId::Allocated(session) = stream.session_id() {
            crate::platform::voice::remove_echo(session.get());
        }
        return Ok(stream);
    }
    open(false)
}

impl Sound {
    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn rate(&self) -> i32 {
        self.rate
    }

    pub fn stale(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    pub fn open(
        kind: Kind,
        heard: Sender<Input>,
        queue: Arc<Mutex<Queue>>,
        levels: Levels,
    ) -> Result<Self, String> {
        let lost = Arc::new(AtomicBool::new(false));
        let mut streams = Vec::new();
        if kind.hears() {
            streams.push(microphone(kind, &heard, &lost)?);
        }
        if kind.speaks() {
            let speaker = builder(AudioDirection::Output, AudioPerformanceMode::LowLatency, &lost)?
                .usage(AudioUsage::Assistant)
                .content_type(AudioContentType::Speech)
                .data_callback(Box::new(move |_, out, count| {
                    let out = unsafe {
                        std::slice::from_raw_parts_mut(out.cast::<f32>(), count.max(0) as usize)
                    };
                    play(&queue, &levels, out, SPEAKER);
                    AudioCallbackResult::Continue
                }))
                .open_stream()
                .map_err(fail("The speaker could not be opened"))?;
            streams.push(speaker);
        }
        for stream in &streams {
            stream
                .request_start()
                .map_err(fail("Sound could not be started"))?;
        }
        Ok(Self {
            streams,
            kind,
            rate: if kind.speaks() { SPEAKER } else { 0 },
            lost,
        })
    }
}
