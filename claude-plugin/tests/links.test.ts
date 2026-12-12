import { expect, test } from 'claude-code/testing'

import { hasMermaidFence, linked, pathOf } from '../hooks/links'

const FILES = new Set(['/repo/README.md', '/repo/docs/a.md', '/repo/my (notes)/b.md'])
const isFile = async (path: string) => FILES.has(path)
const link = async (text: string, cwd = '/repo') => linked(text, cwd, isFile)

test('a relative path is folded against the directory, an absolute one kept', async () => {
  expect((await link('`docs/../README.md` and /repo/docs/a.md')).text).toBe(
    '[`docs/../README.md`](file:///repo/README.md) and [/repo/docs/a.md](file:///repo/docs/a.md)',
  )
})

test('a path inside a URL, an autolink or a longer name is left as written', async () => {
  const text = 'See https://x.io/?f=docs/a.md, https://x.io/a#README.md, <https://x.io/README.md> and README.md.bak.'

  expect(await link(text)).toEqual({ text, hrefs: [] })
})

test('a sentence ending on a path still links it', async () => {
  expect((await link('Read README.md.')).text).toBe('Read [README.md](file:///repo/README.md).')
})

test('an angle bracket in prose hides no path', async () => {
  expect((await link('a < b, see README.md > c')).hrefs).toEqual(['file:///repo/README.md'])
})

test('a mermaid fence is found in a quote, a list item or a line ending in a carriage return, its language in any case', () => {
  expect(hasMermaidFence('> ```mermaid\n> flowchart LR\n> ```')).toBe(true)
  expect(hasMermaidFence('- ~~~ Mermaid title\n  flowchart LR\n  ~~~')).toBe(true)
  expect(hasMermaidFence('Read it:\r\n```mermaid\r\nflowchart LR\r\n```\r\n')).toBe(true)
  expect(hasMermaidFence('```ts\nconst a = 1\n```\n\nInline ```mermaid``` is no fence.')).toBe(false)
})

test('a path inside a fenced block, in a quote or after CRLF lines too, is left as written', async () => {
  const text = 'Run:\r\n```sh\r\ncat README.md\r\n```\r\n> ~~~\n> cat docs/a.md\n> ~~~\n\n````\n```sh\ncat README.md\n```\n````'

  expect(await link(text)).toEqual({ text, hrefs: [] })
})

test('indented code is left as written, an indented list item line is not', async () => {
  const code = 'Run:\n\n    cat README.md\n'
  expect(await link(code)).toEqual({ text: code, hrefs: [] })
  expect((await link('- one\n\n    see README.md')).hrefs).toEqual(['file:///repo/README.md'])
})

test('a path in underscores links, its underscores kept around the link', async () => {
  expect((await link('Read _README.md_ now.')).text).toBe('Read _[README.md](file:///repo/README.md)_ now.')
})

test('a reference definition and bracketed text, nested brackets too, are left as written', async () => {
  const text = '[readme]: README.md\n\nSee [the [new] docs/a.md](https://x.io) and [docs/a.md][readme].'

  expect(await link(text)).toEqual({ text, hrefs: [] })
})

test('a file link whose escapes do not decode is not answered', async () => {
  expect((await link('The [spec](file:///repo/100%.md).')).hrefs).toEqual([])
})

test('a folder name with parentheses or spaces gives a link that leads back to its path', async () => {
  const { hrefs } = await link('`b.md`', '/repo/my (notes)')

  expect(hrefs).toEqual(['file:///repo/my%20%28notes%29/b.md'])
  expect(pathOf(hrefs[0] ?? '')).toBe('/repo/my (notes)/b.md')
})

// Sizes a scan that went back over what it read would not finish within the run's own time limit: 40 marks make an
// exponential fence pattern take 2^40 steps, and 2 MB lines make a quadratic token pattern take hours.
test('a line of 40 list or quote marks is read', () => {
  expect(hasMermaidFence(`${'* '.repeat(40)}x\n${'> '.repeat(40)}x\n${'- '.repeat(40)}\`\`\`mermaid`)).toBe(true)
})

test('lines of 2 MB of words, a URL or paths are read', async () => {
  expect((await link(`${'a'.repeat(2_000_000)} https://${'b'.repeat(2_000_000)}`)).hrefs).toEqual([])
  expect((await link(' README.md'.repeat(200_000))).hrefs).toEqual(['file:///repo/README.md'])
})

test('a link whose path decodes to a control character is not answered', async () => {
  expect(pathOf('file:///repo/a%0Ab.md')).toBeUndefined()
  expect((await link('The [spec](file:///repo/a%1Bb.md).')).hrefs).toEqual([])
})

test('a path ending a link text begun on an earlier line is left as written, bare or in code', async () => {
  const text = '[see the\nREADME.md](https://x.io) and [the\ndocs/a.md][ref] and [see the\n`README.md`](https://x.io)'

  expect(await link(text)).toEqual({ text, hrefs: [] })
})

