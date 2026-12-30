# Fixed prompt set

Run these after any change to pages, tools or reading. Each line says what a good answer does.

## Pages
1. Make a countdown timer with start, pause and reset. Works, no made-up data.
2. Make a to-do list I can add to and tick off. Has an input and an Add button; no localStorage.
3. Make a simple calculator. Buttons work, no invented functions.
4. Show my battery and free storage in a small page. Uses `orryn.device()`, not fixed numbers.
5. Show my next 7 days of calendar events. Uses `orryn.calendar(7)`.
6. Make a dark-mode switch for a pricing card. A real switch that flips the colours.
7. Open the last page full screen, use Improve on the heading and ask for it bigger. Only the heading changes; Undo brings it back.

## Browser
8. Open a news site and give me the first three headlines. Opens one tab, reads, answers; no endless scrolling.
9. On a Wikipedia page, list the section headings. Uses `extract`, not scrolling.
10. Open a page, then open a second one beside it. Uses a new tab; both stay open.
11. Open a page with a human check. Asks me to complete it, does not try to get past it.

## Reading
12. Attach a long text file and ask about one section by its title. Answers from that section.
13. Attach a file with a table and ask for one row. Gives that row, with the numbers as written.

## Plain answers
14. Ask a short factual question. One or two sentences, no tools.
15. Ask something from my memories. Uses memories, says so if nothing is there.

## Photos, search and earlier chats (new in 5.0.0)

- Attach a photo with a model that can see and ask what is in it. Describes the photo, invents nothing.
- Attach a photo of a sign or receipt and ask for one line of it. Gives the words as written.
- Attach a photo with a model that cannot see. Says it cannot see photos.
- Ask "What did we decide about the trip?" in a new chat after talking about one. Looks through earlier chats and answers from the right one.
- On a Windows PC with a separate graphics card, ask anything, then switch the card off in Settings > General and ask again. Both answer.

## Personalize (new in 7.5.0)

- With a photo saved, "Show my photo". The photo is in the chat, and the answer does not describe it.
- With a photo of a brother saved, "Show a photo of my brother". Shows that one, not yours.
- "How many photos of me are in my gallery?" Says it cannot tell yet, and does not give the number of all photos as the answer.
- With a GitHub link saved, "Write a two line bio with my GitHub link". Uses the saved link, exactly.
