<p align="center">
  <img src="docs/media/banner.png" alt="Orryn, your private super AI. It runs on your own device: Android, macOS and Windows." width="100%">
</p>

<p align="center">
  <a href="https://github.com/faizhussain7/orryn/releases/latest"><img src="https://img.shields.io/github/v/release/faizhussain7/orryn?style=flat-square&label=release&color=E5A446&labelColor=101011" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/code-MIT-E5A446?style=flat-square&labelColor=101011" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/runs_on-Android_%7C_macOS_%7C_Windows-E5A446?style=flat-square&labelColor=101011" alt="Runs on Android, macOS and Windows">
  <img src="https://img.shields.io/badge/built_in-Rust-E5A446?style=flat-square&labelColor=101011" alt="Built in Rust">
</p>

<h3 align="center">Your private super AI, working on your device instead of someone else's computer.</h3>

<p align="center">
  Download an open model once. Orryn then thinks, answers and gets things done on your own phone or computer.<br>
  Its own browser. Hands for your apps. An encrypted memory.<br>
  No account. No message cap. No hidden prompt.
</p>

<p align="center">
  <a href="https://github.com/faizhussain7/orryn/releases/latest"><b>Download</b></a> &nbsp;|&nbsp;
  <a href="#new-in-410">What's new</a> &nbsp;|&nbsp;
  <a href="#private-by-design">Privacy</a> &nbsp;|&nbsp;
  <a href="#how-it-compares">Compare</a> &nbsp;|&nbsp;
  <a href="#what-it-is-built-with">Built with</a> &nbsp;|&nbsp;
  <a href="#get-started">Build it</a>
</p>

## Watch it

<table>
  <tr>
    <td width="68%" align="center" valign="middle">
      <a href="docs/media/orryn-launch.mp4"><img src="docs/media/preview.webp" alt="Widescreen preview of the Orryn film: nine other AI apps and their drawbacks, the Orryn reveal, one request carried out across two apps with an approval before sending, where each app keeps its browser, and a side by side comparison."></a>
    </td>
    <td width="32%" align="center" valign="middle">
      <a href="docs/media/orryn-launch-4x5.mp4"><img src="docs/media/preview-4x5.webp" alt="Vertical preview of the same film"></a>
    </td>
  </tr>
  <tr>
    <td align="center"><a href="docs/media/orryn-launch.mp4"><b>Full film with sound</b></a> (2 min 4 s, 16:9)</td>
    <td align="center"><a href="docs/media/orryn-launch-4x5.mp4"><b>Vertical cut</b></a> (4:5)</td>
  </tr>
</table>

<p align="center">
  Same film, other soundtracks: <a href="docs/media/orryn-launch-close-up.mp4">Close Up</a> or <a href="docs/media/orryn-launch-skyline.mp4">Skyline</a>
</p>

## New in 4.1.0

- **It hears you better.** Orryn now listens with OpenAI's Whisper, running on your device, and answers in the language you speak. In our recorded tests it made about half as many word errors on Indian English as before.
- **Ten voices to choose from.** Tap one in Settings to hear it, and pick one of three speeds.
- **It keeps your screen in mind.** Ask about the app in front once, then keep asking. The panel stays open, and you can type in it too.
- **Models you can find.** One search box for all of Hugging Face, results while you type, and a clear line for what fits your device.
- **Search everything** with <kbd>Cmd</kbd>/<kbd>Ctrl</kbd> <kbd>K</kbd>: chats by what was said in them, settings and models.
- **Steadier chats.** A chat you open again no longer turns into nonsense, and a reply that starts to loop is stopped.

[Full release notes](docs/releases/4.1.0.md)

## New in 4.0.0

**Orryn is now an assistant you can call from anywhere, not only an app you open.**

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/media/panel.png" alt="The floating Orryn panel on a computer, with an answer and buttons to insert, open or copy it"></td>
    <td width="50%" valign="top"><img src="docs/media/assistant.png" alt="The Orryn panel at the bottom of an Android phone, over another app"></td>
  </tr>
  <tr>
    <td valign="top"><b>Over any window on Mac and Windows.</b> Hold <kbd>Option</kbd>/<kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>Space</kbd>, speak and let go. A small panel shows what Orryn heard and answers without bringing the app forward.</td>
    <td valign="top"><b>Your phone's assistant on Android.</b> Choose Orryn once, then hold the power button or swipe from a corner. There is a quick settings button too, and "Hey Orryn" can listen outside the app if you turn it on.</td>
  </tr>
