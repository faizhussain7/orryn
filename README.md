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
  <a href="#what-orryn-is">What it is</a> &nbsp;|&nbsp;
  <a href="#whats-new">What's new</a> &nbsp;|&nbsp;
  <a href="#private-by-design">Privacy</a> &nbsp;|&nbsp;
  <a href="#how-it-compares">Compare</a> &nbsp;|&nbsp;
  <a href="#what-it-is-built-with">Built with</a> &nbsp;|&nbsp;
  <a href="#get-started">Build it</a>
</p>

## What Orryn is

Orryn is a personal AI app for Android, macOS and Windows. You can chat with it, talk to it, or call it over whatever you are doing. It writes and explains, reads your documents, answers questions about the app in front of you, and carries out tasks in your files and other apps.

The part that thinks is an open model you choose and download once. It runs on your phone or computer, so there is no Orryn server in the middle, no account to make, and chat keeps working with the internet off. If you want a bigger model now and then, you can connect one in the cloud with your own account. That stays off until you choose it.

**From question to answer**

1. **You pick a model.** Orryn looks at your device's memory, processor and free space, and marks each model from Hugging Face as *Runs well*, *Slower*, *Tight fit* or *Too large*. It suggests one to start with.
2. **You download it once.** The file is checked against its published SHA-256. From then on it is yours, offline.
3. **You ask**, by typing, by speaking, or from another app.
4. **It works on it.** If the answer needs your calendar, a file, a web page or another app, the model picks the tool by itself, and Orryn asks you first where it matters.
5. **You get an answer you can use**: text, a table, a chart, a checklist or a small working page. The chat and every step behind it are saved encrypted.

**Things to ask it**

| You say | What happens |
|---|---|
| "What is on this screen?" | Orryn reads the text of the app in front and explains it |
| "Reply that I will be late" | It writes the reply, and **Insert** puts it in the box you were typing in |
| "What does this contract say about leaving early?" | With the PDF attached, it finds the passages that match and answers from them |
| "What do I have on Thursday?" | It asks to see your calendar, then answers |
| "What does this sign say?" | With a photo attached, a model that can see reads it on your device |
| "What did we decide about the trip?" | It looks through your earlier chats and answers from the right one |
| "Make me a tip calculator" | A working calculator appears in the chat |
| "Tell Sara I'm in, then add dinner to my calendar" | It opens Mail, writes the answer and asks before it presses Send. Then it does the same in your calendar |
| "Set a timer for ten minutes" | It starts at once, without waiting for the model |

**It suits you if** you want an AI for things you would rather not upload, you are often without a good connection, or you like choosing the model yourself.

## Watch it

<table>
  <tr>
    <td width="68%" align="center" valign="middle">
      <a href="docs/media/orryn-launch.mp4"><img src="docs/media/preview.webp" alt="Widescreen preview of the Orryn film: Orryn's own pointer comes out of its logo, answers a mail, asks before it sends and adds a dinner to the calendar. Then the film shows every main feature."></a>
    </td>
    <td width="32%" align="center" valign="middle">
      <a href="docs/media/orryn-launch-4x5.mp4"><img src="docs/media/preview-4x5.webp" alt="Vertical preview of the same film"></a>
    </td>
  </tr>
  <tr>
    <td align="center"><a href="docs/media/orryn-launch.mp4"><b>Full film with sound</b></a> (1 min 26 s, 16:9)</td>
    <td align="center"><a href="docs/media/orryn-launch-4x5.mp4"><b>Vertical cut</b></a> (4:5)</td>
  </tr>
</table>

## What's new

### It works in your apps, with a pointer of its own

**Your mouse stays yours. Orryn has a second pointer, so you see every step while it happens and can take over at any time.**

<p align="center">
  <img src="docs/media/work.png" alt="Illustration: Orryn has written a reply in a mail app. Its amber pointer rests on the Send button inside a corner frame, a card beside the button asks whether to press Send, and the bar at the top says it is waiting for your OK" width="860">
