//! Changes a game on behalf of a language model, so that nothing it does can spoil the work
//! of the author.
//!
//! A change is kept only if the game has no new mistakes and the files were as the model last
//! saw them. Each one can be undone, also after closing the program.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use spector_core::{Problem, Project};

const OBJECT_TEXTS: &str = "objects/OBJECTS.md";
const VOCABULARY: &str = "config/vocabulary.json";
/// How many changes can be undone.
const LONGEST_HISTORY: usize = 100;

/// The text files of a game by name, such as `scenes/start.md`.
type Files = BTreeMap<String, String>;

pub struct Workshop {
    folder: PathBuf,
    /// Where the changes are written down.
    history: PathBuf,
    /// Files, or sections of `OBJECTS.md`, as the model saw them.
    seen: Files,
}

/// The files that a change touched, before and after it. A file that did not exist, or that
/// no longer does, is `None`.
#[derive(Clone, Serialize, Deserialize)]
struct Change {
    summary: String,
    files: BTreeMap<String, (Option<String>, Option<String>)>,
}

#[derive(Default, Serialize, Deserialize)]
struct History {
    /// The folder of the game.
    folder: PathBuf,
    changes: Vec<Change>,
}

impl Workshop {
    pub fn new(folder: &Path, history: PathBuf) -> Self {
        Workshop {
            folder: folder.to_owned(),
            history,
            seen: Files::new(),
        }
    }

    pub fn project(&self) -> Result<Project, String> {
        Project::open(&self.folder).map_err(|problems| list(&problems))
    }

    /// Returns the contents of a file, and remembers that the model saw it.
    pub fn show(&mut self, file: &str) -> Result<String, String> {
        let source = fs::read_to_string(self.folder.join(file));
        let source = source.map_err(|error| format!("{file} cannot be read: {error}"))?;
        self.seen.insert(file.to_owned(), source.clone());
        Ok(source)
    }

    /// The text of a section of `OBJECTS.md`, which the model saw too.
    pub fn show_section(&mut self, title: &str) -> Option<String> {
        let source = fs::read_to_string(self.folder.join(OBJECT_TEXTS)).ok()?;
        let name = section_name(title);
        let text = sections(&source).remove(&name)?;
        self.seen.insert(name, text.clone());
        Some(text)
    }

    /// Runs `edit`, and either keeps all it did or nothing. Returns what to tell the model.
    pub fn change(
        &mut self,
        summary: &str,
        edit: impl FnOnce(&Self) -> Result<String, String>,
    ) -> Result<String, String> {
        let before = read_files(&self.folder).map_err(|error| error.to_string())?;
        let project = self.project()?;
        let result = edit(self);
        let after = read_files(&self.folder).map_err(|error| error.to_string())?;
        let change = Change {
            summary: summary.to_owned(),
            files: differences(&before, &after),
        };
        let kept = result.and_then(|done| {
            self.check_seen(&before, &after)?;
            let now = self.project()?;
            check_mistakes(&project, &now, &change)?;
            if !change.files.is_empty() {
                self.write_down(&change)?;
            }
            Ok((done, now))
        });
        let (done, now) = match kept {
            Ok(kept) => kept,
            Err(reason) => {
                for (file, (before, _)) in &change.files {
                    put(&self.folder, file, before.as_deref())
                        .map_err(|error| format!("{reason}\n{file} was left changed: {error}"))?;
                }
                return Err(format!("Nothing was changed. {reason}"));
            }
        };
        if change.files.is_empty() {
            return Ok("It was already like that.".to_owned());
        }
        let mut report = format!("{done}\n");
        self.report(&before, &after, &mut report);
        let old: BTreeSet<String> = notes(&project).iter().map(ToString::to_string).collect();
        let mut new = notes(&now);
        new.retain(|note| !old.contains(&note.to_string()));
        if !new.is_empty() {
            let _ = write!(report, "\nWorth a look:\n{}", list(&new));
        }
        if !now.errors.is_empty() {
            let errors = list(&now.errors);
            let _ = write!(report, "\nThe game still has these mistakes:\n{errors}");
        }
        Ok(report)
    }

    /// Takes back the last change that is written down.
    pub fn undo(&mut self) -> Result<String, String> {
        let mut history = self.read_history()?;
        let Some(change) = history.changes.pop() else {
            return Err("There is nothing to undo.".to_owned());
        };
        let before = read_files(&self.folder).map_err(|error| error.to_string())?;
        for (file, (_, after)) in &change.files {
            if before.get(file) != after.as_ref() {
                return Err(format!(
                    "Nothing was changed. {file} was edited after the last change ({}), and \
                     undoing it would lose that.",
                    change.summary
                ));
            }
        }
        for (file, (old, _)) in &change.files {
            put(&self.folder, file, old.as_deref())
                .map_err(|error| format!("{file} cannot be restored: {error}"))?;
        }
        self.write_history(&history)?;
        let after = read_files(&self.folder).map_err(|error| error.to_string())?;
        let mut report = format!("Undone: {}\n", change.summary);
        self.report(&before, &after, &mut report);
        Ok(report)
    }

    /// Fails if a change replaced something that is not as the model saw it.
    fn check_seen(&self, before: &Files, after: &Files) -> Result<(), String> {
        let before = pieces(before);
        let after = pieces(after);
        for (name, old) in &before {
            // Changes only add words to the vocabulary.
            if after.get(name) == Some(old) || name == VOCABULARY {
                continue;
            }
            match self.seen.get(name) {
                Some(seen) if seen == old => {}
                Some(_) => {
                    return Err(format!(
                        "{name} changed since you read it. Read it again before editing it."
                    ));
                }
                None => return Err(format!("Read {name} before editing it.")),
            }
        }
        Ok(())
    }

