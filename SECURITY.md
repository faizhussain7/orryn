# Security Policy

## Reporting a vulnerability

Please **do not** open a public issue for a security problem.

Report it privately through GitHub: **Security → Report a vulnerability** on this
repository. Include the affected version, platform, steps to reproduce and the
impact you expect.

You can expect an acknowledgement within 7 days. Please allow up to 90 days for a
fix before public disclosure.

## Supported versions

Only the latest release on `main` receives security fixes.

## How Orryn handles data

- Chats and the photos in them, memories, your details, people and documents
  with their scans, saved pages, connected services, keys and sign-ins, learned
  tasks, suggestions and the search index are encrypted at rest with
  ChaCha20-Poly1305. Settings, skills, the model list, downloaded
  models, browsing data and your own files are not.
- The vault key is protected by Android Keystore, macOS Keychain or Windows
  Credential Manager. A backup is encrypted with a key made from your password
  with Argon2id, so choose a strong one. On a Mac each version of Orryn keeps its
  own copy of the key in the Keychain, which only that version can read. During an
  update the running version hands the key to the new one, after checking that the
  new app is signed by the same maker. Copies of older versions are removed.
- Updates come from this repository's releases over https and are checked against
  the release's SHA-256 list before they are installed. Orryn installs them by
  itself unless you turn that off in **Settings, Updates**. On Android this happens
  on Wi‑Fi while you are not using Orryn, and Android accepts only an update signed
  with the same key as the app you have.
- Inference runs on the device unless you connect and choose a cloud model. Then
  what you type, the web pages it reads, the skills it uses and the names and
  descriptions of tools go to that service. Memories, files and command output,
  photos and screen pictures, app and personal data, and earlier answers made on
  the device each follow your rule for them: Allow, Ask or Off. They start on Ask.
  Work Orryn does by itself in the background never goes to a cloud model, apart
  from the routines you set.
- Keys and sign-ins for cloud models are encrypted like chats, are left out of
  backups and are sent only to the service they belong to. An address you add
  must use https unless it is on your own network. The service's own rules decide
  what it keeps.
- Network access is also used to browse and download
  models from Hugging Face, to show their details and maker logos (cached on the
  device), and for web lookups, Wikipedia pictures and live links that you
  switch on with Web search. A live link is loaded from its own site, which sees
  the address, such as the place in a map link. Search words go to DuckDuckGo,
  to Google News for news and to Wikipedia for facts. When DuckDuckGo gives
  nothing they also go to Marginalia Search, which you can switch off under
  **Settings, Web**. Links in a reply that read
  private content load only when you press **Show here** or open them.
- Your other devices can use this one, and it can use them, only after you add
  each one by checking that both show the same six digits. You can switch that
  off for this device in **Settings, Your devices**. A computer then accepts
  connections on port 47632 from your own network only. A phone opens no port:
  it keeps a connection to your computers, which ask through it, and shows a
  notification with a pause button while it does. Everything sent is encrypted
  with the Noise protocol (X25519, ChaCha20-Poly1305) and a key made when you
  added the device, which is kept encrypted. An added device can use the models
  here and, unless you switch that off for it, the cloud models you connected
  here, and give this device tasks with its files and apps. Your keys are not
  sent to it. A cloud model used through another device counts as a cloud model,
  and your rules for what it may see apply. Steps that need a yes are asked on
  that device, so whoever holds it can give one. Remove a device and it can no
  longer connect.
- Keeping chats in sync is off until you switch it on, on both devices. Then
  chats, memories and projects go over that same encrypted connection, and
  nothing goes to a server. Keys, sign-ins and settings are not included.
- What you enter under Personalize goes with every chat as a few short lines, and
  never includes a document. For My documents the model is told only the kind and
  whose it is, such as "Passport (Sara)". It gets the name, number and expiry date
  only when you ask what is written on one. With a cloud model your rules for
  Memories and about you, and for My documents, apply, and both start on Ask. A
  scan opens on your screen and is not given to the model.
