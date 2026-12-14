import { expect, test } from 'claude-code/testing'
import type { Engine } from 'claude-code/testing'

import { PANE, engine, reply, styledLine } from './engine'

/** The spec's title and body as a theme draws them, from its `h1` and `text` colours in `src/theme/presets.rs`. */
const drawnIn = ({ h1, text }: { h1: string; text: string }) => ({
  title: [{ text: 'Security', color: h1, bold: true }],
  body: [
    { text: 'Markdown is ', color: text },
    { text: 'untrusted', color: text, bold: true },
    { text: ' input.', color: text },
  ],
})

async function titleAndBody($: Engine) {
  const ui = await $.ui.mount(reply('Read `specs/02-security.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/specs/02-security.md' } })
  const pane = await $.ui.mount(PANE)
  const lines = { title: await styledLine(pane, 'Security'), body: await styledLine(pane, 'Markdown is untrusted input.') }
  await pane.unmount()
  await ui.unmount()

  return lines
}

test('with no theme chosen the pane draws in mrk-dark', async ($, on) => {
  engine(on)

  expect(await titleAndBody($)).toEqual(drawnIn({ h1: '#c594f7', text: '#d4d7e0' }))
})

test('the theme chosen in the config is the one the pane draws in', { options: { theme: 'dracula' } }, async ($, on) => {
  engine(on)

  expect(await titleAndBody($)).toEqual(drawnIn({ h1: '#ff79c6', text: '#f8f8f2' }))
})
