# Documents

**Agreed design and host contract. Rendered reading is built; asking and editing are not.**
The project owner decided that Plait takes on part of what
[Sidelit](https://github.com/mostlyheath/sidelit) does for documents: reading
files as they will appear, pointing at a passage to ask the agent about it,
and editing their source, all natively, with no web view. Editing the
rendered page and previewing web pages stay in Sidelit; see
[Plait and Sidelit](#plait-and-sidelit), decided on 2026-12-03. The
host contract below was agreed on 2026-11-26. Its implementation still gets
an independent review before it merges (see [Contributing](../CONTRIBUTING.md)). Tracked in
[#195](https://github.com/mostlyheath/plait/issues/195).

Agents produce plans, designs, diagrams and docs. Reading them as raw text
in a code viewer is the wrong tool. In Plait, a Markdown file opens rendered,
you select what needs attention, and you send the agent a question, a review
request, or an edit instruction in the thread you are working in.

## Decisions

1. **Native only.** Everything is drawn with GPUI. HTML and MDX files open as
   source with **Open in Browser**. No web view, no live pages, no running
   page scripts. Web previews may be revisited later.
2. **Plait edits documents in Source.** This reverses the read-only file
   viewer for Markdown and plain text. Saving is always explicit, and Plait
   never silently replaces a draft or a file. The rendered view is for
   reading and asking; it is not an editor.
3. **The same words as Sidelit.** The request actions are **Explain**,
   **Review** and **Change**, a request kept for later is a note, and marks
   are cleared with **Mark reviewed**, as in
   [Stillwater for apps](https://github.com/mostlyheath/stillwater/blob/main/APPS.md#words).

## Reading

Files in the Files panel, Changes, and a turn's changed files open rendered
when they are Markdown, with a **Rendered / Source** switch. Rendered is the
default. Source is the existing highlighted viewer.

- **Markdown:**
  - CommonMark with GitHub extensions: tables, task lists, strikethrough,
    footnotes and autolinks.
  - Code blocks are highlighted with the existing highlighter.
  - Frontmatter is folded behind a **Metadata** row.
  - Raw HTML and comments are shown as text, never run.
- **Images:** relative and absolute paths inside the checkout, read through
  the host, so they work on remote machines. PNG, JPEG, GIF and WebP, bounded
  in size. Remote image URLs are not fetched; they show as links.
- **Math:** `$…$` and `$$…$$` are drawn natively. Money and shell variables
  such as `$5` and `$HOME` stay text. Anything the renderer cannot draw falls
  back to its source.
- **Mermaid:** fenced `mermaid` blocks are drawn natively, starting with
  flowcharts and sequence diagrams. Other diagram types, and anything over the
  size limits, show their source with a note. A diagram that fails to draw
  shows its source, and the rest of the document is unaffected.
- **Links:** links to other documents open them in Plait and follow heading
  anchors (`other.md#setup`), using GitHub's anchor rules. Web links open in
  the browser.
- **Find your way:** an **Outline** of the document's headings, **Find**
  (`Cmd-F`) across rendered text, and **Check Links** (File menu or palette) for local links whose
  file or heading is missing.

Rendering runs on the background executor and is cached per file version.
The view is virtualized so that long documents can scroll at the frame
budget; that target is not yet measured in the installed app.

## Asking about a passage

Select text in a rendered or source document. A small card offers
**Explain**, **Review** and **Change**:

| Action | Asks the agent to | Instruction |
| --- | --- | --- |
| Explain | Answer a question about the selection | Optional |
| Review | Report problems and suggestions | Optional |
| Change | Change the file | Required |

The request goes to the thread you choose. That is the current thread by
default, or **New thread** in the file's project. It arrives as an ordinary
message with the selection attached as a chip that shows the file, the line
range, and a bounded excerpt. It follows the thread's normal approvals and
queue: a busy thread takes it as a follow-up.

- **Explain and Review ask for no edits.** This is an instruction, not a
  permission boundary, and the card says so. A person who wants it enforced
  sends it to a Discuss thread (see the [thread graph](THREAD-GRAPH.md)).
- **What was captured.** The selection is tied to the file version it was
  made on. If the file has changed since, or the selection is in an unsaved
  draft, the chip says so before you send.
- **Notes.** Instead of sending at once, **Save as note** keeps the
  request. **Send notes** later sends several together, as one message to
  one thread.

## Editing

Markdown and plain-text files can be edited in Source. To edit the rendered
page, **Open in Sidelit** hands the file over (see
[Plait and Sidelit](#plait-and-sidelit)).

- **Saving is explicit.** **Save** (`Cmd-S`) writes through the host, so it
  works on any machine. Opening, switching modes, or focusing never writes.
- **Agent changes to a clean document** refresh it, and the changed passages
  are marked until you choose **Mark reviewed**. **Previous** and **Next**
  step through the changes.
- **Agent changes to a document you are editing** never replace your draft.
  The document shows **Compare**, **Reload from Disk** and **Save Copy**.
  Compare puts the file and your draft side by side. You take changes into
  the draft piece by piece, then **Save Merged**.
- **Drafts survive.** Unsaved document drafts are kept in the desktop
  journal, like message drafts, so quitting or a crash does not lose them.
  Quitting with unsaved documents asks: **Save**, **Discard** or **Cancel**.
- Change requests to the agent use the saved file. If your draft has unsaved
  changes, the card asks you to save first, or to attach the draft's changes
  to the request.

## Host contract (agreed)

- **Reading a document** uses the existing bounded, symlink-safe file read.
  An image read returns bytes with a size cap, for paths inside the
  checkout only.
- **Writing a document** is new. `write_file` writes one file inside the
  checkout. It takes the content and the hash of the version the draft was
  based on, and is refused if the file on disk no longer has that hash. The
  write goes to a temporary file in the same folder, which then replaces the
  original. It never follows symlinks out of the checkout and never writes
  inside `.git`. Each write has a request ID, so a retry never writes twice.
  It is a file write, not a Git write: nothing is staged or committed.
- **Changes** reuse the existing checkout watcher's events.
- **Compatibility:** older hosts refuse `write_file` cleanly. The app then
  shows documents read-only, with a note.

## Speed

Targets:

- a cached document opens in under 50 ms;
- a 1 MB Markdown file renders off the render thread with no dropped frames;
- scrolling holds 60 FPS or better;
- a keystroke while editing costs less than one frame.

Diagrams and math are laid out in the background and cached by their source.

## Not in this design

- HTML, MDX and live-page previews; a web view. Sidelit has these.
- Editing the rendered page. Sidelit has this.
- A general code editor. Source editing is for Markdown and plain text;
  other files keep **Open in Editor**.
- Agent walkthroughs (Sidelit's `--find` and `--note`). These could come
  later as a Pi tool.

## Build order

1. Rendered Markdown in Files, Changes and changed files: blocks, tables,
   images through the host, links and anchors, Outline, and Find.
2. Select and ask: the Explain, Review and Change card, the attachment chip,
   and review notes.
3. Host `write_file`, then Source editing with explicit save, conflicts,
   Compare, and drafts in the journal.
4. Change marks with **Mark reviewed**.
5. Math, then Mermaid flowcharts and sequence diagrams.
6. **Open in Sidelit**.
7. Inspection in the native macOS app, with the speed targets measured.

## Decided later

- **Documents is part of v0.1.0,** beside automations and the thread graph.
  Rendered reading and asking about a passage come first, since they change
  no storage. Editing follows once its host contract is reviewed.

## Plait and Sidelit

Decided on 2026-12-03. The two apps are kept as two tools with one design
language, and they divide documents by where the person is working.

| | Plait | Sidelit |
| --- | --- | --- |
| Read rendered Markdown | Yes, on any machine, through the host | Yes, files on this computer |
| Select a passage and ask | Yes, into a thread | Yes, to an agent running beside it |
| See what an agent changed; **Mark reviewed** | Yes | Yes |
| Edit in Source, with explicit save | Yes | Yes |
| Edit the rendered page | No | Yes |
| HTML, MDX, and live pages | No | Yes |

- **Plait** is for documents inside a thread: read what the agent wrote, ask
  about it in that thread, see what a turn changed, and fix the source.
- **Sidelit** is the place to write and preview, beside any terminal.
- **Open in Sidelit** is a handoff like **Open in Editor**: this Mac only,
  for a file in a checkout on this Mac. It is offered for Markdown, and for
  HTML and MDX in place of **Open in Browser** when Sidelit is installed.
  It runs no command the person did not configure and reports a failure in
  plain words.
- **Sidelit keeps its own Pi delivery**, for people who run agents in a
  terminal. This answers the question this page left open.

Not agreed, and not built by the steps above:

- **A Sidelit request sent to a Plait thread.** It would let another app add
  a message to a thread, which changes the host contract and needs its own
  permission rule.
- **Sidelit reading and writing through a Plait host**, so that it can open
  files on another machine.
