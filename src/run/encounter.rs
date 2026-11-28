//! Encounters: an opponent's threats, round by round, and the counters
//! that answer them.
//!
//! ```text
//! pattern rhyme: flame, frost, blink, sunfall ~ repeat ~ one per round
//! ~ recall first when hask.saw_heart and holder != nobody
//! ~ falter instead of sunfall when holder != nobody
//!
//! threat flame: fire ~ at roland ~ answered by prevent, block, cover, absorb
//! ~ then wound target 1
//!
//! :: sanctum [encounter]
//! encounter hask ~ round by round ~ acts last ~ until hask.wards == 0
//! ```
//!
//! **Rounds are turns.** Entering an `[encounter]` passage begins the
//! encounter. The Linkers act as the story lets them, and when the turn
//! ends (by `~ pass ~ ends turn`, `turn ends when …`, or each action under
//! `clock: … ~ each action`), the opponent acts: its pattern's next threat
//! comes, the counters set up this round answer it, and the pov is shown
//! the encounter's `[resolve]` passage, where `threat.name`,
//! `threat.target` and `threat.outcome` say what came of it. Links to the
//! `[round]` passage and back into the encounter are not actions: reading
//! the next round costs no turn.
//!
//! **The pattern** gives one threat a round, in order (`~ repeat` starts it
//! again). `x first when …` comes before the next step, while it holds,
//! without using it up; `x instead of y when …` takes y's place. The
//! opponent's pattern is one declared in its own passage, or one whose
//! passage is named for it (`:: hask_duel`), or else the story's only one.
//!
//! **A threat** is `at` someone (a list, for `pov.all`), and `answered by`
//! the counters that can stop it. In this order:
//!
//! 1. It `fails when …`: outcome `fail`, and its `on fail:` effects.
//! 2. `prevent hask` this round: outcome `prevent`.
//! 3. `absorb with lumen` this round: the item takes it, outcome `absorb`,
//!    and `on absorb with lumen` fires.
//! 4. For each target: someone did `block for` them: if the blocker holds
//!    an item that `~ deflects` the threat's tag, `deflect`; one that
//!    `~ absorbs any`, `absorb`; otherwise the blocker takes it, `block`.
//!    Else the target is `cover`ed: the cover is used up, `cover`. Else it
//!    lands: `hit`, and the threat's `then` effects run with `target`.
//!
//! The outcome reported is `hit` if it landed on anyone, otherwise the
//! first target's. `skip hask this round` skips the opponent's turn
//! (outcome `skip`). Inside a threat's effects `actor` is the opponent, so
//! `take heart` is the opponent taking it.
//!
//! Counters last the round, except `cover`, which lasts until a threat
//! uses it (or `~ for N turns`). `pin hask` sets `hask.pinned` for the
//! round. `end encounter` ends it; so does leaving its passages.

use std::collections::{BTreeMap, BTreeSet};

use super::{f, strs, Event, Local, Run, R, V};
use crate::json::Value;

/// The encounter under way.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Encounter {
    pub opponent: String,
    /// Every opponent named, in order: `encounter orrel, sentry_a,
    /// sentry_b`. One fights only while it stands here.
    pub opponents: Vec<String>,
    /// The threats of opponents after the first, fixed as the round began.
    pub others: BTreeMap<String, Option<String>>,
    /// The pattern each opponent was following, for `on pattern … begins`.
    pub phase: BTreeMap<String, String>,
    /// `~ one command each`: who has given theirs this round.
    pub commanded: BTreeSet<String>,
    /// `end round`: the round goes on, whoever is still to command.
    pub round_ended: bool,
    /// `~ cooldown 3 rounds`: `(who, act or threat)` → the last round it waits.
    pub cooling: BTreeMap<(String, String), u32>,
    /// The `[encounter]` passage. Its family is the encounter's: its
    /// sub-Nibs (`sanctum:round`), or its siblings (`warden:round` beside
    /// `warden:fight`).
    pub passage: String,
    /// The place the pov was in when it began: where they stand throughout,
    /// and where `->here` returns them once it is over.
    pub from: String,
    /// `until …` held, or `end encounter`: the round passages may still be
    /// read, and the next Link back to `here` leaves.
    pub over: bool,
    /// What the Linkers have set up this round.
    pub prevented: BTreeSet<String>,
    pub skipped: BTreeSet<String>,
    /// Who blocks for whom: `protected → blocker`.
    pub blocks: BTreeMap<String, String>,
    pub absorbing: Option<String>,
    /// The last threat, for the `[resolve]` passage: name, target, outcome.
    pub threat: Option<(String, String, String)>,
    /// What answered it, when it was `answered`: `distinction`.
    pub answered_with: Option<String>,
    /// What kind of exchange it is now: `fight`, then `seduction` once a
    /// move `~ as seduction` is made.
    pub kind: Vec<String>,
    /// The round under way: 1 for the first.
    pub round: u32,
    /// The threat coming this round, fixed as the round begins, so the one
    /// announced is the one that comes.
    pub next: Option<String>,
    /// Whether `next` has been fixed for this round.
    pub fixed: bool,
    /// Who did the threat in this round's slot, if not the opponent:
    /// `unleash carols_question ~ by carol ~ instead of ben`.
    pub next_by: Option<String>,
    /// `answer ben`: the tags of the act that answered, this round.
    pub answers: BTreeMap<String, Vec<String>>,
    /// Threats let loose this round beside the opponent's: name and actor.
    pub unleashed: Vec<(String, Option<String>)>,
    /// A round has been resolved, and its `[resolve]` passage not yet shown.
    pub resolved: bool,
    /// What the threat's effects said (a death handler's lines), shown after
    /// the `[resolve]` passage tells what happened.
    pub after: Vec<super::prose::Para>,
}