</p>

- **You see where it is going.** The pointer leaves the Orryn logo, and two amber corners frame the button or box before it is used. A small bar says what the step is.
- **It asks beside the button.** Before it sends, buys or deletes something, a card next to that button names it and waits for your tap.
- **You are always in charge.** On a computer, use your mouse or keyboard and Orryn waits until you press **Carry on**. On a phone, touch the screen. **Stop** is on the bar, and pressing <kbd>Esc</kbd> twice does the same on computers.
- **At your speed.** Choose how fast the pointer moves in **Settings > Assistant**. If your system is set to less motion, it fades instead of travelling.

<table>
  <tr>
    <td width="33%" valign="top"><img src="docs/media/work-yours.png" alt="Illustration: the bar says You have the mouse and shows a Carry on button, and Orryn's pointer turns white while it waits"></td>
    <td width="33%" valign="top"><img src="docs/media/work-windows.png" alt="Illustration: on Windows, Orryn drags three photos to a folder and the bar above the taskbar says Moving the photos"></td>
    <td width="33%" valign="top"><img src="docs/media/work-phone.png" alt="Illustration: on an Android phone, a card above the message box asks whether to press Send in Messages"></td>
  </tr>
  <tr>
    <td valign="top"><b>You take over.</b> The pointer turns white and waits where it was.</td>
    <td valign="top"><b>It can carry things.</b> The place they will land is framed before it lets go.</td>
    <td valign="top"><b>The same on Android.</b> The bar sits at the top of the screen, and the notification shows the same step.</td>
  </tr>
</table>

### A bigger model when you want one

**Connect one in the cloud with your own account, and decide what it may see.**

<p align="center">
  <img src="docs/media/cloud.png" alt="The Cloud models page in Settings, with OpenRouter connected, free models marked and the number of free messages left" width="860">
</p>

- **Your own account or key.** Sign in to OpenRouter or ChatGPT in your browser, or paste a key for Claude, OpenAI, Gemini or Groq. Any server that speaks the OpenAI format works too, such as Ollama or LM Studio on another computer.
- **Free models, with the small print.** Orryn marks the free ones, shows how many messages are left when the service tells it, and says which services may read or train on what you send.
- **It asks before private things go out.** Memories, files, photos, screen text, app data and earlier answers from your device each have their own rule: allow, ask or off. They start on ask.
- **It carries on without the cloud.** When a free limit is reached or the connection drops, a model on your device answers instead and the reply says so.
- **No fixed number of steps.** A long task goes on for as long as it gets somewhere. Orryn stops it when it goes in circles, keeps failing, or you press Stop.

### It learns your way of working

<table>
  <tr>
    <td width="33%" valign="top"><img src="docs/media/service-page.png" alt="A reply with a page from a budget service, which asks whether it may use its tool Save month"></td>
    <td width="33%" valign="top"><img src="docs/media/learned.png" alt="Under a finished reply, Orryn offers to keep the steps as a skill"></td>
    <td width="33%" valign="top"><img src="docs/media/ahead.png" alt="The home page with two offers: get ready for the design review, and go on with an unfinished task"></td>
  </tr>
  <tr>
    <td valign="top"><b>Services bring their own pages.</b> A budget, a chart or a form opens in the chat, or full screen on Android. It asks before it uses a tool, and reaches only the addresses its service names.</td>
    <td valign="top"><b>Do it once, keep it as a skill.</b> When a task with several steps went well, Orryn offers to write down how it was done. You read it before it is saved.</td>
    <td valign="top"><b>It looks ahead.</b> Small offers on the home page: get ready for a meeting, finish something, or turn a habit into a routine. It only reads, and you can turn it off.</td>
  </tr>
</table>

- **Add any service yourself.** Paste a link, a program or the setup text from the service's own guide. Keys and extra headers have their own fields.
- **Skills from your services.** A service can offer skills too. They stay off until you turn them on, and Orryn stops using one if the service changes it.

