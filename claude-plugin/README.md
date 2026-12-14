# mrk for Claude Code

A Claude Code mod that opens a Markdown file a reply names in a pane beside the transcript, drawn by [mrk](https://github.com/vmeyet/mrk-cli): headings, code, tables and Mermaid diagrams as text, in mrk's colours.

## Install

At the prompt of a Claude Code session in the terminal:

```text
/plugin marketplace add vmeyet/claude-plugins
/plugin install mrk@vmeyet
```

## What it does

- In the fullscreen transcript, a plain click on a `.md` file Claude names, in a code span or as a bare path, opens it in the pane; a ctrl, alt or cmd click opens it as before.
- Every other link, such as a `.png`, keeps Claude Code's own behaviour, and so does every reply outside the fullscreen terminal.
- A reply with a `mermaid` block, or a summary, stays Claude Code's own, so vt-mermaid still draws its diagrams: its paths open Claude Code's file pane.
  In a reply the mod draws, another mod's drawing of a fence in another language does not run: Claude Code raises no event a mod can answer for a click on a link it drew itself.
- A width change lays the file out again; a pane under 20 columns, a file over 8 MiB or one that cannot be read shows a short dim line instead.
- The pane draws in `mrk-dark` unless you pick another theme: Claude Code does not say whether its theme is light or dark.

## Theme

Pick the pane's theme when you install the mod, or later on its Theme row in `/config`: `mrk-dark`, `mrk-light`, `catppuccin-mocha`, `catppuccin-latte`, `tokyo-night`, `nord`, `dracula`, `gruvbox-dark`, `gruvbox-light`, `github-dark` or `github-light`.
A theme colours the text and code blocks, not the pane's background, so a light theme reads well only on a light terminal.

It reads the file pressed and nothing else, writes nothing but its own state and never reaches the network: [`specs/03-claude-plugin.md`](../specs/03-claude-plugin.md).

## Develop

`mrk.wasm`, `mrk.js` and `mrk.d.ts` are built by `scripts/wasm` from the repository's root and committed, so an install needs no build.

```sh
claude plugin validate claude-plugin
claude plugin test claude-plugin
tsc -p claude-plugin
claude --plugin-dir claude-plugin
```

The engine lays its types in `.claude-plugin/types/`, which `tsc` reads, when it loads the mod.
CI has no `claude` CLI: run the first three by hand after a change here.