impl Run {
    /// Entering an `[encounter]` passage begins it.
    pub(super) fn begin_encounter(&mut self, passage: &str) -> R<()> {
        let setting = self.story.passages.get(passage).and_then(|p| {
            p.header
                .iter()
                .find(|s| s.get("encounter").is_some())
                .cloned()
        });
        if let Some(s) = setting {
            let opponent = f(&s, "encounter").as_str().unwrap_or("").to_string();
            // Where the pov stands; or, when they stand nowhere yet (a test
            // that starts in the fight), where the opponent is.
            // An encounter passage that is a place is where it happens (Ex
            // 2's sanctum, Ex 11's lift).
            let own = super::place_of(passage).to_string();
            let mine = super::place_of(&self.location(&self.pov.clone())).to_string();
            let from = if self.story.kind(&own) == Some("place") {
                own
            } else if self.story.kind(&mine) == Some("place") {
                mine
            } else {
                self.location(&opponent)
            };
            let mut opponents = strs(f(&s, "opponents"));
            if opponents.is_empty() {
                opponents.push(opponent.clone());
            }
            self.encounter = Some(Encounter {
                opponent: opponent.clone(),
                opponents: opponents.clone(),
                passage: passage.to_string(),
                from,
                kind: strs(f(&s, "as")),
                ..Encounter::default()
            });
            for opp in &opponents {
                self.opponent_stats(opp);
            }
            // The first round's threat is fixed when it is first asked for,
            // so whatever sets the scene (a test's `given:`) comes first.
            self.begin_round_with(false)?;
        }
        Ok(())
    }

    /// A round begins: its count, the threat it will bring, and `on round
    /// begins`.
    pub(super) fn begin_round(&mut self) -> R<()> {
        self.begin_round_with(true)
    }

    fn begin_round_with(&mut self, fix: bool) -> R<()> {
        let Some(opp) = self.encounter.as_ref().map(|e| e.opponent.clone()) else {
            return Ok(());
        };
        let next = if fix {
            self.pattern_choose(&opp, false)?
        } else {
            None
        };
        let rest: Vec<String> = self
            .encounter
            .as_ref()
            .map(|e| e.opponents.iter().filter(|o| **o != opp).cloned().collect())
            .unwrap_or_default();
        let mut others = BTreeMap::new();
        for o in &rest {
            others.insert(o.clone(), self.pattern_choose(o, false)?);
        }
        if let Some(e) = self.encounter.as_mut() {
            e.round += 1;
            e.next = next;
            e.fixed = fix;
            e.next_by = None;
            e.others = others;
            e.commanded.clear();
            e.round_ended = false;
        }
        // `on pattern unbound begins`: an opponent has changed phase.
        let all: Vec<String> = self
            .encounter
            .as_ref()
            .map(|e| e.opponents.clone())
            .unwrap_or_default();
        for o in all {
            let now = self
                .pattern_of(&o)
                .and_then(|p| f(&p, "pattern").as_str().map(str::to_string))
                .unwrap_or_default();
            let before = self
                .encounter
                .as_mut()
                .and_then(|e| e.phase.insert(o.clone(), now.clone()));
            if before.is_some_and(|b| b != now) && !now.is_empty() {
                let what = format!("pattern.{now}");
                self.fire(Event {
                    on: "begins",
                    what: &what,
                    actor: &o,
                    before: false,
                })?;
            }
        }
        let pov = self.pov.clone();
        self.fire(Event {
            on: "begins",
            what: "round",
            actor: &pov,
            before: false,
        })?;
        Ok(())
    }

    /// `encounter.round`, `encounter.over`, `encounter.as`.
    pub(super) fn encounter_member(&self, m: &str) -> V {
        let Some(e) = self.encounter.as_ref() else {
            return match m {
                "over" => V::Bool(true),
                _ => V::Null,
            };
        };
        match m {
            "round" => V::Num(f64::from(e.round)),
            "over" => V::Bool(e.over),
            "as" => e.kind.first().map_or(V::Null, |k| V::Id(k.clone())),
            "opponent" => V::Id(e.opponent.clone()),
            _ => V::Null,
        }
    }