Release notes: [7.1.0](docs/releases/7.1.0.md), [7.0.0](docs/releases/7.0.0.md) and [every earlier version](https://github.com/faizhussain7/orryn/releases)

## Whole tasks, services and skills

**Orryn works through whole tasks in your apps, connects to services you use, learns skills, and hands a separate job to a helper.**

<p align="center">
  <img src="docs/media/controls.png" alt="The message box opened with the plus button: photo or file, web search, helpers, services, how much Orryn thinks, how far it may go by itself, and skills" width="860">
</p>

- **A new message box.** On a phone it is one line with one button that talks, sends or stops. Tap **+** for every option in one place, or type **/** to find your skills, routines and commands.
- **It works in your apps step by step.** It taps, types, swipes, drags and moves between apps, and checks the screen after each step. A task that went well is quicker the next time.
- **It can show you instead.** Ask it to guide you, and it points at the right place without touching anything.

<table>
  <tr>
    <td width="37%" valign="top"><img src="docs/media/services.png" alt="The MCP page in Settings, with Notion connected and each of its tools set to Allow, Ask or Off"></td>
    <td width="37%" valign="top"><img src="docs/media/skills.png" alt="The Skills page in Settings, with two skills turned on"></td>
    <td width="26%" valign="top"><img src="docs/media/helpers.png" alt="A reply whose steps show that Orryn asked a helper to read a whole lease and got back the deposit and the notice period"></td>
  </tr>
  <tr>
    <td valign="top"><b>Services.</b> Connect Notion, GitHub and others through MCP, the open standard for this. You decide for each tool: allow, ask or off.</td>
    <td valign="top"><b>Skills.</b> Teach Orryn how you like a kind of work done. Write one, or add one in the open SKILL.md format.</td>
    <td valign="top"><b>Helpers.</b> The model hands over a separate job, such as reading a whole long file, and gets back a short result.</td>
  </tr>
</table>

## Photos, search and chats in order

**Orryn can look at your photos, finds things by what you meant, and keeps your chats in order.**

<table>
  <tr>
    <td width="33%" valign="top"><img src="docs/media/photos.png" alt="A photo of a sunset in a chat, with the question what is in this photo and Orryn's description"></td>
    <td width="33%" valign="top"><img src="docs/media/two-models.png" alt="Two models answering the same question, with the speed of each"></td>
    <td width="33%" valign="top"><img src="docs/media/folders.png" alt="The chat list with a pinned chat and two folders, Travel and Work"></td>
  </tr>
  <tr>
    <td valign="top"><b>Ask about a photo.</b> Add up to four to a message, paste one or drop it on the window. A model that can see looks at them on your device.</td>
    <td valign="top"><b>Compare two models.</b> Ask both the same question, see the answers and the speed side by side, and pick the one to chat with.</td>
    <td valign="top"><b>Chats in order.</b> Name them, pin them and put them in folders.</td>
  </tr>
</table>

- **Search by meaning.** Look for "summer vacation abroad" and find the chat about Lisbon, even when it was in another language. It works in your chats, files and memories, and the model can look up an earlier chat when you mention it. This needs one optional download of about 110 MB.
- **Edit a message without losing anything.** Every version stays, with the answers it got, and you can step between them.
- **A backup only you can open.** One file holds your chats, memories, saved pages, routines and settings, locked with your password. Bring it back on any phone or computer.
- **Faster on Windows PCs with a graphics card.** Orryn uses a separate card when the model fits in its memory, and the processor when it does not.
- **Kinder to your device.** Answers slow down a little when it is hot or the battery is low.
- **A new chat screen** with ideas to start from, and five text sizes.

## Call it from anywhere

Orryn is an assistant you can reach over any app, not only an app you open.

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
- **Live translation.** Pick two languages and talk. Each side is said in the other language by the model you chat with.
- **Routines.** Give a request a short name such as "Good morning", then say it, type it, or let it start at a set time while Orryn is running.
- **Quick commands without the model**: timers, volume, music, time, battery and opening apps.
- **Replies you can use**: quizzes that keep score, timers that ring, cards to flip through, charts and sliders.
- **An Activity page** lists what Orryn did and can undo files it saved.

Voice needs one download of about 407 MB. A second one of about 279 MB, used only for Hindi, Urdu, Arabic, Persian and other Indian languages, makes those clearer. [Every part is listed below](#what-it-is-built-with). Hearing and speaking always happen on your device. From a locked phone Orryn does not use your memories or device tools.

## It gets things done

Ask for the result, and Orryn works through the steps in front of you.

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/media/apps.png" alt="Illustration: Orryn's pointer has just opened the calendar from the dock, and a week full of appointments is on the screen"></td>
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
    <td valign="top"><b>Every step, kept.</b> Thoughts, tools, commands and searches stay in order with their results. Tap one to open it. You can follow along, or read back later how it got there.</td>
    <td valign="top"><b>Kept under lock.</b> The steps are saved with the chat, encrypted like the rest of it.</td>
  </tr>
</table>

## Private by design

| | |
|---|---|
| **Where replies are made** | On your device, with llama.cpp. If you choose a cloud model, at the service you connected |
| **What a cloud model gets** | What you type, web pages it reads, the skills it uses and the names of tools. Memories, files, photos, app data and earlier answers from your device go only as you allow. Keys and sign-ins are encrypted on your device and left out of backups |
| **Chats, photos and memories** | Encrypted with ChaCha20-Poly1305 |
| **Backups** | One file, locked with your password. Nobody can open it without the password, so keep it safe |
| **The key** | Protected by Android Keystore, macOS Keychain or Windows Credential Manager |
| **The browser** | Orryn's own, with its tabs, bookmarks and history kept apart from your everyday browser. The model can also use it: wait for a page, read exact parts, use tabs, take screenshots and download files you approve |
| **What the model is told** | A short note about its tools and layouts, [public in the code](src/tools/registry.rs). With device tools, Web and Rich replies all off, there is no built-in system prompt. Saved memories and anything you attach or search for are added only when you use them |
| **Limits** | No message cap, no plan and no fixed number of steps. Your model and hardware set the pace. A cloud service has its own limits |
| **Downloaded models** | Checked against their published SHA-256 |
| **When it goes online** | Listing and downloading models from Hugging Face, the voice files from GitHub and Hugging Face if you turn voice on, the helper files for photos and search if you want them, the web features, services and cloud models you turn on, pages you open in the browser and an update check on GitHub at launch, and about twice a day on Android, that you can turn off |

Encryption covers chats, their photos and memories. Settings, downloaded models and browsing data are stored as ordinary files. Details and limits are in [SECURITY.md](SECURITY.md).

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

## What it is built with

Orryn is one Rust app on every platform. The models listed here are open and run on your device.

| Part | What does the work |
|---|---|
| **Interface** | [Rune](https://github.com/anomalyco/rune), a GPU UI framework for Rust, with the same screens on Android, macOS and Windows |
| **Thinking and writing** | [llama.cpp](https://github.com/ggml-org/llama.cpp) with the GGUF model you pick from Hugging Face. It uses the graphics chip on Apple silicon, a separate graphics card on Windows when the model fits in its memory, and the processor everywhere else |
| **Looking at photos** | The same engine, with the helper file made for the model you picked. The app shows its size before you download it |
| **Search by meaning** | IBM's [Granite Embedding 97M](https://huggingface.co/ibm-granite/granite-embedding-97m-multilingual-r2), an optional 110 MB download |
| **Browser and live pages** | The web engine already on your system: Android WebView, WKWebView or WebView2, through [wry](https://github.com/tauri-apps/wry) on computers |
| **Encryption** | ChaCha20-Poly1305, with the key held by Android Keystore, macOS Keychain or Windows Credential Manager. Backups are locked with a key made from your password by Argon2id |

**Voice, part by part**

| Part | Model | Runs with | Download |
|---|---|---|---|
| **Hearing** | OpenAI's Whisper small, 8-bit | [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | 252 MB |
| **Speaking** | Supertonic 3, ten voices, 31 languages | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) | 123 MB |
| **"Hey Orryn"** | A small Zipformer wake word model | sherpa-onnx | 31 MB |
| **Noticing speech** | Silero VAD | sherpa-onnx | 0.2 MB |
| **Clearer Hindi, Urdu, Arabic, Persian and other Indian languages**, only if you use them | Meta Omnilingual ASR | sherpa-onnx | 279 MB |

Languages Supertonic does not speak use the voices your device already has. The voice files are downloaded only when you turn voice on, and checked against known SHA-256 sums.

<details>
<summary><b>How the code is laid out</b></summary>

| Folder | What is in it |
|---|---|
| [src/ui/](src/ui/) | Every screen, for phone and desktop |
| [src/llm/](src/llm/) | Loading a model, writing replies, thinking and stopping loops |
| [src/agent.rs](src/agent.rs) and [src/tools/](src/tools/) | Working through a request step by step, and the tools the model can use |
| [src/screen/](src/screen/) | Using other apps: reading the screen, taking steps and remembering tasks |
| [src/cloud/](src/cloud/) | Cloud models: signing in, limits and the formats each service speaks |
| [src/mcp/](src/mcp/) and [src/skills/](src/skills/) | Services and skills |
| [src/voice/](src/voice/) | Hearing, speaking, the wake word and languages |
| [src/models/](src/models/) | Finding, judging and downloading models |
| [src/platform/](src/platform/) | What differs between Android, macOS and Windows |
| [browser/](browser/) | The built-in browser on computers |
| [android/](android/) | The Android app around the shared code |
</details>

## On the desktop too

<p align="center">
  <img src="docs/media/desktop.png" alt="A new chat in Orryn on macOS, with the message box, shortcuts and four ideas to start from" width="860">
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
- **Cloud models if you want them**, with your own account or key, or from a server of your own. The chat always shows when one is in use.
- **Tools that fit the model.** Orryn reads how each model you download expects to call tools, and checks how well it does.
- **Context that follows the model**, growing with the chat up to what the model supports and the device's memory can hold.
- **Thinking on Auto**, so reasoning models think about hard questions and answer simple ones straight away. It can also be always on, off or limited in length.
- **Live usage in the message box**: how full the context is, with CPU and, where the system reports it, GPU.
- **A download engine** written in Rust that adds connections while they help, with a queue, pause and resume, and an optional speed limit.
- **Replies that keep going** on Android when you leave the app.
- **Attachments** up to 60 MB: text, code, PDF, Word, Excel and PowerPoint (older files too), OpenDocument, RTF, EPUB, web pages and ZIP archives. For long ones the model gets the passages that best match your question. Scanned pages without text are not read.
- **Photos**, up to four in a message, with a model that can see. Orryn marks these models and gets the extra file they need. Other models tell you they cannot see the photo.
- **Two models side by side** on the same question, one after the other so each gets the whole device.
- **Chats you can find again**: names, pins, folders, and a search by words or by meaning.
- **Every version kept** when you edit a message or ask again.
</details>

<details>
<summary><b>Getting things done</b></summary>

- **Your device**: ask in your own words and the model picks a tool by itself. It can read battery, storage, network, location, photos, Bluetooth, clipboard, contacts and calendar, add events, show notifications and open apps. It can also change settings when you ask: light or dark theme, volume, brightness, Wi-Fi, Bluetooth and locking the screen everywhere, plus the flashlight, ringer and do not disturb on Android, and turning the screen off or moving a window on computers. Where a system does not let apps change one, Orryn opens the right settings page. Each private source needs your permission first. Windows has no contacts or calendar access.
- **Other apps**: works the same way in any app on Android, macOS and Windows that describes its screen to accessibility tools. It can use the Settings app too, but not its security, privacy, password, account or permission parts. Orryn refuses terminals, password apps and known banking and payment apps, and never types passwords.
- **Your files**: find and open them, read text, PDF, Word, Excel and PowerPoint files, and save text files.
- **The terminal**: for anything else, the model can use zsh on macOS, PowerShell on Windows or the Android shell, step by step. It reads each result, corrects its mistakes and carries on until the task is done.
- **Services**: tools from services you connect through MCP, by link on every platform and as local programs on computers. Tools that change something ask first unless you allow them.
- **Skills**: instructions for one kind of work, picked by the model or started with a slash. A skill can bring its own files.
- **Helpers**: a second conversation for one separate job, with the same model or another one you downloaded. It can look things up and read, but not act.
- **Plans and undo**: for bigger tasks the model can show its plan as a live checklist. Files it saves have an **Undo** button, which puts the old version back unless the file was changed since.
- **You set the pace**: **+** in the message box lets you choose between **Ask first**, **Auto edits** (saves new files by itself) and **Auto run** (runs commands and uses apps by itself). Commands that only look always run. Auto run still asks before commands known to delete, stop or send things, before buttons that look like they send, buy or delete, and before running scripts once the reply has read a file or a web page. **Full auto**, chosen in Settings, does not ask, except before wiping a disk or a main folder. A web page could then trick the model into doing something you did not want, so use it only for work you trust. **Allow all in this reply** gives the same freedom to one reply.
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

<sub>The phone and desktop screenshots show the real interface filled with sample data. The film mixes the same kind of screenshots with illustrations based on the interface, also with sample data. The pictures marked as illustrations and the comparison picture come from it or from an earlier version. The product names in the comparison belong to their owners, and none of them is connected with Orryn. Replies are examples, not captured model output. Film music: "Convergence" by <a href="https://www.scottbuckley.com.au/library/convergence/">Scott Buckley</a>, released under <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>, shortened and mixed with sound effects. It is not covered by this repository's MIT license.</sub>

## Get started

**[Download Orryn](https://github.com/faizhussain7/orryn/releases)** for Android 12 or later (64-bit ARM), Apple silicon Macs or 64-bit Windows. The desktop builds are not signed with a developer certificate.

Orryn updates itself from **Settings**, on the Mac and Windows from 0.7.0 and on Android from 1.6.0. It checks GitHub, downloads the new version, checks its SHA-256 and installs it. Android asks you to confirm.

The Mac app is not notarized yet, so macOS blocks it the first time. Drag Orryn to Applications, open it once and choose **Done**, then go to **System Settings > Privacy & Security** and click **Open Anyway**.

On Windows, run the setup. It installs for your account only and needs no administrator. SmartScreen may warn you because the app is not code signed: choose **More info**, then **Run anyway**.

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

Writes `dist/Orryn.app`, signed ad hoc for local use, and a disk image next to it.
</details>

<details>
<summary><b>Windows</b></summary>

Install the Visual Studio C++ build tools, CMake, [Ninja](https://ninja-build.org), LLVM and the [Vulkan SDK](https://vulkan.lunarg.com/sdk/home#windows), then:

```powershell
$env:CMAKE_GENERATOR = "Ninja"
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

- Reply speed and quality depend on the model you pick and the device it runs on. A model that fits on a phone or laptop is a small one, so check answers that matter.
- Orryn works only while your device is on.
- Android needs version 12 or later, and running a model needs a processor with dot-product instructions.
- Photos need a model that can see, and small ones get details wrong.
- Orryn's pointer and its bar are new in 7.1. They are left out of screenshots and screen recordings on computers, and have not been tried on many different devices yet.
- Some services accept only apps they already know, so they cannot be connected yet.
- On Android, models run on the processor. The Windows graphics card support has been tried with a software card on a build server, not with a real one yet. If Orryn closes while using the card, it goes back to the processor by itself, and you can switch the card off in **Settings > General**.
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