- Photos of you and your people under Personalize are not given to any model. It is
  told only that there is one and whose it is, such as "Photo (Sara)". A cloud
  model gets that name only if your rule for Memories and about you is Allow, or
  you said yes to it in that chat. When you ask for a photo, Orryn puts it in the
  chat itself. Your links are part of the short lines about you.
- Scans are read on the device: by Vision on a Mac, by Windows' own text
  recognition, and on Android by Google's ML Kit, which is built into the app with
  the part that reports usage to Google taken out. You check what was read before
  it is saved.
- Your details and people, and your documents, can be kept in sync between your
  own devices. Each has its own switch, off until you turn it on on both.
- Projects and their files are encrypted at rest like chats. In a chat of a
  project, its files follow your rule for files when you use a cloud model.
- Meeting notes keep the microphone open until you stop them, also with the
  window closed. The sound is turned into text on the device and is not saved.
  The words are encrypted, line by line. Writing the summary uses the model you
  chose, so with a cloud model the words go there under your rule for files.
- A small program that a cloud model writes runs in a separate JavaScript engine
  with limits on time and memory. It has no files, network or system functions of
  its own, only Orryn's tools, each with the same questions as outside a program.
  What it prints goes to the model under your rules for the data it read.
- What you say is turned into text on the device and the sound is not saved. The
  microphone is open only while you talk with Orryn or it speaks, or all the
  time Orryn is open if you switch on "Hey Orryn". Turning voice on downloads its files from
  GitHub and checks them against known SHA-256 values.
- Once a reply has read web pages, a file or an attachment, tools that act
  outside your files are blocked for the rest of that reply. Once it has read
  private content, such as a file, contacts or the clipboard, the model can no
  longer search the web in that reply.
- Commands and files follow the mode you choose: Ask first, Auto edits or Auto
  run. Replacing a file, commands on a list of risky ones, and any action after
  a file, attachment or web page was read always ask.
- A command changes files only in the folder it works in, and in the project that
  folder belongs to. Folders for passing files, and those where tools such as npm
  and Cargo keep their downloads, stay open. If it needs more, Orryn asks before
  it runs outside its folder. On a Mac the system enforces this, and it also keeps
  keys, passwords, browser data and Orryn's own data unread, except by the program
  they belong to, such as git for SSH keys. It cannot open other apps on its own.
  On Windows the system enforces the folder when it holds fewer than 20,000 files
  and folders. To do so, Orryn adds one entry for itself to the permissions of
  that folder. A command that works in your home folder itself or in a whole
  drive is not held back there, and reading is not limited. Android has no such
  lock for commands inside an app, so Orryn asks before one that names another
  folder. The network is not limited on any device. You can switch the lock off in
  Settings.
- Commands together may use half of the memory of a computer, or a quarter of a
  phone's. Orryn stops the one that goes over it. You can change this in Settings.
- Each chat has a Workbench, a folder inside Orryn's own data. Orryn saves notes,
  long results, drafts and copies of folders there without asking. Notes and
  results are encrypted like your chats. Drafts, downloads and copies are plain
  files, because other programs have to open them. A command can use the
  Workbench of its own chat and no other. What was tried in a copy reaches your
  real folder when you press Keep or say yes. Auto run does not ask first if
  nothing is removed and you did not change the same file, and Full auto never
  does. Notes from private work follow your rules for cloud models. A Workbench is
  deleted with its chat, and files unused for 30 days are cleared. You can clear
  it at any time.
- Notes on how to work in a folder, such as AGENTS.md or CLAUDE.md, are given to
  the model when it works there. They cannot allow anything: every question and
  rule stays. With a cloud model they follow your rule for files.
- After Orryn changes a code file it may look for mistakes with a tool that is
  already on your computer. That only reads the file and never runs it. Checking
  a whole project runs the project's own checker, which can run code from the
  project, so it asks and is locked in like any other command.
