import { expect, test } from 'claude-code/testing'

import { PANE, engine, reply, span } from './engine'

test('a renderer that does not compile says so, and the next draw compiles it again', async ($, on) => {
  engine(on)
  let compiles = 0
  on('wasm.compile', (_, e) => {
    compiles += 1
    return { value: { base64: compiles === 1 ? btoa('no module') : e.base64 } }
  })
  const ui = await $.ui.mount(reply('Read `README.md`.'))
  await $.ui.press({ plugin: 'mrk', key: 'reply', link: { href: 'file:///repo/README.md' } })
  const pane = await $.ui.mount(PANE)

  expect((await pane.find({ type: 'Text' }))?.text).toBe('mrk could not start.')
  await pane.redraw({ ...PANE.props, bodyColumns: 50 })
  expect(await span(pane, 'mrk')).toBeDefined()
  expect(compiles).toBe(2)
  await pane.unmount()
  await ui.unmount()
})
