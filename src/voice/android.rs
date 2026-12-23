//! Sound on Android. The voice call input removes Orryn's own voice where the phone supports it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use ndk::audio::{
    AudioCallbackResult, AudioContentType, AudioDirection, AudioFormat, AudioInputPreset,
    AudioPerformanceMode, AudioStream, AudioStreamBuilder, AudioUsage,
};
use parking_lot::Mutex;
use sherpa_onnx::LinearResampler;

use super::audio::{Kind, Levels, Queue, RATE, play};
use super::listen::Input;

pub struct Sound {
    streams: Vec<AudioStream>,
    kind: Kind,
    rate: i32,
    clean: bool,
    lost: Arc<AtomicBool>,
}

impl Drop for Sound {
    fn drop(&mut self) {
        for stream in &self.streams {
            let _ = stream.request_stop();
        }
    }
}

fn fail(what: &'static str) -> impl Fn(ndk::audio::AudioError) -> String {
    move |e| format!("{what}: {e}")
}

fn builder(direction: AudioDirection, lost: &Arc<AtomicBool>) -> Result<AudioStreamBuilder, String> {
    let lost = lost.clone();
    Ok(AudioStreamBuilder::new()
        .map_err(fail("Sound could not be started"))?
        .direction(direction)
        .format(AudioFormat::PCM_Float)
        .channel_count(1)
        .performance_mode(AudioPerformanceMode::LowLatency)
        .error_callback(Box::new(move |_, _| lost.store(true, Ordering::Release))))
}

impl Sound {
    pub fn clean(&self) -> bool {
        self.clean
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn rate(&self) -> i32 {
        self.rate
    }

    /// Android closes a stream when headphones come or go.
    pub fn stale(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    pub fn open(
        kind: Kind,
        heard: Sender<Input>,
        queue: Arc<Mutex<Queue>>,
        levels: Levels,
    ) -> Result<Self, String> {
        const SPEAKER: i32 = 48_000;
        let lost = Arc::new(AtomicBool::new(false));
        let microphone = builder(AudioDirection::Input, &lost)?
            .sample_rate(SPEAKER)
            .input_preset(if kind == Kind::Both {
                AudioInputPreset::VoiceCommunication
            } else {
                AudioInputPreset::VoiceRecognition
            });
        let lower = LinearResampler::create(SPEAKER, RATE).ok_or("The microphone rate is unusual")?;
        let microphone = microphone
            .data_callback(Box::new(move |_, samples, count| {
                // Safety: Android passes `count` mono float samples that live for this call.
                let samples = unsafe {
                    std::slice::from_raw_parts(samples.cast::<f32>(), count.max(0) as usize)
                };
                let _ = heard.send(Input::Sound(lower.resample(samples, false)));
                AudioCallbackResult::Continue
            }))
            .open_stream()
            .map_err(fail("The microphone could not be opened"))?;
        let mut streams = vec![microphone];
        if kind == Kind::Both {
            let speaker = builder(AudioDirection::Output, &lost)?
                .sample_rate(SPEAKER)
                .usage(AudioUsage::Assistant)
                .content_type(AudioContentType::Speech)
                .data_callback(Box::new(move |_, out, count| {
                    // Safety: Android gives room for `count` mono float samples for this call.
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
            rate: if kind == Kind::Both { SPEAKER } else { 0 },
            clean: kind == Kind::Both && crate::platform::voice::removes_echo(),
            lost,
        })
    }
}
