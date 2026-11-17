//! Editing a roadmap: each edit is a [`Change`] built on the current text (re-read from disk, so
//! changes made in another editor are kept), written at once, and kept for undo / redo.

use crate::roadmap_edit::{Change, apply, invert};
use crate::source::Side;

/// Undo and redo stacks: (what the edit did, the change).
#[derive(Default)]
pub struct Editor {
    pub undo: Vec<(String, Change)>,
    pub redo: Vec<(String, Change)>,
}

/// The side's text as it is now: the file on disk, or the text in memory.
pub fn current_text(side: &Side) -> Result<String, String> {
    match side {
        Side::Git { .. } => Err("a file at a git revision cannot be edited".to_owned()),
        // Read strictly: a lossy read would rewrite every invalid byte of the file.
        Side::File(p) => {
            let bytes =
                std::fs::read(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
            String::from_utf8(bytes).map_err(|_| {
                format!(
                    "{} is not UTF-8 text, so it cannot be edited here",
                    side.label()
                )
            })
        }
        Side::Text { text, .. } => Ok(text.clone()),
    }
}

/// Replaces the side's text: atomically on disk (a temporary file next to it, then a rename), or
/// in memory.
pub fn write(side: &mut Side, text: String) -> Result<(), String> {
    match side {
        Side::Text { text: t, .. } => {
            *t = text;
            Ok(())
        }
        Side::File(link) => {
            // Write through symlinks, so a linked file stays linked.
            let p = &std::fs::canonicalize(&*link).unwrap_or_else(|_| link.clone());
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let tmp = p.with_file_name(format!(".{name}.ernuance-tmp"));
            let err = |e: std::io::Error| format!("cannot write {}: {e}", p.display());
            std::fs::write(&tmp, text).map_err(err)?;
            if let Ok(meta) = std::fs::metadata(p) {
                let _ = std::fs::set_permissions(&tmp, meta.permissions());
            }
            std::fs::rename(&tmp, p).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                err(e)
            })
        }
        Side::Git { .. } => Err("a file at a git revision cannot be edited".to_owned()),
    }
}

/// Applies `c` to the side's current text and writes the result.
fn apply_to(side: &mut Side, c: &Change) -> Result<(), String> {
    let text = current_text(side)?;
    let new = apply(&text, c)?;
    write(side, new)
}

impl Editor {
    /// Builds a change on the current text, writes it and remembers it for undo. Returns a status
    /// line; an edit that changes nothing is not remembered.
    pub fn commit(
        &mut self,
        side: &mut Side,
        label: &str,
        build: impl FnOnce(&str) -> Result<Change, String>,
    ) -> Result<String, String> {
        let text = current_text(side)?;
        let c = build(&text)?;
        if c.is_empty() {
            return Ok("nothing to change".to_owned());
        }
        write(side, apply(&text, &c)?)?;
        self.undo.push((label.to_owned(), c));
        self.redo.clear();
        Ok(label.to_owned())
    }

    /// Undoes the last edit; refused (stacks unchanged) when the file no longer matches.
    pub fn undo(&mut self, side: &mut Side) -> Result<String, String> {
        let Some((label, c)) = self.undo.pop() else {
            return Err("nothing to undo".to_owned());
        };
        match apply_to(side, &invert(&c)) {
            Ok(()) => {
                let status = format!("undone: {label}");
                self.redo.push((label, c));
                Ok(status)
            }
            Err(e) => {
                self.undo.push((label.clone(), c));
                Err(format!("cannot undo {label}: {e}"))
            }
        }
    }

    /// Redoes the last undone edit; refused (stacks unchanged) when the file no longer matches.
    pub fn redo(&mut self, side: &mut Side) -> Result<String, String> {
        let Some((label, c)) = self.redo.pop() else {
            return Err("nothing to redo".to_owned());
        };
        match apply_to(side, &c) {
            Ok(()) => {
                let status = format!("redone: {label}");
                self.undo.push((label, c));
                Ok(status)
            }
            Err(e) => {
                self.redo.push((label.clone(), c));
                Err(format!("cannot redo {label}: {e}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_is_refused_when_the_file_changed_outside() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("r.mmd");
        std::fs::write(&p, "flowchart LR\na\n").unwrap();
        let mut side = Side::File(p.clone());
        let mut ed = Editor::default();
        ed.commit(&mut side, "plan a", |t| {
            crate::roadmap_edit::ticket_change(t, "a", |a| a.plan = Some("no".into()))
        })
        .unwrap();
        std::fs::write(
            &p,
            std::fs::read_to_string(&p)
                .unwrap()
                .replace("plan=no", "plan=x"),
        )
        .unwrap();
        assert!(ed.undo(&mut side).unwrap_err().contains("changed"));
        assert!(
            std::fs::read_to_string(&p).unwrap().contains("plan=x"),
            "file untouched"
        );
        assert_eq!(ed.undo.len(), 1, "undo stack kept");
    }

    #[test]
    fn files_that_are_not_utf8_are_not_edited() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("r.md");
        let bytes = b"Caf\xe9\n```mermaid\nflowchart LR\na\n```\n".to_vec();
        std::fs::write(&p, &bytes).unwrap();
        let mut side = Side::File(p.clone());
        let err = Editor::default()
            .commit(&mut side, "rate", |t| {
                crate::roadmap_edit::ticket_change(t, "a", |a| a.value = Some("high".into()))
            })
            .unwrap_err();
        assert!(err.contains("UTF-8"), "{err}");
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_file_stays_a_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.mmd");
        let link = dir.path().join("link.mmd");
        std::fs::write(&real, "flowchart LR\na\n").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mut side = Side::File(link.clone());
        Editor::default()
            .commit(&mut side, "rate", |t| {
                crate::roadmap_edit::ticket_change(t, "a", |a| a.value = Some("high".into()))
            })
            .unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(
            std::fs::read_to_string(&real)
                .unwrap()
                .contains("value=high")
        );
    }
}
