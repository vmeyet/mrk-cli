import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import { __wbg_reset_state, initSync, max_input_bytes, min_columns, render } from '../mrk.js'
import type { Opened } from '../types'
import { hasMermaidFence, linked, pathOf } from './links'

type Span = { text: string; fg?: string; bg?: string; bold?: boolean; italic?: boolean; underline?: boolean; strike?: boolean; dim?: boolean }
type Drawing = { lines: Span[][] } | { error: string }
type Renderer = { render: typeof render; minColumns: number; maxInputBytes: number }

const PANE = 'mrk'
// Claude Code does not say whether its theme is light or dark.
const THEME = 'dark'
const MAX_BYTES_PER_READ = 4 * 1024 * 1024

// Change the tag when `Opened` changes: it declines what an earlier version stored, which outlives a reload.
const opened = atom({ plugin: 'mrk', key: 'opened' } as const, null, { shape: 'opened-1' })

let renderer: Promise<Renderer> | undefined
let isBroken = false
let last: { key: string; drawing: Drawing } | undefined
let newestKey: string | undefined
const files = new Set<string>()

export const register: Register = on => {
  on('ui.render', { component: 'AssistantMessage' }, async ($, e, next) => {
    if (!isTakenOver(e.surface, e.viewport?.isFullscreen, e.props)) {
      return next(e)
    }
    const { text, hrefs } = await linked(e.props.text, await $.session.cwd(), path => isFile($, path))
    if (hrefs.length === 0) {
      return next(e)
    }
    const { Markdown } = $.ui.resolve(e)

    return <Markdown key="reply" text={text} pressableLinks={hrefs} onLinkPress={link => open($, link.href)} />
  })

  on('ui.render', { component: 'Pane', requestId: PANE }, async ($, e) => {
    const { Box, Text } = $.ui.resolve(e)
    const file = await read($, opened)
    const drawing = file === null ? { error: 'No file opened.' } : await draw($, file, e.props.bodyColumns)
    if ('error' in drawing) {
      return <Text dimColor>{withoutControls(drawing.error)}</Text>
    }

    return (
      <Box flexDirection="column">
        {drawing.lines.map(line => (
          <Text>
            {line.length === 0
              ? ' '
              : line.map(span => (
                  <Text
                    color={span.fg}
                    backgroundColor={span.bg}
                    bold={span.bold}
                    italic={span.italic}
                    underline={span.underline}
                    strikethrough={span.strike}
                    dimColor={span.dim}
                  >
                    {withoutControls(span.text)}
                  </Text>
                ))}
          </Text>
        ))}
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

async function open($: EngineInterface, link: string): Promise<void> {
  const path = pathOf(link)
  if (path === undefined) return
  const name = path.slice(path.lastIndexOf('/') + 1)
  await update($, opened, (): Opened => ({ path, name }))
  await $.ui.open({ id: PANE, title: name })
}

/** The file laid out `columns` wide, the last one kept until the file, the width or the theme changes. */
async function draw($: EngineInterface, file: Opened, columns: number): Promise<Drawing> {
  const mrk = await loadRenderer($).catch(() => undefined)
  if (mrk === undefined) {
    return { error: 'mrk could not start.' }
  }
  try {
    if (columns < mrk.minColumns) {
      return { error: 'The pane is too narrow for the file.' }
    }
    const { size, mtimeMs } = await $.fs.stat(file.path)
    if (size > mrk.maxInputBytes) {
      return { error: `${file.name} is larger than mrk reads.` }
    }
    const key = JSON.stringify([file.path, mtimeMs, columns, THEME])
    if (last?.key === key) {
      return last.drawing
    }
    newestKey = key
    const drawing = rendered(mrk, await readText($, file.path, size), columns)
    if (newestKey === key) {
      last = { key, drawing }
    }

    return drawing
  } catch {
    return { error: `${file.name} could not be read.` }
  }
}

function rendered(mrk: Renderer, markdown: string, columns: number): Drawing {
  try {
    return JSON.parse(mrk.render(markdown, columns, THEME)) as Drawing
  } catch {
    // A panic aborts the call and may leave the instance broken.
    isBroken = true
    return { error: 'mrk could not draw the file.' }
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

/** Whether a file is at `path`, a file found being kept: one not there yet may be written later in the session. */
async function isFile($: EngineInterface, path: string): Promise<boolean> {
  if (files.has(path)) return true
  const isThere = await $.fs.stat(path).then(stat => stat.kind === 'file', () => false)
  if (isThere) files.add(path)

  return isThere
}

/** The renderer, compiled once; a compile that failed is tried again, an instance a call broke started afresh. */
function loadRenderer($: EngineInterface): Promise<Renderer> {
  renderer ??= $.wasm.compile('../mrk.wasm').then(
    module => {
      initSync({ module })

      return { render, minColumns: min_columns(), maxInputBytes: max_input_bytes() }
    },
    (error: unknown) => {
      renderer = undefined
      throw error
    },
  )
  if (isBroken) {
    __wbg_reset_state()
    isBroken = false
  }

  return renderer
}

// Texts quote the untrusted file: a control character would reach the terminal as an escape.
function withoutControls(text: string): string {
  return text.replace(/\p{Cc}/gu, '')
}
