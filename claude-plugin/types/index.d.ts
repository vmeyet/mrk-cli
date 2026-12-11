/** The Markdown file the pane shows: its absolute path, and its name for the pane's title. */
export type Opened = { path: string; name: string }

declare module 'claude-code' {
  interface PluginState {
    mrk: { opened: Shaped<Opened | null> }
  }
}
