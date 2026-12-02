//! The retelling: the reading, told back as a story.
//!
//! ```text
//! :: well:sluice [act]
//! retell: "The sluice opened, and the Well of the Eye drained away into the pit below."
//!
//! :: retelling [retell]
//! retell: past tense ~ third person ~ by turn
//! ~ one chapter per room, on first visit
//! ~ fold deaths into "Again, and again."
//! --
//! {retold}
//! ```
//!
//! **Lines.** A `retell: "…"` in a passage's header is kept when the passage
//! happens, rendered then (names and pronouns as they are at that moment),
//! with the turn and the room it happened in. The retelling is the
//! Linker's, not the world's: a rewind or a death's fall-back does not take
//! lines away, it marks them undone.
//!
//! **`{retold}`** tells the lines in order, as the `[retell]` passage's
//! `retell:` says:
//!
//! - `by turn`: the lines of one turn make one paragraph.
//! - `one chapter per room, on first visit`: the first line in a room comes
//!   under a heading, the room's name.
//! - `fold deaths into "Again, and again."`: each run of lines a death undid
//!   (a checkpoint caught it) is told as that one line. Without it, and for
//!   what a rewind took back, undone lines are left out.
//!
//! The rest (`past tense`, `third person`, `merge walk`, `skip examine when
//! nothing learned`) describe lines for acts with no `retell:` of their
//! own, which the platform writes; the interpreter keeps them in the IR and
//! tells only the lines the Inker wrote.

use super::{f, Run, R};
use crate::json::Value;

/// One part of the retelling as it is told: a chapter's heading, a
/// paragraph, or the line a death's undone stretch is folded into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub kind: ToldKind,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToldKind {
    /// A room's name, on the first visit, under `chapters per room`.
    Chapter,
    /// What happened, a line or (`by turn`) a turn's lines.
    Paragraph,
    /// `fold deaths into "…"`: what stands for a stretch a death undid.
    Folded,
}

impl ToldKind {
    /// The name the platform sees: `chapter`, `paragraph`, `folded`.
    pub fn as_str(self) -> &'static str {
        match self {
            ToldKind::Chapter => "chapter",
            ToldKind::Paragraph => "paragraph",
            ToldKind::Folded => "folded",
        }
    }
}

/// One line of the retelling.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Retold {
    /// The line as written, to know it again (`~ once`).
    pub key: String,
    pub turn: u32,
    pub room: String,
    pub text: String,
    /// Undone by a death (`Some(true)`, folded) or a rewind (`Some(false)`,
    /// left out).
    pub undone: Option<bool>,
}

impl Run {
    /// `retell: "…"`: a line, kept now. `~ once`: not if it stands
    /// already; one a death or a rewind undid lets it be told again.
    pub(super) fn retell_line(&mut self, text: &Value, once: bool) -> R<()> {
        let key = text.to_string();
        if once
            && self
                .retold
                .iter()
                .any(|l| l.key == key && l.undone.is_none())
        {
            return Ok(());
        }
        let text = self.text_of(text)?;
        let room = super::place_of(&self.location(&self.pov.clone())).to_string();
        self.retold.push(Retold {
            key,
            turn: self.chronon,
            room,
            text,
            undone: None,
        });
        Ok(())
    }

    /// A fall-back or a rewind to a snapshot that had `kept` lines: the
    /// lines after it are undone, by a death or not.
    pub(super) fn undo_retold(&mut self, kept: usize, by_death: bool) {
        for line in self.retold.iter_mut().skip(kept) {
            line.undone.get_or_insert(by_death);
        }
    }

    /// How the story's `[retell]` passage says to tell it.
    fn retelling_setting(&self) -> Value {
        for p in self.story.order.iter() {
            for s in &self.story.passages[p].header {
                if let Some(r) = s.get("retelling") {
                    return r.clone();
                }
            }
        }
        Value::Null
    }

    /// The retelling, as paragraphs: what `{retold}` shows.
    pub fn retelling(&self) -> Vec<String> {
        self.retelling_told().into_iter().map(|t| t.text).collect()
    }

    /// The retelling, each part with its kind, so a page can set a
    /// chapter's heading apart from a paragraph.
    pub fn retelling_told(&self) -> Vec<Told> {
        let setting = self.retelling_setting();
        let by_turn = f(&setting, "by_turn") == &Value::Bool(true);
        let chapters = f(&setting, "chapters") == &Value::Bool(true);
        let fold = f(&setting, "fold").as_str().map(str::to_string);
        let mut out: Vec<Told> = Vec::new();
        let mut rooms: Vec<String> = Vec::new();
        // The paragraph being gathered, and the turn it is of.
        let mut para: Option<(u32, String)> = None;
        let mut folded = false;
        // A fold waiting to know whether its room's chapter begins.
        let mut held: Option<String> = None;
        let flush = |out: &mut Vec<Told>, para: &mut Option<(u32, String)>| {
            if let Some((_, text)) = para.take() {
                out.push(Told {
                    kind: ToldKind::Paragraph,
                    text,
                });
            }
        };
        for line in &self.retold {
            // Left out: taken back by a rewind, or undone by a death with
            // nothing to fold it into.
            let shown = match line.undone {
                None => true,
                Some(true) => fold.is_some(),
                Some(false) => false,
            };
            if !shown {
                continue;
            }
            let new_room = chapters && !line.room.is_empty() && !rooms.contains(&line.room);
            let folded_line = Told {
                kind: ToldKind::Folded,
                text: fold.clone().unwrap_or_default(),
            };
            if line.undone == Some(true) {
                // A fold in a room with no chapter yet waits: if something
                // is told there next, the chapter begins and the fold goes
                // under it; if not, it has no chapter, and runs together
                // with the folds after it.
                if !folded {
                    flush(&mut out, &mut para);
                    folded = true;
                    if new_room {
                        held = Some(line.room.clone());
                    } else {
                        out.push(folded_line);
                    }
                }
                continue;
            }
            if new_room {
                flush(&mut out, &mut para);
                let under = held.as_ref() == Some(&line.room);
                if held.take().is_some() && !under {
                    out.push(folded_line.clone());
                }
                rooms.push(line.room.clone());
                out.push(Told {
                    kind: ToldKind::Chapter,
                    text: heading(&self.label(&line.room)),
                });
                if under {
                    out.push(folded_line);
                }
            } else if held.take().is_some() {
                flush(&mut out, &mut para);
                out.push(folded_line);
            }
            folded = false;
            match para.as_mut() {
                Some((turn, text)) if by_turn && *turn == line.turn => {
                    text.push(' ');
                    text.push_str(&line.text);
                }
                _ => {
                    flush(&mut out, &mut para);
                    para = Some((line.turn, line.text.clone()));
                }
            }
        }
        flush(&mut out, &mut para);
        if held.is_some() {
            out.push(Told {
                kind: ToldKind::Folded,
                text: fold.unwrap_or_default(),
            });
        }
        out
    }
}

/// A room's name as a chapter heading: "The well of the eye".
fn heading(label: &str) -> String {
    let mut chars = label.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
