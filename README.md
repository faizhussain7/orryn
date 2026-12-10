<p align="center">
  <img src="assets/orryn-logo.svg" width="120" alt="Orryn logo">
</p>

<h1 align="center">Orryn</h1>

<p align="center">
  A private AI companion that runs the model on your own phone or computer.<br>
  Android, macOS and Windows, from one Rust codebase.
</p>

## What it does

- **Offline chat** with GGUF models through llama.cpp. After the model is downloaded, replies are generated on the device.
- **Model library** from Hugging Face, filtered to what fits your hardware, with each maker's logo, license, context length, downloads and likes.
- **Memory vault** for facts you want every reply to know, encrypted on disk.
- **Device tools** such as status, calendar, contacts and sharing on Android.
- **Web lookups and pictures** only when you switch Web on.
- **Rich replies**: Markdown, code highlighting, math, diagrams, charts and checklists.
- **Command palette** (Cmd/Ctrl+K), chat history, message menus and swipe actions.
- **Desktop extras**: tray icon, Cmd/Ctrl+Shift+Space to bring Orryn forward, native menus and drag-and-drop text files.

The interface is built with [Rune](https://github.com/anomalyco/rune), a GPU UI framework for Rust, and adapts to portrait, landscape and desktop windows.

## Build

You need [rustup](https://rustup.rs) (the toolchain is pinned in `rust-toolchain.toml`) and CMake for llama.cpp.

### macOS

```bash
cargo run --release
scripts/bundle-macos.sh
```

The second command writes `dist/Orryn.app`, signed ad hoc for local use.

### Windows

Install the Visual Studio C++ build tools, CMake and LLVM, then:

```powershell
cargo run --release
```

### Android

You need the Android SDK, NDK `28.2.13676358`, JDK 17 and `cargo install cargo-ndk --locked`.

```bash
rustup target add aarch64-linux-android
scripts/package-android-libs.sh
cd android/gradle && ./gradlew installDebug
```

Only `arm64-v8a` is built.

### Built-in browser

Links open in Orryn's own browser, in [browser/](browser/), built on the [Servo](https://servo.org) engine written in Rust. It has tabs, bookmarks, history and settings. Servo does not yet handle every site, and videos on sites such as YouTube do not play.

It is a separate crate with a long first build. `scripts/bundle-macos.sh` and `scripts/package-android-libs.sh` include it unless `ORRYN_SKIP_BROWSER=1` is set. For `cargo run`, build it once into the same folder:

```bash
cargo build --release --manifest-path browser/Cargo.toml --target-dir target
```

Without it, links open in your system browser. On Android it needs Android 12 or later.

### Without a model engine

`--no-default-features` skips llama.cpp, which makes interface work much faster to compile:

```bash
cargo run --no-default-features
cargo test --no-default-features
```

## Network use

Orryn goes online to list and download models and show their details from Hugging Face, and for the web features you turn on. See [SECURITY.md](SECURITY.md).

## License

Code is [MIT](LICENSE). The Orryn name, logo and icons are reserved; see [NOTICE](NOTICE). Bundled and linked components are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Copyright (c) 2026 Mohammed Faiz Hussain (MFH Apps / MFH APP Studio)
