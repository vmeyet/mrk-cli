import { expect, test } from 'claude-code/testing'

import { FILES, PANE, REPLY, engine, reply, span } from './engine'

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

test('a reply with a mermaid block is left to the engine, so a CodeBlock hook such as vt-mermaid\'s still draws it', async ($, on) => {
  engine(on)
  const ui = await $.ui.mount(reply('Read `README.md`:\n\n```mermaid\nflowchart LR\n  A --> B\n```'))

  expect(await ui.keepsBeneath()).toBe(true)
  await ui.unmount()
})

test('a reply with another fenced block is taken over, its paths outside the block linked', async ($, on) => {
  engine(on)
  const text = 'Read `README.md`:\n\n```ts\nimport \'README.md\'\n```'
  const ui = await $.ui.mount(reply(text))

  const markdown = await ui.find({ type: 'Markdown' })
  expect(markdown?.props['text']).toBe(text.replace('`README.md`:', '[`README.md`](file:///repo/README.md):'))
  expect(markdown?.props['pressableLinks']).toEqual(['file:///repo/README.md'])
  await ui.unmount()
})

test('a summary is left to the engine, which marks it', async ($, on) => {
  engine(on)
  const ui = await $.ui.mount({ ...REPLY, props: { text: 'Read `README.md`.', isFirstOfReply: true, isSummary: true } })

  expect(await ui.keepsBeneath()).toBe(true)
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

test('a long file draws the lines in and around the window, which a scroll moves', async ($, on) => {
  const items = Array.from({ length: 5000 }, (_, index) => `- item ${index}`).join('\n')
  engine(on, { '/repo/long.md': items })
  const ui = await $.ui.mount(reply('Read `long.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/long.md' } })
  const pane = await $.ui.mount(PANE)

  expect(JSON.stringify(await pane.drawn()).length).toBeLessThan(100_000)
  expect(await pane.find({ type: 'Text', text: 'item 0' })).toBeDefined()
  expect(await pane.find({ type: 'Text', text: 'item 3000' })).toBeUndefined()
  await pane.redraw({ ...PANE.props, scroll: { offset: 3000, bodyRows: 20 } })
  expect(await pane.find({ type: 'Text', text: 'item 3000' })).toBeDefined()
  expect(await pane.find({ type: 'Text', text: 'item 0' })).toBeUndefined()
  await pane.unmount()
  await ui.unmount()
})

test('a reply drawn again asks for no file again', async ($, on) => {
  let asks = 0
  on('session.cwd', () => ({ value: '/repo' }))
  on('fs.stat', (_, e) => ((asks += 1), { value: { kind: e.path === '/repo/README.md' ? 'file' : 'other', size: 6, mtimeMs: 1, isLink: false, version: 1 } }))
  const ui = await $.ui.mount(reply('Read `README.md`, not `gone.md`.'))
  const asked = asks
  await ui.redraw({ text: 'Read `README.md`, not `gone.md`.', isFirstOfReply: true })

  expect(asked).toBeGreaterThan(0)
  expect(asks).toBe(asked)
  await ui.unmount()
})

test('a window past the end of a shorter layout draws its last lines', async ($, on) => {
  engine(on)
  const ui = await $.ui.mount(reply('Read `README.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/README.md' } })
  const pane = await $.ui.mount({ ...PANE, props: { ...PANE.props, scroll: { offset: 3000, bodyRows: 20 } } })

  expect(await pane.find({ type: 'Text', text: 'mrk' })).toBeDefined()
  expect((await pane.find({ type: 'Box', key: 'above' }))?.props['height']).toBe(0)
  await pane.unmount()
  await ui.unmount()
})

test('a file a tool call writes after the reply named it becomes a link', async ($, on) => {
  const files: Record<string, string> = { ...FILES }
  engine(on, files)
  on('tool.call', () => ({ result: {} }))
  const text = 'I will write `docs/plan.md`.'
  const ui = await $.ui.mount(reply(text))
  expect(await ui.keepsBeneath()).toBe(true)

  files['/repo/docs/plan.md'] = '# Plan\n'
  await $.tool.call({ tool: 'Write', file_path: '/repo/docs/plan.md', content: '# Plan\n' })
  await ui.redraw({ text, isFirstOfReply: true })

  expect((await ui.find({ type: 'Markdown' }))?.props['pressableLinks']).toEqual(['file:///repo/docs/plan.md'])
  await ui.unmount()
})