    /// A move made in the encounter with a kind of its own, `~ as
    /// seduction`: that is what the exchange is now.
    pub(super) fn move_as(&mut self, act: &str) {
        let kind = strs(self.story.field(act, "as"));
        if kind.is_empty() {
            return;
        }
        if let Some(e) = self.encounter.as_mut() {
            e.kind = kind;
        }
    }

    /// `answer ben`: the act being done answers Ben's threat this round, if
    /// one of its tags is among the threat's `answered by`.
    pub(super) fn answer_threat(&mut self, opp: &str, act: Option<&str>) {
        let tags = act
            .map(|a| strs(self.story.field(a, "tags")))
            .unwrap_or_default();
        if let Some(e) = self.encounter.as_mut() {
            e.answers.insert(opp.to_string(), tags);
        }
    }

    /// `unleash klaxon`, `unleash carols_question ~ by carol ~ instead of
    /// ben`: a threat let loose now. In an encounter it joins the round, or
    /// takes the opponent's place; outside one, it lands at once, on
    /// whatever counters are already up.
    pub(super) fn unleash(
        &mut self,
        threat: &str,
        by: Option<String>,
        instead: Option<String>,
    ) -> R<()> {
        if self.story.kind(threat) != Some("threat") {
            return Err(format!("`unleash {threat}`: `{threat}` is not a threat"));
        }
        let Some(e) = self.encounter.as_mut().filter(|e| !e.over) else {
            let e = Encounter::default();
            let actor = by.unwrap_or_default();
            self.threaten(&actor, threat, &e)?;
            return Ok(());
        };
        match instead {
            Some(opp) if opp == e.opponent => {
                e.next = Some(threat.to_string());
                e.fixed = true;
                e.next_by = by;
            }
            _ => e.unleashed.push((threat.to_string(), by)),
        }
        Ok(())
    }

    /// `stat wards: 3`, `stat wards: 2 when heart.cracked` in the
    /// opponent's passage: its values as the encounter begins, the last
    /// that holds winning.
    fn opponent_stats(&mut self, opp: &str) {
        let story = std::sync::Arc::clone(&self.story);
        for name in &story.order {
            if name != opp && !name.strip_prefix(opp).is_some_and(|r| r.starts_with('_')) {
                continue;
            }
            for s in &story.passages[name].header {
                if f(s, "declare").as_str() != Some("stat") {
                    continue;
                }
                let when = f(s, "when");
                if *when != Value::Null && !self.eval(when).is_ok_and(|v| v.truthy()) {
                    continue;
                }
                let v = match self.constant(f(s, "range")) {
                    V::Range { lo, .. } => V::Num(lo.unwrap_or(0.0)),
                    v => v,
                };
                let id = f(s, "id").as_str().unwrap_or("");
                if let Some(n) = v.num() {
                    self.full.insert(format!("{opp}.{id}"), n);
                }
                self.vals.insert(format!("{opp}.{id}"), v);
            }
        }
    }

    /// The prefix the encounter's passages share: `sanctum:`, `warden:`.
    fn family(e: &Encounter) -> String {
        match e.passage.rsplit_once(':') {
            Some((parent, _)) => format!("{parent}:"),
            None => format!("{}:", e.passage),
        }
    }

    /// Is this passage one of the encounter's?
    pub(super) fn in_encounter(&self, passage: &str) -> bool {
        self.encounter
            .as_ref()
            .is_some_and(|e| passage == e.passage || passage.starts_with(&Self::family(e)))
    }

    /// Where the pov stands while in the encounter's passages: the place it
    /// began in, when those passages are not a place themselves.
    pub(super) fn encounter_place(&self, passage: &str) -> Option<String> {
        let e = self.encounter.as_ref()?;
        let own = self.story.kind(super::place_of(passage)) == Some("place");
        (!own && self.in_encounter(passage) && !e.from.is_empty()).then(|| e.from.clone())
    }

    /// `->here` from an encounter that is over: back to the place.
    pub(super) fn leave_encounter(&mut self) -> Option<String> {
        let e = self.encounter.as_ref()?;
        (e.over && self.in_encounter(self.here())).then(|| e.from.clone())
    }

    /// A Link that only moves between the encounter's passages to read the
    /// next round is not an action: to the `[round]` or `[encounter]`.
    pub(super) fn reads_round(&self, link: &Value) -> bool {
        let target = f(link, "target").as_str().unwrap_or("");
        self.in_encounter(target)
            && self
                .story
                .passages
                .get(target)
                .is_some_and(|p| p.tags.iter().any(|t| t == "round" || t == "encounter"))
    }

