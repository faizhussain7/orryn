# Third-Party Notices

Orryn is built on the work of others. The main components shipped in its
binaries are listed here; `Cargo.lock` is the complete list of Rust crates, each
under its own license.

| Component | License | Source |
| --- | --- | --- |
| Rune (`rune`, `rune-kit`, `rune-notify`, Android host) | MIT, © 2026 Anomaly | <https://github.com/anomalyco/rune> |
| llama.cpp / ggml | MIT | <https://github.com/ggml-org/llama.cpp> |
| llama-cpp-2 | MIT OR Apache-2.0 | <https://github.com/utilityai/llama-cpp-rs> |
| Inter and IBM Plex Mono fonts | SIL OFL 1.1 | <https://github.com/rsms/inter>, <https://github.com/IBM/plex> |
| Marcellus font | SIL OFL 1.1 | <https://github.com/google/fonts/tree/main/ofl/marcellus> |
| winit, sctk-adwaita, parley_engine, wgpu-hal, naga (patched by Rune) | Their upstream licenses | via the Rune repository |
| LLVM libc++ (`libc++_shared.so` on Android) | Apache-2.0 WITH LLVM-exception | <https://libcxx.llvm.org> |
| wry (in the built-in browser and generated pages on macOS and Windows) | MIT or Apache-2.0 | <https://github.com/tauri-apps/wry> |
| whisper.cpp (hearing engine, in `third_party/whisper`) | MIT, © 2023-2026 The ggml authors | <https://github.com/ggml-org/whisper.cpp> |
| sherpa-onnx (voice, wake word and language pack engine) | Apache-2.0 | <https://github.com/k2-fsa/sherpa-onnx> |
| qrcodegen (the payment codes in Settings) | MIT | <https://github.com/nayuki/QR-Code-generator> |
| ONNX Runtime | MIT | <https://github.com/microsoft/onnxruntime> |
| Gradle Wrapper | Apache-2.0 | <https://gradle.org> |

Rune's own notices, including cursor images and other bundled assets, are in
[its THIRD_PARTY_NOTICES.md](https://github.com/anomalyco/rune/blob/befa88921d40e1b4d28537675538d8006b97ad93/THIRD_PARTY_NOTICES.md).

Model maker names and logos shown in the model list are loaded from Hugging Face
and belong to their owners.

The voice files are downloaded only when you turn voice on. OpenAI's Whisper
(small, MIT) for hearing comes from
[ggerganov/whisper.cpp on Hugging Face](https://huggingface.co/ggerganov/whisper.cpp).
Supertonic 3 for the voice, Silero VAD, a Zipformer wake word model and the
optional language pack, Meta Omnilingual ASR, come from the
[sherpa-onnx releases](https://github.com/k2-fsa/sherpa-onnx/releases). Each has
its own license.

Models are not part of Orryn. Each model you download from Hugging Face has its
own license and usage terms; check them before use.
