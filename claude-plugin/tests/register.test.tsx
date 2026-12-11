import { expect, test } from 'claude-code/testing'
import type { Mounted } from 'claude-code/testing'
import type { On } from 'claude-code'

const CWD = '/repo'
const SPEC = '# Security\n\nMarkdown is **untrusted** input.\n'
const FILES: Readonly<Record<string, string>> = {
  '/repo/specs/02-security.md': SPEC,
  '/repo/README.md': '# mrk\n',
  '/repo/logo.png': 'png',
}

const REPLY = { plugin: 'mrk', surface: 'terminal', component: 'AssistantMessage', viewport: { columns: 100, rows: 40, isFullscreen: true } } as const
const PANE = {
  plugin: 'mrk',
  surface: 'terminal',
  component: 'Pane',
  requestId: 'mrk',
  props: { title: '02-security.md', isFocused: false, bodyColumns: 60, placement: 'dock', scroll: { offset: 0, bodyRows: 20 }, view: {} },
} as const

const reply = (text: string) => ({ ...REPLY, props: { text, isFirstOfReply: true } })

/** The innermost Text showing `text`: a span, not the line holding it. */
async function span(ui: Pick<Mounted, 'findAll'>, text: string) {
  const texts = await ui.findAll({ type: 'Text', text })
  return texts.find(found => found.children.every(child => typeof child === 'string'))
}

/** The engine beneath the plugin: a project at `/repo` holding `files`, and a pane that always opens. Counts the reads. */
function engine(on: On, files: Readonly<Record<string, string>> = FILES, size?: number) {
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

test('a code span naming a relative .md file becomes a link to it, its code kept in the link text', async ($, on) => {
  engine(on)
  const ui = await $.ui.mount(reply('Read `specs/02-security.md` first.'))

  const markdown = await ui.find({ type: 'Markdown' })
  expect(markdown?.props['text']).toBe('Read [`specs/02-security.md`](file:///repo/specs/02-security.md) first.')
  expect(markdown?.props['pressableLinks']).toEqual(['file:///repo/specs/02-security.md'])
  await ui.unmount()
})

test('a bare absolute path to a .md file becomes a link', async ($, on) => {
  engine(on)
  const ui = await $.ui.mount(reply('See /repo/README.md.'))

  expect((await ui.find({ type: 'Markdown' }))?.props['text']).toBe('See [/repo/README.md](file:///repo/README.md).')
  await ui.unmount()
})

test('a path to a missing file, a fenced block, a link already written and a .png are left as written', async ($, on) => {
  engine(on)
  const text = 'Gone: `docs/missing.md`.\n\n```sh\ncat README.md\n```\n\n[the readme](README.md) and `logo.png`.'
  const ui = await $.ui.mount(reply(text))

  expect(await ui.keepsBeneath()).toBe(true)
  await ui.unmount()
})

test('a file link to a .md file already written is answered as it stands', async ($, on) => {
  engine(on)
  const ui = await $.ui.mount(reply('The [spec](file:///repo/specs/02-security.md).'))

  const markdown = await ui.find({ type: 'Markdown' })
  expect(markdown?.props['text']).toBe('The [spec](file:///repo/specs/02-security.md).')
  expect(markdown?.props['pressableLinks']).toEqual(['file:///repo/specs/02-security.md'])
  await ui.unmount()
})

test('a reply naming no .md file is left to the engine', async ($, on) => {
  engine(on)
  const ui = await $.ui.mount(reply('All done, the tests pass.'))

  expect(await ui.keepsBeneath()).toBe(true)
  await ui.unmount()
})

test('outside the fullscreen terminal a reply is left to the engine', async ($, on) => {
  engine(on)
  const ui = await $.ui.mount({ ...reply('Read `README.md`.'), viewport: { columns: 100, rows: 40, isFullscreen: false } })

  expect(await ui.keepsBeneath()).toBe(true)
  await ui.unmount()
})

test('a press opens the pane on the file, drawn by mrk in colour', async ($, on) => {
  engine(on)
  const ui = await $.ui.mount(reply('Read `specs/02-security.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/specs/02-security.md' } })
  const pane = await $.ui.mount(PANE)

  const title = await span(pane, 'Security')
  expect(title?.props['bold']).toBe(true)
  expect(String(title?.props['color'])).toMatch(/^#[0-9a-f]{6}$/)
  expect((await span(pane, 'untrusted'))?.props['bold']).toBe(true)
  await pane.unmount()
  await ui.unmount()
})

test('a new pane width lays the file out again, the same width reads it once', async ($, on) => {
  const reads = engine(on)
  const ui = await $.ui.mount(reply('Read `specs/02-security.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/specs/02-security.md' } })
  const pane = await $.ui.mount(PANE)
  const rule = async () => (await pane.find({ type: 'Text', text: /━/ }))?.text.length

  expect(await rule()).toBe(60)
  await pane.redraw({ ...PANE.props })
  expect(reads).toHaveLength(1)
  await pane.redraw({ ...PANE.props, bodyColumns: 40 })
  expect(await rule()).toBe(40)
  await pane.unmount()
  await ui.unmount()
})

test('a pane narrower than mrk lays out says so without reading the file', async ($, on) => {
  const reads = engine(on)
  const ui = await $.ui.mount(reply('Read `README.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/README.md' } })
  const pane = await $.ui.mount({ ...PANE, props: { ...PANE.props, bodyColumns: 19 } })

  const message = await pane.find({ type: 'Text' })
  expect(message?.text).toBe('The pane is too narrow for the file.')
  expect(message?.props['dimColor']).toBe(true)
  expect(reads).toEqual([])
  await pane.unmount()
  await ui.unmount()
})

test('a file gone since the reply says it could not be read', async ($, on) => {
  const files: Record<string, string> = { ...FILES }
  engine(on, files)
  const ui = await $.ui.mount(reply('Read `specs/02-security.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/specs/02-security.md' } })
  delete files['/repo/specs/02-security.md']
  const pane = await $.ui.mount(PANE)

  expect((await pane.find({ type: 'Text' }))?.text).toBe('02-security.md could not be read.')
  await pane.unmount()
  await ui.unmount()
})

test('a file larger than mrk reads says so without reading it', async ($, on) => {
  const reads = engine(on, FILES, 8 * 1024 * 1024 + 1)
  const ui = await $.ui.mount(reply('Read `README.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/README.md' } })
  const pane = await $.ui.mount(PANE)

  expect((await pane.find({ type: 'Text' }))?.text).toBe('README.md is larger than mrk reads.')
  expect(reads).toEqual([])
  await pane.unmount()
  await ui.unmount()
})

test('a pane with no file opened says so', async ($, on) => {
  engine(on)
  const pane = await $.ui.mount(PANE)

  expect((await pane.find({ type: 'Text' }))?.text).toBe('No file opened.')
  await pane.unmount()
})

test('control characters in the file never reach a text', async ($, on) => {
  engine(on, { '/repo/evil.md': '# Title\u001b]52;c;aGk=\u0007\n\n`\u001b[31mred`\n' })
  const ui = await $.ui.mount(reply('Read `evil.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/evil.md' } })
  const pane = await $.ui.mount(PANE)

  const texts = (await pane.findAll({ type: 'Text' })).map(text => text.text).join('')
  expect(/\p{Cc}/u.test(texts)).toBe(false)
  await pane.unmount()
  await ui.unmount()
})
