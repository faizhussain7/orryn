use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use parking_lot::Mutex;
use sherpa_onnx::LinearResampler;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
    AUDIO_EFFECT_STATE_ON, AudioCategory_Communications, AudioCategory_Speech,
    AudioClientProperties, EDataFlow, IAudioCaptureClient, IAudioClient2, IAudioEffectsManager,
    IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eCapture,
    eCommunications, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects};
use windows::core::GUID;

use super::audio::{Kind, Levels, Queue, RATE, play};
use super::listen::Input;

const SPEAKER: i32 = 48_000;
const FLOAT: u16 = 3;
const BUFFER: i64 = 1_000_000;
const ECHO: GUID = GUID::from_u128(0x6f64adbe_8211_11e2_8c70_2c27d7f001fa);

pub struct Sound {
    kind: Kind,
    clean: bool,
    stop: Arc<AtomicBool>,
    lost: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Event(HANDLE);

impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Com;

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn device(flow: EDataFlow, call: bool) -> windows::core::Result<(IMMDevice, String)> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device =
            all.GetDefaultAudioEndpoint(flow, if call { eCommunications } else { eConsole })?;
        let id = device.GetId()?;
        let name = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.as_ptr().cast()));
        Ok((device, name))
    }
}

struct Line {
    client: IAudioClient2,
    ready: Event,
    name: String,
}

fn line(flow: EDataFlow, call: bool) -> windows::core::Result<Line> {
    unsafe {
        let (device, name) = device(flow, call)?;
        let client: IAudioClient2 = device.Activate(CLSCTX_ALL, None)?;
        client.SetClientProperties(&AudioClientProperties {
            cbSize: size_of::<AudioClientProperties>() as u32,
            eCategory: if call { AudioCategory_Communications } else { AudioCategory_Speech },
            ..Default::default()
        })?;
        let format = WAVEFORMATEX {
            wFormatTag: FLOAT,
            nChannels: 1,
            nSamplesPerSec: SPEAKER as u32,
            nAvgBytesPerSec: SPEAKER as u32 * 4,
            nBlockAlign: 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            BUFFER,
            0,
            &format,
            None,
        )?;
        let ready = Event(CreateEventW(None, false, false, None)?);
        client.SetEventHandle(ready.0)?;
        Ok(Line { client, ready, name })
    }
}

fn removes_echo(client: &IAudioClient2) -> bool {
    unsafe {
        let Ok(effects) = client.GetService::<IAudioEffectsManager>() else {
            return false;
        };
        let (mut list, mut count) = (std::ptr::null_mut(), 0);
        if effects.GetAudioEffects(&mut list, &mut count).is_err() || list.is_null() {
            return false;
        }
        let found = std::slice::from_raw_parts(list, count as usize)
            .iter()
            .any(|effect| effect.id == ECHO && effect.state == AUDIO_EFFECT_STATE_ON);
        CoTaskMemFree(Some(list.cast()));
        found
    }
}

struct Lines {
    microphone: Option<(Line, IAudioCaptureClient)>,
    speaker: Option<(Line, IAudioRenderClient, u32)>,
}

fn open(kind: Kind) -> windows::core::Result<Lines> {
    let call = kind == Kind::Both;
    unsafe {
        let microphone = if kind.hears() {
            let microphone = line(eCapture, call)?;
            let capture = microphone.client.GetService()?;
            Some((microphone, capture))
        } else {
            None
        };
        let speaker = if kind.speaks() {
            let speaker = line(eRender, call)?;
            let (render, size) = (speaker.client.GetService()?, speaker.client.GetBufferSize()?);
            speaker.client.Start()?;
            Some((speaker, render, size))
        } else {
            None
        };
        if let Some((microphone, _)) = &microphone {
            microphone.client.Start()?;
        }
        Ok(Lines { microphone, speaker })
    }
}

