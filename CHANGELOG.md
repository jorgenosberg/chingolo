# Changelog

## Unreleased

Chat replies use less of your Gemini or OpenAI credit.

- When you come back to a chat after a pause of more than five minutes, earlier replies are sent as their text and the passages they cited, not every search result again. While you keep chatting nothing changes, so the provider's cache keeps working. The model can read any other passage again when it needs to.
- The model plans three rounds of searches and answers in the fourth request, so the extra request that cost a full price on long replies is rare. It also stops asking for passages it already has in the same reply.
- When Gemini says the account is out of credit, the app says so and where to add it.

## 0.6.1

Formulas, scientific notation and code read better, in replies and in your sources.

- Replies show inline formulas properly. Before, only formulas on their own line were drawn, and short ones appeared as raw `$...$`. Years, ranges and percentages stay plain text. Code in replies is highlighted, including R.
- Copying a reply with a formula gives the LaTeX back, and a formula on its own line keeps its double dollar signs.
- Superscripts and subscripts in PDFs now come through as such: 10⁶ cells L⁻¹, mg m⁻³, H₂O, xₙ. Minus and times signs set in math fonts are no longer lost, and sums in typeset equations show as ∑. Equations that stand alone on a line stay in place between the paragraphs around them.
- Code listings in PDFs and Word files keep their line breaks and indentation. Word equations, superscripts, subscripts and Greek letters are read too.
- Searching for H2O or Ca2+ finds H₂O and Ca²⁺, and 10-5 finds 10⁻⁵.
- Tables, code and formulas in saved passages and in the Word preview are shown as tables and code instead of plain lines.
- Papers you added earlier get the new text with "Read again". The Library's selection bar can do it for several at once.
- When a PDF's symbols can't be read, the model is told to say so instead of guessing.

## 0.6.0

Chat about anything, and look things up on the web.

- The Sources menu in the composer has a new option, General chat. Replies then come from the model's own knowledge instead of your papers, and each one says so under the text. A line in the conversation marks where it switches between general chat and your sources.
- Choosing General chat turns on web search. A switch in the same menu turns it off. The model searches when a question needs recent or checkable facts, and the pages it used are listed under the reply. Your question goes to OpenAI's or Google's search, and each search can cost extra. With Gemini, Google's search suggestions show under the reply while the app is open.
- While a reply is being prepared, the status line shows what the model is doing, such as the search it is running or a short note on its thinking.
- The window follows the app's light or dark setting, also when macOS is set the other way.
- If you turned on usage statistics, general chat replies, web searches and the Sources option you pick are counted. Nothing from your chats or searches is sent.

## 0.5.0

Organize what you have saved with tags and folders.

- Give saved items tags, from the card menu, the item's own page or the selection bar for several at once. Tags are shared by all projects. Each has a colour you can change, and "Manage tags" renames, recolours and deletes them. Renaming a tag to a name that already exists merges the two.
- A saved item now has a folder. It starts as the folder of the conversation it came from, and "Move to" changes the project and folder together.
- Mark items as used in your text, and show only the ones that are or aren't.
- Filter by tag, folder, source, conversation and use. Sort by newest, oldest, latest note or source. Group the list by folder, tag, source or conversation.
- Search for saved items from the command search (⌘K).

## 0.4.2

A faster way to sort what you have saved.

- Tick saved items on the Saved page to move them to a project (or to no project), copy them or delete them all at once. Shift-click selects a range, Escape clears the selection. It works in the list and both grids.
- While anything is selected, clicking a card selects it instead of opening it. The checkbox has a larger click target in the card's top-left corner.
- Copy with references puts the text of the selected items on the clipboard with one reference list, one line per document, ready to paste into Word.
- Filter saved items by the conversation they came from. Items from a deleted conversation are grouped by the title they kept.
- Tooltips wait a little longer before they show and close sooner after you move away, so they no longer pop up while the cursor passes over something.

## 0.4.1

A faster way to sort the library.

- Tick documents in the Library to change their projects, refresh their details or delete them all at once. Shift-click selects a range.
- Each document shows the projects it is in and its original file name. Click the file name to show a copy of the file in Finder, for opening it in another program or importing it elsewhere.
- Show only documents that are in no project, and filter by file type or status.
- Sort by date added, title, author or year.
- Notes under a document are orange when they are a warning and red when reading failed, each with a triangle.

## 0.4.0

Optionally send crash reports, bug reports and usage counts to a server you set up.

