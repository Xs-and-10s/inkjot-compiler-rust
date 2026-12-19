//! Talk among a cohort: who may talk, to whom, and when.
//!
//! ```text
//! talk table: "the table" ~ open when phase == day ~ spoken by all(guest, where: it.alive) ~ heard by cohort
//! talk syndicate: "the syndicate" ~ open when phase == night ~ spoken by all(guest, where: it.alive and it.team == mafia) ~ heard by all(guest, where: it.team == mafia)
//! ```
//!
//! A channel says only who may read and write it, and when: the messages
//! are the platform's, outside the run. `heard by` is a list of characters,
//! or `cohort` for everyone seated (the default); `spoken by` the same, and
//! `heard by` unless it says otherwise; `open when` is a condition (always,
//! unless it says). A character who `~ sees all` hears every channel. What a
//! seat's words appear under is the face it shows: its name as the others
//! know it, so a Doppelgänger speaks as whom it wears.

use super::value::V;
use super::{Run, R};
use crate::json::Value;

/// One channel, as the Linker being served has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Talk {
    /// The channel: `table`.
    pub id: String,
    /// Its name: "the table".
    pub label: String,
    /// It may be spoken in now (`open when`).
    pub open: bool,
    /// The Linker being served is among those who may speak in it.
    pub speaks: bool,
    /// The name their words appear under: the face they show.
    pub as_name: String,
}

impl Run {
    /// Every channel the pov hears, in source order.
    pub fn talk_all(&mut self) -> R<Vec<Talk>> {
        let ids = self.story.talk_channels().to_vec();
        let mut out = Vec::new();
        for id in ids {
            if let Some(t) = self.talk(&id)? {
                out.push(t);
            }
        }
        Ok(out)
    }

    /// The channel `id` as the pov has it, or `None` if they do not hear
    /// it.
    pub fn talk(&mut self, id: &str) -> R<Option<Talk>> {
        let story = self.story.clone();
        let heard_by = story.field(id, "heard_by").clone();
        let me = self.pov.clone();
        let sees_all = story.field(&me, "sees_all") == &Value::Bool(true);
        if !sees_all && !self.among(&heard_by, &me)? {
            return Ok(None);
        }
        let spoken_by = match story.field(id, "spoken_by") {
            Value::Null => heard_by,
            v => v.clone(),
        };
        let open = match story.field(id, "open_when") {
            Value::Null => true,
            when => self.eval(when)?.truthy(),
        };
        Ok(Some(Talk {
            id: id.to_string(),
            label: story.field(id, "label").as_str().unwrap_or(id).to_string(),
            open,
            speaks: self.among(&spoken_by, &me)?,
            as_name: self.label(&me),
        }))
    }

    /// Is `who` among the characters this names: `cohort` (or nothing
    /// said) is everyone seated; anything else is worked out, a list or one.
    fn among(&mut self, who_: &Value, who: &str) -> R<bool> {
        if matches!(who_, Value::Null) || who_.as_str() == Some("cohort") {
            return Ok(true);
        }
        Ok(match self.eval(who_)? {
            V::List(items) => items.iter().any(|v| v.name() == Some(who)),
            v => v.name() == Some(who),
        })
    }
}