    /// The encounter's `[resolve]` passage.
    fn resolve_passage(&self) -> Option<String> {
        let e = self.encounter.as_ref()?;
        let prefix = Self::family(e);
        self.story
            .order
            .iter()
            .find(|n| {
                n.starts_with(&prefix)
                    && self.story.passages[*n].tags.iter().any(|t| t == "resolve")
            })
            .cloned()
    }

    /// After an action: a round resolved shows its `[resolve]` passage,
    /// unless the action already led there.
    pub(super) fn show_resolve(&mut self) -> R<bool> {
        let pending = self.encounter.as_ref().is_some_and(|e| e.resolved);
        if !pending {
            return Ok(false);
        }
        let after = match self.encounter.as_mut() {
            Some(e) => {
                e.resolved = false;
                std::mem::take(&mut e.after)
            }
            None => Vec::new(),
        };
        let entered = match self.resolve_passage() {
            Some(p) if p != self.here() => {
                self.enter(&p, BTreeMap::new())?;
                true
            }
            _ => false,
        };
        self.output.extend(after);
        Ok(entered)
    }

    /// The end of a round: the opponent's threat.
    pub(super) fn resolve_round(&mut self) -> R<()> {
        let Some(e) = self.encounter.clone() else {
            return Ok(());
        };
        let opp = e.opponent.clone();
        let said = self.output.len();
        // Threats let loose beside the opponent's come first; then the
        // other opponents, in the order named, each while it stands here.
        for (name, by) in &e.unleashed {
            self.threaten(by.as_deref().unwrap_or(""), name, &e)?;
        }
        let mut last = None;
        for (o, next) in e.others.clone() {
            if !self.fighting(&o) || e.skipped.contains(&o) {
                continue;
            }
            if let Some(name) = next {
                self.pattern_used(&o, &name)?;
                last = Some(self.threaten(&o, &name, &e)?);
            }
        }
        // The threat in the opponent's slot: its own, fixed as the round
        // began, or one let loose `instead of` it.
        let result = if e.skipped.contains(&opp) || (!self.fighting(&opp) && e.next_by.is_none()) {
            last.unwrap_or((String::new(), String::new(), "skip".to_string()))
        } else {
            let next = self.round_threat()?;
            let e = self.encounter.clone().unwrap_or_default();
            match next {
                Some(name) => {
                    if e.next_by.is_none() {
                        self.pattern_used(&opp, &name)?;
                    }
                    let actor = e.next_by.clone().unwrap_or_else(|| opp.clone());
                    self.threaten(&actor, &name, &e)?
                }
                None => (String::new(), String::new(), "skip".to_string()),
            }
        };
        let answered_with = (result.2 == "answered")
            .then(|| self.answered_with(&result.0, &e))
            .flatten();
        // The round's counters are spent; a pin wears off.
        for who in self
            .story
            .ids_of("npc")
            .into_iter()
            .chain(self.story.ids_of("character"))
        {
            self.vals.remove(&format!("{who}.pinned"));
        }
        // `until hask.wards == 0 or pov.all.down`: over, once this round
        // has been told.
        let until = self
            .story
            .passages
            .get(&e.passage)
            .and_then(|p| p.header.iter().find(|s| s.get("encounter").is_some()))
            .map(|s| f(s, "until").clone())
            .unwrap_or(Value::Null);
        let over = until != Value::Null && self.eval(&until)?.truthy();
        if let Some(e) = self.encounter.as_mut() {
            e.prevented.clear();
            e.skipped.clear();
            e.blocks.clear();
            e.absorbing = None;
            e.answers.clear();
            e.unleashed.clear();
            e.threat = Some(result);
            e.answered_with = answered_with;
            e.resolved = true;
            e.over |= over;
        }
        // The next round, if there is one. What it says is told after this
        // round's `[resolve]` passage.
        if !over && self.encounter.as_ref().is_some_and(|e| !e.over) {
            self.begin_round()?;
        }
        let after = self.output.split_off(said.min(self.output.len()));
        if let Some(e) = self.encounter.as_mut() {
            e.after = after;
        }
        Ok(())
    }

