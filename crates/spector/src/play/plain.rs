//! Plain text output, for screen readers, pipes and very simple terminals.

use std::io::{BufRead, Write};

use anyhow::Result;
use spector_core::{Output, Session};

use super::paragraphs;

const WIDTH: usize = 78;

pub fn run(mut session: Session, mut input: impl BufRead, mut output: impl Write) -> Result<()> {
    let mut news = session.start();
    loop {
        for item in &news {
            match item {
                Output::Scene { title, text } => {
                    writeln!(output, "\n== {title} ==\n")?;
                    write_text(&mut output, text)?;
                }
                Output::Text(text) => write_text(&mut output, text)?,
                Output::TheEnd => writeln!(output, "{}", session.messages().the_end)?,
            }
        }
        if session.is_over() {
            return Ok(());
        }
        for (index, choice) in session.choices().iter().enumerate() {
            writeln!(output, "  {}. {}", index + 1, choice.label)?;
        }
        write!(output, "\n> ")?;
        output.flush()?;
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            writeln!(output)?;
            return Ok(());
        }
        news = session.input(&line);
    }
}

fn write_text(output: &mut impl Write, text: &str) -> Result<()> {
    for paragraph in paragraphs(text) {
        writeln!(output, "{}\n", textwrap::fill(&paragraph, WIDTH))?;
    }
    Ok(())
}