impl Lines {
    fn turn(
        &self,
        lower: &LinearResampler,
        heard: &Sender<Input>,
        queue: &Mutex<Queue>,
        levels: &Levels,
    ) -> windows::core::Result<()> {
        const WAIT: u32 = 200;
        unsafe {
            let microphone = self.microphone.iter().map(|(line, _)| line.ready.0);
            let speaker = self.speaker.iter().map(|(line, _, _)| line.ready.0);
            let events: Vec<HANDLE> = microphone.chain(speaker).collect();
            WaitForMultipleObjects(&events, false, WAIT);
            if let Some((_, capture)) = &self.microphone {
                while capture.GetNextPacketSize()? > 0 {
                    let (mut data, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                    capture.GetBuffer(&mut data, &mut count, &mut flags, None, None)?;
                    let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    let samples = if silent || data.is_null() {
                        vec![0.0; count as usize]
                    } else {
                        std::slice::from_raw_parts(data.cast::<f32>(), count as usize).to_vec()
                    };
                    capture.ReleaseBuffer(count)?;
                    let _ = heard.send(Input::Sound(lower.resample(&samples, false)));
                }
            }
            if let Some((speaker, render, size)) = &self.speaker {
                let ahead = (SPEAKER as u32 / 25).min(*size);
                let free = ahead.saturating_sub(speaker.client.GetCurrentPadding()?);
                if free > 0 {
                    let out = render.GetBuffer(free)?.cast::<f32>();
                    play(queue, levels, std::slice::from_raw_parts_mut(out, free as usize), SPEAKER);
                    render.ReleaseBuffer(free, 0)?;
                }
            }
        }
        Ok(())
    }

    fn changed(&self, call: bool) -> bool {
        let other = |flow, line: &Line| device(flow, call).is_ok_and(|(_, name)| name != line.name);
        self.microphone.as_ref().is_some_and(|(line, _)| other(eCapture, line))
            || self.speaker.as_ref().is_some_and(|(line, _, _)| other(eRender, line))
    }
}

impl Drop for Lines {
    fn drop(&mut self) {
        unsafe {
            if let Some((microphone, _)) = &self.microphone {
                let _ = microphone.client.Stop();
            }
            if let Some((speaker, _, _)) = &self.speaker {
                let _ = speaker.client.Stop();
            }
        }
    }
}

impl Sound {
    pub fn clean(&self) -> bool {
        self.clean
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn rate(&self) -> i32 {
        if self.kind.speaks() { SPEAKER } else { 0 }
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
        let stop = Arc::new(AtomicBool::new(false));
        let lost = Arc::new(AtomicBool::new(false));
        let (tell, opened) = channel();
        let (stopped, gone) = (stop.clone(), lost.clone());
        let thread = std::thread::Builder::new()
            .name("orryn-sound".into())
            .spawn(move || {
                if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                    return;
                }
                let _com = Com;
                let Some(lower) = LinearResampler::create(SPEAKER, RATE) else {
                    return;
                };
                let lines = match open(kind) {
                    Ok(lines) => lines,
                    Err(problem) => {
                        let _ = tell.send(Err(problem.message()));
                        return;
                    }
                };
                let clean = lines.microphone.as_ref().is_some_and(|(line, _)| removes_echo(&line.client));
                let _ = tell.send(Ok(clean));
                let mut checked = std::time::Instant::now();
                while !stopped.load(Ordering::Acquire) {
                    let broken = lines.turn(&lower, &heard, &queue, &levels).is_err();
                    let look = checked.elapsed().as_secs() >= 2;
                    if look {
                        checked = std::time::Instant::now();
                    }
                    if broken || look && lines.changed(kind == Kind::Both) {
                        gone.store(true, Ordering::Release);
                        return;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let clean = opened
            .recv()
            .unwrap_or_else(|_| Err("Windows sound is not available".into()))
            .map_err(|e| {
                let what = if kind.hears() { "microphone" } else { "speaker" };
                format!("The {what} could not be opened: {e}")
            })?;
        Ok(Self {
            kind,
            clean: clean && kind == Kind::Both,
            stop,
            lost,
            thread: Some(thread),
        })
    }
}
