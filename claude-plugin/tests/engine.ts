import type { Mounted } from 'claude-code/testing'
import type { On } from 'claude-code'

export const CWD = '/repo'
export const SPEC = '# Security\n\nMarkdown is **untrusted** input.\n'
export const FILES: Readonly<Record<string, string>> = {
  '/repo/specs/02-security.md': SPEC,
  '/repo/README.md': '# mrk\n',
  '/repo/logo.png': 'png',
}

export const REPLY = { plugin: 'mrk', surface: 'terminal', component: 'AssistantMessage', viewport: { columns: 100, rows: 40, isFullscreen: true } } as const
export const PANE = {
  plugin: 'mrk',
  surface: 'terminal',
  component: 'Pane',
  requestId: 'mrk',
  props: { title: '02-security.md', isFocused: false, bodyColumns: 60, placement: 'dock', scroll: { offset: 0, bodyRows: 20 }, view: {} },
} as const

export const reply = (text: string) => ({ ...REPLY, props: { text, isFirstOfReply: true } })

/** The innermost Text showing `text`: a span, not the line holding it. */
export async function span(ui: Pick<Mounted, 'findAll'>, text: string) {
  const texts = await ui.findAll({ type: 'Text', text })
  return texts.find(found => found.children.every(child => typeof child === 'string'))
}

type Drawn = { props: Record<string, unknown>; children: unknown[] }

const isDrawn = (child: unknown): child is Drawn => typeof child === 'object' && child !== null && 'props' in child && 'children' in child

/** The line showing `text`, as its spans: each one's text and style. */
export async function styledLine(ui: Pick<Mounted, 'find'>, text: string) {
  const line = await ui.find({ type: 'Text', text })
  return line?.children.filter(isDrawn).map(drawn => ({ text: drawn.children.join(''), ...drawn.props }))
}

/** The engine beneath the plugin: a project at `/repo` holding `files`, and a pane that always opens. Counts the reads. */
export function engine(on: On, files: Readonly<Record<string, string>> = FILES, size?: number) {
  const reads: string[] = []
  on('session.cwd', () => ({ value: CWD }))
  on('ui.open', () => ({ value: { isPlaced: true } }))
  on('fs.stat', (_, e) => {
    const text = files[e.path]
    if (text === undefined) throw new Error(`stat ${e.path} failed: ENOENT`)
    return { value: { kind: 'file', size: size ?? new TextEncoder().encode(text).length, mtimeMs: 1, isLink: false, version: 1 } }
  })
  on('fs.read', (_, e) => {
    reads.push(e.path)
    const bytes = new TextEncoder().encode(files[e.path] ?? '')
    return { value: { base64: btoa(String.fromCharCode(...bytes)) } }
  })
  return reads
}
