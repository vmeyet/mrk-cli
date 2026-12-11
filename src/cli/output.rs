use std::io::{self, BufWriter, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use mrk::document::{Deadline, Document, MIN_CHOSEN_WIDTH, Settings};
use mrk::terminal::pager::{self, Rendered, Session};
use mrk::terminal::{self, Align, Capabilities};
use mrk::theme::Theme;
use signal_hook::consts::{SIGINT, SIGQUIT};

use super::UsageError;
use super::signals::{Held, Interrupted};
use crate::config::DEFAULT_WIDTH;

const SIDE_MARGINS: usize = 4;
/// How long one render may lay out diagrams and highlight code, the diagrams left showing as source and the code left
/// plain: the budgets keep a document they let through under it on this machine, a slower one may reach it
/// (`specs/02-security.md` rule 4).
const RENDER_TIME: Duration = Duration::from_secs(10);

/// Where the rendered document goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Print,
    Pager,
    /// The `MRK_PAGER` command, split into its words.
    Command(Vec<String>),
}

/// The built-in pager, or the `MRK_PAGER` command when set, but only when asked for and stdout is a terminal.
/// The command is split like a shell would split words and run without one, so nothing in it expands.
pub fn choose(wants_pager: bool, is_terminal: bool, command: Option<&str>) -> Result<Output> {
    if !wants_pager || !is_terminal {
        return Ok(Output::Print);
    }
    let words = command
        .map(shell_words::split)
        .transpose()
        .with_context(|| UsageError("MRK_PAGER does not split into words".to_owned()))?
        .unwrap_or_default();
    Ok(if words.is_empty() { Output::Pager } else { Output::Command(words) })
}

fn default_width(columns: u16) -> usize {
    usize::from(columns).saturating_sub(SIDE_MARGINS).min(DEFAULT_WIDTH)
}

pub fn width(requested: Option<usize>, columns: u16) -> usize {
    requested.unwrap_or_else(|| default_width(columns)).max(MIN_CHOSEN_WIDTH)
}

/// Everything that decides the layout except the window width, so the pager can lay the document out again on resize.
pub struct Layout {
    pub source: String,
    pub requested_width: Option<usize>,
    pub align: Align,
    pub theme: Theme,
    /// Level-1 headings are wanted two rows tall, where the terminal can draw them so.
    pub jumbo_title: bool,
    pub capabilities: Capabilities,
}

impl Layout {
    pub fn render(&self, columns: u16) -> Rendered {
        let mut capabilities = self.capabilities;
        capabilities.columns = columns;
        let mut settings = Settings::default();
        settings.width = width(self.requested_width, columns);
        settings.theme = self.theme;
        settings.cell = capabilities.graphics.map(|graphics| graphics.cell);
        settings.hyperlinks = capabilities.hyperlinks;
        settings.jumbo_title = if self.jumbo_title { terminal::jumbo_title(&capabilities) } else { None };
        settings.deadline = Some(Deadline::At(Instant::now() + RENDER_TIME));

        let margin = terminal::margin(self.align, &capabilities, settings.width);
        Rendered { document: mrk::markdown::render(&self.source, &settings), margin }
    }
}

fn write_all(out: &mut impl Write, document: &Document, capabilities: &Capabilities, margin: usize) -> io::Result<()> {
    terminal::write(document, capabilities, margin, out).and_then(|()| out.flush())
}

pub fn ignore_broken_pipe(written: io::Result<()>) -> io::Result<()> {
    match written {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

pub fn print(document: &Document, capabilities: &Capabilities, margin: usize) -> Result<()> {
    let written = write_all(&mut BufWriter::new(io::stdout().lock()), document, capabilities, margin);
    ignore_broken_pipe(written).context("writing to stdout")
}

/// Ctrl-C and Ctrl-\\ belong to the pager while it runs, as with git: ending mrk would leave it reading a terminal
/// the shell takes back. A pager they end ends mrk as quietly.
fn pipe(words: &[String], layout: &Layout) -> Result<()> {
    let Some((program, arguments)) = words.split_first() else { bail!("MRK_PAGER is empty") };
    let Rendered { document, margin } = layout.render(layout.capabilities.columns);
    let _held = Held::hold(&[SIGINT, SIGQUIT]).context("holding Ctrl-C for MRK_PAGER")?;
    let mut child =
        Command::new(program).args(arguments).stdin(Stdio::piped()).spawn().with_context(|| format!("starting MRK_PAGER {program}"))?;
    let written = child.stdin.take().map_or(Ok(()), |mut stdin| write_all(&mut stdin, &document, &layout.capabilities, margin));
    let status = child.wait().with_context(|| format!("waiting for MRK_PAGER {program}"))?;
    if let Some(signal) = status.signal().filter(|signal| [SIGINT, SIGQUIT].contains(signal)) {
        return Err(Interrupted(signal).into());
    }
    ignore_broken_pipe(written).context("writing to MRK_PAGER")?;
    if !status.success() {
        bail!("MRK_PAGER {program} failed: {status}");
    }
    Ok(())
}

pub fn show(output: &Output, layout: &Layout, name: &str) -> Result<()> {
    match output {
        Output::Print => {
            let Rendered { document, margin } = layout.render(layout.capabilities.columns);
            print(&document, &layout.capabilities, margin)
        }
        Output::Pager => {
            let session = Session { name, palette: &layout.theme.palette, capabilities: &layout.capabilities };
            pager::run(&session, |columns| layout.render(columns)).context("running the pager")
        }
        Output::Command(words) => pipe(words, layout),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn the_default_width_leaves_margins_and_caps_at_100() {
        assert_eq!(width(None, 80), 76);
        assert_eq!(width(None, 200), 100);
        assert_eq!(width(None, 10), MIN_CHOSEN_WIDTH);
        assert_eq!(width(Some(120), 80), 120);
    }

    fn words(list: &[&str]) -> Output {
        Output::Command(list.iter().map(|&word| word.to_owned()).collect())
    }

    #[test]
    fn the_pager_only_opens_when_asked_and_on_a_terminal() {
        assert_eq!(choose(false, true, None).unwrap(), Output::Print);
        assert_eq!(choose(true, false, Some("less -R")).unwrap(), Output::Print);
        assert_eq!(choose(true, true, None).unwrap(), Output::Pager);
        assert_eq!(choose(true, true, Some("  ")).unwrap(), Output::Pager);
    }

    #[test]
    fn mrk_pager_is_split_into_words_without_a_shell() {
        assert_eq!(choose(true, true, Some("less -R")).unwrap(), words(&["less", "-R"]));
        assert_eq!(choose(true, true, Some("'my pager' --title \"a b\" x\\ y")).unwrap(), words(&["my pager", "--title", "a b", "x y"]));
        assert_eq!(
            choose(true, true, Some("less $HOME; rm -rf ~ | cat")).unwrap(),
            words(&["less", "$HOME;", "rm", "-rf", "~", "|", "cat"])
        );
    }

    #[test]
    fn an_unbalanced_quote_is_refused() {
        assert!(choose(true, true, Some("less 'oops")).unwrap_err().is::<UsageError>());
    }
}
