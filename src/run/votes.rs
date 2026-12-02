//! Votes in a cohort: Links chosen together (`~ consensus`), a `{ballot}`
//! for one of a list, and who sits next to whom.
//!
//! ```text
//! > ~ for guest where: it.alive and it.team == mafia ~ consensus
//! > [[Kill {target}->night:done]] ~ at guest where: it.alive ~ then set victim: target
//!
//! {ballot for: chosen_special, from: specials, voters: all(guest), ties: draw}
//! ```
//!
//! **Consensus.** The Links of a group marked `~ consensus` are a vote among
//! those the group is `for`. Taking one casts a vote for its target, and
//! the voter goes on where it leads; nothing it says to do is done yet.
//! A voter who comes back to the Links (`[[Change your mind->night]]`) may
//! vote again: a vote for a target already chosen stands as it was, and
//! one more than they may cast replaces their earliest. Each Link shows
//! the voters who have chosen its target so far (`State`'s view:
//! `consensus`), and whether the Linker seeing it is one; only those the
//! group is for see the Links at all.
//! When the turn ends, the votes cast count (all of them, or as many as
//! came before a deadline; none, and nothing happens): the target most
//! chosen wins, a tie going to the one chosen first. Then the effects of
//! the first vote placed on the winner are done, by that voter (`me`), with
//! `target` the winner. `x.chosen_by` lists who voted for x, first to last.
//! `~ consensus 2`: each voter chooses two, and `targets` is the two most
//! chosen, most first.
//!
//! **A ballot** asks each voter (`voters:`, everyone seated unless it says)
//! for one of a list. When all have answered, the most chosen is kept in
//! `for:`, and `ballot.done` holds; a tie is drawn by lot (`ties: draw`,
//! and `ballot.drawn`).
//!
//! **Seats.** `relation seat: each guest ~ ring` sits the cohort in a ring,
//! in the order they joined: `spreads 1 from heard to nearest(guest,
//! where: …) ~ along seat` goes round it, to the next seat that fits.

use super::{f, Local, Run, R, V};
use crate::json::Value;

/// One vote in a consensus.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Vote {
    pub voter: String,
    pub target: String,
    /// The Link voted with, whose effects the winner's first vote does.
    pub link: Value,
}

impl Run {
    /// The consensus a Link votes in: its passage and who its group is
    /// for, which every Link of a group shares. `None` for any other Link.
    pub(super) fn consensus_of(link: &Value) -> Option<String> {
        link.get("consensus")?;
        let id = f(link, "id").as_str().unwrap_or("");
        let passage = id.split("->").next().unwrap_or(id);
        Some(format!(
            "{passage}|{}|{}",
            f(link, "for"),
            f(link, "for_where")
        ))
    }

    /// How many each voter chooses: `~ consensus 2`.
    fn choices_each(link: &Value) -> usize {
        f(link, "consensus").as_u64().unwrap_or(1).max(1) as usize
    }

    /// What the Link is taken on: `{target}`.
    fn target_of(link: &Value) -> Option<String> {
        f(f(link, "with"), "target").as_str().map(str::to_string)
    }

