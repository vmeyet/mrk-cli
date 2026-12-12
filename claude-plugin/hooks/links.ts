/** A reply's text with the Markdown files it names made into `file://` links, and the links a press answers. */
export type Linked = { text: string; hrefs: string[] }

type Candidate = { start: number; end: number; label: string; file: string }

const FENCE = /^(?:[ \t]*(?:>|[-*+]|\d+[.)]))*[ \t]*(`{3,}|~{3,})(.*)$/
const LIST_ITEM = /^ {0,3}(?:[-*+]|\d+[.)])\s/
const INDENTED = /^(?: {4}|\t)/
const REFERENCE_DEFINITION = /^ {0,3}\[[^\]]+\]:/
// Bracketed text (one nesting deep, with its inline or reference target), a URL, an autolink, a code span, or a bare
// `.md` path after a space, a bracket, a quote or an emphasis mark, followed by no word, path or extension.
const TOKEN =
  /\[(?:[^[\]\n]|\[[^[\]\n]*\])*\](?:\(([^)\s]*)[^)\n]*\)|\[[^\]\n]*\])?|(?<![\w+.-])[a-zA-Z][\w+.-]*:\/\/\S+|<[a-zA-Z][\w+.-]*:[^\s>]*>|(`+)([^`\n]+?)\2|(?<![^\s([{"'*_])((?:\.{1,2}\/|\/)?[a-zA-Z0-9.-][\w.-]*(?:\/[\w.-]+)*\.md)(?!\.?[a-zA-Z0-9/-]|\.?_\w)/g
const LINK_TEXT_END = /\]\(|\]\[/
const PATH = /^(?:\.{1,2}\/|\/)?[\w.-]+(?:\/[\w.-]+)*\.md$/
const FILE_LINK = /^file:\/\/\/.+\.md$/
const MAX_PRESSABLE_LINKS = 256
const MAX_PRESSABLE_LINK_LENGTH = 2048

/** Whether the text holds a `mermaid` fenced block, in a quote or a list item too. */
export function hasMermaidFence(text: string): boolean {
  return text.split('\n').some(line => language(FENCE.exec(withoutReturn(line))?.[2]) === 'mermaid')
}

/**
 * Makes each `.md` path the text names, in a code span or bare, into a link to the file, when `isFile` says the file is
 * there; relative paths resolve against `cwd`. Fenced and indented code, bracketed text, URLs and reference definitions
 * are left as written, a `file:` link to a `.md` file already written joining the links a press answers.
 */
export async function linked(text: string, cwd: string, isFile: (path: string) => Promise<boolean>): Promise<Linked> {
  const { candidates, written } = scanned(text, cwd)
  const files = [...new Set(candidates.map(candidate => candidate.file))].slice(0, MAX_PRESSABLE_LINKS)
  const found = new Set((await Promise.all(files.map(async file => ((await isFile(file)) ? file : undefined)))).filter(isDefined))
  const links = [...written.filter(link => pathOf(link) !== undefined), ...candidates.filter(candidate => found.has(candidate.file)).map(candidate => href(candidate.file))]
  const answered = new Set([...new Set(links)].filter(link => link.length <= MAX_PRESSABLE_LINK_LENGTH).slice(0, MAX_PRESSABLE_LINKS))
  const kept = candidates.filter(candidate => answered.has(href(candidate.file)))

  return { text: rewritten(text, kept), hrefs: [...answered] }
}

/** The absolute path a pressed link names, `undefined` when its escapes do not decode or decode to a control character. */
export function pathOf(link: string): string | undefined {
  try {
    const path = decodeURIComponent(new URL(link).pathname)
    return /\p{Cc}/u.test(path) ? undefined : path
  } catch {
    return undefined
  }
}

function scanned(text: string, cwd: string): { candidates: Candidate[]; written: string[] } {
  const candidates: Candidate[] = []
  const written: string[] = []
  let offset = 0
  let previous: 'blank' | 'code' | 'text' = 'blank'
  let isInList = false
  let fence: string | undefined
  for (const line of text.split('\n')) {
    const [, marks, info = ''] = FENCE.exec(withoutReturn(line)) ?? []
    const isFenced = fence !== undefined || marks !== undefined
    const closes = fence !== undefined && marks !== undefined && marks[0] === fence[0] && marks.length >= fence.length && info.trim() === ''
    fence = fence === undefined ? marks : closes ? undefined : fence
    const isBlank = line.trim() === ''
    const isCode: boolean = INDENTED.test(line) && !isInList && (previous === 'blank' || previous === 'code')
    isInList = isBlank || INDENTED.test(line) ? isInList : LIST_ITEM.test(line)
    previous = isBlank ? 'blank' : isCode ? 'code' : 'text'
    if (!isFenced && !isCode && !REFERENCE_DEFINITION.test(line)) {
      const openUntil = linkTextEnd(line)
      for (const match of line.matchAll(TOKEN)) {
        const [whole, link, , code, bare] = match
        const [start, end] = [offset + match.index, offset + match.index + whole.length]
        if (match.index < openUntil) continue
        if (link !== undefined && FILE_LINK.test(link)) written.push(link)
        if (code !== undefined && PATH.test(code)) candidates.push({ start, end, label: whole, file: absolute(code, cwd) })
        if (bare !== undefined) candidates.push({ start, end, label: bare, file: absolute(bare, cwd) })
      }
    }
    offset += line.length + 1
  }

  return { candidates, written }
}

/** Where a link text begun on an earlier line ends on this one (`](` or `][` before any `[`), 0 when none does. */
function linkTextEnd(line: string): number {
  const end = LINK_TEXT_END.exec(line)?.index ?? -1
  const opening = line.indexOf('[')
  return end >= 0 && (opening < 0 || end < opening) ? end : 0
}

function rewritten(text: string, kept: Candidate[]): string {
  let result = ''
  let from = 0
  for (const candidate of kept) {
    result += `${text.slice(from, candidate.start)}[${candidate.label}](${href(candidate.file)})`
    from = candidate.end
  }

  return result + text.slice(from)
}

/** The first word of a fence's info string, lower-cased. */
function language(info: string | undefined): string | undefined {
  return info?.trim().split(/\s/)[0]?.toLowerCase()
}

function withoutReturn(line: string): string {
  return line.replace(/\r$/, '')
}

function absolute(path: string, cwd: string): string {
  const parts = (path.startsWith('/') ? path : `${cwd}/${path}`).split('/')
  const resolved = parts.reduce<string[]>((kept, part) => {
    if (part === '..') return kept.slice(0, -1)
    if (part === '' || part === '.') return kept
    return [...kept, part]
  }, [])

  return `/${resolved.join('/')}`
}

// A link's target ends at its first `)`, so a folder name's parentheses are escaped along with `#`, `?` and spaces.
function href(path: string): string {
  const segments = path.split('/').map(segment => encodeURIComponent(segment).replace(/\(/g, '%28').replace(/\)/g, '%29'))
  return `file://${segments.join('/')}`
}

function isDefined<T>(value: T | undefined): value is T {
  return value !== undefined
}
