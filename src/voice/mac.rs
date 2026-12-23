//! Sound on a Mac. Apple's voice unit removes Orryn's own voice from the microphone.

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

/// `kAudioOutputUnitProperty_EnableIO`
const ENABLE_IO: u32 = 2003;
/// `kAUVoiceIOProperty_OtherAudioDuckingConfiguration` and its lowest level, macOS 14 and later.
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

// The unit is only started here and stopped on drop; its callbacks own everything they use.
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
    /// Orryn's own voice is taken out, so it can listen while it speaks.
    pub fn clean(&self) -> bool {
        self.kind == Kind::Both
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The rate that `Queue` must be filled at, or 0 without a speaker.
    pub fn rate(&self) -> i32 {
        self.rate
    }

    /// The person switched to another microphone or speaker.
    pub fn stale(&self) -> bool {
        self.devices != devices()
    }

    pub fn open(
        kind: Kind,
        heard: Sender<Input>,
        queue: Arc<Mutex<Queue>>,
        levels: Levels,
    ) -> Result<Self, String> {
        let devices = devices();
        let microphone = devices[0].ok_or("No microphone was found")?;
        let mut unit = match kind {
            Kind::Both => AudioUnit::new_uninitialized(IOType::VoiceProcessingIO),
            Kind::Microphone => audio_unit_from_device_id_uninitialized(microphone, true),
        }
        .map_err(fail("The microphone could not be opened"))?;
        if kind == Kind::Both {
            unit.set_property(ENABLE_IO, Scope::Input, Element::Input, Some(&1u32))
                .map_err(fail("The microphone could not be opened"))?;
            // Older systems do not know this one. They lower other sound a little more.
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
        let format = StreamFormat {
            sample_rate: native.sample_rate,
            sample_format: SampleFormat::F32,
            flags: LinearPcmFlags::IS_FLOAT
                | LinearPcmFlags::IS_PACKED
                | LinearPcmFlags::IS_NON_INTERLEAVED,
            channels: 1,
        };
        unit.set_stream_format(format, Scope::Output, Element::Input)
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
            unit.set_stream_format(format, Scope::Input, Element::Output)
                .map_err(fail("The speaker could not be set up"))?;
            unit.set_render_callback(
                move |mut args: render_callback::Args<data::NonInterleaved<f32>>| {
                    let mut channels = args.data.channels_mut();
                    let Some(out) = channels.next() else {
                        return Ok(());
                    };
                    play(&queue, &levels, out, rate);
                    Ok(())
                },
            )
            .map_err(fail("The speaker could not be started"))?;
        }
        unit.initialize()
            .map_err(fail("Sound could not be started"))?;
        unit.start().map_err(fail("Sound could not be started"))?;
        Ok(Self {
            unit,
            kind,
            rate: if kind == Kind::Both { rate } else { 0 },
            devices,
        })
    }
}
