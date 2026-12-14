import { expect, test } from 'claude-code/testing'
import type { Engine } from 'claude-code/testing'

import { PANE, engine, reply, span } from './engine'

const MRK_DARK = { h1: '#c594f7', text: '#d4d7e0' }
const DRACULA = { h1: '#ff79c6', text: '#f8f8f2' }

async function colours($: Engine) {
  const ui = await $.ui.mount(reply('Read `specs/02-security.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/specs/02-security.md' } })
  const pane = await $.ui.mount(PANE)
  const drawn = { h1: (await span(pane, 'Security'))?.props['color'], text: (await span(pane, ' input.'))?.props['color'] }
  await pane.unmount()
  await ui.unmount()

  return drawn
}

test('with no theme chosen the pane draws in mrk-dark', async ($, on) => {
  engine(on)

  expect(await colours($)).toEqual(MRK_DARK)
})

test('the theme chosen in the config is the one the pane draws in', { options: { theme: 'dracula' } }, async ($, on) => {
  engine(on)

  expect(await colours($)).toEqual(DRACULA)
})