    /// Adds to `report` what changed as it is now, so the model does not have to read it.
    fn report(&mut self, before: &Files, after: &Files, report: &mut String) {
        let (before, after) = (pieces(before), pieces(after));
        for (name, (_, new)) in differences(&before, &after) {
            if let Some(new) = new {
                let _ = write!(report, "\n--- {name}\n{}\n", new.trim_end());
                self.seen.insert(name, new);
            } else {
                let _ = writeln!(report, "\n--- {name} was removed");
                self.seen.remove(&name);
            }
        }
    }

    fn read_history(&self) -> Result<History, String> {
        let unusable = |error: &dyn std::fmt::Display| {
            let file = self.history.display();
            format!("the record of changes in {file} cannot be used: {error}")
        };
        let empty = History {
            folder: self.folder.clone(),
            changes: Vec::new(),
        };
        let source = match fs::read_to_string(&self.history) {
            Ok(source) => source,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(empty),
            Err(error) => return Err(unusable(&error)),
        };
        let history: History = serde_json::from_str(&source).map_err(|error| unusable(&error))?;
        Ok(if history.folder == self.folder {
            history
        } else {
            empty
        })
    }

    fn write_history(&self, history: &History) -> Result<(), String> {
        let write = || -> io::Result<()> {
            if let Some(folder) = self.history.parent() {
                fs::create_dir_all(folder)?;
            }
            write_in_one_step(&self.history, &serde_json::to_string(history)?)
        };
        write().map_err(|error| format!("the change could not be written down to undo it: {error}"))
    }

    fn write_down(&self, change: &Change) -> Result<(), String> {
        let mut history = self.read_history()?;
        history.changes.push(change.clone());
        let extra = history.changes.len().saturating_sub(LONGEST_HISTORY);
        history.changes.drain(..extra);
        self.write_history(&history)
    }
}

/// Where the changes of the game in `folder` are written down.
pub fn history_file(data: &Path, folder: &Path) -> PathBuf {
    // FNV-1a, which gives the same number in every version of the program.
    let hash = folder
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    data.join("spector")
        .join("changes")
        .join(format!("{hash:016x}.json"))
}

/// Warnings and advice about a game.
pub fn notes(project: &Project) -> Vec<Problem> {
    let mut notes = project.warnings.clone();
    notes.extend(project.advice());
    notes
}

pub fn list(problems: &[Problem]) -> String {
    problems.iter().fold(String::new(), |mut list, problem| {
        let _ = writeln!(list, "- {problem}");
        list
    })
}

/// Fails if a change brought mistakes. Those that were there before do not count.
fn check_mistakes(before: &Project, after: &Project, change: &Change) -> Result<(), String> {
    let mut new = after.errors.clone();
    new.retain(|error| !before.errors.contains(error));
    if !before.errors.is_empty() {
        // Solving one mistake lets the engine find others that were already there.
        new.retain(|error| change.files.contains_key(&error.file));
    }
    if new.is_empty() {
        return Ok(());
    }
    Err(format!("The game would have mistakes:\n{}", list(&new)))
}

fn differences(
    before: &Files,
    after: &Files,
) -> BTreeMap<String, (Option<String>, Option<String>)> {
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    names
        .into_iter()
        .map(|name| {
            let change = (before.get(name).cloned(), after.get(name).cloned());
            (name.clone(), change)
        })
        .filter(|(_, (old, new))| old != new)
        .collect()
}

/// The files, with each section of `OBJECTS.md` on its own, since they belong to different
/// objects.
fn pieces(files: &Files) -> Files {
    let mut pieces = files.clone();
    if let Some(source) = pieces.remove(OBJECT_TEXTS) {
        pieces.extend(sections(&source));
    }
    pieces
}

fn section_name(title: &str) -> String {
    format!("{OBJECT_TEXTS} ## {title}")
}

fn sections(source: &str) -> Files {
    let mut sections = Files::new();
    let mut current = None;
    for line in source.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            current = Some(section_name(title.trim()));
            sections.insert(section_name(title.trim()), String::new());
        } else if let Some(text) = current.as_ref().and_then(|name| sections.get_mut(name)) {
            text.push_str(line);
            text.push('\n');
        }
    }
    for text in sections.values_mut() {
        *text = text.trim().to_owned();
    }
    sections
}

fn read_files(folder: &Path) -> io::Result<Files> {
    let mut files = Files::new();
    for inside in ["", "config", "config/languages", "scenes", "objects"] {
        let entries = match fs::read_dir(folder.join(inside)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries {
            let path = entry?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let is_text = matches!(
                path.extension().and_then(|extension| extension.to_str()),
                Some("json" | "md")
            );
            if !is_text || !path.is_file() || (inside.is_empty() && name != "game.json") {
                continue;
            }
            let name = if inside.is_empty() {
                name.into_owned()
            } else {
                format!("{inside}/{name}")
            };
            match fs::read_to_string(&path) {
                Ok(source) => files.insert(name, source),
                // The engine reports it, and no change can touch it.
                Err(error) if error.kind() == ErrorKind::InvalidData => continue,
                Err(error) => return Err(error),
            };
        }
    }
    Ok(files)
}

/// Leaves a file with some contents, or without existing.
fn put(folder: &Path, file: &str, contents: Option<&str>) -> io::Result<()> {
    let path = folder.join(file);
    match contents {
        Some(contents) => write_in_one_step(&path, contents),
        None => match fs::remove_file(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    }
}

fn write_in_one_step(path: &Path, contents: &str) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, contents)?;
    fs::rename(temporary, path)
}
