import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import { __wbg_reset_state, initSync, max_input_bytes, min_columns, render } from '../mrk.js'
import type { Opened } from '../types'
import { hasMermaidFence, linked, pathOf } from './links'
import type { Linked } from './links'

type Span = { text: string; fg?: string; bg?: string; bold?: boolean; italic?: boolean; underline?: boolean; strike?: boolean; dim?: boolean }
type Drawing = { lines: Span[][] } | { error: string }
type Renderer = { render: typeof render; minColumns: number; maxInputBytes: number }

const PANE = 'mrk'
const DEFAULT_THEME = 'mrk-dark'
const MAX_BYTES_PER_READ = 4 * 1024 * 1024
const MAX_LINKED_REPLIES = 64
// The lines drawn above and below the window, so a scroll shows drawn lines while the pane is asked again.
const WINDOW_MARGIN_ROWS = 40

// Change the tag when `Opened` changes: it declines what an earlier version stored, which outlives a reload.
const opened = atom({ plugin: 'mrk', key: 'opened' } as const, null, { shape: 'opened-1' })

let renderer: Promise<Renderer> | undefined
let isBroken = false
let last: { key: string; drawing: Drawing } | undefined
let newestKey: string | undefined
const replies = new Map<string, Promise<Linked>>()
const found = new Set<string>()
// Paths not there, asked again once a tool call or the turn ends, since either may write them.
const missing = new Set<string>()

export const register: Register = (on, options) => {
  const theme = typeof options['theme'] === 'string' ? options['theme'] : DEFAULT_THEME

  on('ui.render', { component: 'AssistantMessage' }, async ($, e, next) => {
    if (!isTakenOver(e.surface, e.viewport?.isFullscreen, e.props)) {
      return next(e)
    }
    const { text, hrefs } = await linkedReply($, e.props.text)
    if (hrefs.length === 0) {
      return next(e)
    }
    const { Markdown } = $.ui.resolve(e)

    return <Markdown key="reply" text={text} pressableLinks={hrefs} onLinkPress={link => open($, link.href)} />
  })

  on('tool.call', async ($, e, next) => {
    const result = await next(e)
    forgetMissing()

    return result
  })

  on('turn.complete', ($, e, next) => {
    forgetMissing()

    return next(e)
  })

  on('ui.render', { component: 'Pane', requestId: PANE }, async ($, e) => {
    const { Box, Text } = $.ui.resolve(e)
    const file = await read($, opened)
    const drawing = file === null ? { error: 'No file opened.' } : await draw($, file, e.props.bodyColumns, theme)
    if ('error' in drawing) {
      return <Text dimColor>{drawing.error}</Text>
    }
    const { offset, bodyRows } = e.props.scroll
    const first = Math.min(Math.max(0, offset - WINDOW_MARGIN_ROWS), Math.max(0, drawing.lines.length - bodyRows))
    const end = Math.min(drawing.lines.length, offset + bodyRows + WINDOW_MARGIN_ROWS)

    return (
      <Box flexDirection="column">
        <Box key="above" height={first} />
        {drawing.lines.slice(first, end).map((line, index) => (
          <Text key={`line-${first + index}`}>
            {line.length === 0
              ? ' '
              : line.map((span, column) => (
                  <Text
                    key={`span-${column}`}
                    color={span.fg}
                    backgroundColor={span.bg}
                    bold={span.bold}
                    italic={span.italic}
                    underline={span.underline}
                    strikethrough={span.strike}
                    dimColor={span.dim}
                  >
                    {span.text}
                  </Text>
                ))}
          </Text>
        ))}
        <Box key="below" height={drawing.lines.length - end} />
      </Box>
    )
  })
}

/**
 * Whether the mod draws the reply itself: in the fullscreen terminal, where a plain click reaches it, and only a reply
 * naming a Markdown file. Its own `Markdown` skips the `CodeBlock` hooks the engine asks, and a summary's mark, so a
 * reply holding a diagram vt-mermaid draws, and a summary, stay the engine's.
 */
function isTakenOver(surface: string, isFullscreen: boolean | undefined, reply: { text: string; isSummary?: true }): boolean {
  const isClickable = surface === 'terminal' && isFullscreen === true
  return isClickable && reply.isSummary === undefined && reply.text.includes('.md') && !hasMermaidFence(reply.text)
}

