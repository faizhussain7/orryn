use std::path::PathBuf;

use crate::models::parts::{Files, Part};

const HEAR: &str = "ggml-small-q8_0.bin";
const PACK: &str = "sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-v2-int8-2026-02-05";
const SPEAK: &str = "sherpa-onnx-supertonic-3-tts-int8-2026-05-11";
const WAKE: &str = "sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20";
const SPEECH: &str = "silero_vad.int8.onnx";

const BASIC: &[Part] = &[
    Part {
        name: SPEECH,
        from: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models",
        size: 212_860,
        sha256: "c36d490aff5ab924ca6c7aeec4d8f6bd3d22db6fa17611b9c5b17eae58ac3a20",
        packed: false,
    },
    Part {
        name: WAKE,
        from: "https://github.com/k2-fsa/sherpa-onnx/releases/download/kws-models",
        size: 32_885_699,
        sha256: "68447f4fbc67e70eee3a93961f36e81e98f47aef73ce7e7ca00885c6cd3616a6",
        packed: true,
    },
    Part {
        name: SPEAK,
        from: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models",
        size: 128_774_318,
        sha256: "82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427",
        packed: true,
    },
    Part {
        name: HEAR,
        from: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1",
        size: 264_464_607,
        sha256: "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f",
        packed: false,
    },
];

const LANGUAGES: &[Part] = &[Part {
    name: PACK,
    from: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models",
    size: 292_313_120,
    sha256: "951b32409aade32bd525310bb39e9666773ba3fc611a39e817f620936d76c631",
    packed: true,
}];

pub fn folder() -> PathBuf {
    crate::paths::app_root().join("voice")
}

pub fn speech() -> PathBuf {
    folder().join(SPEECH)
}

pub fn hear() -> PathBuf {
    folder().join(HEAR)
}

pub fn pack() -> PathBuf {
    folder().join(PACK)
}

pub fn speak() -> PathBuf {
    folder().join(SPEAK)
}

pub fn wake() -> PathBuf {
    folder().join(WAKE)
}

pub fn basic() -> Files {
    Files::new(folder(), BASIC)
}

pub fn languages() -> Files {
    Files::new(folder(), LANGUAGES)
}