- Settings > Privacy has a new "Reports to a server" section. Enter a server address and a token, then choose what to send. Everything is off until you turn it on.
- Usage statistics are daily counts such as chats sent, documents imported, errors and how long chats get, with the model name. Crash reports send the error and where it happened, the next time you open the app. "Send a bug report" shows exactly what will be sent first.
- Nothing you wrote or read is sent: no chat text, titles, file names or keys. The log no longer includes file names.

## 0.3.1

See how full a chat is, and get a warning before it gets more expensive.

- A small ring in the chat header shows how much of the model's context window the conversation uses. Hover it for the token count and how much of the last reply's input was cached. It turns red at 80%.
- Some models charge more for every message once a chat passes a certain size (for example double above 200k or 272k tokens). A warning next to the ring appears as a chat gets close to that size. It offers to hand off to a new conversation, or you can fork from an earlier message, or keep going.
- Handing off a conversation now reuses the model's cached input, so the note usually costs less to write.

## 0.3.0

See everything Chingolo is working on in one place, and pause, retry or cancel it.

- A line at the bottom of the sidebar shows when Chingolo is reading, indexing or downloading, when something is paused, or when something needs attention. Click it, or the status line on the library page, to open the new Activity page.
- The Activity page lists reading, page layout and tables, paper details, indexing and the model downloads. Each shows its progress, the document it is on, and anything that failed. Filter by running, waiting, paused or needs attention.
- Pause reading, page layout, paper details or indexing. The document being worked on finishes first, and the pause is kept after a restart. Cancel the document being read, skip one in page layout, retry anything that failed, and cancel or restart a model download, also from Settings.
- New imports are read before the page layout backlog, so a new folder no longer waits behind it.
- A chat with text you typed but didn't send shows a pencil before its title in the sidebar. The text is kept, also after a restart.
- A document whose page layout fails is tried twice, then left alone until you press Retry, and the Activity page shows why. Before, it was tried again at every start and the reason was only in the log.
- A quote saved from a document now finds its passage more often when the selection runs over a line that ends in a hyphen, so it opens with the highlight.
- If the macOS Keychain can't be read (locked or missing), Chingolo still opens. Settings says what went wrong, and saved API keys can't be used until it is unlocked.

## 0.2.0

Save replies, quotes and passages from your documents, and keep notes on them.

- Bookmark a reply with the button under it. Or select text in a reply or in a document and choose Save. A saved item keeps its text and the sources it cites, so it still opens after the chat or the document is deleted.
- The new Saved page (in the sidebar, and under each project) shows what you saved as a list or as a small or large grid. Filter by kind, source or notes, search the text, and move items between projects.
- Open a saved item to see the full text, every source with a button to open the document, a link back to the message in its chat, and your notes. An item can have several notes, each with its own date.
- Copying a saved item adds one plain reference line per source (author and year, title, page, DOI), ready to match against EndNote in Word.

## 0.1.2

Copying a reply now gives clean text, and scans are read once the text recognition model is ready.

- Copying a reply, with the copy button or by selecting text, no longer includes markdown marks or citation handles like [S2]. Bold, italics, headings, lists and tables stay formatted when you paste into Word or Google Docs.
- Scans imported before the text recognition model was downloaded are read again when the download finishes.
- Icon buttons show a tooltip, and menus, popovers and tooltips share one look. Menu rows highlight and show a pointer cursor on hover.
- A new conversation you leave without writing anything is no longer kept in the list. If you had started typing, it is kept as a draft under "Drafts" in the sidebar, and opening it brings back your text, also after a restart.

## 0.1.1

Search now takes you to the exact message, and you can find text inside a chat.

- Search (⌘K) now finds single messages and shows the matching text. Clicking a result opens the chat at that message.
- ⌘F finds text in the open chat, with a match count and next and previous buttons.
- After an update, Chingolo shows what changed.

## 0.1.0

First release. macOS on Apple Silicon only, not notarized.

- Projects and chats with Gemini or OpenAI, using your own API key (kept in the macOS Keychain). Per-conversation cost, forks and hand-off notes.
- A research library. Import PDF and Word files. Titles, authors and years are read from the file and checked against Crossref and similar sources. Scanned pages are read with local text recognition.
- Search that combines keywords and meaning, with a local layout model that drops headers and footers and keeps tables and footnotes apart from body text.
- Tables are read into grids from the PDF's own text. A second reader (Apple Vision) marks numbers and signs it cannot confirm.
- Grounded answers. The model searches the library with tools and cites numbered sources. The app checks each citation against the passages it supplied, and a click opens the PDF at the passage.
- Updates are checked at start and installed from a signed release.