</table>

- **It works out which language you speak.** Speak any of 36 languages and Orryn answers in the same one, and stays in it until you change. You can also name the languages you use, which makes it more exact.
- **Ask about what is on your screen.** "What is on this screen?" or "Reply that I will be late". Orryn reads the text of the app in front and keeps reading it for your next questions until you tap its name away. **Insert** puts the reply into the box you were typing in.
- **Dictate into any app.** Hold <kbd>Option</kbd>/<kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>D</kbd> on a computer. On Android, Orryn can also be the voice input for apps that ask for one.
- **Live translation.** Pick two languages and talk. Each side is said in the other language by the model you downloaded.
- **Routines.** Give a request a short name such as "Good morning", then say it, type it, or let it start at a set time while Orryn is running.
- **Quick commands without the model**: timers, volume, music, time, battery and opening apps.
- **Replies you can use**: quizzes that keep score, timers that ring, cards to flip through, charts and sliders.
- **A new Home, an Activity page** that lists what Orryn did and can undo saved files, and **Settings** sorted into short pages with a search.

Voice needs one download of about 407 MB. A second one of about 279 MB, used only for Hindi, Urdu, Arabic, Persian and other Indian languages, makes those clearer. [Every part is listed below](#what-it-is-built-with). Hearing, speaking and translating happen on your device. From a locked phone Orryn does not use your memories or device tools. [Full release notes](docs/releases/4.0.0.md)

## New in 1.5.0

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/media/apps.png" alt="Illustration: Orryn asks before it presses Send in a messages app"></td>
    <td width="50%" valign="top"><img src="docs/media/notifications.png" alt="Illustration: three notifications with a countdown, a picture with buttons, and live progress"></td>
  </tr>
  <tr>
    <td valign="top"><b>It can use your apps.</b> Ask for something inside an app. Orryn opens it, reads the screen, then taps and types step by step. It asks before it uses an app, and always before a button that looks like it sends, buys or deletes.</td>
    <td valign="top"><b>It designs its own notifications.</b> Pictures, lists, progress, countdowns, colours and link buttons, as far as your system supports them. A running reply shows its current step, and you can answer its questions from there.</td>
  </tr>
  <tr>
    <td valign="top"><img src="docs/media/steps.png" alt="Illustration: the desktop app listing every step of a reply, with one step opened"></td>
    <td valign="top"><img src="docs/media/encrypted.png" alt="Illustration: chat messages turned into encrypted text with a lock"></td>
  </tr>
  <tr>
    <td valign="top"><b>Every step, kept.</b> Thoughts, tools, commands and searches stay in order with their results. Tap one to open it. On the desktop, the sidebar now folds down to a slim strip.</td>
    <td valign="top"><b>Kept under lock.</b> The steps are saved with the chat, encrypted like the rest of it.</td>
  </tr>
</table>

Attachments grew too: documents up to 60 MB, plus older Office files, RTF, EPUB, web pages and ZIP archives. [Full release notes](docs/releases/1.5.0.md)

## Private by design

| | |
|---|---|
| **Where replies are made** | On your device, with llama.cpp |
| **Chats and memories** | Encrypted with ChaCha20-Poly1305 |
| **The key** | Protected by Android Keystore, macOS Keychain or Windows Credential Manager |
| **The browser** | Orryn's own, with its tabs, bookmarks and history kept apart from your everyday browser. The model can also use it: wait for a page, read exact parts, use tabs, take screenshots and download files you approve |
| **What the model is told** | A short note about its tools and layouts, [public in the code](src/tools/registry.rs). With device tools, Web and Rich replies all off, there is no built-in system prompt. Saved memories and anything you attach or search for are added only when you use them |
| **Limits** | No message cap and no plan. Your model and hardware set the pace, and one reply can take up to 24 steps |
| **Downloaded models** | Checked against their published SHA-256 |
| **When it goes online** | Listing and downloading models from Hugging Face, the voice files from GitHub and Hugging Face if you turn voice on, the web features you turn on, pages you open in the browser and an update check on GitHub at launch, and about twice a day on Android, that you can turn off |

Encryption covers chats and memories. Settings, downloaded models and browsing data are stored as ordinary files. Details and limits are in [SECURITY.md](SECURITY.md).

## Yours to shape

<table>
  <tr>
    <td width="33%" valign="top"><img src="docs/media/memory.png" alt="The memory vault with three saved facts"></td>
    <td width="33%" valign="top"><img src="docs/media/models.png" alt="The model library showing which models run well on this phone"></td>
    <td width="33%" valign="top"><img src="docs/media/browser.png" alt="The built-in browser's start page with bookmarks and history"></td>
  </tr>
  <tr>
    <td valign="top"><b>Memory vault.</b> Save what every reply should know. Encrypted on disk.</td>
    <td valign="top"><b>Model library.</b> GGUF models from Hugging Face, marked by what your hardware can run.</td>
    <td valign="top"><b>Built-in browser.</b> Links open in Orryn, with tabs, bookmarks, a private window, tracker blocking and clear on exit.</td>
  </tr>
</table>

## Replies that take shape

Tables, code, diagrams and math are drawn as part of the reply. Ask for a calculator, game, chart or tool and the model writes a working page: live inside the chat on macOS and Windows. On Android the chat shows a picture of the finished page, and a tap opens it full screen. Ask for a change and the model can rewrite only that part. Pages keep their own data between visits and can read device facts such as battery or calendar through a short allowed list. They cannot reach the internet or your files.

<table>
  <tr>
    <td width="33%" valign="top"><img src="docs/media/chat.png" alt="A reply laid out as a four step weekly timeline"></td>
    <td width="33%" valign="top"><img src="docs/media/cards.png" alt="A reply with a bar chart of study hours and a checklist"></td>
    <td width="33%" valign="top"><img src="docs/media/table.png" alt="A reply comparing three coffee brewing methods in a table"></td>
  </tr>
  <tr>
    <td align="center">Plan</td>
    <td align="center">Review</td>
    <td align="center">Compare</td>
  </tr>
</table>

## How it compares

<p align="center">
  <img src="docs/media/compare.png" alt="Ten AI apps compared on running on your device, working offline, open source and an Android app. Orryn is the only one of the ten with all four." width="860">
</p>

**Built in, or added on**

| | A browser | Using other apps for you |
|---|---|---|
| **Orryn** | **Built in, on your device** | **Built in**: reads the screen, taps and types on your device |
| **LM Studio** | Through [MCP servers](https://lmstudio.ai/docs/app/plugins/mcp) you set up | Through MCP servers you set up |
| **Jan** | Through an [MCP server and a Chrome extension](https://www.jan.ai/docs/desktop/mcp) | Through MCP servers you set up |
| **Ollama** | [Web search](https://docs.ollama.com/capabilities/web-search), no browser listed | Not listed in its [docs](https://docs.ollama.com/) |
| **Grok Bot** | On its [cloud computer](https://docs.grok.com/grok-bot/faq) | On its cloud computer. It can run commands on your desktop if you allow it |
| **Claude Duet** | [In the cloud](https://support.claude.com/en/articles/17631495-get-started-with-claude-duet) | Through the accounts you connect |

**What happens to your chats**

| | |
|---|---|
| **Orryn** | Made and kept on your device, encrypted |
| **ChatGPT** | [May be used for training](https://help.openai.com/en/articles/5722486-how-your-data-is-used-to-improve-model-performance) on personal plans unless you switch it off |
| **Gemini** | [People may review some chats](https://support.google.com/gemini/answer/13594961?hl=en). Reviewed ones are kept for up to three years |
| **Copilot** | [Can be used to personalise Bing and MSN](https://support.microsoft.com/en-us/privacy/microsoft-copilot/privacy-controls) unless you switch it off |
| **Perplexity** | [Data retention for AI is on by default](https://www.perplexity.ai/help-center/en/articles/11564572-data-collection-at-perplexity). Data already used for training cannot be removed |

**Next to cloud agents**

| | Orryn | Grok Bot | Claude Duet |
|---|---|---|---|
| **Works on** | Your phone or computer | A [cloud computer](https://docs.grok.com/grok-bot/faq) | A [cloud computer](https://support.claude.com/en/articles/17631495-get-started-with-claude-duet) |
| **Usage limits** | None from Orryn | [Weekly](https://docs.grok.com/x-subscription/grok-bot) | [Per session and weekly](https://support.claude.com/en/articles/11647753-how-do-usage-and-length-limits-work), depending on the plan |
| **Account** | None | Required | Required |
| **Price** | Free | Comes with paid plans | Comes with paid plans |
| **System prompt** | Public in this repository | xAI [publishes prompts](https://github.com/xai-org/grok-prompts) for the Grok chat assistant. Grok Bot is not on that list | Anthropic [publishes one version](https://platform.claude.com/docs/en/release-notes/system-prompts) of the core prompt for its Claude apps and says other versions are not published |
| **Keeps going with your device off** | No | Yes | Yes |

**Next to other local apps**

| | Orryn | LM Studio | Jan | Ollama |
|---|---|---|---|---|
| **Computers** | macOS, Windows | [macOS, Windows, Linux](https://lmstudio.ai/docs/app/system-requirements) | [macOS, Windows, Linux](https://github.com/janhq/jan) | [macOS, Windows, Linux](https://github.com/ollama/ollama) |
| **Phones** | Android | [iPhone and iPad](https://lmstudio.ai/locally), as Locally | None listed | None listed |
| **Cloud models** | None | [Optional, paid](https://lmstudio.ai/pricing) | [Optional](https://github.com/janhq/jan) | [Optional](https://docs.ollama.com/cloud) |
| **App code** | MIT | [Closed](https://lmstudio.ai/app-terms) | Apache 2.0 | MIT |

**Where the others are ahead.** Cloud agents run much larger models than a phone or laptop can, and they carry on when your device is off. LM Studio, Jan and Ollama also answer on your own computer when you use local models. They run on Linux too, and can act as a local server for other programs.

<sub>Taken from each maker's public pages on 15 December 2026. Products and plans change, so check their pages. All product names belong to their owners, and none of them is connected with Orryn.</sub>

## What it is built with

Orryn is one Rust app on every platform. The models are open, and all of them run on your device.

| Part | What does the work |
|---|---|
| **Interface** | [Rune](https://github.com/anomalyco/rune), a GPU UI framework for Rust, with the same screens on Android, macOS and Windows |
| **Thinking and writing** | [llama.cpp](https://github.com/ggml-org/llama.cpp) with the GGUF model you pick from Hugging Face. It uses the graphics chip on Apple silicon and the processor on Android and Windows |
| **Browser and live pages** | The web engine already on your system: Android WebView, WKWebView or WebView2, through [wry](https://github.com/tauri-apps/wry) on computers |
| **Encryption** | ChaCha20-Poly1305, with the key held by Android Keystore, macOS Keychain or Windows Credential Manager |

**Voice, part by part**

| Part | Model | Runs with | Download |
|---|---|---|---|
| **Hearing** | OpenAI's Whisper small, 8-bit | [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | 252 MB |
| **Speaking** | Supertonic 3, ten voices, 31 languages | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) | 123 MB |
| **"Hey Orryn"** | A small Zipformer wake word model | sherpa-onnx | 31 MB |
| **Noticing speech** | Silero VAD | sherpa-onnx | 0.2 MB |
| **Clearer Hindi, Urdu, Arabic, Persian and other Indian languages**, only if you use them | Meta Omnilingual ASR | sherpa-onnx | 279 MB |

Languages Supertonic does not speak use the voices your device already has. The voice files are downloaded only when you turn voice on, and checked against known SHA-256 sums.

## On the desktop too

<p align="center">
  <img src="docs/media/desktop.png" alt="Orryn on macOS with a sidebar, recent chats and a timeline reply" width="860">
</p>

One interface adapts to portrait, landscape and desktop windows, in dark or light. Desktop builds add a tray icon, native menus, opening at login, in-app updates, and dropping files on the window.

| Shortcut | |
|---|---|
| <kbd>Option/Alt</kbd> <kbd>Shift</kbd> <kbd>Space</kbd> | Hold to talk from any app |
| <kbd>Option/Alt</kbd> <kbd>Shift</kbd> <kbd>D</kbd> | Hold to dictate into any app |
| <kbd>Cmd/Ctrl</kbd> <kbd>Shift</kbd> <kbd>Space</kbd> | Bring Orryn forward |
| <kbd>Cmd/Ctrl</kbd> <kbd>K</kbd> | Search all of Orryn: chats, models, settings and actions |
| <kbd>Cmd/Ctrl</kbd> <kbd>B</kbd> | Fold the sidebar |

## Everything in the box

<details open>
<summary><b>Chat and models</b></summary>

- **Offline chat** through llama.cpp once a model is downloaded.
- **Tools that fit the model.** Orryn reads how each model you download expects to call tools, and checks how well it does.
- **Context that follows the model**, growing with the chat up to what the model supports and the device's memory can hold.
- **Thinking on Auto**, so reasoning models think about hard questions and answer simple ones straight away. It can also be always on, off or limited in length.
- **Live usage in the message box**: how full the context is, with CPU and, where the system reports it, GPU.
- **A download engine** written in Rust that adds connections while they help, with a queue, pause and resume, and an optional speed limit.
- **Replies that keep going** on Android when you leave the app.
- **Attachments**: text, code, PDF, Word, Excel, PowerPoint, OpenDocument, RTF, EPUB, web pages and ZIP archives. For long ones the model gets the passages that best match your question. Scans and photos are not read.
</details>

<details>
<summary><b>Getting things done</b></summary>

- **Your device**: ask in your own words and the model picks a tool by itself. It can read battery, storage, network, location, photos, Bluetooth, clipboard, contacts and calendar, add events, show notifications and open apps. Each private source needs your permission first. Windows has no contacts or calendar access.
- **Other apps**: works the same way in any app on Android, macOS and Windows that describes its screen to accessibility tools. Orryn refuses system settings, terminals, password apps and known banking and payment apps, and never types passwords.
- **Your files**: find and open them, read text, PDF, Word, Excel and PowerPoint files, and save text files.
- **The terminal**: for anything else, the model can use zsh on macOS, PowerShell on Windows or the Android shell, step by step. It reads each result, corrects its mistakes and carries on until the task is done.
- **Plans and undo**: for bigger tasks the model can show its plan as a live checklist. Files it saves have an **Undo** button, which puts the old version back unless the file was changed since.
- **You set the pace**: the mode button in the message box switches between **Ask first**, **Auto edits** (saves new files by itself) and **Auto run** (runs commands and uses apps by itself). Commands that only look always run. Auto run still asks before commands known to delete, stop or send things, before buttons that look like they send, buy or delete, and before running scripts once the reply has read a file or a web page. **Full auto**, chosen in Settings, does not ask, except before wiping a disk or a main folder. A web page could then trick the model into doing something you did not want, so use it only for work you trust. **Allow all in this reply** gives the same freedom to one reply.
</details>

<details>
<summary><b>Talking</b></summary>

- **It listens with Whisper and speaks with Supertonic**, both on your device. Recordings of your voice are not sent anywhere.
- **Talk over it.** Start speaking while Orryn answers and it stops and listens. A short "yes" or a cough only makes it quieter for a moment.
- **Your words appear as you speak**, and the answer starts from the first finished sentence.
- **Ten voices to choose from**, each with a preview, at three speeds.
- **Its own voice for 31 languages**, with your device's voices for others. If there is none, the answer is shown on the screen.
- **"Hey Orryn"** and spoken calendar reminders are off until you turn them on. On Android a notification shows while Orryn listens outside the app and can turn it off.
- **Approvals still wait for a tap.** Speaking never approves anything.
- **Screens stay private.** Orryn looks at the app in front only when you ask about it and while its name shows in the panel, never saves what it read, skips password fields, and refuses password, banking and payment apps it knows.
</details>

<details>
<summary><b>The web, when you want it</b></summary>

- **Lookups, page reading and image search**, off until you switch Web on. The model searches only when a question needs it, and leaves the web alone when you say so.
- **Live links**: a map, video or page opens inside the chat on macOS and Windows, ready to use. On Android it opens in the built-in browser.
</details>

<sub>The phone and desktop screenshots show the real interface filled with sample data. The film mixes the same kind of screenshots with illustrations based on the interface, also with sample data. The comparison picture and the four pictures under New in 1.5.0 come from it. Replies are examples, not captured model output. Film music is from Mixkit under the <a href="https://mixkit.co/license/">Mixkit Stock Music Free License</a> and is not covered by this repository's MIT license.</sub>

## Get started

**[Download Orryn](https://github.com/faizhussain7/orryn/releases)** for Android 12 or later (64-bit ARM), Apple silicon Macs or 64-bit Windows. The desktop builds are not signed with a developer certificate.

Orryn updates itself from **Settings**, on the Mac and Windows from 0.7.0 and on Android from 1.6.0. It checks GitHub, downloads the new version, checks its SHA-256 and installs it. Android asks you to confirm.

The Mac app is not notarized yet, so macOS blocks it the first time. Drag Orryn to Applications, open it once and choose **Done**, then go to **System Settings > Privacy & Security** and click **Open Anyway**.

To build from source instead, you need [rustup](https://rustup.rs) (the toolchain is pinned in [rust-toolchain.toml](rust-toolchain.toml)) and CMake for llama.cpp.

```bash
git clone https://github.com/faizhussain7/orryn.git
cd orryn
cargo run --release
```

<details>
<summary><b>macOS app bundle</b></summary>

```bash
scripts/bundle-macos.sh
```

Writes `dist/Orryn.app`, signed ad hoc for local use.
</details>

<details>
<summary><b>Windows</b></summary>

Install the Visual Studio C++ build tools, CMake and LLVM, then:

```powershell
cargo run --release
```
</details>

<details>
<summary><b>Android</b></summary>

You need the Android SDK, NDK `28.2.13676358`, JDK 17 and `cargo install cargo-ndk --locked`.

```bash
rustup target add aarch64-linux-android
scripts/package-android-libs.sh
cd android/gradle && ./gradlew installDebug
```

Only `arm64-v8a` is built.
</details>

<details>
<summary><b>The built-in browser</b></summary>

It uses the web engine already on your system: Android WebView, WKWebView on macOS and WebView2 on Windows. The Android version is part of the app. The desktop version is a small crate in [browser/](browser/), which `scripts/bundle-macos.sh` includes unless `ORRYN_SKIP_BROWSER=1` is set. For `cargo run`, build it once into the same folder:

```bash
cargo build --release --manifest-path browser/Cargo.toml --target-dir target
```

Without it, links open in your system browser.
</details>

<details>
<summary><b>Faster interface work</b></summary>

`--no-default-features` skips llama.cpp, which compiles much faster:

```bash
cargo run --no-default-features
cargo test --no-default-features
```
</details>

## Known limits

- Reply speed and quality depend on the model you pick and the device it runs on.
- Android needs version 12 or later, and running a model needs a processor with dot-product instructions.
- In the macOS browser, pages cannot show their own pop-up messages.
- Voice is an early version. Hearing was tested on recordings (200 clips in English and 216 in 18 other languages), not with many real people, rooms or microphones. Very short phone calls and noisy recordings are still hard for it.
- Voice keeps its hearing and speaking models in memory while you talk, and the hearing model alone is about 250 MB. Phones with little free memory may be slow.
- Routines with a set time start only while Orryn is running, and on Android only while it is open.
- The Windows build is opened on a build server before each release, but has not been tried on an everyday Windows PC yet.

## Bugs and issues

In the app, open **Settings > Help**. It starts a GitHub report with your version and device filled in, or an email to the developer. You can also [open an issue here](https://github.com/faizhussain7/orryn/issues/new/choose) or write to [mfaizhussain7@gmail.com](mailto:mfaizhussain7@gmail.com).

Issues are public, so leave out private chats and personal details. Report security problems as described in [SECURITY.md](SECURITY.md).

## Buy me a coffee

Orryn is free. If it helps you, you can support it. Scan a card with your phone, or use the details under it.

<table>
  <tr>
    <td width="50%" align="center" valign="top"><img src="docs/media/pay-upi.png" alt="QR code for paying with any UPI app, to faizhussain7@sbi" width="300"></td>
    <td width="50%" align="center" valign="top"><a href="https://www.paypal.com/qrcodes/p2pqrc/CR7X8Q3Z78SU6"><img src="docs/media/pay-paypal.png" alt="QR code for paying with PayPal" width="300"></a></td>
  </tr>
  <tr>
    <td align="center"><b>UPI ID</b> <code>faizhussain7@sbi</code><br><b>UPI number</b> <code>8688848217</code></td>
    <td align="center"><a href="https://www.paypal.com/qrcodes/p2pqrc/CR7X8Q3Z78SU6"><b>Open PayPal</b></a></td>
  </tr>
</table>

The same cards are in the app under **Settings > Buy me a coffee**.

## Contributing and license

Start with [CONTRIBUTING.md](CONTRIBUTING.md). The interface is built with [Rune](https://github.com/anomalyco/rune), a GPU UI framework for Rust.

Code is [MIT](LICENSE). The Orryn name, logo and icons are reserved; see [NOTICE](NOTICE). Bundled and linked components are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Copyright (c) 2026 Mohammed Faiz Hussain (MFH Apps / MFH APP Studio)
