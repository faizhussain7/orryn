# Regression checks

Run `scripts/regress.sh` before every release (add `--android` to build the phone library too). It needs no model, no phone and no network.

## What runs

| Check | Where | What it protects |
| --- | --- | --- |
| Scripted-model turns | `src/regression/turns.rs` | Whole chat turns with a fake model that replies from a list: plain answers, tool calls (clean and damaged), page requests, a bad page being sent back, edits to a shown page, history. The fake model records what it was sent, so tests can check the prompts and tools too. |
| Every tool | `src/tools/regression.rs` | Built from the real tool list, so a new tool is tested without writing anything. Each tool must have a valid schema, be read in the tagged, fenced and bare formats, survive damaged calls, and every browser action must become a browser call. Commands and file writes must still ask. Pages may reach only the reading tools. |
| Doing, not saying | `src/regression/turns.rs` | A reply that only announces a step is followed by the step, an answer that needs no step is left alone, and a claim of work that never happened is corrected. |
| Device settings | `src/controls.rs`, `src/tools/regression.rs` tests | Theme, volume, Wi-Fi, windows and settings pages are read the way models write them, a switch flips from where it is, and a wrong value comes back with the values that work. |
| Using apps | `src/screen.rs` tests | The settings app can be used but never its guarded parts, and a second try on an unchanged screen uses the real pointer. |
| Prompt routing | `src/regression/prompts.rs` | Tables of prompts that must, or must not, be treated as a page request or a device question, and that page requests never think without a limit. |
| Pages | `src/regression/pages.rs` | A matrix of bad pages that must be caught and good pages that must pass, the starter pages passing their own checks, what every page document carries (safe areas, tweak and status hooks, policy), and the page runtime being valid JavaScript. |
| Reading | `src/regression/reading.rs` | Long files keep their start and the part you asked about, headings and table rows are found, short files are given whole. |
| Page messages | `src/ui/pages.rs` tests | Every message a page can send is understood, and broken or oversized ones are ignored. |
| Loops | `src/llm/loops.rs`, `src/llm/llama.rs` tests | A reply or thought that goes round in circles is caught and cut. |
| Conversation memory | `src/llm/llama.rs` tests | A memory with a missing start is never read as whole. With `ORRYN_MODEL=<model file> cargo test --lib -- --ignored a_restored_conversation`, a real model must answer the same from a restored conversation as from a fresh one. |
| Model formats | `src/llm/template.rs`, `src/llm/thoughts.rs`, `src/llm/grammar.rs` tests | Thought marks and tool-call formats are learned from sample templates, marks never leak into an answer, and every tool gets a whole grammar in every format. |
| Talking | `src/voice/*.rs` tests | A pause is not the end, only heard words are kept after an interruption, sentences that were said never change, quick commands in 20 languages, a conversation keeps its language until the person clearly changes it, noise never becomes words, Hindi or Urdu, when the screen may be read, and when live translation starts and stops. |
| "Hey Orryn" | `src/voice/call.rs`, `src/voice/room.rs` tests | The name counts where a sentence begins, in a silent room and in one with a hum, and nothing said after it is lost. With `scripts/regress.sh --talk`, ten voices must be heard near, far and in noisy rooms, everyday talk must not start Orryn, and "Hey Orryn, do this" in one breath must become the request alone. |
| The panel | `src/assistant.rs`, `src/ui/panel.rs` tests | Silence turns the microphone off and leaves the panel open, a problem stays until it is read, the button stops listening, typing turns the microphone off, follow-ups about a screen work in any language, and a dragged panel always stays in reach. |
| Screens | `src/regression/screens.rs` | Every question about a screen still has what was on it, a changed screen is read again, stopping forgets it, and it is never saved. |
| Finding models | `src/library.rs` tests | An older answer never replaces a newer search, typing narrows the list at once, and your own models are searched on the device. |
| Search by meaning | `src/meaning.rs`, `src/documents.rs`, `src/regression/reading.rs` tests | Close passages come first, chats that share words are found without the helper, the open chat is left out, and the saved index is encrypted and drops deleted chats. With `ORRYN_SENSE=<helper file> cargo test --lib -- --ignored meaning::`, the real helper must find a chat by what it means, also across languages. |
| Photos | `src/photo.rs`, `src/llm/llama.rs` tests | A photo is turned upright and made smaller, a long message is cut between photos and never through one, and a model that cannot see says so. |
| Personalize | `src/personal/*.rs`, `src/link/tests/own.rs`, `src/regression/personal.rs` tests | A photo or a document comes into the chat and no model sees it, a paper of one person is never taken for another's, a link is read from a username or a pasted address, and older saved details still open. |
| Message versions | `src/chat.rs` tests | An edited message keeps every earlier version with its answers. |
| Backup | `src/backup.rs` tests | A wrong password or a changed file never opens, and bringing a backup back keeps what is already on the device. |
| Graphics card | `src/llm/graphics.rs` tests | A model goes on the card only as far as it fits, a separate card is chosen over a built-in one, and a crash leaves a mark that turns the card off. With `ORRYN_MODEL=<model file>` on a PC with a card, `the_graphics_card_answers_like_the_processor` must pass. |
| Routines | `src/routines.rs` tests | A timed routine runs once a day and never hours late, answers to its name, and understands the ways people write a time. |
| Tasks for another device | `src/link/tests/loan.rs`, `src/link/tests.rs` | The model chosen where the user types does the work, also when the other device has no model. Private things of that device are asked about once in each chat, its memories stay there, and an older Orryn still gets its task done. |
| Locked phone and translation | `src/regression/turns.rs` | From the lock screen the model gets no memories and no device tools. A translated sentence is sent alone, without tools or earlier messages. |
| Opening prompt | `src/tools/regression.rs`, `src/regression/turns.rs` | It stays small, is the same for every question, and never says the opposite of what the tools do. |
| Java | `scripts/regress.sh` | Every Java file compiles except the three that need the Rune library. This is the check that would have caught the 2.1.0 build failure. |
| Screens and generated cards, real pixels | `scripts/regress.sh` | Renders Home, the chat list, editing, comparing models, photos, backup, Models, the search, Routines, Activity, Voice, the desktop panel and every card scene, dark and light, narrow and wide, with the real app and fails on a crash or blank picture. |
| Generated cards fit | `src/ui/fits.rs`, `src/place.rs` | Measures every word of every sample card at phone, small-window and desktop width and fails if any runs past the edge of what holds it. File paths from Android, macOS and Windows are read as a name and a short folder. |
| Both builds | `scripts/regress.sh` | Desktop and Android Rust builds. |

## The rule

A bug is not fixed until a test fails without the fix. Add the prompt, page or reply that went wrong to the matching table, make it fail, then fix the code. New tools need no test of their own beyond a row in the tables above, because the tool tests read the real list.

## What cannot be checked automatically

These need a real model or a phone, so they stay manual: [test-prompts.md](test-prompts.md).

- Whether a model actually obeys the instructions it is given.
- Tool-call grammar with a real Qwen-style model.
- Full screen, Improve drag selection and the saved pages sheet on a screen.
- Android edge-to-edge and the keyboard.
- Talking for real: the microphone, echo removal, "Hey Orryn", and each system's own voices.
- The assistant over other apps: the panel, the power button, reading a screen, dictation and typing into another app.
- Real websites, human checks and downloads.
