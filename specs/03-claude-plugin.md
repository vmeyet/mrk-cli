# 03 · Claude Code mod

`claude-plugin/` is a Claude Code mod: in the fullscreen transcript, a plain click on a Markdown file a reply names opens it in a pane beside the transcript, drawn by mrk.
It runs mrk as WebAssembly (`01-architecture.md`, WebAssembly), from the committed `mrk.wasm`, `mrk.js` and `mrk.d.ts`.

## The reply

- A `ui.render` hook on `AssistantMessage`, in the terminal's fullscreen transcript only, draws the reply as one `Markdown` answering its own links (`onLinkPress`, `pressableLinks`); anywhere else, and for a reply naming no Markdown file, it hands the reply to the engine unchanged.
- A summary, and a reply holding a `mermaid` fenced block (its info string's first word, in any case; in a quote or a list item too, a line ending in `\r` too), stay the engine's, their paths not clickable here: the engine marks a summary itself, and asks `CodeBlock` hooks, such as vt-mermaid's, from the text the `AssistantMessage` hooks pass on, which a `Markdown` of the mod's own does not.
  Known limit: in a reply the mod draws, another mod's `CodeBlock` hook for a fence in another language does not run; the `Markdown` draws the fence as code.
  No route keeps both: the engine raises `ui.press` only for links a plugin's own `Markdown` drew, `ui.pointer` only for a backdrop, and no event for a click on a link it drew itself or for its own file pane, so a rewrite passed on through `next` would draw links nobody answers.
- Claude Code links bare paths itself and opens them in its own file pane, before a plugin hears the click, so the mod writes the paths as links first: a code span or a bare word that is a path ending in `.md` (letters, digits, `_`, `.`, `-` and `/`, absolute or relative to the session's directory, `.` and `..` folded) becomes `[path](file:///absolute/path)`, the code span kept inside the link text.
  A bare path starts a line or follows a space, a bracket, a quote or an emphasis mark, starts on no `_` (`_README.md_` links `README.md`), and no word, path or extension follows it, nor does a path, bare or in a code span, before the `](` or `][` that ends a link text begun on an earlier line (`README.md.bak` is none).
  Only a path to a file that is there becomes a link (`$.fs.stat`, at most 256 distinct paths a reply, a file found kept for the module's life, one not found (`ENOENT`; another error is asked again) until a tool call or the turn ends, since either may write it); fenced blocks (closed only by a bare fence of their kind), indented code (outside a list), reference definitions, URLs, autolinks and bracketed text stay as written: link text, a reference link's text and a bracket nested one deep, a path among deeper brackets being a known limit.
- The links a press answers are those it wrote and the `file:///….md` links the reply already holds, at most 256 of at most 2,048 characters; every other link keeps the surface's own behaviour.
- A reply's links are worked out once per directory and text, the last 64 kept (all dropped when a tool call or the turn ends), so a redraw asks the files nothing; scanning a line reads each character a bounded number of times, whatever its marks or words.
- A pressed link whose path does not decode, or decodes to a control character, opens nothing.

## The pane

- A press keeps the file's path in `$.state` (`mrk.opened`) and opens the pane `mrk`, titled with the file's name.
- The pane draws the file at its `bodyColumns`, as `render` lays it out in the theme the `theme` field of the manifest's `userConfig` holds: each span a `Text` with its colours, bold, italic, underline, strikethrough and dim.
  The field offers every theme mrk ships, in `theme::names()` order, `mrk-dark` by default (Claude Code does not say whether its theme is light or dark); a test in `wasm/` holds the list to mrk's and lays each out.
  A theme colours the text and code panels only, never the page: plain text lands on the terminal's own background, so a light theme suits a light terminal.
  A new width, theme, file or modification time lays it out again; otherwise the last layout is drawn, a layout kept only when no newer one was asked for meanwhile.
  The tree holds the lines of the window (`scroll.offset`, `scroll.bodyRows`) and 40 above and below it, between two empty `Box`es as tall as the lines left out, so a file of any length stays within a tree's bounds (100,000 characters); a scroll asks the pane again. The architecture spec's window at 80 columns serializes to about 43,000 characters.
- Below `min_columns()` (20) the pane says it is too narrow and reads nothing; a file over `max_input_bytes()` (`markdown::MAX_INPUT_BYTES`, 8 MiB) says it is too large, read no further than its size; a file that cannot be read, or that mrk refuses, says so in one dim line, and so does a renderer that does not compile, compiled again at the next draw; a layout is kept only when `render` returned it. Nothing throws.
- Every text drawn has its control characters stripped, after `sanitize`, since it quotes the file.
- A call that throws (a panic aborts it on WebAssembly) marks the instance broken, and the next call starts a fresh one with the glue's `__wbg_reset_state` (`scripts/wasm` passes `--experimental-reset-state-function`).

## What it reads

The mod reads, through `$.fs`, only the Markdown file pressed, by ranges of at most 4 MiB up to its size, and stats the `.md` paths a reply names; it asks the session for its directory.
It writes nothing but its own `$.state`, runs nothing and never reaches the network: `claude plugin validate claude-plugin` lists its calls, `$.fs.read`, `$.fs.stat`, `$.session.cwd`, `$.state`, `$.ui.open`, `$.ui.resolve` and `$.wasm.compile`.
The rules of `02-security.md` hold for the text it draws: mrk sanitizes every span and the mod strips control characters again.

## Checks

`claude plugin validate claude-plugin`, `claude plugin test claude-plugin` and `tsc -p claude-plugin` run by hand after a change there, as for vt-mermaid's mod: CI has no `claude` CLI, and the engine lays the types `tsc` reads in `.claude-plugin/types/` when it loads the mod.