    /// Who has chosen this offered Link's target in its consensus so far,
    /// in the order they chose, and whether the pov is one of them. `None`
    /// for a Link that is not a vote.
    pub fn consensus_tally(&self, id: &str) -> Option<(Vec<String>, bool)> {
        let link = self
            .links
            .iter()
            .find(|l| f(l, "id").as_str() == Some(id))?;
        let key = Self::consensus_of(link)?;
        let target = Self::target_of(link);
        let by: Vec<String> = self
            .votes
            .get(&key)
            .map(|votes| {
                votes
                    .iter()
                    .filter(|v| Some(&v.target) == target.as_ref())
                    .map(|v| v.voter.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mine = by.contains(&self.pov);
        Some((by, mine))
    }

    /// Cast the pov's vote: one for a target they have already chosen
    /// stands as it was, and one more than they may cast replaces their
    /// earliest. Whether they have chosen all they may, and go on where the
    /// Link leads.
    pub(super) fn cast_vote(&mut self, link: &Value) -> bool {
        let Some(key) = Self::consensus_of(link) else {
            return true;
        };
        let each = Self::choices_each(link);
        let target = Self::target_of(link).unwrap_or_default();
        let pov = self.pov.clone();
        let votes = self.votes.entry(key).or_default();
        let again = votes.iter().any(|v| v.voter == pov && v.target == target);
        if !again {
            if votes.iter().filter(|v| v.voter == pov).count() >= each {
                if let Some(i) = votes.iter().position(|v| v.voter == pov) {
                    votes.remove(i);
                }
            }
            votes.push(Vote {
                voter: pov.clone(),
                target,
                link: link.clone(),
            });
        }
        votes.iter().filter(|v| v.voter == pov).count() >= each
    }

    /// The turn is ending: every consensus counts the votes cast, and the
    /// winner's first vote is done.
    pub(super) fn settle_votes(&mut self) -> R<()> {
        let all = std::mem::take(&mut self.votes);
        for (_, votes) in all {
            let Some(first) = votes.first() else { continue };
            let n = Self::choices_each(&first.link);
            // Each target, with its voters, in the order first chosen.
            let mut tally: Vec<(String, Vec<String>)> = Vec::new();
            for v in &votes {
                match tally.iter_mut().find(|(t, _)| *t == v.target) {
                    Some((_, by)) => by.push(v.voter.clone()),
                    None => tally.push((v.target.clone(), vec![v.voter.clone()])),
                }
            }
            for (target, by) in &tally {
                let by = V::List(by.iter().cloned().map(V::Id).collect());
                self.vals.insert(format!("{target}.chosen_by"), by);
            }
            // Most chosen first; a stable sort keeps the first chosen first.
            let mut ranked = tally.clone();
            ranked.sort_by_key(|(_, by)| std::cmp::Reverse(by.len()));
            let winners: Vec<String> = ranked.iter().take(n).map(|(t, _)| t.clone()).collect();
            let winner = winners[0].clone();
            let deed = votes
                .iter()
                .find(|v| v.target == winner)
                .cloned()
                .expect("the winner was voted for");
            let saved_pov = std::mem::replace(&mut self.pov, deed.voter.clone());
            let saved = self.locals.get("targets").cloned();
            self.locals.insert(
                "targets".into(),
                Local::Value(V::List(winners.iter().cloned().map(V::Id).collect())),
            );
            let effects = f(&deed.link, "effects").as_arr().unwrap_or(&[]).to_vec();
            let done = self.with_link(&deed.link, |run| {
                for e in &effects {
                    run.apply(e, &[])?;
                }
                Ok(())
            });
            self.restore_local("targets", saved);
            self.pov = saved_pov;
            done?;
        }
        Ok(())
    }

    /// `cohort.all.chose`: everyone seated has done something this turn.
    pub(super) fn all_chose(&self) -> bool {
        let seated = if self.order.is_empty() {
            vec![self.pov.clone()]
        } else {
            self.order.clone()
        };
        seated.iter().all(|s| self.chose.contains(s))
    }

    /// `it.voted_with(cult)`: x's vote at the last jury was the same as
    /// someone else's of that team (or that person's).
    pub(super) fn voted_with(&mut self, who: &str, side: &V) -> R<bool> {
        let Some(mine) = self.vals.get(&format!("{who}.voted_for")).cloned() else {
            return Ok(false);
        };
        let side = side.name().unwrap_or("").to_string();
        for other in self.order.clone() {
            if other == who {
                continue;
            }
            let theirs = self.vals.get(&format!("{other}.voted_for"));
            let same_side = other == side
                || self
                    .vals
                    .get(&format!("{other}.team"))
                    .and_then(V::name)
                    .is_some_and(|t| t == side);
            if same_side && theirs == Some(&mine) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `~ along seat`: is `relation` a ring the cohort sits in?
    pub(super) fn is_ring(&self, relation: &str) -> bool {
        self.story.kind(relation) == Some("relation") && self.story.has_tag(relation, "ring")
    }

    /// Steps round the ring from one seat to another, in the order they
    /// joined. `None` for anyone not seated.
    pub(super) fn seats_from(&self, from: &str, to: &str) -> Option<usize> {
        let n = self.order.len();
        let a = self.order.iter().position(|s| s == from)?;
        let b = self.order.iter().position(|s| s == to)?;
        Some((b + n - a) % n)
    }
}
