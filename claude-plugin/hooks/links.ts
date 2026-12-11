/** A reply's text with the Markdown files it names made into `file://` links, and the links a press answers. */
export type Linked = { text: string; hrefs: string[] }

type Candidate = { start: number; end: number; label: string; file: string }

// A fence opens on a line of its own, in a quote or a list item too; only a bare fence of its kind closes it.
const FENCE = /^(?:\s*(?:>|[-*+]|\d+[.)])\s*)*(`{3,}|~{3,})(.*)$/
// A link, a URL, an autolink, a code span, or a bare path ending in `.md` that no word or path runs into.
const TOKEN =
  /\[[^\]\n]*\]\(([^)\s]*)[^)\n]*\)|[a-zA-Z][\w+.-]*:\/\/\S+|<[a-zA-Z][\w+.-]*:[^\s>]*>|(`+)([^`\n]+?)\2|(?<![^\s([{"'*_])((?:\.{1,2}\/|\/)?[\w.-]+(?:\/[\w.-]+)*\.md)(?!\.?[\w/-])/g
const PATH = /^(?:\.{1,2}\/|\/)?[\w.-]+(?:\/[\w.-]+)*\.md$/
const FILE_LINK = /^file:\/\/\/.+\.md$/
// What `pressableLinks` holds at most.
const MAX_HREFS = 256
const MAX_HREF_LENGTH = 2048

/**
 * Makes each `.md` path the text names, in a code span or bare, into a link to the file, when `isFile` says the file is
 * there; relative paths resolve against `cwd`. Fenced blocks, links and URLs are left as written, a `file:` link to a
 * `.md` file already there joining the links a press answers.
 */
export async function linked(text: string, cwd: string, isFile: (path: string) => Promise<boolean>): Promise<Linked> {
  const { candidates, written } = scanned(text, cwd)
  const files = [...new Set(candidates.map(candidate => candidate.file))]
  const found = new Set((await Promise.all(files.map(async file => ((await isFile(file)) ? file : undefined)))).filter(isDefined))
  const answered = new Set<string>()
  written.forEach(link => answers(answered, link))
  const kept = candidates.filter(candidate => found.has(candidate.file) && answers(answered, href(candidate.file)))

  return { text: rewritten(text, kept), hrefs: [...answered] }
}

/** The absolute path a pressed link names. */
export function pathOf(link: string): string {
  return decodeURIComponent(new URL(link).pathname)
}

/** Whether a press can answer `link`, which joins the answered ones while there is room. */
function answers(answered: Set<string>, link: string): boolean {
  if (!answered.has(link) && answered.size < MAX_HREFS && link.length <= MAX_HREF_LENGTH) answered.add(link)
  return answered.has(link)
}

function scanned(text: string, cwd: string): { candidates: Candidate[]; written: string[] } {
  const candidates: Candidate[] = []
  const written: string[] = []
  let offset = 0
  let fence: string | undefined
  for (const line of text.split('\n')) {
    const [, marks, info = ''] = FENCE.exec(line) ?? []
    if (fence !== undefined) {
      const closes = marks !== undefined && marks[0] === fence[0] && marks.length >= fence.length && info.trim() === ''
      fence = closes ? undefined : fence
    } else if (marks !== undefined) {
      fence = marks
    } else {
      for (const match of line.matchAll(TOKEN)) {
        const [whole, link, , code, bare] = match
        const [start, end] = [offset + match.index, offset + match.index + whole.length]
        if (link !== undefined && FILE_LINK.test(link)) written.push(link)
        if (code !== undefined && PATH.test(code)) candidates.push({ start, end, label: whole, file: absolute(code, cwd) })
        if (bare !== undefined) candidates.push({ start, end, label: bare, file: absolute(bare, cwd) })
      }
    }
    offset += line.length + 1
  }

  return { candidates, written }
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
