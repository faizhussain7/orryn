use std::sync::Arc;
use std::sync::mpsc::Sender;

use coreaudio::audio_unit::audio_format::LinearPcmFlags;
use coreaudio::audio_unit::macos_helpers::{
    audio_unit_from_device_id_uninitialized, get_default_device_id,
};
use coreaudio::audio_unit::render_callback::{self, data};
use coreaudio::audio_unit::{AudioUnit, Element, IOType, SampleFormat, Scope, StreamFormat};
use parking_lot::Mutex;
use sherpa_onnx::LinearResampler;

use super::audio::{Kind, Levels, Queue, RATE, play};
use super::listen::Input;

const ENABLE_IO: u32 = 2003;
const DUCKING: u32 = 2108;
const DUCK_LEAST: u32 = 10;

#[repr(C)]
struct Ducking {
    advanced: u8,
    level: u32,
}

pub struct Sound {
    unit: AudioUnit,
    kind: Kind,
    rate: i32,
    devices: [Option<u32>; 2],
}

const PLAIN: LinearPcmFlags = LinearPcmFlags::IS_FLOAT
    .union(LinearPcmFlags::IS_PACKED)
    .union(LinearPcmFlags::IS_NON_INTERLEAVED);

fn mono(sample_rate: f64) -> StreamFormat {
    StreamFormat { sample_rate, sample_format: SampleFormat::F32, flags: PLAIN, channels: 1 }
}

fn speak(unit: &mut AudioUnit, rate: f64, queue: Arc<Mutex<Queue>>, levels: Levels) -> Result<(), String> {
    unit.set_stream_format(mono(rate), Scope::Input, Element::Output)
        .map_err(fail("The speaker could not be set up"))?;
    unit.set_render_callback(move |mut args: render_callback::Args<data::NonInterleaved<f32>>| {
        let mut channels = args.data.channels_mut();
        if let Some(out) = channels.next() {
            play(&queue, &levels, out, rate as i32);
        }
        Ok(())
    })
    .map_err(fail("The speaker could not be started"))
}

fn begin(unit: &mut AudioUnit) -> Result<(), String> {
    unit.initialize().map_err(fail("Sound could not be started"))?;
    unit.start().map_err(fail("Sound could not be started"))
}

unsafe impl Send for Sound {}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = self.unit.stop();
    }
}

fn devices() -> [Option<u32>; 2] {
    [get_default_device_id(true), get_default_device_id(false)]
}

fn fail(what: &'static str) -> impl Fn(coreaudio::Error) -> String {
    move |e| format!("{what}: {e}")
}

impl Sound {
    pub fn clean(&self) -> bool {
        self.kind == Kind::Both
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn rate(&self) -> i32 {
        self.rate
    }

    pub fn stale(&self) -> bool {
        let now = devices();
        self.devices[1] != now[1] || self.kind.hears() && self.devices[0] != now[0]
    }

    pub fn open(
        kind: Kind,
        heard: Sender<Input>,
        queue: Arc<Mutex<Queue>>,
        levels: Levels,
    ) -> Result<Self, String> {
        let devices = devices();
        if kind == Kind::Speaker {
            let mut unit = AudioUnit::new_uninitialized(IOType::DefaultOutput)
                .map_err(fail("The speaker could not be opened"))?;
            let rate = unit
                .stream_format(Scope::Output, Element::Output)
                .map_err(fail("The speaker could not be opened"))?
                .sample_rate;
            speak(&mut unit, rate, queue, levels)?;
            begin(&mut unit)?;
            return Ok(Self { unit, kind, rate: rate as i32, devices });
        }
        let microphone = devices[0].ok_or("No microphone was found")?;
        let mut unit = match kind {
            Kind::Both => AudioUnit::new_uninitialized(IOType::VoiceProcessingIO),
            _ => audio_unit_from_device_id_uninitialized(microphone, true),
        }
        .map_err(fail("The microphone could not be opened"))?;
        if kind == Kind::Both {
            unit.set_property(ENABLE_IO, Scope::Input, Element::Input, Some(&1u32))
                .map_err(fail("The microphone could not be opened"))?;
            let _ = unit.set_property(
                DUCKING,
                Scope::Global,
                Element::Output,
                Some(&Ducking { advanced: 0, level: DUCK_LEAST }),
            );
        }
        let native = unit
            .stream_format(
                if kind == Kind::Both { Scope::Output } else { Scope::Input },
                Element::Input,
            )
            .map_err(fail("The microphone could not be read"))?;
        unit.set_stream_format(mono(native.sample_rate), Scope::Output, Element::Input)
            .map_err(fail("The microphone could not be set up"))?;
        let rate = native.sample_rate as i32;
        let lower = LinearResampler::create(rate, RATE).ok_or("The microphone rate is unusual")?;
        unit.set_input_callback(move |args: render_callback::Args<data::NonInterleaved<f32>>| {
            if let Some(samples) = args.data.channels().next() {
                let _ = heard.send(Input::Sound(lower.resample(samples, false)));
            }
            Ok(())
        })
        .map_err(fail("The microphone could not be started"))?;
        if kind == Kind::Both {
            speak(&mut unit, native.sample_rate, queue, levels)?;
        }
        begin(&mut unit)?;
        Ok(Self {
            unit,
            kind,
            rate: if kind == Kind::Both { rate } else { 0 },
            devices,
        })
    }
}