    /// Under `~ one command each`, has every able member of the party (the
    /// povs not down) given a command this round, or did the lead `end
    /// round`?
    pub(super) fn round_done(&mut self) -> R<bool> {
        let Some(e) = self.encounter.clone().filter(|e| !e.over) else {
            return Ok(false);
        };
        let commands = self
            .story
            .passages
            .get(&e.passage)
            .and_then(|p| p.header.iter().find(|s| s.get("encounter").is_some()))
            .is_some_and(|s| f(s, "one_command_each") == &Value::Bool(true));
        if !commands {
            return Ok(false);
        }
        if e.round_ended {
            return Ok(true);
        }
        for who in self.story.povs.clone() {
            if !e.commanded.contains(&who) && !self.member(&V::Id(who.clone()), "down")?.truthy() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// `wound orrel 4 ~ type kinetic`: how much lands, by her resistances
    /// (half, rounded down), weaknesses (double) and immunities (none),
    /// each `when` asked with `self` as her. Her archetype's count too.
    pub(super) fn harm(&mut self, who: &str, base: f64, types: &[String]) -> R<f64> {
        if types.is_empty() {
            return Ok(base);
        }
        let story = std::sync::Arc::clone(&self.story);
        let like = story.field(who, "like").as_str().unwrap_or("").to_string();
        let mut factor = 1.0;
        for (key, by) in [("immunity", 0.0), ("resistance", 0.5), ("weakness", 2.0)] {
            let entries: Vec<Value> = [who, like.as_str()]
                .iter()
                .flat_map(|id| story.field(id, key).as_arr().unwrap_or(&[]).to_vec())
                .collect();
            for entry in entries {
                if !strs(f(&entry, "types")).iter().any(|t| types.contains(t)) {
                    continue;
                }
                let when = f(&entry, "when").clone();
                let holds = if when == Value::Null {
                    true
                } else {
                    let saved = self
                        .locals
                        .insert("self".into(), Local::Value(V::Id(who.to_string())));
                    let v = self.eval(&when);
                    match saved {
                        Some(old) => self.locals.insert("self".into(), old),
                        None => self.locals.remove("self"),
                    };
                    v?.truthy()
                };
                if holds {
                    factor *= by;
                    break;
                }
            }
        }
        Ok((base * factor).floor())
    }

    /// Does this opponent fight this round: here, and not down?
    pub(super) fn fighting(&mut self, o: &str) -> bool {
        let Some(place) = self.encounter.as_ref().map(|e| e.from.clone()) else {
            return false;
        };
        // One with no place of its own (Ex 2's Host) is where the
        // encounter is.
        let at = self.location(o);
        let here = place.is_empty() || at.is_empty() || at == place;
        let down = self
            .member(&V::Id(o.to_string()), "down")
            .is_ok_and(|v| v.truthy());
        here && !down
    }

    /// The tag that answered a threat: the first of the answer's tags among
    /// the threat's `answered by`.
    fn answered_with(&self, threat: &str, e: &Encounter) -> Option<String> {
        let answered = strs(self.story.field(threat, "answered_by"));
        e.answers
            .get(&e.opponent)
            .and_then(|tags| tags.iter().find(|t| answered.contains(t)).cloned())
    }

    /// One threat, at its targets, against this round's counters. `opp` is
    /// whoever does it: the opponent, someone it was let loose `~ by`, or
    /// no one (the world's).
    fn threaten(&mut self, opp: &str, name: &str, e: &Encounter) -> R<(String, String, String)> {
        let story = std::sync::Arc::clone(&self.story);
        let answered = strs(story.field(name, "answered_by"));
        let answers = |k: &str| answered.iter().any(|a| a == k);
        let tags = strs(story.field(name, "tags"));
        let then = story.field(name, "then").as_arr().unwrap_or(&[]).to_vec();
        let at = story.field(name, "at").clone();
        let targets = if at == Value::Null {
            Vec::new()
        } else {
            self.targets(std::slice::from_ref(&at), &self.pov.clone())?
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect()
        };
        let first = targets.first().cloned().unwrap_or_default();
        let done = |outcome: &str| (name.to_string(), first.clone(), outcome.to_string());

        // Effects run with `actor` the opponent and `target` whom it reached.
        let run_effects = |run: &mut Run, effects: &[Value], target: &str| -> R<()> {
            let saved: Vec<(&str, Option<Local>)> = ["actor", "target", "self"]
                .iter()
                .map(|k| (*k, run.locals.get(*k).cloned()))
                .collect();
            let actor = if opp.is_empty() {
                V::Null
            } else {
                V::Id(opp.to_string())
            };
            run.locals
                .insert("actor".into(), Local::Value(actor.clone()));
            let t = if target.is_empty() {
                V::Null
            } else {
                V::Id(target.to_string())
            };
            run.locals.insert("target".into(), Local::Value(t));
            // Inside its own threat, `self` is whoever does it: `heal self 3`.
            if actor != V::Null {
                run.locals.insert("self".into(), Local::Value(actor));
            }
            let result = effects.iter().try_for_each(|eff| run.apply(eff, &[]));
            for (k, v) in saved {
                run.restore_local(k, v);
            }
            result
        };

        let fails = story.field(name, "fails_when").clone();
        if fails != Value::Null && self.eval(&fails)?.truthy() {
            let on_fail = story
                .field(name, "on_fail")
                .as_arr()
                .unwrap_or(&[])
                .to_vec();
            run_effects(self, &on_fail, &first)?;
            return Ok(done("fail"));
        }
        if e.prevented.contains(opp) && answers("prevent") {
            return Ok(done("prevent"));
        }
        // `answer ben` with an act tagged as the threat is `answered by`:
        // a debate's counters. The answer is to the opponent's slot.
        let answered = e
            .answers
            .get(&e.opponent)
            .is_some_and(|tags| tags.iter().any(|t| answers(t)));
        if answered && (opp == e.opponent || e.next.as_deref() == Some(name)) {
            return Ok(done("answered"));
        }
        if let Some(item) = e.absorbing.clone().filter(|_| answers("absorb")) {
            self.absorbed(&item)?;
            return Ok(done("absorb"));
        }
        // Aimed at someone, and there is no one: it comes to nothing.
        if targets.is_empty() && at != Value::Null {
            return Ok(done("fail"));
        }
        if targets.is_empty() {
            run_effects(self, &then, "")?;
            return Ok(done("landed"));
        }
        let mut outcomes = Vec::new();
        for t in &targets {
            let outcome = match e.blocks.get(t).filter(|_| answers("block")) {
                Some(blocker) => {
                    let held: Vec<String> = self
                        .holder
                        .iter()
                        .filter(|(_, h)| *h == blocker)
                        .map(|(i, _)| i.clone())
                        .collect();
                    let deflects = held.iter().any(|i| {
                        strs(story.field(i, "deflects"))
                            .iter()
                            .any(|d| tags.contains(d) || d == "any")
                    });
                    let absorber = held.iter().find(|i| {
                        strs(story.field(i, "absorbs"))
                            .iter()
                            .any(|a| a == "any" || tags.contains(a))
                    });
                    if deflects {
                        "deflect"
                    } else if let Some(item) = absorber.cloned() {
                        self.absorbed(&item)?;
                        "absorb"
                    } else {
                        let blocker = blocker.clone();
                        run_effects(self, &then, &blocker)?;
                        "block"
                    }
                }
                None if self
                    .vals
                    .get(&format!("{t}.covered"))
                    .is_some_and(V::truthy)
                    && answers("cover") =>
                {
                    self.vals.insert(format!("{t}.covered"), V::Bool(false));
                    "cover"
                }
                None => {
                    run_effects(self, &then, t)?;
                    "landed"
                }
            };
            outcomes.push(outcome);
        }
        let outcome = if outcomes.contains(&"landed") {
            "landed"
        } else {
            outcomes[0]
        };
        Ok(done(outcome))
    }

    /// An item took a threat: `on absorb with lumen`.
    fn absorbed(&mut self, item: &str) -> R<()> {
        let pov = self.pov.clone();
        self.fire(Event {
            on: "absorb",
            what: item,
            actor: &pov,
            before: false,
        })?;
        Ok(())
    }

    /// The pattern an opponent follows: declared in its passage, or a
    /// passage named for it, or the story's only one.
    fn pattern_of(&mut self, opp: &str) -> Option<Value> {
        let mut all = Vec::new();
        for name in &self.story.order {
            let p = &self.story.passages[name];
            for s in p.header.iter().filter(|s| s.get("pattern").is_some()) {
                all.push((name.clone(), s.clone()));
            }
        }
        // Its own passage's, or a passage named for it, or its archetype's;
        // of several, the first whose `~ while` holds (pattern phases).
        let like = self
            .story
            .field(opp, "like")
            .as_str()
            .unwrap_or("")
            .to_string();
        let mine = |n: &String| {
            n == opp
                || n.strip_prefix(opp).is_some_and(|r| r.starts_with('_'))
                || (!like.is_empty() && *n == like)
        };
        let own: Vec<&Value> = all
            .iter()
            .filter(|(n, _)| mine(n))
            .map(|(_, s)| s)
            .collect();
        if own.is_empty() {
            return (all.len() == 1).then(|| all[0].1.clone());
        }
        for p in &own {
            let phase = f(p, "while");
            if *phase == Value::Null {
                return Some((*p).clone());
            }
            let holds = self.eval(&phase.clone()).is_ok_and(|v| v.truthy());
            if holds {
                return Some((*p).clone());
            }
        }
        own.last().map(|p| (*p).clone())
    }

    /// The name of the pattern an opponent follows now: `drill`, then
    /// `unbound`.
    pub(super) fn pattern_name(&mut self, opp: &str) -> Option<String> {
        self.pattern_of(opp)
            .and_then(|p| f(&p, "pattern").as_str().map(str::to_string))
    }

    /// Is `name` the name of a pattern? `hask.rhyme`.
    pub(super) fn is_pattern(&self, name: &str) -> bool {
        self.story.passages.values().any(|p| {
            p.header
                .iter()
                .any(|s| f(s, "pattern").as_str() == Some(name))
        })
    }

    /// The opponent's next threat: `hask.rhyme.next`. `advance` uses it up.
    /// In an encounter, it is the one fixed as the round began.
    pub(super) fn pattern_next(&mut self, opp: &str, advance: bool) -> R<Option<String>> {
        if !advance && self.encounter.as_ref().is_some_and(|e| e.opponent == opp) {
            return self.round_threat();
        }
        self.pattern_choose(opp, advance)
    }

    /// The threat this round brings: fixed the first time it is asked for.
    fn round_threat(&mut self) -> R<Option<String>> {
        let Some(e) = self.encounter.as_ref() else {
            return Ok(None);
        };
        if e.fixed {
            return Ok(e.next.clone());
        }
        let opp = e.opponent.clone();
        let next = self.pattern_choose(&opp, false)?;
        if let Some(e) = self.encounter.as_mut() {
            e.next = next.clone();
            e.fixed = true;
        }
        Ok(next)
    }

    /// What the pattern gives next, worked out now.
    fn pattern_choose(&mut self, opp: &str, advance: bool) -> R<Option<String>> {
        let Some(p) = self.pattern_of(opp) else {
            return Ok(None);
        };
        let name = f(&p, "pattern").as_str().unwrap_or("").to_string();
        for rule in f(&p, "first").as_arr().unwrap_or(&[]).to_vec() {
            let when = f(&rule, "when");
            if *when == Value::Null || self.eval(when)?.truthy() {
                return Ok(f(&rule, "threat").as_str().map(str::to_string));
            }
        }
        let steps = strs(f(&p, "steps"));
        if steps.is_empty() {
            return Ok(None);
        }
        // `~ by weight`: the heaviest that may come now, the first of equals;
        // `~ each once`: none twice.
        if f(&p, "by_weight") == &Value::Bool(true) {
            let used = self.pattern_spent(opp, &name);
            let mut best: Option<(u64, String)> = None;
            for step in &steps {
                if used.contains(step) || self.cooling(opp, step) {
                    continue;
                }
                let when = self.story.field(step, "when").clone();
                if when != Value::Null && !self.eval(&when)?.truthy() {
                    continue;
                }
                let w = self.story.field(step, "weight").as_u64().unwrap_or(1);
                if best.as_ref().is_none_or(|(bw, _)| w > *bw) {
                    best = Some((w, step.clone()));
                }
            }
            return Ok(best.map(|(_, s)| s));
        }
        let key = format!("{opp}.{name}.at");
        let mut at = self.vals.get(&key).and_then(V::num).unwrap_or(0.0) as usize;
        if at >= steps.len() {
            if f(&p, "repeat") != &Value::Bool(true) {
                return Ok(None);
            }
            at %= steps.len();
        }
        let mut next = steps[at].clone();
        for rule in f(&p, "instead").as_arr().unwrap_or(&[]).to_vec() {
            if f(&rule, "of").as_str() != Some(next.as_str()) {
                continue;
            }
            let when = f(&rule, "when");
            if *when == Value::Null || self.eval(when)?.truthy() {
                next = f(&rule, "threat").as_str().unwrap_or(&next).to_string();
            }
        }
        if advance {
            self.vals.insert(key, V::Num((at + 1) as f64));
        }
        Ok(Some(next))
    }

    /// `ivo.cooling(frostfall)`: used within its cooldown, this encounter.
    pub(super) fn cooling(&self, who: &str, what: &str) -> bool {
        self.encounter.as_ref().is_some_and(|e| {
            e.cooling
                .get(&(who.to_string(), what.to_string()))
                .is_some_and(|until| e.round <= *until)
        })
    }

    /// An act used, in an encounter: if it has a cooldown, it waits.
    pub(super) fn used_act(&mut self, who: &str, act: &str) {
        let Some(n) = self.story.field(act, "cooldown").as_u64() else {
            return;
        };
        if let Some(e) = self.encounter.as_mut() {
            e.cooling
                .insert((who.to_string(), act.to_string()), e.round + n as u32);
        }
    }

    /// The steps of a pattern `~ each once` already used: `ben.objections.used`.
    fn pattern_spent(&self, opp: &str, pattern: &str) -> Vec<String> {
        match self.vals.get(&format!("{opp}.{pattern}.used")) {
            Some(V::List(l)) => l
                .iter()
                .filter_map(|v| v.name().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// A threat of the opponent's has come: its pattern moves on. A pattern
    /// `~ each once` remembers it; a fixed one goes to its next step.
    fn pattern_used(&mut self, opp: &str, threat: &str) -> R<()> {
        let Some(p) = self.pattern_of(opp) else {
            return Ok(());
        };
        let name = f(&p, "pattern").as_str().unwrap_or("").to_string();
        // A `first` threat comes without using a step up.
        let firsts: Vec<String> = f(&p, "first")
            .as_arr()
            .unwrap_or(&[])
            .iter()
            .filter_map(|r| f(r, "threat").as_str().map(str::to_string))
            .collect();
        // `~ cooldown 3 rounds` on a threat: it waits.
        if let Some(n) = self.story.field(threat, "cooldown").as_u64() {
            if let Some(e) = self.encounter.as_mut() {
                e.cooling
                    .insert((opp.to_string(), threat.to_string()), e.round + n as u32);
            }
        }
        let once = strs(self.story.field(threat, "tags"))
            .iter()
            .any(|t| t == "once");
        if f(&p, "by_weight") == &Value::Bool(true) {
            if (once || f(&p, "each_once") == &Value::Bool(true))
                && !firsts.iter().any(|t| t == threat)
            {
                let mut used = self.pattern_spent(opp, &name);
                used.push(threat.to_string());
                let list = used.into_iter().map(V::Id).collect();
                self.vals
                    .insert(format!("{opp}.{name}.used"), V::List(list));
            }
            return Ok(());
        }
        if firsts.iter().any(|t| t == threat) {
            return Ok(());
        }
        // The next step, as `pattern_choose` counts them.
        let len = strs(f(&p, "steps")).len();
        let key = format!("{opp}.{name}.at");
        let mut at = self.vals.get(&key).and_then(V::num).unwrap_or(0.0) as usize;
        if at >= len && f(&p, "repeat") == &Value::Bool(true) && len > 0 {
            at %= len;
        }
        self.vals.insert(key, V::Num((at + 1) as f64));
        Ok(())
    }

    /// `ben.objections.done`: a pattern with nothing left to give: every
    /// step of one `~ each once` used, or none of those left that may come
    /// now.
    pub(super) fn pattern_done(&mut self, opp: &str) -> R<bool> {
        let Some(p) = self.pattern_of(opp) else {
            return Ok(true);
        };
        let name = f(&p, "pattern").as_str().unwrap_or("").to_string();
        let steps = strs(f(&p, "steps"));
        if f(&p, "by_weight") == &Value::Bool(true) {
            let used = self.pattern_spent(opp, &name);
            for step in steps.iter().filter(|s| !used.contains(s)) {
                let when = self.story.field(step, "when").clone();
                if when == Value::Null || self.eval(&when)?.truthy() {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        let at = self
            .vals
            .get(&format!("{opp}.{name}.at"))
            .and_then(V::num)
            .unwrap_or(0.0) as usize;
        Ok(f(&p, "repeat") != &Value::Bool(true) && at >= steps.len())
    }

    /// `threat.name`, `threat.target`, `threat.outcome`.
    pub(super) fn threat_member(&self, m: &str) -> V {
        let Some((name, target, outcome)) = self.encounter.as_ref().and_then(|e| e.threat.clone())
        else {
            return V::Null;
        };
        let id = |s: String| if s.is_empty() { V::Null } else { V::Id(s) };
        match m {
            "name" => id(name),
            "target" => id(target),
            "outcome" => id(outcome),
            "answered_with" => self
                .encounter
                .as_ref()
                .and_then(|e| e.answered_with.clone())
                .map_or(V::Null, V::Id),
            _ => V::Null,
        }
    }

    /// The counters, as effects.
    pub(super) fn counter(&mut self, verb: &str, args: &[Value]) -> R<()> {
        let word = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
        match verb {
            // `prevent orrel`, or a list: `prevent all(opponent, in: here)`.
            "prevent" | "skip" => {
                let pov = self.pov.clone();
                for who in self.targets(&args[..args.len().min(1)], &pov)? {
                    if let Some(e) = self.encounter.as_mut() {
                        if verb == "prevent" {
                            e.prevented.insert(who);
                        } else {
                            e.skipped.insert(who);
                        }
                    }
                }
            }
            // `block for eldric`, or for everyone: `block for pov.all`.
            "block" => {
                let blocker = match self.locals.get("actor") {
                    Some(Local::Value(V::Id(a))) => a.clone(),
                    _ => self.pov.clone(),
                };
                let pov = self.pov.clone();
                for who in self.targets(&args[1..args.len().min(2)], &pov)? {
                    if who == blocker {
                        continue;
                    }
                    if let Some(e) = self.encounter.as_mut() {
                        e.blocks.insert(who, blocker.clone());
                    }
                }
            }
            "absorb" => {
                let item = self.who(&word(1))?;
                if let Some(e) = self.encounter.as_mut() {
                    e.absorbing = Some(item);
                }
            }
            "cover" => {
                for who in self.targets(&args[..args.len().min(1)], &self.pov.clone())? {
                    self.vals.insert(format!("{who}.covered"), V::Bool(true));
                }
            }
            "pin" => {
                let who = self.who(&word(0))?;
                self.vals.insert(format!("{who}.pinned"), V::Bool(true));
            }
            // `end encounter`, or `end round`: the round goes on now.
            "end" if word(0).as_str() == Some("round") => {
                if let Some(e) = self.encounter.as_mut() {
                    e.round_ended = true;
                }
            }
            "end" => {
                if let Some(e) = self.encounter.as_mut() {
                    e.over = true;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