/** The reply's text with its links, worked out once per directory and text: a redraw asks the files nothing. */
async function linkedReply($: EngineInterface, text: string): Promise<Linked> {
  const cwd = await $.session.cwd()
  const key = JSON.stringify([cwd, text])
  const known = replies.get(key) ?? linked(text, cwd, path => isFile($, path))
  replies.delete(key)
  replies.set(key, known)
  const oldest = replies.size > MAX_LINKED_REPLIES ? replies.keys().next().value : undefined
  if (oldest !== undefined) replies.delete(oldest)

  return known
}

async function open($: EngineInterface, link: string): Promise<void> {
  const path = pathOf(link)
  if (path === undefined) return
  const name = path.slice(path.lastIndexOf('/') + 1)
  await update($, opened, (): Opened => ({ path, name }))
  await $.ui.open({ id: PANE, title: name })
}

/** The file laid out `columns` wide in `theme`, the last one kept until the file, the width or the theme changes. */
async function draw($: EngineInterface, file: Opened, columns: number, theme: string): Promise<Drawing> {
  const mrk = await loadRenderer($)
  if (mrk === undefined) {
    return { error: 'mrk could not start.' }
  }
  try {
    if (columns < mrk.minColumns) {
      return { error: 'The pane is too narrow for the file.' }
    }
    const { size, mtimeMs } = await $.fs.stat(file.path)
    if (size > mrk.maxInputBytes) {
      return { error: `${withoutControls(file.name)} is larger than mrk reads.` }
    }
    const key = JSON.stringify([file.path, mtimeMs, columns, theme])
    if (last?.key === key) {
      return last.drawing
    }
    newestKey = key
    const drawing = rendered(mrk, await readText($, file.path, size), columns, theme)
    if (drawing === undefined) {
      return { error: 'mrk could not draw the file.' }
    }
    if (newestKey === key) {
      last = { key, drawing }
    }

    return drawing
  } catch {
    return { error: `${withoutControls(file.name)} could not be read.` }
  }
}

/** The layout, its texts stripped of control characters, `undefined` when the call threw or its answer is no layout. */
function rendered(mrk: Renderer, markdown: string, columns: number, theme: string): Drawing | undefined {
  let answer: string
  try {
    answer = mrk.render(markdown, columns, theme)
  } catch {
    // A panic aborts the call and may leave the instance broken.
    isBroken = true
    return undefined
  }
  try {
    const drawing = JSON.parse(answer) as Drawing
    if ('error' in drawing) return { error: withoutControls(drawing.error) }
    return { lines: drawing.lines.map(line => line.map(span => ({ ...span, text: withoutControls(span.text) }))) }
  } catch {
    return undefined
  }
}

async function readText($: EngineInterface, path: string, size: number): Promise<string> {
  const offsets = Array.from({ length: Math.ceil(size / MAX_BYTES_PER_READ) }, (_, index) => index * MAX_BYTES_PER_READ)
  const chunks = await Promise.all(offsets.map(offset => $.fs.read(path, { as: 'bytes', offset, length: MAX_BYTES_PER_READ })))
  const decoded = chunks.map(({ base64 }) => Uint8Array.from(atob(base64), character => character.charCodeAt(0)))
  const bytes = new Uint8Array(decoded.reduce((total, chunk) => total + chunk.length, 0))
  decoded.reduce((at, chunk) => (bytes.set(chunk, at), at + chunk.length), 0)

  return new TextDecoder().decode(bytes)
}

async function isFile($: EngineInterface, path: string): Promise<boolean> {
  if (found.has(path)) return true
  if (missing.has(path)) return false
  const isThere = await $.fs.stat(path).then(
    stat => stat.kind === 'file',
    (error: unknown) => (error instanceof Error && error.message.endsWith('ENOENT') ? false : undefined),
  )
  if (isThere === true) found.add(path)
  if (isThere === false) missing.add(path)

  return isThere === true
}

/** Drops what a written file may change: the paths not found, and the replies they were left out of. */
function forgetMissing(): void {
  missing.clear()
  replies.clear()
}

/** The renderer, compiled once; a compile that failed is tried again, an instance a call broke started afresh. */
async function loadRenderer($: EngineInterface): Promise<Renderer | undefined> {
  try {
    renderer ??= $.wasm.compile('../mrk.wasm').then(module => {
      initSync({ module })

      return { render, minColumns: min_columns(), maxInputBytes: max_input_bytes() }
    })
    const mrk = await renderer
    if (isBroken) {
      __wbg_reset_state()
      isBroken = false
    }

    return mrk
  } catch {
    renderer = undefined
    return undefined
  }
}

// Texts quote the untrusted file: a control character would reach the terminal as an escape.
function withoutControls(text: string): string {
  return text.replace(/\p{Cc}/gu, '')
}
