import { expect, test } from 'claude-code/testing'

import { linked, pathOf } from '../hooks/links'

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

test('a fence in a quote is skipped, and a fence with an info string does not close one', async () => {
  const text = '> ```\n> cat README.md\n> ```\n\n````\n```sh\ncat docs/a.md\n```\n````'

  expect(await link(text)).toEqual({ text, hrefs: [] })
})

test('a folder name with parentheses or spaces gives a link that leads back to its path', async () => {
  const { hrefs } = await link('`b.md`', '/repo/my (notes)')

  expect(hrefs).toEqual(['file:///repo/my%20%28notes%29/b.md'])
  expect(pathOf(hrefs[0] ?? '')).toBe('/repo/my (notes)/b.md')
})
