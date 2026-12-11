import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import { __wbg_reset_state, initSync, max_input_bytes, min_columns, render } from '../mrk.js'
import type { Opened } from '../types'
import { linked, pathOf } from './links'

type Span = { text: string; fg?: string; bg?: string; bold?: boolean; italic?: boolean; underline?: boolean; strike?: boolean; dim?: boolean }
type Drawing = { lines: Span[][] } | { error: string }
type Renderer = { render: typeof render; minColumns: number; maxInputBytes: number }

const PANE = 'mrk'
// Claude Code does not say whether its theme is light or dark.
const THEME = 'dark'
// The most bytes one `$.fs.read` hands back.
const READ_BYTES = 4 * 1024 * 1024

// Change the tag when `Opened` changes: it declines what an earlier version stored, which outlives a reload.
const opened = atom({ plugin: 'mrk', key: 'opened' } as const, null, { shape: 'opened-1' })

let renderer: Promise<Renderer> | undefined
let isBroken = false
let last: { key: string; drawing: Drawing } | undefined
const files = new Set<string>()

export const register: Register = on => {
  on('ui.render', { component: 'AssistantMessage' }, async ($, e, next) => {
    if (e.surface !== 'terminal' || e.viewport?.isFullscreen !== true || !e.props.text.includes('.md')) {
      return next(e)
    }
    const { text, hrefs } = await linked(e.props.text, await $.session.cwd(), path => isFile($, path))
    if (hrefs.length === 0) {
      return next(e)
    }
    const { Markdown } = $.ui.resolve(e)

    return <Markdown key="reply" text={text} pressableLinks={hrefs} onLinkPress={link => open($, pathOf(link.href))} />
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

async function open($: EngineInterface, path: string): Promise<void> {
  const name = path.slice(path.lastIndexOf('/') + 1)
  await update($, opened, (): Opened => ({ path, name }))
  await $.ui.open({ id: PANE, title: name })
}

/** The file laid out `columns` wide, the last one kept until the file, the width or the theme changes. */
async function draw($: EngineInterface, file: Opened, columns: number): Promise<Drawing> {
  try {
    const mrk = await loadRenderer($)
    if (columns < mrk.minColumns) {
      return { error: 'The pane is too narrow for the file.' }
    }
    const { size, mtimeMs } = await $.fs.stat(file.path)
    if (size > mrk.maxInputBytes) {
      return { error: `${file.name} is larger than mrk reads.` }
    }
    const key = JSON.stringify([file.path, mtimeMs, columns, THEME])
    if (last?.key !== key) {
      last = { key, drawing: rendered(mrk, await readText($, file.path, size), columns) }
    }

    return last.drawing
  } catch {
    return { error: `${file.name} could not be read.` }
  }
}

function rendered(mrk: Renderer, markdown: string, columns: number): Drawing {
  try {
    return JSON.parse(mrk.render(markdown, columns, THEME)) as Drawing
  } catch {
    // A panic aborts the call and may leave the instance broken: the next call starts a fresh one.
    isBroken = true
    return { error: 'mrk could not draw the file.' }
  }
}

async function readText($: EngineInterface, path: string, size: number): Promise<string> {
  const offsets = Array.from({ length: Math.ceil(size / READ_BYTES) }, (_, index) => index * READ_BYTES)
  const chunks = await Promise.all(offsets.map(offset => $.fs.read(path, { as: 'bytes', offset, length: READ_BYTES })))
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

function loadRenderer($: EngineInterface): Promise<Renderer> {
  renderer ??= $.wasm.compile('../mrk.wasm').then(module => {
    initSync({ module })

    return { render, minColumns: min_columns(), maxInputBytes: max_input_bytes() }
  })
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