- A routine works like a message from you: it uses the model you chose, also a
  cloud model, and your mode and rules hold. What needs a yes waits for you. What
  a watched page, file or service says counts as something it read. A command is
  watched only after you agreed that it runs again and again, or typed it in
  yourself. So that a routine can start while Orryn is closed, Orryn leaves an
  entry with the system: a launch agent on a Mac, a task on Windows, a job on
  Android. The entry is there only while a routine needs it, and it goes when you
  switch off **Run routines when Orryn is closed** in **Settings, Routines**.
- A service you connect (MCP) gets what its tools are asked with. You allow each
  tool. One that is a program runs on your computer only after you agreed to it.
  Its prompts and files reach the model only when you pick them, or when a routine
  watches a file. The words of a prompt land in the chat box, so you can read and
  change them before you send. A file counts as something Orryn read.
- A skill is text that tells the model how to work. It never adds rights. You can
  take some away: a skill may be kept from your files, the web, apps, personal
  things, services, other devices or commands. That holds from the moment the
  skill is opened until the answer is done. An app that a skill may use can still
  show files and websites.
- A bundle from a link, a file or a folder shows what is in it before anything is
  added. Services in it ask like any other, and its routines arrive switched off.
  The maker's name is what the bundle says itself, and Orryn does not check it. A
  bundle you make leaves out keys and sign-ins, but the words of your skills and
  routines are in it as you wrote them.
- A helper follows the same mode and asks the same questions as Orryn itself.
- With Plan first on, everything that changes, sends or opens something is held
  back until you agree to the plan. Commands that only look still run.
- Your own rules come before the mode. An allowed folder lets Orryn save and
  change files there without asking, an allowed app or site is opened without
  asking, and steps such as sending or buying still ask. A closed site or app is
  not opened in any mode. A closed folder stops file changes and commands that
  name it. On a Mac the system also stops commands from changing files there. On
  Windows and Android a command can still reach it in ways Orryn cannot see.
- To make Undo possible, Orryn copies files before it changes them, and before a
  command runs also the files that the command names or that are in its folder,
  up to a limit. The copies stay in Orryn's own data folder as they were, not
  encrypted, and the oldest go first when the space for them is full.
- Full auto, which can be chosen only in Settings, does not ask, except before
  wiping a disk or a main folder. A web page or a file could then trick the
  model, so use it only for work you trust.
- Orryn can use other apps only after you switch on Control other apps on
  Android (Accessibility) or macOS (Accessibility). Windows has no such switch,
  so there only Orryn's own questions apply. In Ask first and Auto edits, Orryn
  asks before it uses each app in a reply. In every mode except Full auto it asks
  before pressing Enter or a button whose name looks like it sends, buys or
  deletes. That check reads button names, so it can miss one.
- Orryn takes a screenshot only when a request calls for one. It is saved in your
  pictures and shown in the chat. The model is not given the picture. Handing it
  to an app counts as using that app, and sending it there is asked as above.
- Orryn can change a few settings directly when you ask, such as the theme, volume
  or brightness, and asks before it turns Wi-Fi or Bluetooth on or off, except in
  Auto run and Full auto. In the system's Settings app it asks before each switch,
  except in those two modes, and refuses parts whose name is about security,
  privacy, passwords, accounts or permissions.
- Orryn refuses installers, terminals, password apps and known
  banking and payment apps by name, and does not type into password fields. The
  list cannot name every such app. What it reads from a screen goes only to the
  model you chose, following the rule above when that is a cloud model, and the web is blocked for the rest of that reply.
- After a reply has read a web page, a file or an attachment, the model opens by
  itself only links that you gave or that a search returned. Any other link asks
  first, except in Auto run (unless private content was read) and Full auto.
- Downloaded model files are checked against their published SHA-256.

Encryption at rest does not protect data from malware running as your user, or
from someone with an unlocked device.
