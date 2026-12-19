//! A small interpreter over the IR: the first piece of an Inklinks runtime.
//!
//! It runs one Linker at a time, Link by Link: enter a passage, run its
//! header, render its body, offer its Links, take one. That is enough to play
//! a solo Inklink and to run `[test]` passages. Simultaneous turns, NPC
//! agendas and clashes are not here yet; anything the interpreter cannot do
//! is an error naming the feature, never a silent guess.

mod agenda;
mod cards;
mod clock;
mod cohort;
mod encounter;
mod events;
mod hints;
mod inklog;
mod inputs;
mod limits;
mod making;
mod map;
mod prose;
mod reach;
mod retell;
mod senses;
mod talk;
pub mod test;
mod time;
mod timers;
mod value;
mod votes;

use events::Event;
use std::sync::Arc;

use std::collections::{BTreeMap, BTreeSet};

use crate::json::Value;
use crate::period::{Calendar, Each, Period};
pub use inputs::{Ask, Votes};
pub use map::{Edge, Node, StoryMap};
pub use prose::{Item, Para, Pause, Quote, Span, Speech, BAR};
pub use retell::{Told, ToldKind};
pub use talk::Talk;
pub use value::V;

/// An interpreter result. The error says what went wrong in plain words.
pub type R<T> = Result<T, String>;

/// A declaration, as the IR records it.
#[derive(Debug, Clone)]
struct Decl {
    kind: String,
    fields: Value,
    /// The passage it was declared in, for things declared in a place margin.
    home: Option<String>,
}

#[derive(Debug, Clone)]
struct Passage {
    tags: Vec<String>,
    title: Option<String>,
    /// `narration: first person` in this passage: `first`.
    narration: Option<String>,
    header: Vec<Value>,
    body: Vec<Value>,
}

/// A compiled Inklink, indexed for running.
#[derive(Debug)]
pub struct Story {
    decls: BTreeMap<String, Decl>,
    passages: BTreeMap<String, Passage>,
    /// The passages' names, in the order the source has them.
    order: Vec<String>,
    start: String,
    povs: Vec<String>,
    /// Where each pov starts, from `start: a for x, b for y`.
    start_for: BTreeMap<String, String>,
    /// Every way between two places: `(way, from, to)`. A two-way way is
    /// listed in both directions; a `route` adds one way per step.
    ways: Vec<(String, String, String)>,
    /// Every `on` handler, in source order, with the NPC or character whose
    /// margin it is in: that is who `self` means inside it.
    handlers: Vec<(Value, Option<String>)>,
    /// `default moves: walk, dash`, `default clash: random_winner`.
    defaults: BTreeMap<String, Value>,
    /// Every `checkpoint name ~ on death in …` declaration.
    checkpoints: Vec<Value>,
    /// `measure name: expression`, in order: reported when a reading ends.
    measures: Vec<(String, Value)>,
    /// `talk table: …`: the channels, in the order the source has them.
    talk: Vec<String>,
    /// The config's `let`s and `get`s, in order: in scope in every passage.
    config_lets: Vec<Value>,
    /// The `rewind:` setting, if the Inklink has one.
    rewind: Option<Value>,
    /// Does any passage show `{ballots}`? Then the Inker frames the tally.
    shows_ballots: bool,
    /// `narration: second person` in the config: `second`.
    narration: Option<String>,
    /// `cue names: …` and `cue directions: …`: `{"names": ["capital", "bold"]}`.
    cue: Value,
    /// Every `recipe`, in source order.
    recipes: Vec<Value>,
    /// Every `period`: `clock.phase`, `on phase begins night`.
    calendar: Calendar,
    /// The rows of tables with named columns, by row: its table and values;
    /// and the tables themselves, by name. (Kept apart from the other
    /// declarations: Ex 7's `table syndicate` shares its name with the
    /// `state syndicate` that holds the row drawn.)
    rows: BTreeMap<String, (String, Vec<Value>)>,
    tables: BTreeMap<String, Value>,
    /// `cohort: 5..=12`: the fewest and most in a cohort.
    cohort: Option<(u32, Option<u32>)>,
    /// Every Inklog `rule` and `never`, in source order (`inklog.rs`).
    rules: Vec<Value>,
    nevers: Vec<Value>,
}

/// `5m`, `30s`, `400ms`: a real time, in milliseconds.
pub(crate) fn clock_millis(text: &str) -> Option<u64> {
    clock::millis(text)
}

/// Does a lowered statement say `me` (or `my`, which is lowered to it)?
fn mentions_me(v: &Value) -> bool {
    match v {
        Value::Str(s) => s == "me",
        Value::Arr(items) => items.iter().any(mentions_me),
        Value::Obj(pairs) => pairs.iter().any(|(_, v)| mentions_me(v)),
        _ => false,
    }
}

/// One of a set of pronouns, by its `they` form: `pronoun("she", "their")`
/// is "her".
fn pronoun(set: &str, form: &str) -> &'static str {
    let forms: [&'static str; 5] = match set {
        "she" => ["she", "her", "her", "hers", "herself"],
        "he" => ["he", "him", "his", "his", "himself"],
        "it" => ["it", "it", "its", "its", "itself"],
        _ => ["they", "them", "their", "theirs", "themself"],
    };
    let i = ["they", "them", "their", "theirs", "themself"]
        .iter()
        .position(|f| *f == form)
        .unwrap_or(0);
    forms[i]
}

/// The calendar the config's `period`s make.
fn calendar(config: &[Value]) -> R<Calendar> {
    let mut periods = Vec::new();
    for s in config
        .iter()
        .filter(|s| f(s, "declare").as_str() == Some("period"))
    {
        let each = if let Some(lens) = f(s, "lengths").as_arr() {
            Each::Own(
                lens.iter()
                    .filter_map(Value::as_u64)
                    .map(|n| n as u32)
                    .collect(),
            )
        } else if let Some(n) = f(s, "each").as_u64() {
            Each::Turns(n as u32)
        } else if let Some(unit) = f(s, "of").as_str() {
            Each::Of(unit.to_string())
        } else {
            Each::Turns(1)
        };
        periods.push(Period {
            name: f(s, "id").as_str().unwrap_or("").to_string(),
            names: strs(f(s, "names")),
            each,
        });
    }
    Calendar::new(periods)
}

/// `you`, `me`, `i`, `myself`, `yourself`: the pov.
fn syntax_pov(name: &str) -> bool {
    crate::syntax::POV_NAMES.contains(&name)
}

/// The text with its first letter a capital: `the foreman` → `The foreman`.
fn capital_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The field `key` of a JSON object, or `null`.
fn f<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}

/// An English plural: `card` → `cards`, `box` → `boxes`, `fly` → `flies`.
fn plural_of(word: &str) -> String {
    let ends = |s: &str| word.ends_with(s);
    if ends("s") || ends("x") || ends("z") || ends("ch") || ends("sh") {
        format!("{word}es")
    } else if ends("y")
        && !word
            .chars()
            .rev()
            .nth(1)
            .is_some_and(|c| "aeiou".contains(c))
    {
        format!("{}ies", &word[..word.len() - 1])
    } else {
        format!("{word}s")
    }
}

/// A whole number, as the IR writes one.
fn num(n: impl std::fmt::Display) -> Value {
    Value::Num(n.to_string())
}

/// A name, or `null`.
fn str_or_null(s: Option<&str>) -> Value {
    s.map_or(Value::Null, Value::str)
}

fn strs(v: &Value) -> Vec<String> {
    v.as_arr()
        .unwrap_or(&[])
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

impl Story {
    /// Index a compiled IR. Fails if the IR is not one `inkjot build` made.
    pub fn new(ir: &Value) -> R<Story> {
        let mut story = Story {
            decls: BTreeMap::new(),
            passages: BTreeMap::new(),
            order: Vec::new(),
            start: f(ir, "start").as_str().unwrap_or("").to_string(),
            povs: Vec::new(),
            start_for: BTreeMap::new(),
            ways: Vec::new(),
            handlers: Vec::new(),
            defaults: BTreeMap::new(),
            checkpoints: Vec::new(),
            measures: Vec::new(),
            talk: Vec::new(),
            config_lets: Vec::new(),
            rewind: None,
            shows_ballots: false,
            narration: None,
            cue: Value::obj([("names", Value::Arr(vec![Value::str("capital")]))]),
            recipes: Vec::new(),
            calendar: Calendar::default(),
            rows: BTreeMap::new(),
            tables: BTreeMap::new(),
            cohort: None,
            rules: Vec::new(),
            nevers: Vec::new(),
        };
        let config = ir
            .get("config")
            .and_then(Value::as_arr)
            .ok_or("this IR has no config")?;
        story.statements(config, None);
        for p in ir
            .get("passages")
            .and_then(Value::as_arr)
            .ok_or("this IR has no passages")?
        {
            let name = f(p, "name").as_str().unwrap_or("").to_string();
            let header = f(p, "header").as_arr().unwrap_or(&[]).to_vec();
            story.statements(&header, Some(&name));
            story.order.push(name.clone());
            story.passages.insert(
                name,
                Passage {
                    tags: strs(f(p, "tags")),
                    title: f(p, "title").as_str().map(str::to_string),
                    narration: f(f(p, "narration"), "person").as_str().map(str::to_string),
                    header,
                    body: f(p, "body").as_arr().unwrap_or(&[]).to_vec(),
                },
            );
        }
        story.calendar = calendar(config)?;
        story.cohort = config
            .iter()
            .find(|s| f(s, "setting").as_str() == Some("cohort"))
            .and_then(|s| {
                let v = f(s, "value");
                let r = f(v, "range").as_arr()?;
                let lo = r.first().and_then(Value::as_u64).unwrap_or(1) as u32;
                let inclusive = f(v, "inclusive") == &Value::Bool(true);
                let hi = r.get(1).and_then(Value::as_u64).map(|h| {
                    if inclusive {
                        h as u32
                    } else {
                        (h as u32).saturating_sub(1)
                    }
                });
                Some((lo, hi))
            });
        for t in config.iter().filter(|s| s.get("columns").is_some()) {
            let table = f(t, "id").as_str().unwrap_or("").to_string();
            story.tables.insert(table.clone(), t.clone());
            for row in f(t, "rows").as_arr().unwrap_or(&[]) {
                if let Some(id) = f(row, "row").as_str() {
                    let values = f(row, "values").as_arr().unwrap_or(&[]).to_vec();
                    story.rows.insert(id.to_string(), (table.clone(), values));
                }
            }
        }
        story.clock_in_turns();
        story.shows_ballots = ir.to_string().contains("\"insert\": \"ballots\"");
        story.seat_characters(config);
        story.config_lets = config
            .iter()
            .filter(|s| s.get("let").is_some())
            .cloned()
            .collect();
        Ok(story)
    }

    /// `syndicate.mafia`, where `syndicate` is a row of a table with named
    /// columns: that row's value in that column.
    fn column(&self, row: &str, column: &str) -> Option<&Value> {
        let (table, values) = self.rows.get(row)?;
        let i = strs(f(self.tables.get(table)?, "columns"))
            .iter()
            .position(|c| c == column)?;
        values.get(i)
    }

    /// Two names of one period, as where they come in it: `ten` and
    /// `eleven` are 2 and 3 of the `hour`'s. `None` for anything else.
    fn times_in_order(&self, a: &V, b: &V) -> Option<(V, V)> {
        let (V::Id(a), V::Id(b)) = (a, b) else {
            return None;
        };
        let period = &self.calendar.period_of(a)?.name;
        if self.calendar.period_of(b)?.name != *period {
            return None;
        }
        let at = |n: &str| V::Num(self.calendar.index(n).unwrap_or(0) as f64);
        Some((at(a), at(b)))
    }

    /// The clock's first stop: 0, or where `clock: new_years_eve.eight ..`
    /// begins.
    fn first_stop(&self) -> u32 {
        self.defaults
            .get("clock")
            .and_then(|c| c.get("range"))
            .and_then(Value::as_arr)
            .and_then(|b| b.first())
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32
    }

    /// `clock: new_years_eve.eight ..= new_years_eve.midnight`: the clock's
    /// range in turns, `0..=7`, wherever it is written in the periods' names.
    fn clock_in_turns(&mut self) {
        let Some(clock) = self.defaults.get("clock").cloned() else {
            return;
        };
        let Some(bounds) = clock.get("range").and_then(Value::as_arr) else {
            return;
        };
        let inclusive = f(&clock, "inclusive") == &Value::Bool(true);
        let mut turns = Vec::new();
        for (i, b) in bounds.iter().enumerate() {
            let path = match b.get("get").and_then(Value::as_arr) {
                Some(parts) => strs(&Value::Arr(parts.to_vec())).join("."),
                None => b.as_str().unwrap_or("").to_string(),
            };
            let span = (!path.is_empty())
                .then(|| self.calendar.span(&path))
                .flatten();
            turns.push(match span {
                // The first turn of where it starts; the last of where it ends.
                Some(r) if i == 0 => num(r.start),
                Some(r) if inclusive => num(r.end - 1),
                Some(r) => num(r.end),
                None => b.clone(),
            });
        }
        if let Value::Obj(pairs) = self.defaults.get_mut("clock").unwrap() {
            for (k, v) in pairs.iter_mut() {
                if k == "range" {
                    *v = Value::Arr(turns.clone());
                }
            }
        }
    }

    /// Record the declarations and the few settings the interpreter needs.
    fn statements(&mut self, stmts: &[Value], home: Option<&str>) {
        for s in stmts {
            if s.get("on").is_some() {
                self.handlers.push((s.clone(), home.map(str::to_string)));
            }
            if s.get("rule").is_some() {
                self.rules.push(s.clone());
            }
            if s.get("never").is_some() {
                self.nevers.push(s.clone());
            }
            // `checkpoint cells ~ on death in prison …` declares one;
            // `checkpoint threshold` in a passage reaches it.
            if let Some(name) = f(s, "measure").as_str() {
                self.measures
                    .push((name.to_string(), f(s, "value").clone()));
            }
            if s.get("checkpoint").is_some()
                && (s.get("on_death_in").is_some() || s.get("on_death").is_some())
            {
                self.checkpoints.push(s.clone());
            }
            if f(s, "declare").as_str() == Some("way") {
                let id = f(s, "id").as_str().unwrap_or("").to_string();
                let (from, to) = (
                    f(s, "from").as_str().unwrap_or(""),
                    f(s, "to").as_str().unwrap_or(""),
                );
                self.ways
                    .push((id.clone(), from.to_string(), to.to_string()));
                if f(s, "one_way") != &Value::Bool(true) {
                    self.ways.push((id, to.to_string(), from.to_string()));
                }
            }
            if f(s, "setting").as_str() == Some("route") {
                let stops = strs(f(s, "value"));
                for pair in stops.windows(2) {
                    self.ways
                        .push((String::new(), pair[0].clone(), pair[1].clone()));
                    self.ways
                        .push((String::new(), pair[1].clone(), pair[0].clone()));
                }
            }
            if let (Some(kind), Some(id)) = (f(s, "declare").as_str(), f(s, "id").as_str()) {
                // `state salt: 3` in the Warden's margin, beside a config's
                // `resource salt`: the Warden's own, `warden.salt`.
                if kind == "state" && self.decls.contains_key(id) {
                    if let Some(home) = home {
                        let key = format!("{}.{id}", place_of(home));
                        let decl = Decl {
                            kind: kind.to_string(),
                            fields: s.clone(),
                            home: None,
                        };
                        self.decls.insert(key, decl);
                        continue;
                    }
                }
                let decl = Decl {
                    kind: kind.to_string(),
                    fields: s.clone(),
                    home: home.map(str::to_string),
                };
                self.decls.insert(id.to_string(), decl);
                if kind == "talk" && !self.talk.contains(&id.to_string()) {
                    self.talk.push(id.to_string());
                }
                // `item stave: … ~ count 4`: four staves, each an item of its
                // own, `stave#1` to `stave#4`, each `of` stave.
                let count = f(s, "count").as_u64().unwrap_or(1);
                if kind == "item" && count > 1 {
                    for n in 1..=count {
                        let mut fields = s.clone();
                        if let Value::Obj(pairs) = &mut fields {
                            pairs.retain(|(k, _)| k != "count" && k != "id");
                            pairs.push(("id".into(), Value::str(format!("{id}#{n}"))));
                            pairs.push(("of".into(), Value::str(id)));
                        }
                        let decl = Decl {
                            kind: kind.to_string(),
                            fields,
                            home: home.map(str::to_string),
                        };
                        self.decls.insert(format!("{id}#{n}"), decl);
                    }
                }
            }
            if s.get("recipe").is_some() {
                self.recipes.push(s.clone());
            }
            match f(s, "setting").as_str() {
                Some("pov") => self.povs = strs(f(s, "value")),
                Some("clock") => {
                    self.defaults.insert("clock".into(), f(s, "value").clone());
                    self.defaults
                        .insert("clock_each_action".into(), f(s, "each_action").clone());
                    self.defaults
                        .insert("clock_shown_as".into(), f(s, "shown_as").clone());
                    self.defaults
                        .insert("clock_day".into(), f(s, "day").clone());
                    self.defaults.insert(
                        "clock_turn_ends_when".into(),
                        f(s, "turn_ends_when").clone(),
                    );
                }
                Some("rewind") => self.rewind = Some(s.clone()),
                Some("narration") => {
                    self.narration = f(f(s, "value"), "person").as_str().map(str::to_string)
                }
                Some("cue") => {
                    if let (Value::Obj(pairs), Some(of)) = (&mut self.cue, f(s, "of").as_str()) {
                        pairs.retain(|(k, _)| k != of);
                        pairs.push((of.to_string(), f(s, "value").clone()));
                    }
                }
                Some("default") => {
                    if let Some(of) = f(s, "of").as_str() {
                        self.defaults.insert(of.to_string(), f(s, "value").clone());
                    }
                }
                Some("start") => match f(s, "value") {
                    Value::Obj(pairs) => {
                        for (who, at) in pairs {
                            self.start_for
                                .insert(who.clone(), at.as_str().unwrap_or("").to_string());
                        }
                    }
                    Value::Str(at) => self.start = at.clone(),
                    _ => {}
                },
                _ => {}
            }
        }
    }

    fn kind(&self, id: &str) -> Option<&str> {
        self.decls.get(id).map(|d| d.kind.as_str())
    }

    pub fn field(&self, id: &str, key: &str) -> &Value {
        self.decls
            .get(id)
            .map_or(&Value::Null, |d| f(&d.fields, key))
    }

    fn ids_of(&self, kind: &str) -> Vec<String> {
        let mut ids: Vec<String> = self
            .decls
            .iter()
            .filter(|(_, d)| d.kind == kind)
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    }

    pub fn has_tag(&self, id: &str, tag: &str) -> bool {
        strs(self.field(id, "tags")).iter().any(|t| t == tag)
    }

    /// `item stave: … ~ count 4`: the name of the four, not a thing itself;
    /// likewise a character `~ one per linker`.
    fn counted(&self, id: &str) -> bool {
        self.field(id, "of") == &Value::Null
            && (self.field(id, "count").as_u64().unwrap_or(1) > 1
                || self.field(id, "one_per_linker") == &Value::Bool(true))
    }

    /// `character guest ~ one per linker`: a character for each seat,
    /// `guest_1` to as many as the cohort may have (twelve, if it does not
    /// say). Tests name them: `set guest_2.alive: no`.
    fn seat_characters(&mut self, config: &[Value]) {
        let most = config
            .iter()
            .find(|s| f(s, "setting").as_str() == Some("cohort"))
            .and_then(|s| {
                f(f(s, "value"), "range")
                    .as_arr()
                    .and_then(|r| r.get(1))
                    .and_then(Value::as_u64)
            })
            .unwrap_or(12);
        let per: Vec<(String, Decl)> = self
            .decls
            .iter()
            .filter(|(_, d)| f(&d.fields, "one_per_linker") == &Value::Bool(true))
            .map(|(id, d)| (id.clone(), d.clone()))
            .collect();
        for (id, d) in per {
            for n in 1..=most {
                let mut fields = d.fields.clone();
                if let Value::Obj(pairs) = &mut fields {
                    pairs.retain(|(k, _)| k != "id");
                    pairs.push(("id".into(), Value::str(format!("{id}_{n}"))));
                    pairs.push(("of".into(), Value::str(&id)));
                }
                let seat = Decl {
                    kind: d.kind.clone(),
                    fields,
                    home: d.home.clone(),
                };
                self.decls.insert(format!("{id}_{n}"), seat);
            }
        }
    }

    /// What a counted thing is one of: `stave#2` is a `stave`.
    /// What a thing is one of: `guest_2` of `guest`, `stave#3` of `stave`.
    /// A value's `~ of guest` (`state victim: nobody ~ of guest`) says what
    /// it may hold, and is not one.
    pub fn of(&self, id: &str) -> Option<&str> {
        match self.kind(id) {
            Some("character" | "npc" | "item") => self.field(id, "of").as_str(),
            _ => None,
        }
    }

    /// A passage's tags: `[act]`, `[finale]`. None for a passage that is
    /// not there.
    /// A passage's own `narration:`, or that of the passage it is a sub-Nib
    /// of: `martha:tom_out` is told as `martha` is.
    fn narration_of(&self, passage: &str) -> Option<String> {
        let mut name = passage;
        loop {
            if let Some(n) = self.passages.get(name).and_then(|p| p.narration.clone()) {
                return Some(n);
            }
            name = name.rsplit_once(':')?.0;
        }
    }

    /// Does the Inklink declare any `measure`?
    /// The `talk` channels, in source order.
    pub fn talk_channels(&self) -> &[String] {
        &self.talk
    }

    pub fn has_measures(&self) -> bool {
        !self.measures.is_empty()
    }

    pub fn passage_tags(&self, passage: &str) -> &[String] {
        self.passages.get(passage).map_or(&[], |p| &p.tags)
    }

    /// A passage's `title: "…"`, if it has one.
    pub fn passage_title(&self, passage: &str) -> Option<&str> {
        self.passages.get(passage).and_then(|p| p.title.as_deref())
    }

    /// The `pov:` setting: who a Linker looks through, the default first.
    pub fn povs(&self) -> &[String] {
        &self.povs
    }

    /// The passages whose forks may be asked for from `nib`: the ones
    /// whose `~ inquest from` names it.
    pub fn asked_from(&self, nib: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (name, p) in &self.passages {
            let asks = p.body.iter().any(|n| {
                n.get("inquest")
                    .is_some_and(|i| strs(f(i, "from")).iter().any(|x| x == nib))
            });
            if asks && !out.contains(name) {
                out.push(name.clone());
            }
        }
        out
    }

    /// Does any passage hide a fork?
    pub fn has_forks(&self) -> bool {
        self.passages
            .values()
            .any(|p| p.body.iter().any(|n| n.get("inquest").is_some()))
    }

    /// `cohort: 5..=12`: the fewest and most a table seats, if it says.
    pub fn cohort_range(&self) -> Option<(u32, Option<u32>)> {
        self.cohort
    }

    /// The characters marked `~ selectable`, whom a lobby lets a Linker pick.
    pub fn selectable(&self) -> Vec<String> {
        self.ids_of("character")
            .into_iter()
            .filter(|c| self.has_tag(c, "selectable") && self.of(c).is_none())
            .collect()
    }

    /// The characters `~ one per linker` (`guest`): kinds a seat is made
    /// of, as many as the cohort has, each seat `guest_1`, `guest_2`, ….
    pub fn one_per_linker(&self) -> Vec<String> {
        self.ids_of("character")
            .into_iter()
            .filter(|c| {
                self.of(c).is_none() && self.field(c, "one_per_linker") == &Value::Bool(true)
            })
            .collect()
    }
}

/// What an NPC saw at the end of one turn: the turn, and each person in
/// its place with what they held.
type Sighting = (u32, Vec<(String, Vec<String>)>);

/// A name bound in a passage.
#[derive(Debug, Clone)]
enum Local {
    /// A value fixed when it was bound: a `let`, a Link parameter, or
    /// anything `set` since.
    Value(V),
    /// A `get`: an expression, worked out again each time the name is read.
    /// So `get aligned: orrery.ember == orrery.tide` is true the moment the
    /// planets line up, even later in the same passage.
    Expr(Value),
}

/// One entry on a `list`.
#[derive(Debug, Clone)]
struct Entry {
    id: String,
    /// The entry's own text, as the IR has it: plain or styled.
    label: Option<Value>,
    mark: Option<String>,
    struck: bool,
}

/// A story being played.
#[derive(Clone)]
pub struct Run {
    story: Arc<Story>,
    /// Who the Linker is looking through. Empty before a lobby picks someone.
    pub pov: String,
    /// The passage each character is at.
    at: BTreeMap<String, String>,
    /// Where each NPC is.
    place: BTreeMap<String, String>,
    /// Every stored value, keyed by path: `grate_up`, `vell.cornered`, `roland.hp`.
    vals: BTreeMap<String, V>,
    knows: BTreeMap<String, BTreeSet<String>>,
    /// Who or where holds each item. An item with no entry is gone.
    holder: BTreeMap<String, String>,
    lists: BTreeMap<String, Vec<Entry>>,
    visits: BTreeMap<String, u32>,
    /// The same, for each Linker: `(who, passage)`. A cohort's arrival is
    /// one for each of them, not one for all.
    seat_visits: BTreeMap<(String, String), u32>,
    once: BTreeSet<String>,
    /// `let`s and Link parameters of the passage being run.
    locals: BTreeMap<String, Local>,
    /// The `let`s being worked out right now, to catch one that uses itself.
    evaluating: Vec<String>,
    /// The Links of the passage the pov is at, as last rendered.
    links: Vec<Value>,
    /// Text shown since the output was last taken.
    output: Vec<Para>,
    chronon: u32,
    rng: u64,
    /// Per NPC: the order its `aka` names come out in, and how many are used.
    aka: BTreeMap<String, (Vec<usize>, usize)>,
    /// Failed `expect:` checks in the story's own passages.
    pub failures: Vec<String>,
    /// How many times each handler has fired, by its index in the story.
    handler_counts: Vec<u32>,
    /// How deeply handlers are nested right now.
    firing: usize,
    started: bool,
    /// While an NPC works out `toward`: the kind of way it keeps to (`via wide`).
    via: Option<String>,
    /// Several Linkers: the characters seated, in order. Empty for one.
    order: Vec<String>,
    /// The seated Linkers not being served right now.
    parked: BTreeMap<String, cohort::Seat>,
    /// Each Linker's move for this stop, once locked in.
    committed: BTreeMap<String, Value>,
    /// Shared acts waiting to be settled.
    claims: Vec<cohort::Claim>,
    /// While a claim is settled: who else reached for it (`{claimants}`)...
    claimants: String,
    /// ...and how it came out for this Linker: `(success, clashed)`.
    verdict: Option<(bool, bool)>,
    /// What each NPC saw at the end of each turn: who, holding what.
    sightings: BTreeMap<String, Vec<Sighting>>,
    /// The world at the start of every turn, oldest first.
    history: Vec<Arc<time::Snapshot>>,
    /// Each checkpoint's snapshot: from the start, or from when it was reached.
    saved: BTreeMap<String, Arc<time::Snapshot>>,
    /// The checkpoints reached so far, in order.
    reached: Vec<String>,
    /// Linkers re-living an earlier stop, and which.
    past: BTreeMap<String, u32>,
    /// Who dashed through each place, by the stop it was: `here.passed`.
    passed: BTreeMap<(u32, String), Vec<String>>,
    /// Characters who died during this Link, and where.
    dying: Vec<(String, String)>,
    /// While a rewind is announced: whose handlers do not see it.
    unseen_by: Vec<String>,
    /// The inputs open to the Linker being served: `{name input}`, `{accuse}`.
    asking: Vec<Value>,
    /// The open inputs the Linker being served has answered, by `Ask::id`,
    /// with the words: kept until they arrive somewhere new.
    answered: BTreeMap<String, Vec<String>>,
    /// An arrival paused at a header input until it is answered.
    paused: Option<inputs::Paused>,
    /// The jury's ballots, by voter, until the jury decides.
    ballots: BTreeMap<String, inputs::Ballot>,
    /// The jury's last count: `(who, how, votes)`, most votes first.
    tally: Vec<(String, String, usize)>,
    /// Hints heard: the player's, so a rewind keeps them.
    heard: hints::Heard,
    /// The Linker has turned hints off.
    no_hints: bool,
    /// The Linkers' moves each NPC saw this turn.
    seen: BTreeMap<String, Vec<senses::SeenMove>>,
    /// Uses of acts that rewind: the player's, so a rewind keeps them.
    player_uses: BTreeMap<String, V>,
    /// Effects waiting on the clock: `after 2 turns`, `for 4 turns`.
    timers: Vec<time::Timer>,
    /// While an NPC finds its way: the places it keeps to (`~ where:`).
    keep_to: Option<Value>,
    /// Who `nearest` measures from, while a statement says (`reach.rs`).
    near: Option<String>,
    /// An ending a `play` sent the pov to, entered when the action is done.
    go_to: Option<String>,
    /// A `finale when:` that has come to hold: everyone goes there once the
    /// action is done.
    finale_now: Option<String>,
    /// What Inklog last worked out for each base and owner, and the world
    /// it worked it out in (`inklog.rs`).
    closures: BTreeMap<(String, String), Arc<inklog::Worked>>,
    /// While a `never` is checked: note which facts each solution used.
    tracing: bool,
    /// The act of the Link being taken: what `answer ben` answers with.
    acting: Option<String>,
    /// What each `hp` (and any stat) was at the start: `heal` stops there.
    pub(super) full: BTreeMap<String, f64>,
    /// `lead ivo` during a Link's effects: the pov once they are done.
    leading: Option<String>,
    /// The retelling's lines, the Linker's (`retell.rs`).
    retold: Vec<retell::Retold>,
    /// A Link `~ for cohort` brings the table to a passage whose header has
    /// run once, for the one who took it: the others arrive with its `let`s
    /// as they were, and its effects are not done again.
    table_arrival: Option<BTreeMap<String, Local>>,
    /// The votes cast in each consensus this turn (`votes.rs`), and who
    /// has done something this turn (`cohort.all.chose`).
    votes: BTreeMap<String, Vec<votes::Vote>>,
    chose: BTreeSet<String>,
    /// The acts each did this turn (`you.did(ask)`), and the parameters of
    /// the pov's last Link (`topic`), for NPCs' reactions.
    did: BTreeMap<String, BTreeSet<String>>,
    did_with: BTreeMap<String, V>,
    /// While the pov does an act kept away from any place (a spellbook's,
    /// `spell:kindle`): the place they are doing it in.
    acting_in: Option<String>,
    /// The encounter under way, if any (`encounter.rs`).
    encounter: Option<encounter::Encounter>,
    /// Who asked for a hint this round: `me.asked_hint`.
    hinted: BTreeSet<String>,
    /// Has the action in hand waited (`wait until night`)? Then its turns
    /// have ended already.
    waited: bool,
    /// Real time, as the platform has counted it out with `wait`, in
    /// milliseconds; and when each timed Link (`~ after 5m`) was first
    /// offered this turn, by its id. Neither is part of the world.
    ms: u64,
    offered_at: BTreeMap<String, u64>,
    /// What the action in hand has done so far, against the step limit.
    work: Work,
    /// The passages the action in hand entered, in order, each with who
    /// entered it (a `~ for cohort` Link moves everyone).
    trail: Vec<(String, String)>,
    /// What happened during the action in hand that the engine reports as
    /// an event: `(type, data)`, in order. Not part of the world, so a
    /// rewind never takes it back.
    noted: Vec<(&'static str, Value)>,
    /// Where the line being shown starts, in characters: after a speech
    /// cue's `Name: `, so the first word of the line counts as a sentence's.
    line_start: usize,
    /// Whose words the engine writes in the passage being shown:
    /// `first`, `second` or `third` (`narration:`), or not said.
    telling: Option<String>,
}

/// The most passages one action may enter. A `next:` that leads back to
/// where it came from would otherwise recurse until the stack runs out, and
/// a stack overflow ends the whole process: nothing can catch it.
pub const MAX_ENTERED: u32 = 64;

/// The most expressions one action may evaluate.
pub const MAX_STEPS: u64 = 100_000;

/// What one action has done: the passages entered and the expressions
/// evaluated. Every action (`start`, `choose`, `answer`, `vote`) begins at
/// zero; past either limit, the action fails.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub entered: u32,
    pub steps: u64,
}

impl Work {
    pub fn over_limit(&self) -> bool {
        self.entered > MAX_ENTERED || self.steps > MAX_STEPS
    }
}

impl Run {
    /// A fresh run. The seed decides every roll and shuffle, so a run with
    /// the same seed and the same Links always goes the same way.
    pub fn new(story: Arc<Story>, seed: u64) -> Run {
        let pov = story.povs.first().cloned().unwrap_or_default();
        let first_stop = story.first_stop();
        let mut run = Run {
            story,
            pov,
            at: BTreeMap::new(),
            place: BTreeMap::new(),
            vals: BTreeMap::new(),
            knows: BTreeMap::new(),
            holder: BTreeMap::new(),
            lists: BTreeMap::new(),
            visits: BTreeMap::new(),
            seat_visits: BTreeMap::new(),
            once: BTreeSet::new(),
            locals: BTreeMap::new(),
            evaluating: Vec::new(),
            links: Vec::new(),
            output: Vec::new(),
            chronon: first_stop,
            rng: seed.max(1),
            aka: BTreeMap::new(),
            failures: Vec::new(),
            handler_counts: Vec::new(),
            firing: 0,
            started: false,
            via: None,
            order: Vec::new(),
            parked: BTreeMap::new(),
            committed: BTreeMap::new(),
            claims: Vec::new(),
            claimants: String::new(),
            verdict: None,
            sightings: BTreeMap::new(),
            timers: Vec::new(),
            keep_to: None,
            near: None,
            go_to: None,
            finale_now: None,
            closures: BTreeMap::new(),
            tracing: false,
            acting: None,
            full: BTreeMap::new(),
            leading: None,
            retold: Vec::new(),
            table_arrival: None,
            votes: BTreeMap::new(),
            chose: BTreeSet::new(),
            did: BTreeMap::new(),
            did_with: BTreeMap::new(),
            acting_in: None,
            encounter: None,
            hinted: BTreeSet::new(),
            waited: false,
            ms: 0,
            offered_at: BTreeMap::new(),
            history: Vec::new(),
            saved: BTreeMap::new(),
            reached: Vec::new(),
            past: BTreeMap::new(),
            passed: BTreeMap::new(),
            dying: Vec::new(),
            unseen_by: Vec::new(),
            asking: Vec::new(),
            answered: BTreeMap::new(),
            paused: None,
            ballots: BTreeMap::new(),
            tally: Vec::new(),
            heard: Default::default(),
            no_hints: false,
            seen: BTreeMap::new(),
            player_uses: BTreeMap::new(),
            work: Work::default(),
            trail: Vec::new(),
            noted: Vec::new(),
            telling: None,
            line_start: 0,
        };
        run.init();
        run.place_npcs();
        run.pick_scenario();
        run.start_the_log();
        run
    }

    /// Set every declared thing to its starting state.
    fn init(&mut self) {
        let story = Arc::clone(&self.story);
        let characters = story.ids_of("character");
        let mut ids: Vec<&String> = story.decls.keys().collect();
        ids.sort();
        for id in ids {
            let d = &story.decls[id];
            let field = |key: &str| f(&d.fields, key);
            match d.kind.as_str() {
                "character" | "npc" => {
                    for clue in strs(field("knows")) {
                        self.knows.entry(id.clone()).or_default().insert(clue);
                    }
                    // `fact rose_wants: "…" ~ known`: printed on the packet;
                    // every character knows it from the start.
                    if d.kind == "character" {
                        for fact in story.ids_of("fact") {
                            if story.has_tag(&fact, "known") {
                                self.knows.entry(id.clone()).or_default().insert(fact);
                            }
                        }
                    }
                    if let Value::Obj(stats) = field("stats") {
                        for (stat, v) in stats {
                            self.vals.insert(format!("{id}.{stat}"), self.constant(v));
                        }
                    }
                    if let Some(place) = field("in").as_str() {
                        self.place.insert(id.clone(), place.to_string());
                    }
                    // `~ state alive: yes`: its archetype's, its own, `with`.
                    let like = field("like").as_str().unwrap_or("");
                    for source in [story.field(like, "state"), field("state"), field("with")] {
                        if let Value::Obj(facts) = source {
                            for (name, v) in facts {
                                let v = self.constant(v);
                                self.vals.entry(format!("{id}.{name}")).or_insert(v);
                            }
                        }
                    }
                }
                "item" if story.counted(id) => {}
                // A place's facts: its archetype's, its own, then `with`.
                "place" => {
                    let like = field("like").as_str().unwrap_or("");
                    for source in [story.field(like, "state"), field("state"), field("with")] {
                        if let Value::Obj(facts) = source {
                            for (name, v) in facts {
                                self.vals.insert(format!("{id}.{name}"), self.constant(v));
                            }
                        }
                    }
                }
                "item" => {
                    let home = field("in")
                        .as_str()
                        .or(field("held_by").as_str())
                        .or(d.home.as_deref());
                    if let Some(home) = home {
                        let home = home.to_string();
                        self.hold(id, &home);
                    }
                    // Facts come from the archetype first, then the item, then `with`.
                    let like = field("like").as_str().unwrap_or("");
                    for source in [story.field(like, "state"), field("state"), field("with")] {
                        if let Value::Obj(facts) = source {
                            for (name, v) in facts {
                                self.vals.insert(format!("{id}.{name}"), self.constant(v));
                            }
                        }
                    }
                }
                "state" => {
                    let v = self.constant(field("value"));
                    // A fact declared in a passage belongs to its place, or to the
                    // character or NPC whose margin it is: `orrery.ember`, `vell.cornered`.
                    let owner = d.home.as_deref().map(place_of);
                    match field("belongs_to").as_str().or(owner) {
                        Some("character") => {
                            for c in &characters {
                                self.vals.insert(format!("{c}.{id}"), v.clone());
                            }
                        }
                        // `state heat: 0 ~ belongs to place`: every place has
                        // one, unless it says otherwise (`~ with heat: 1`).
                        Some(kind @ ("place" | "item" | "npc")) => {
                            for each in story.ids_of(kind) {
                                self.vals
                                    .entry(format!("{each}.{id}"))
                                    .or_insert_with(|| v.clone());
                            }
                        }
                        Some(owner) => {
                            self.vals.insert(format!("{owner}.{id}"), v);
                        }
                        None => {
                            self.vals.insert(id.clone(), v);
                        }
                    }
                }
                // `stat footing: 3` in the config: each character's, from
                // the start. (One in an opponent's margin is the
                // opponent's, set as the encounter begins.)
                "stat" if d.home.is_none() => {
                    let v = match self.constant(field("range")) {
                        V::Range { lo, .. } => V::Num(lo.unwrap_or(0.0)),
                        V::Null => continue,
                        v => v,
                    };
                    for c in &characters {
                        self.vals.entry(format!("{c}.{id}")).or_insert(v.clone());
                    }
                }
                "resource" => {
                    let v = self.constant(field("value"));
                    // A resource is each character's own unless it is `shared`.
                    if !story.has_tag(id, "shared") {
                        for c in &characters {
                            self.vals.entry(format!("{c}.{id}")).or_insert(v.clone());
                        }
                    } else {
                        self.vals.insert(id.clone(), v);
                    }
                }
                // `relation trust: gardener, each gnome`: one for each of
                // them, `sorrel.trust`; between two, one value, `trust`.
                "relation" => {
                    let lo = match self.constant(field("range")) {
                        V::Range { lo, .. } => V::Num(lo.unwrap_or(0.0)),
                        _ => V::Num(0.0),
                    };
                    let each = strs(field("between"))
                        .iter()
                        .find_map(|b| b.strip_prefix("each ").map(str::to_string));
                    match each {
                        Some(kind) => {
                            for who in self.things(&kind, None) {
                                self.vals.insert(format!("{who}.{id}"), lo.clone());
                            }
                        }
                        None => {
                            self.vals.insert(id.clone(), lo);
                        }
                    }
                }
                "fuse" => {
                    self.vals
                        .insert(format!("{id}.left"), self.constant(field("start")));
                    let lit = !story.has_tag(id, "unlit");
                    self.vals.insert(format!("{id}.lit"), V::Bool(lit));
                }
                "list" => {
                    let entries = field("holds")
                        .as_arr()
                        .unwrap_or(&[])
                        .iter()
                        .enumerate()
                        .map(|(i, e)| {
                            let mut e = entry(e);
                            // Text alone: `vampire_deaths#1`.
                            if e.id.is_empty() {
                                e.id = format!("{id}#{}", i + 1);
                            }
                            e
                        })
                        .collect();
                    self.lists.insert(id.clone(), entries);
                }
                _ => {}
            }
        }
        for (who, at) in &story.start_for {
            self.at.insert(who.clone(), at.clone());
        }
        // `:: vanguard [archetype]` with `stat hp: 14`: every one like it
        // has its own, from the start.
        for name in story.order.clone() {
            let p = &story.passages[&name];
            if !p.tags.iter().any(|t| t == "archetype") {
                continue;
            }
            let members: Vec<String> = story
                .decls
                .iter()
                .filter(|(_, d)| f(&d.fields, "like").as_str() == Some(name.as_str()))
                .map(|(id, _)| id.clone())
                .collect();
            for s in p
                .header
                .iter()
                .filter(|s| f(s, "declare").as_str() == Some("stat"))
            {
                let id = f(s, "id").as_str().unwrap_or("");
                let v = match self.constant(f(s, "range")) {
                    V::Range { lo, .. } => V::Num(lo.unwrap_or(0.0)),
                    v => v,
                };
                for m in &members {
                    self.vals.entry(format!("{m}.{id}")).or_insert(v.clone());
                }
            }
        }
        // What each stat was at the start: `heal` stops there.
        for (key, v) in &self.vals {
            if let Some(n) = v.num() {
                self.full.insert(key.clone(), n);
            }
        }
    }

    /// A value from a declaration, which is a constant: `no`, `3`, `2..=4`.
    fn constant(&self, v: &Value) -> V {
        match v {
            Value::Null => V::Null,
            Value::Bool(b) => V::Bool(*b),
            Value::Num(n) => V::Num(n.parse().unwrap_or(0.0)),
            Value::Str(s) if s == "nothing" || s == "nobody" => V::Null,
            Value::Str(s) => V::Id(s.clone()),
            Value::Obj(_) if v.get("range").is_some() => {
                let bounds = f(v, "range").as_arr().unwrap_or(&[]);
                let bound = |i: usize| bounds.get(i).and_then(|b| self.constant(b).num());
                V::Range {
                    lo: bound(0),
                    hi: bound(1),
                    inclusive: f(v, "inclusive") == &Value::Bool(true),
                }
            }
            Value::Obj(_) if v.get("str").is_some() => {
                V::Str(f(v, "str").as_str().unwrap_or("").to_string())
            }
            // `methods device, poison, fall`.
            Value::Arr(items) => V::List(items.iter().map(|i| self.constant(i)).collect()),
            _ => V::Null,
        }
    }

    // ------------------------------------------------------------ playing

    /// Begin at `passage`, or at the story's start, looking through `who`.
    /// Set a value before the reading starts: a lobby's choice (`state
    /// moderator: engine ~ chosen before start`).
    pub fn choose_setting(&mut self, name: &str, value: &str) {
        self.vals.insert(name.to_string(), V::Id(value.to_string()));
    }

    pub fn start(&mut self, passage: Option<&str>, who: Option<&str>) -> R<()> {
        self.begin_action();
        if let Some(who) = who {
            // Alone, with only `~ one per linker` seats to play: the first.
            self.pov = if self.order.is_empty() && self.is_per_linker(who) {
                self.seat_for(who, &[])
            } else {
                who.to_string()
            };
        }
        let passage = match passage {
            Some(p) => p.to_string(),
            None => self.story.start.clone(),
        };
        if !self.started {
            self.started = true;
            // `~ starts with {{ … }}`: each base's first facts.
            self.start_bases()?;
            let actor = self.pov.clone();
            self.fire(Event {
                on: "start",
                what: "",
                actor: &actor,
                before: false,
            })?;
        }
        self.enter(&passage, BTreeMap::new())?;
        // Alone, a pov with no start of its own (`start: oubliette for
        // roland`) begins where the story does: Ex 11's party, together.
        if self.order.is_empty() {
            let here = self.here().to_string();
            for p in self.story.povs.clone() {
                self.at.entry(p).or_insert_with(|| here.clone());
            }
        }
        // The log begins where play does.
        self.history = vec![Arc::new(self.snapshot())];
        Ok(())
    }

    /// Every action (`start`, `choose`, `answer`, `vote`) begins here: no
    /// work done, no passages entered, nothing noted.
    pub(super) fn begin_action(&mut self) {
        self.work = Work::default();
        self.trail.clear();
        self.noted.clear();
        self.waited = false;
    }

    /// Note something that happened, for the engine's events.
    pub(super) fn note(&mut self, kind: &'static str, data: Value) {
        self.noted.push((kind, data));
    }

    /// Every `measure`, worked out now, in the order written. One that
    /// cannot be worked out reads as nothing, so the rest still report.
    pub fn measures(&mut self) -> Vec<(String, V)> {
        let story = Arc::clone(&self.story);
        story
            .measures
            .iter()
            .map(|(name, e)| (name.clone(), self.eval(e).unwrap_or(V::Null)))
            .collect()
    }

    /// What was noted since the action began, oldest first.
    pub fn take_noted(&mut self) -> Vec<(&'static str, Value)> {
        std::mem::take(&mut self.noted)
    }

    /// The values the Inker marked `~ track`, by path: `leo.trust`,
    /// `crossed`. The engine reports how an action changed them.
    pub fn tracked(&self) -> BTreeMap<String, V> {
        let ids: Vec<&String> = self
            .story
            .decls
            .iter()
            .filter(|(_, d)| strs(f(&d.fields, "tags")).iter().any(|t| t == "track"))
            .map(|(id, _)| id)
            .collect();
        self.vals
            .iter()
            .filter(|(key, _)| {
                let last = key.rsplit('.').next().unwrap_or(key);
                ids.iter().any(|id| *id == *key || *id == last)
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// The passages the last action entered, in order: the pov's own.
    pub fn trail(&self) -> Vec<String> {
        self.trail_of(&self.pov)
    }

    /// The passages the last action entered for `who`, in order. Alone,
    /// every one, whoever the pov was then (a `lead` changes it).
    pub fn trail_of(&self, who: &str) -> Vec<String> {
        let alone = self.order.is_empty();
        self.trail
            .iter()
            .filter(|(w, _)| alone || w == who)
            .map(|(_, p)| p.clone())
            .collect()
    }

    /// How many times `who` has arrived at this passage, on the path the
    /// reading kept: in a cohort, their own arrivals; alone, `visits_to`.
    pub fn visits_by(&self, who: &str, passage: &str) -> u32 {
        if self.order.is_empty() {
            return self.visits_to(passage);
        }
        self.seat_visits
            .get(&(who.to_string(), passage.to_string()))
            .copied()
            .unwrap_or(0)
    }

    /// How many times the pov's side has arrived at this passage.
    pub fn visits_to(&self, passage: &str) -> u32 {
        self.visits.get(passage).copied().unwrap_or(0)
    }

    /// The story being played.
    pub fn story(&self) -> &Story {
        &self.story
    }

    /// What the last action did, against the step limit.
    pub fn work(&self) -> Work {
        self.work
    }

    /// The text shown since this was last called.
    pub fn take_output(&mut self) -> Vec<String> {
        self.take_text().iter().map(Para::plain).collect()
    }

    /// The text shown since this was last called, with its styles.
    pub fn take_text(&mut self) -> Vec<Para> {
        std::mem::take(&mut self.output)
    }

    /// A text field as it reads now: plain text, or `{"text": […]}` worked
    /// out.
    pub(super) fn text_of(&mut self, v: &Value) -> R<String> {
        Ok(self.text_para(v)?.plain())
    }

    /// A text field as it reads now, with its styles: `"*Wanted*: {who}"`.
    pub(super) fn text_para(&mut self, v: &Value) -> R<Para> {
        match v {
            Value::Str(s) => Ok(Para::plain_text(s.clone())),
            Value::Null => Ok(Para::default()),
            Value::Obj(_) if v.get("text").is_some() => {
                let mut out = Para::default();
                self.parts(f(v, "text"), &[], false, &mut out, &mut Vec::new())?;
                Ok(out)
            }
            other => {
                let v = self.eval(other)?;
                Ok(Para::plain_text(self.show(&v)))
            }
        }
    }

    /// A Link's label as the Linker reads it: its parts worked out now. A
    /// Link the interpreter made has a plain label.
    pub(super) fn label_of(&mut self, link: &Value) -> R<Para> {
        match f(link, "label") {
            Value::Str(s) => Ok(Para::plain_text(s.clone())),
            Value::Arr(_) => {
                let parts = f(link, "label").clone();
                Ok(self.paragraph(&parts, false)?.0)
            }
            _ => Ok(Para::default()),
        }
    }

    /// `she`, `he`, `they` or `it`: set (`set x.pronouns: she`), given
    /// (`~ pronouns she`), or `they`. `~ pronouns chosen` is the Linker's
    /// to set, and `they` until they do.
    fn pronouns(&self, id: &str) -> String {
        let set = self.vals.get(&format!("{id}.pronouns")).and_then(V::name);
        let given = self.story.field(id, "pronouns").as_str();
        match set.or(given) {
            Some(p @ ("she" | "he" | "it")) => p.to_string(),
            _ => "they".to_string(),
        }
    }

    /// The clock's last stop, if it has one: 5 for `clock: 0..=5`.
    fn last_stop(&self) -> Option<u32> {
        match self.constant(self.story.defaults.get("clock")?) {
            V::Range {
                hi: Some(hi),
                inclusive,
                ..
            } => Some(if inclusive { hi as u32 } else { hi as u32 - 1 }),
            _ => None,
        }
    }

    /// When the clock runs out, where everyone goes: the `[finale]` passage
    /// no Link leads to (Ex 1's `terminus`, not its `verdict`).
    fn finale(&self) -> Option<String> {
        let targets: std::collections::BTreeSet<&str> = self
            .story
            .passages
            .values()
            .flat_map(|p| p.body.iter().chain(p.header.iter()))
            .filter_map(|n| f(n, "target").as_str())
            .collect();
        let mut finales: Vec<&String> = self
            .story
            .passages
            .iter()
            .filter(|(name, p)| {
                p.tags.iter().any(|t| t == "finale") && !targets.contains(name.as_str())
            })
            .map(|(name, _)| name)
            .collect();
        finales.sort();
        finales.first().map(|f| f.to_string())
    }

    /// Is this the last stop, with a finale to go to when it ends?
    pub(super) fn finale_due(&self) -> bool {
        self.last_stop() == Some(self.when()) && self.finale().is_some()
    }

    /// The stop it is: `clock.now`.
    pub fn now(&self) -> u32 {
        self.chronon
    }

    /// Shared acts reached for and not yet settled.
    pub fn open_claims(&self) -> usize {
        self.claims.len()
    }

    /// Where the pov is.
    pub fn here(&self) -> &str {
        self.at.get(&self.pov).map_or("", String::as_str)
    }

    /// The place someone at `passage` stands in: the passage's own, or,
    /// for an act kept away from any place, where the act is done.
    fn stands(&self, passage: &str) -> String {
        if let Some(place) = self.encounter_place(passage) {
            return place;
        }
        match &self.acting_in {
            Some(place)
                if self.story.kind(place_of(passage)) != Some("place")
                    && self
                        .story
                        .passages
                        .get(passage)
                        .is_some_and(|p| p.tags.iter().any(|t| t == "act")) =>
            {
                place.clone()
            }
            _ => place_of(passage).to_string(),
        }
    }

    /// The Links the pov can take now, as `(id, label)`.
    pub fn choices(&mut self) -> R<Vec<(String, String)>> {
        Ok(self
            .offers()?
            .into_iter()
            .map(|(id, label)| (id, label.plain()))
            .collect())
    }

    /// The Links the pov can take now, with their labels styled.
    pub fn offers(&mut self) -> R<Vec<(String, Para)>> {
        let mut out = Vec::new();
        // A Linker who has locked in their move waits for the others; one
        // paused at an input answers it first.
        if self.waiting() || self.paused.is_some() {
            return Ok(out);
        }
        for link in self.links.clone() {
            // A fork is hidden: only an Inquest shows it.
            if link.get("inquest").is_some() {
                continue;
            }
            let shown = self.with_link(&link, |run| {
                Ok(if run.available(&link)? {
                    Some(run.label_of(&link)?)
                } else {
                    None
                })
            })?;
            if let Some(label) = shown {
                let id = f(&link, "id").as_str().unwrap_or("").to_string();
                out.push((id, label));
            }
        }
        Ok(out)
    }

    /// A Link with `~ at item here where: …` is one Link for each thing
    /// that fits, with `target` set to it: `lamp->here@lamp`. Any other
    /// Link is itself.
    fn expand(&mut self, link: &Value) -> R<Vec<Value>> {
        // `~ by ivo` names who does it, as `~ order ivo` does; `~ by ledge`
        // on a walk is the way.
        let by = f(link, "by").as_str().unwrap_or("");
        if matches!(self.story.kind(by), Some("character" | "npc")) && link.get("order").is_none() {
            let mut ordered = link.clone();
            if let Value::Obj(pairs) = &mut ordered {
                pairs.push(("order".into(), Value::str(by)));
            }
            return self.expand(&ordered);
        }
        let Some(at) = link.get("at") else {
            return Ok(vec![link.clone()]);
        };
        let kind = f(at, "kind").as_str().unwrap_or("").to_string();
        let place =
            (f(at, "here") == &Value::Bool(true)).then(|| place_of(self.here()).to_string());
        let mut targets = self.things(&kind, place.as_deref());
        let cond = f(at, "where").clone();
        if cond != Value::Null {
            targets = self.where_filter(targets, &cond)?;
        }
        let id = f(link, "id").as_str().unwrap_or("").to_string();
        Ok(targets
            .into_iter()
            .map(|t| {
                let mut one = link.clone();
                if let Value::Obj(pairs) = &mut one {
                    for (k, v) in pairs.iter_mut() {
                        if k == "id" {
                            *v = Value::str(format!("{id}@{t}"));
                        }
                    }
                    match pairs.iter_mut().find(|(k, _)| k == "with") {
                        Some((_, Value::Obj(with))) => {
                            with.retain(|(k, _)| k != "target");
                            with.push(("target".into(), Value::str(&t)));
                        }
                        _ => pairs.push(("with".into(), Value::obj([("target", Value::str(&t))]))),
                    }
                }
                one
            })
            .collect())
    }

    /// The things that pass a `where:` condition, `it` each in turn.
    pub(super) fn where_filter(&mut self, ids: Vec<String>, cond: &Value) -> R<Vec<String>> {
        let saved = self.locals.get("it").cloned();
        let mut out = Vec::new();
        for id in ids {
            self.locals
                .insert("it".into(), Local::Value(V::Id(id.clone())));
            match self.eval(cond) {
                Ok(v) if v.truthy() => out.push(id),
                Ok(_) => {}
                Err(e) => {
                    self.restore_local("it", saved);
                    return Err(e);
                }
            }
        }
        self.restore_local("it", saved);
        Ok(out)
    }

    fn restore_local(&mut self, name: &str, old: Option<Local>) {
        match old {
            Some(v) => {
                self.locals.insert(name.into(), v);
            }
            None => {
                self.locals.remove(name);
            }
        }
    }

    /// Work something out with a Link's `~ with` values in scope: its
    /// `target`, chiefly, for its label, its conditions and its effects.
    fn with_link<T>(&mut self, link: &Value, work: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        let params: Vec<(String, V)> = match f(link, "with") {
            Value::Obj(pairs) => {
                let mut out = Vec::new();
                for (k, v) in pairs {
                    out.push((k.clone(), self.param_value(v)?));
                }
                out
            }
            _ => return work(self),
        };
        let saved: Vec<(String, Option<Local>)> = params
            .iter()
            .map(|(k, _)| (k.clone(), self.locals.get(k).cloned()))
            .collect();
        for (k, v) in params {
            self.locals.insert(k, Local::Value(v));
        }
        let result = work(self);
        for (k, old) in saved {
            self.restore_local(&k, old);
        }
        result
    }

    /// The forks that stand in for the offered Link `link_id`, in the order
    /// written, as `(id, label)`. With `from`, asked from a later passage:
    /// only forks whose `~ inquest from` names it. A fork is there only
    /// while its offered Link is, and while its own conditions hold.
    pub fn forks(&mut self, link_id: &str, from: Option<&str>) -> R<Vec<(String, Para)>> {
        let mut out = Vec::new();
        if self.waiting() || self.paused.is_some() {
            return Ok(out);
        }
        let links = self.links.clone();
        let Some(offered) = links
            .iter()
            .find(|l| l.get("inquest").is_none() && f(l, "id").as_str() == Some(link_id))
        else {
            return Ok(out);
        };
        if !self.available(offered)? {
            return Ok(out);
        }
        let here = self.here().to_string();
        for link in &links {
            let Some(inquest) = link.get("inquest") else {
                continue;
            };
            if f(inquest, "stands_in_for").as_str() != Some(link_id) {
                continue;
            }
            let askable = match from {
                None => true,
                Some(nib) if nib == here => true,
                Some(nib) => strs(f(inquest, "from")).iter().any(|p| p == nib),
            };
            if askable && self.available(link)? {
                let id = f(link, "id").as_str().unwrap_or("").to_string();
                out.push((id, self.label_of(link)?));
            }
        }
        Ok(out)
    }

    /// Is any fork here to be had, asked from `from` (or from here)?
    pub fn any_forks(&mut self, from: Option<&str>) -> R<bool> {
        for (id, _) in self.offers()? {
            if !self.forks(&id, from)?.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Take a fork an Inquest showed.
    pub fn choose_fork(&mut self, id: &str, from: Option<&str>) -> R<()> {
        self.begin_action();
        let mut offered = Vec::new();
        for (link_id, _) in self.offers()? {
            offered.extend(self.forks(&link_id, from)?.into_iter().map(|(f, _)| f));
        }
        if !offered.iter().any(|f| f == id) {
            return Err(format!("no fork `{id}` can be taken here"));
        }
        let link = self
            .links
            .iter()
            .find(|l| f(l, "id").as_str() == Some(id))
            .cloned()
            .ok_or_else(|| format!("there is no fork `{id}` here"))?;
        self.take(&link)?;
        self.settle_deaths()?;
        self.enter_finale()
    }

    /// Take the available Link with this id.
    pub fn choose(&mut self, id: &str) -> R<()> {
        self.begin_action();
        if self
            .links
            .iter()
            .any(|l| f(l, "id").as_str() == Some(id) && l.get("inquest").is_some())
        {
            return Err(format!("`{id}` is a fork: only an Inquest takes it"));
        }
        let link = self
            .links
            .iter()
            .find(|l| f(l, "id").as_str() == Some(id))
            .cloned()
            .ok_or_else(|| format!("there is no Link `{id}` here"))?;
        if !self.with_link(&link, |run| run.available(&link))? {
            return Err(format!("the Link `{id}` is not available"));
        }
        // `~ after 5m`: it is taken by itself, when its time comes.
        if let Some(left) = self.due_in(&link).filter(|l| *l > 0) {
            return Err(format!(
                "the Link `{id}` is taken by itself, when its time comes ({}s from now)",
                left.div_ceil(1000)
            ));
        }
        let chooser = self.pov.clone();
        let doing = !matches!(
            f(&link, "kind").as_str(),
            Some("hint" | "switch" | "rewind")
        );
        self.take(&link)?;
        if doing {
            self.chose.insert(chooser);
        }
        self.settle_deaths()?;
        self.enter_finale()
    }

    fn available(&mut self, link: &Value) -> R<bool> {
        // A hint is offered only when it would tell something.
        if f(link, "kind").as_str() == Some("hint") && !self.may_hint()? {
            return Ok(false);
        }
        // An echo may look and learn, but take nothing and reach for nothing.
        if self.in_past() && (self.is_claim(link) || f(link, "act").as_str() == Some("take")) {
            return Ok(false);
        }
        // In an encounter: a party member's command, `~ by ivo`, once a
        // round under `~ one command each`, and not while he is down; an
        // act still cooling down is not offered.
        if let (Some(doer), Some(e)) = (f(link, "order").as_str(), self.encounter.as_ref()) {
            let doer = doer.to_string();
            let commands = self
                .story
                .passages
                .get(&e.passage)
                .and_then(|p| p.header.iter().find(|s| s.get("encounter").is_some()))
                .is_some_and(|s| f(s, "one_command_each") == &Value::Bool(true));
            if commands && !e.over && (e.commanded.contains(&doer) || e.round_ended) {
                return Ok(false);
            }
            if self.member(&V::Id(doer.clone()), "down")?.truthy() {
                return Ok(false);
            }
        }
        if let Some(act) = f(link, "act").as_str() {
            let doer = f(link, "order").as_str().unwrap_or(&self.pov).to_string();
            if self.cooling(&doer, act) {
                return Ok(false);
            }
        }
        // Already reached for, and waiting to be settled.
        if self.claimed(link) {
            return Ok(false);
        }
        // Each character is played by one Linker.
        if let Some(who) = f(link, "become").as_str() {
            if who != self.pov && self.order.iter().any(|o| o == who) {
                return Ok(false);
            }
        }
        if let Some(audience) = link.get("for").and_then(Value::as_arr) {
            let pov = self.pov.clone();
            let seated = self.order.is_empty() || self.order.contains(&pov);
            let fits = |w: &Value| match w.as_str() {
                Some("pov") => true,
                // `~ for cohort`: everyone at the table.
                Some("cohort") => seated,
                Some(w) => {
                    w == pov
                        || self.story.has_tag(&pov, w)
                        || self.story.kind(&pov) == Some(w)
                        || self.story.of(&pov) == Some(w)
                }
                None => false,
            };
            if !audience.iter().any(fits) {
                return Ok(false);
            }
            // `~ for guest where: it.alive`: and the one being served fits.
            let cond = f(link, "for_where").clone();
            if cond != Value::Null && self.where_filter(vec![pov], &cond)?.is_empty() {
                return Ok(false);
            }
        }
        for key in ["when", "hidden_until"] {
            let cond = f(link, key);
            if *cond != Value::Null && !self.eval(cond)?.truthy() {
                return Ok(false);
            }
        }
        // What the act requires, and how often it may be done.
        let doer = f(link, "order")
            .as_str()
            .map_or(self.pov.clone(), str::to_string);
        if !self.act_allowed(link, &doer)? {
            return Ok(false);
        }
        // `take x` is offered only while x is within reach.
        if f(link, "act").as_str() == Some("take") {
            if let Some(item) = f(link, "arg").as_str() {
                if !self.in_reach(item) {
                    return Ok(false);
                }
            }
        }
        let actor = f(link, "order")
            .as_str()
            .map_or(self.pov.clone(), str::to_string);
        let have = self.purse(&actor);
        // `observe: cost rest ~ min 1`; `dash: requires full vults`.
        if let (Some(min), Some(have)) = (f(link, "min").as_u64(), have) {
            if have < min as f64 {
                return Ok(false);
            }
        }
        if let Some(resource) = f(link, "requires_full").as_str() {
            if !self.is_full(&actor, resource) {
                return Ok(false);
            }
        }
        let payers = if self.paid_by_each(link)? {
            self.story.povs.clone()
        } else {
            vec![actor]
        };
        match self.cost(link)? {
            Some(cost) => Ok(payers
                .iter()
                .all(|p| self.purse(p).is_none_or(|have| have >= cost))),
            None => Ok(true),
        }
    }

    /// `cost 30 from each`: does the cost that applies fall on every pov?
    fn paid_by_each(&mut self, link: &Value) -> R<bool> {
        let mut each = false;
        for entry in f(link, "cost").as_arr().unwrap_or(&[]) {
            let when = f(entry, "when");
            if *when == Value::Null || self.eval(when)?.truthy() {
                each = f(entry, "from").as_str() == Some("each");
            }
        }
        Ok(each)
    }

    /// What a Link costs, in the resource acts spend: the last cost entry
    /// whose condition holds.
    /// `rest` costs whatever is left, which is always affordable.
    fn cost(&mut self, link: &Value) -> R<Option<f64>> {
        let mut cost = None;
        for entry in f(link, "cost").as_arr().unwrap_or(&[]) {
            let when = f(entry, "when");
            if *when == Value::Null || self.eval(when)?.truthy() {
                cost = Some(entry);
            }
        }
        Ok(cost.and_then(|c| match f(c, "amount") {
            Value::Num(n) => n.parse().ok(),
            _ => Some(0.0),
        }))
    }

    /// The resource acts spend: `default cost: vults`. Without one, acts
    /// cost nothing.
    pub(super) fn currency(&self) -> Option<String> {
        self.story
            .defaults
            .get("cost")
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    /// How much of the spent resource `who` has left.
    fn purse(&self, who: &str) -> Option<f64> {
        let currency = self.currency()?;
        self.vals.get(&format!("{who}.{currency}")).and_then(V::num)
    }

    /// Set how much of the spent resource `who` has left.
    fn set_purse(&mut self, who: &str, amount: f64) {
        if let Some(currency) = self.currency() {
            self.vals
                .insert(format!("{who}.{currency}"), V::Num(amount));
        }
    }

    /// Does `who` have as much of `resource` as it holds full, its declared
    /// value? `requires full vults`. Someone without it is not held back.
    pub(super) fn is_full(&self, who: &str, resource: &str) -> bool {
        let full = self.constant(self.story.field(resource, "value")).num();
        let have = self.vals.get(&format!("{who}.{resource}")).and_then(V::num);
        have.zip(full).is_none_or(|(h, f)| h >= f)
    }

    /// Is an item here: lying in this place, or held by an NPC who is?
    fn in_reach(&self, item: &str) -> bool {
        let here = self.here();
        let place = place_of(here);
        match self.holder.get(item) {
            Some(h) if h == here || h == place => true,
            Some(h) => self.story.kind(h) == Some("npc") && self.location(h) == place,
            None => false,
        }
    }

    /// Take a Link: a move or an ends-turn act in a world of stops is
    /// committed, a shared act with limited room is claimed, and anything
    /// else happens at once.
    fn take(&mut self, link: &Value) -> R<()> {
        if f(link, "kind").as_str() == Some("rewind") {
            return self.rewind_to(link);
        }
        // An echo moves through the past, one stop at a time.
        if self.in_past() && self.ends_turn(link) {
            return self.echo_moves(link);
        }
        if self.story.field("walk", "ends_turn") == &Value::Bool(true) && self.ends_turn(link) {
            if matches!(f(link, "kind").as_str(), Some("walk" | "stay")) {
                return self.commit(link, false);
            }
            // An act that ends the turn (`wind`) happens now; then the
            // Linker stays where they are.
            self.perform(link, false)?;
            let stay = Value::obj([("kind", Value::str("stay"))]);
            return self.commit(&stay, true);
        }
        if self.is_claim(link) {
            return self.claim(link);
        }
        self.perform(link, false)?;
        // `play burned`: an ending, once the action is done. No turn passes.
        if let Some(ending) = self.go_to.take() {
            return self.enter(&ending, BTreeMap::new());
        }
        // `clock: 0.. ~ each action`: whatever the Linker does is a turn.
        // Not a hint or a switch of pov, which are not done in the story,
        // nor a `pass`, which ended the turn itself; and not once the story
        // has ended, or is waiting on an answer.
        let free = matches!(
            f(link, "kind").as_str(),
            Some("hint" | "switch" | "pass" | "rewind")
        ) || f(link, "target").as_str() == Some("rewind")
            || self.reads_round(link);
        let playing = !self.in_past() && self.paused.is_none() && !self.links.is_empty();
        // `turn ends when pov.all.passed`: after any action, a pass too.
        // A `wait until` has already ended the turns it waited through.
        let over = playing
            && !self.waited
            && f(link, "target").as_str() != Some("rewind")
            && self.turn_is_over()?;
        // `~ one command each`: the round ends when every able member of
        // the party has given theirs, or the lead said `end round`.
        let commanded = playing && self.round_done()?;
        if over || commanded || (self.each_action() && !free && playing && !self.waited) {
            self.end_turn()?;
            if let Some(ending) = self.go_to.take() {
                return self.enter(&ending, BTreeMap::new());
            }
            if !self.show_resolve()? {
                self.relist()?;
            }
            return Ok(());
        }
        // A round ended by a `pass` that led somewhere else: its outcome.
        self.show_resolve()?;
        Ok(())
    }

    /// Does every action take a turn? `clock: 0.. ~ each action`.
    fn each_action(&self) -> bool {
        self.story.defaults.get("clock_each_action") == Some(&Value::Bool(true))
    }

    /// A scene or an ending an effect played outside any action (a test's
    /// `given:`, time passing): arrive there now.
    pub(crate) fn arrive_pending(&mut self) -> R<()> {
        if let Some(p) = self.go_to.take() {
            self.enter(&p, BTreeMap::new())?;
        }
        self.enter_finale()
    }

    /// `finale when: no guest where: it.alive and it.team != town`: at the
    /// start of each turn, the first `[finale]` (in source order) whose
    /// condition holds is due.
    fn check_finales(&mut self) -> R<()> {
        if self.finale_now.is_some() {
            return Ok(());
        }
        let story = Arc::clone(&self.story);
        for name in &story.order {
            let Some(p) = story.passages.get(name) else {
                continue;
            };
            let cond = p.header.iter().find_map(|s| s.get("finale_when"));
            if let Some(cond) = cond {
                if self.eval(cond)?.truthy() {
                    self.finale_now = Some(name.clone());
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// A finale due: every Linker seated goes there (alone, the pov).
    pub(super) fn enter_finale(&mut self) -> R<()> {
        let Some(finale) = self.finale_now.take() else {
            return Ok(());
        };
        if self.order.is_empty() {
            return self.enter(&finale, BTreeMap::new());
        }
        let served = self.pov.clone();
        for who in self.order.clone() {
            self.sit(&who)?;
            self.enter(&finale, BTreeMap::new())?;
        }
        self.sit(&served)
    }

    /// Pay what a Link costs, from whoever acts.
    fn pay(&mut self, link: &Value) -> R<()> {
        if self.in_past() {
            return Ok(()); // the past is already paid for
        }
        let actor = f(link, "order")
            .as_str()
            .map_or(self.pov.clone(), str::to_string);
        if let Some(cost) = self.cost(link)? {
            if self.paid_by_each(link)? {
                for p in self.story.povs.clone() {
                    if let Some(have) = self.purse(&p) {
                        self.set_purse(&p, have - cost);
                    }
                }
                return Ok(());
            }
            if f(link, "cost")
                .as_arr()
                .and_then(|c| c.last())
                .is_some_and(|c| f(c, "amount").as_str() == Some("rest"))
            {
                self.set_purse(&actor, 0.0);
            } else if let Some(have) = self.purse(&actor) {
                self.set_purse(&actor, have - cost);
            }
        }
        Ok(())
    }

    /// Do what a Link does, now. `paid`: its cost was taken when it was claimed.
    fn perform(&mut self, link: &Value, paid: bool) -> R<()> {
        if !paid {
            self.pay(link)?;
        }
        let pov = self.pov.clone();
        if !self.in_past() {
            let doer = f(link, "order").as_str().unwrap_or(&pov).to_string();
            self.record_use(link, &doer);
        }
        // An order: the other character acts, with the pov's ideas.
        if let Some(actor) = f(link, "order").as_str() {
            self.pov = actor.to_string();
        }
        let actor = self.pov.clone();
        // A settled claim brings its verdict; it still has to succeed.
        let (success, clashed) = match self.verdict.take() {
            Some((won, clashed)) => (won && self.attempt(link)?, clashed),
            None => (self.attempt(link)?, false),
        };
        self.vals.insert("attempt.success".into(), V::Bool(success));
        self.vals.insert("attempt.clashed".into(), V::Bool(clashed));
        if success && f(link, "act").as_str() == Some("drop") {
            if let Some(item) = f(link, "arg").as_str() {
                self.drop_item(item);
                self.fire(Event {
                    on: "drop",
                    what: item,
                    actor: &actor,
                    before: false,
                })?;
            }
        }
        if success && f(link, "kind").as_str() == Some("make") {
            if let Some(made) = f(link, "arg").as_str() {
                self.make(made)?;
                self.fire(Event {
                    on: "make",
                    what: made,
                    actor: &actor,
                    before: false,
                })?;
            }
        }
        if success && f(link, "act").as_str() == Some("take") {
            if let Some(item) = f(link, "arg").as_str() {
                if self.fire(Event {
                    on: "take",
                    what: item,
                    actor: &actor,
                    before: true,
                })? {
                    self.pov = pov;
                    return self.relist();
                }
                self.hold(item, &actor);
                self.fire(Event {
                    on: "take",
                    what: item,
                    actor: &actor,
                    before: false,
                })?;
            }
        }
        // A loud act is heard: `force`, `dash`, or a Link marked `~ loud`.
        let act = f(link, "act").as_str().unwrap_or("");
        // It wakes sleepers once its own passage has been told.
        let mut noise = None;
        if self.story.has_tag(act, "loud") || f(link, "loud") == &Value::Bool(true) {
            noise = Some(self.location(&actor));
            self.fire(Event {
                on: "loud",
                what: act,
                actor: &actor,
                before: false,
            })?;
        }
        // `~ consensus`: a vote, done when the turn ends (`votes.rs`); a
        // voter with more to choose stays.
        let voting = Self::consensus_of(link).is_some();
        let chosen_all = !voting || self.cast_vote(link);
        // The act being done: what `answer ben` answers with. In an
        // encounter, it is a command given, and its cooldown starts.
        self.acting = f(link, "act").as_str().map(str::to_string);
        if self.encounter.is_some() {
            let doer = f(link, "order").as_str().unwrap_or(&pov).to_string();
            if let Some(act) = self.acting.clone() {
                self.used_act(&doer, &act);
            }
            if link.get("order").is_some() || self.acting.is_some() {
                if let Some(e) = self.encounter.as_mut() {
                    e.commanded.insert(doer);
                }
            }
        }
        if !voting {
            let effects = f(link, "effects").as_arr().unwrap_or(&[]).to_vec();
            self.with_link(link, |run| {
                for effect in &effects {
                    run.apply(effect, &[])?;
                }
                Ok(())
            })?;
        }
        self.pov = self.leading.take().unwrap_or(pov);
        let target = if chosen_all {
            f(link, "target").as_str().unwrap_or("here").to_string()
        } else {
            "here".to_string()
        };
        let params = match f(link, "with") {
            Value::Obj(pairs) => {
                let mut out = BTreeMap::new();
                for (k, v) in pairs {
                    out.insert(k.clone(), self.param_value(v)?);
                }
                out
            }
            _ => BTreeMap::new(),
        };
        // `you.did(ask)`, for the NPCs who see it this turn; and in an
        // encounter, a move `~ as seduction`.
        if let Some(act) = f(link, "act").as_str() {
            self.did
                .entry(actor.clone())
                .or_default()
                .insert(act.to_string());
            self.did_with = params.clone();
            if self.encounter.is_some() {
                self.move_as(act);
            }
        }
        match f(link, "kind").as_str() {
            Some("walk") => {
                let to = self
                    .arrival(&target)
                    .ok_or_else(|| format!("there is nowhere to arrive at `{target}`"))?;
                // Crossing a way: `before` handlers may stop it.
                let way = f(link, "way").as_str().unwrap_or("").to_string();
                if !way.is_empty() {
                    let actor = self.pov.clone();
                    if self.fire(Event {
                        on: "cross",
                        what: &way,
                        actor: &actor,
                        before: true,
                    })? {
                        return self.relist();
                    }
                    self.fire(Event {
                        on: "cross",
                        what: &way,
                        actor: &actor,
                        before: false,
                    })?;
                }
                if self.story.field("walk", "ends_turn") == &Value::Bool(true) {
                    self.end_turn()?;
                }
                return self.enter(&to, BTreeMap::new());
            }
            Some("switch") => {
                let other = self.story.povs.iter().find(|p| **p != self.pov).cloned();
                self.pov = other.ok_or("`switch` needs a second pov")?;
                let at = self.here().to_string();
                return self.enter(&at, BTreeMap::new());
            }
            // With `turn ends when`, a pass says the pov is done, and the
            // turn ends when the condition says.
            Some("pass") if self.turn_ends_when().is_some() && !self.ends_turn(link) => {
                self.vals
                    .insert(format!("{}.passed", self.pov), V::Bool(true));
            }
            Some("pass") => self.end_turn()?,
            Some("hint") => self.give_hint()?,
            Some("inquest") => {
                return Err("Inquests are not supported by the interpreter yet".into())
            }
            _ => {}
        }
        if let Some(who) = f(link, "become").as_str() {
            // The seat now plays `who`.
            if let Some(seat) = self.order.iter_mut().find(|o| **o == self.pov) {
                *seat = who.to_string();
            }
            self.pov = who.to_string();
        }
        // A finale came due on the way (`finale when:`): the game is over,
        // and nobody goes where the Link led.
        let target = if self.finale_now.is_some() {
            "here".to_string()
        } else {
            target
        };
        match target.as_str() {
            "here" if self.finale_now.is_some() => {}
            "here" if self.leave_encounter().is_some() => {
                let place = self.leave_encounter().unwrap_or_default();
                self.encounter = None;
                let to = self.arrival(&place).unwrap_or(place);
                self.enter(&to, BTreeMap::new())?;
            }
            "here" => self.relist()?,
            "rewind" => self.begin_rewind()?,
            _ => {
                self.enter(&target, params)?;
                // `~ for cohort`: one Linker takes it for the whole table,
                // and everyone goes.
                let together = f(link, "for")
                    .as_arr()
                    .is_some_and(|a| a.iter().any(|w| w.as_str() == Some("cohort")));
                if together && !self.order.is_empty() {
                    self.everyone_to(&target)?;
                }
            }
        }
        if let Some(place) = noise {
            if self.loud_act(&place) {
                self.relist()?; // the woken change what is on offer
            }
        }
        // The tools it used, once it is done: one may break.
        if success && self.use_tools(link)? {
            self.relist()?;
        }
        Ok(())
    }

    /// Does the act succeed? A `check` must hold; a `chance` is rolled.
    fn attempt(&mut self, link: &Value) -> R<bool> {
        let act = f(link, "act").as_str().unwrap_or("");
        let check = match f(link, "check") {
            Value::Null => self.story.field(act, "check").clone(),
            c => c.clone(),
        };
        if check != Value::Null && !self.eval(&check)?.truthy() {
            return Ok(false);
        }
        // `chance might in 6`: roll a d6, succeed on the stat or under.
        if let Some(chance) = link.get("chance").and_then(Value::as_arr) {
            let stat = chance.first().and_then(Value::as_str).unwrap_or("");
            let sides = chance.get(2).and_then(Value::as_u64).unwrap_or(6);
            let need = self.name(stat)?.num().unwrap_or(0.0);
            return Ok(self.roll(sides) as f64 <= need);
        }
        Ok(true)
    }

    fn end_turn(&mut self) -> R<()> {
        // The votes cast this turn count now.
        self.settle_votes()?;
        self.chose.clear();
        let actor = self.pov.clone();
        self.fire(Event {
            on: "turn",
            what: "",
            actor: &actor,
            before: false,
        })?;
        self.note("turn_ended", Value::obj([("stop", num(self.chronon))]));
        // `on hour ends eleven`, before the clock moves on.
        self.periods_end()?;
        // The clock stops at its last stop: `clock: 0..=5`.
        let moved = self.last_stop().is_none_or(|last| self.chronon < last);
        if moved {
            self.chronon += 1;
        }
        let story = Arc::clone(&self.story);
        for id in story.ids_of("resource") {
            // `refill each chronon`, or `each turn`: a turn is a chronon.
            if matches!(
                story.field(&id, "refill").as_str(),
                Some("chronon" | "turn")
            ) {
                let full = self.constant(story.field(&id, "value"));
                for c in story.ids_of("character") {
                    self.vals.insert(format!("{c}.{id}"), full.clone());
                }
            }
        }
        // A new turn: a timed Link's time starts again, and nobody has
        // passed in it yet.
        self.offered_at.clear();
        // Only the people's: an Inker's own `gate.passed` is left alone.
        for who in story
            .ids_of("character")
            .into_iter()
            .chain(story.ids_of("npc"))
        {
            self.vals.remove(&format!("{who}.passed"));
        }
        // `on phase begins night`, `on turn begins`; then, is the game over?
        if moved {
            self.periods_begin()?;
            self.check_finales()?;
        } else if self.finale_now.is_none() && self.last_stop().is_some() {
            // The clock has run out: its finale, if it has one (Ex 5's
            // Harvest Fair, after the last month).
            self.finale_now = self.finale();
        }
        // What was waiting on the clock.
        self.run_timers()?;
        // In an encounter, the round ends with the opponent's threat.
        if self.encounter.as_ref().is_some_and(|e| !e.over) && self.in_encounter(self.here()) {
            self.resolve_round()?;
        }
        self.hinted.clear();
        // A fuse that was lit with `light` burns down by one each turn.
        for id in story.ids_of("fuse") {
            if self
                .vals
                .get(&format!("{id}.ticking"))
                .is_some_and(V::truthy)
            {
                self.burn(&id, 1.0)?;
            }
        }
        // Then everyone you are not playing takes their move, and the NPCs
        // note who they saw.
        self.agendas()?;
        self.did.clear();
        self.did_with.clear();
        self.look();
        self.history.push(Arc::new(self.snapshot()));
        Ok(())
    }

    /// Arrive at a passage: run its header, show its body, offer its Links.
    fn enter(&mut self, passage: &str, params: BTreeMap<String, V>) -> R<()> {
        let story = Arc::clone(&self.story);
        let p = story
            .passages
            .get(passage)
            .ok_or_else(|| format!("there is no passage `{passage}`"))?;
        self.work.entered += 1;
        if self.work.entered > MAX_ENTERED {
            return Err(format!(
                "this action entered more than {MAX_ENTERED} passages, the step limit; \
                 check for a `next:` that leads back where it came from"
            ));
        }
        self.trail.push((self.pov.clone(), passage.to_string()));
        // An encounter begins where the pov stands; leaving its passages
        // ends it.
        let is_act = p.tags.iter().any(|t| t == "act");
        if p.tags.iter().any(|t| t == "encounter") && !self.in_encounter(passage) {
            self.begin_encounter(passage)?;
        } else if self.encounter.is_some() && !self.in_encounter(passage) && !is_act {
            self.encounter = None;
        }
        let from = self.here().to_string();
        self.at.insert(self.pov.clone(), passage.to_string());
        *self.visits.entry(passage.to_string()).or_default() += 1;
        *self
            .seat_visits
            .entry((self.pov.clone(), passage.to_string()))
            .or_default() += 1;
        let actor = self.pov.clone();
        // An act is done where the pov is, wherever its passage is kept: a
        // spellbook's act does not take them to the spellbook.
        // An encounter's passages are in the place it began: going into
        // one is not going anywhere, and whoever follows stays there too.
        let to = if p.tags.iter().any(|t| t == "act") && !from.is_empty() {
            self.stands(&from)
        } else {
            self.stands(passage)
        };
        // An act kept in a lib, not a place: `here` is still where they are.
        self.acting_in = (story.kind(place_of(passage)) != Some("place")
            && p.tags.iter().any(|t| t == "act"))
        .then(|| to.clone());
        if place_of(&from) != to {
            if !from.is_empty() {
                self.fire(Event {
                    on: "leave",
                    what: place_of(&from),
                    actor: &actor,
                    before: false,
                })?;
                // Whoever `follows me` comes too, before the pov arrives.
                self.followers(place_of(&from), &to)?;
            }
            self.fire(Event {
                on: "enter",
                what: &to,
                actor: &actor,
                before: false,
            })?;
            if !from.is_empty() {
                self.fire(Event {
                    on: "move",
                    what: &actor,
                    actor: &actor,
                    before: false,
                })?;
            }
        }
        if p.tags.iter().any(|t| t == "act") {
            self.fire(Event {
                on: "act",
                what: passage,
                actor: &actor,
                before: false,
            })?;
        }
        // A cell, `dining@2`, is a place at a time: being there means it is stop 2.
        let cell_time = passage.rsplit_once('@').and_then(|(_, n)| n.parse().ok());
        if let Some(n) = cell_time.filter(|_| !self.in_past()) {
            self.chronon = n;
        }
        self.locals.clear();
        // The config's `let`s and `get`s, in scope everywhere; then the
        // Link's `~ with` values; then the passages this one belongs to.
        for stmt in story.config_lets.clone() {
            self.statement(&stmt)?;
        }
        self.locals
            .extend(params.into_iter().map(|(k, v)| (k, Local::Value(v))));
        self.parent_lets(passage)?;
        self.arrive(passage, &from, 0, None)
    }

    /// Run a passage's header from statement `start`, then show it and
    /// offer its Links. A header input pauses the arrival there until it is
    /// answered (see `inputs.rs`).
    fn arrive(
        &mut self,
        passage: &str,
        from: &str,
        start: usize,
        mut next: Option<String>,
    ) -> R<()> {
        let story = Arc::clone(&self.story);
        let p = &story.passages[passage];
        let from = from.to_string();
        let joining = self.table_arrival.take();
        if let Some(shared) = &joining {
            self.locals = shared.clone();
        }
        for (i, stmt) in p.header.iter().enumerate().skip(start) {
            // Joining the table: what was done for it is done. What is each
            // Linker's own is done again, for them: a statement about `me`
            // (`set me.role: top of my hand`), a `next:`, an input.
            if joining.is_some()
                && !inputs::is_input(stmt)
                && f(stmt, "setting").as_str() != Some("next")
                && !mentions_me(stmt)
            {
                continue;
            }
            if inputs::is_input(stmt) {
                self.asking.clear();
                self.answered.clear();
                let prompt = self.meet_input(stmt)?;
                self.output.push(prompt.into());
                self.links.clear();
                self.paused = Some(inputs::Paused {
                    passage: passage.to_string(),
                    from,
                    next_statement: i + 1,
                    next,
                });
                return Ok(());
            }
            if let Some(n) = self.statement(stmt)? {
                next = Some(n);
            }
        }
        self.asking.clear();
        self.answered.clear();
        let links = self.render(passage, false)?;
        if let Some(next) = next {
            return self.enter(&next, BTreeMap::new());
        }
        let now = self.here().to_string();
        if p.tags.iter().any(|t| t == "act") {
            if now == passage {
                // An act shows its result, and the pov is where they were.
                self.at.insert(self.pov.clone(), from.clone());
                self.relist()?;
            } else {
                // The act moved them: show where they are now.
                return self.enter(&now, BTreeMap::new());
            }
        } else {
            self.links = links;
            let more = self.standing_links()?;
            self.links.extend(more);
        }
        Ok(())
    }

    /// The passage a walk to `place` arrives at: the place's cell for the
    /// chronon it will be by then, or the place's own passage.
    fn arrival(&self, place: &str) -> Option<String> {
        let ends_turn = self.story.field("walk", "ends_turn") == &Value::Bool(true);
        self.arrival_at(place, self.when() + u32::from(ends_turn))
    }

    /// The passage for being at `place` at stop `when`: its cell, or the
    /// place's own passage.
    fn arrival_at(&self, place: &str, when: u32) -> Option<String> {
        let cell = format!("{place}@{when}");
        if self.story.passages.contains_key(&cell) {
            Some(cell)
        } else if self.story.field("walk", "ends_turn") == &Value::Bool(true) {
            // In a world of stops, you arrive at a time: a cell or nothing.
            None
        } else if self.story.passages.contains_key(place) {
            Some(place.to_string())
        } else {
            None
        }
    }

    /// Work out the Links on offer where the pov is, without showing anything:
    /// re-run the passage's `let`s, then render it quietly.
    fn relist(&mut self) -> R<()> {
        let at = self.here().to_string();
        self.asking.clear();
        self.locals.clear();
        // The config's `let`s and `get`s, as on arrival.
        for stmt in self.story.config_lets.clone() {
            self.statement(&stmt)?;
        }
        self.parent_lets(&at)?;
        self.lets_of(&at)?;
        self.links = self.render(&at, true)?;
        let more = self.standing_links()?;
        self.links.extend(more);
        Ok(())
    }

    /// A sub-Nib sees the `let`s of the passages it belongs to:
    /// `orrery:crank` sees those of `orrery`. Outermost first.
    fn parent_lets(&mut self, passage: &str) -> R<()> {
        let mut parents = Vec::new();
        let mut name = passage;
        while let Some((parent, _)) = name.rsplit_once(':') {
            parents.push(parent.to_string());
            name = parent;
        }
        for parent in parents.iter().rev() {
            self.lets_of(parent)?;
        }
        Ok(())
    }

    /// Run only the `let`s of a passage's header.
    fn lets_of(&mut self, passage: &str) -> R<()> {
        let header = self
            .story
            .passages
            .get(passage)
            .map(|p| p.header.clone())
            .unwrap_or_default();
        for stmt in header.iter().filter(|s| s.get("let").is_some()) {
            self.statement(stmt)?;
        }
        Ok(())
    }

    /// Links offered everywhere: the Links of `[lib everywhere]` passages,
    /// and a walk along each open way out of the pov's place.
    fn standing_links(&mut self) -> R<Vec<Value>> {
        let story = Arc::clone(&self.story);
        let mut links = Vec::new();
        // In a lobby, before play begins, and in an ending, after it,
        // nothing stands everywhere; nor in a prologue that is not a place
        // (Ex 1's is the lounge at stop 0, Ex 9's is the town above).
        let here_is_place = story.kind(place_of(self.here())) == Some("place");
        let in_lobby = story.passages.get(self.here()).is_some_and(|p| {
            p.tags.iter().any(|t| match t.as_str() {
                "lobby" | "ending" | "finale" | "epilogue" => true,
                "prologue" => !here_is_place,
                _ => false,
            })
        });
        if self.pov.is_empty() || in_lobby {
            return Ok(links);
        }
        let mut libs: Vec<&String> = story
            .passages
            .iter()
            .filter(|(_, p)| p.tags.iter().any(|t| t == "everywhere"))
            .map(|(n, _)| n)
            .collect();
        libs.sort();
        for lib in libs {
            links.extend(self.render(lib, true)?);
        }
        // In an encounter, the round's Links are the moves: no walks, takes
        // or recipes (running away is the encounter's own Link).
        if self.in_encounter(self.here()) {
            return Ok(links);
        }
        // In a world of stops, moving ends the turn: walk, dash, slip, stay.
        if story.field("walk", "ends_turn") == &Value::Bool(true) {
            links.extend(self.move_links()?);
            return Ok(links);
        }
        let here = place_of(self.here()).to_string();
        let walk_cost = story.field("walk", "cost").clone();
        for (way, from, to) in story.ways.clone() {
            if from != here {
                continue;
            }
            // A way `for npc` is closed to Linkers.
            if strs(story.field(&way, "for")).iter().any(|w| w == "npc") {
                continue;
            }
            if !way.is_empty() {
                if let Value::Obj(_) = story.field(&way, "open_when") {
                    let cond = story.field(&way, "open_when").clone();
                    if !self.eval(&cond)?.truthy() {
                        continue;
                    }
                } else if let Some(name) = story.field(&way, "open_when").as_str() {
                    if !self.name(name)?.truthy() {
                        continue;
                    }
                }
            }
            // No passage to arrive at (the last stop has passed): no walk.
            if self.arrival(&to).is_none() {
                continue;
            }
            // Two ways to the same place (the cage, and the cage rope): each
            // says which it is.
            let twin = story
                .ways
                .iter()
                .filter(|(w, a, b)| *a == here && *b == to && !w.is_empty())
                .count()
                > 1;
            let (label, id) = if twin {
                let by = match story.field(&way, "shown_as") {
                    Value::Null => way.clone(),
                    shown => self.text_now(shown).unwrap_or_else(|| way.clone()),
                };
                let taken = links
                    .iter()
                    .any(|l| f(l, "id").as_str() == Some(&format!("walk:{to}")));
                let id = if taken {
                    format!("walk:{to}#{way}")
                } else {
                    format!("walk:{to}")
                };
                (format!("Go to {} ({by})", self.label(&to)), id)
            } else {
                (format!("Go to {}", self.label(&to)), format!("walk:{to}"))
            };
            links.push(Value::obj([
                ("type", Value::str("link")),
                ("id", Value::str(id)),
                ("way", Value::str(way.clone())),
                ("label", Value::str(label)),
                ("target", Value::str(to)),
                ("kind", Value::str("walk")),
                ("act", Value::str("walk")),
                ("cost", walk_cost.clone()),
            ]));
        }
        links.extend(self.take_links()?);
        links.extend(self.make_links()?);
        Ok(links)
    }

    /// Run one header statement. Returns the passage named by `next:`.
    fn statement(&mut self, s: &Value) -> R<Option<String>> {
        if s.get("spreads").is_some() {
            self.spread(s)?;
            return Ok(None);
        }
        if let Some(name) = f(s, "let").as_str() {
            let when = f(s, "when");
            if *when == Value::Null || self.eval(when)?.truthy() {
                let value = f(s, "value");
                // `get` keeps the expression; `let` works it out now, once.
                let local = if f(s, "derived") == &Value::Bool(true) {
                    Local::Expr(value.clone())
                } else {
                    Local::Value(self.eval(value)?)
                };
                self.locals.insert(name.to_string(), local);
            }
        } else if let Some(text) = s.get("retell") {
            let once = s.get("once") == Some(&Value::Bool(true));
            self.retell_line(&text.clone(), once)?;
        } else if s.get("retelling").is_some() {
            // How a `[retell]` passage tells it: read by `{retold}`.
        } else if let Some(effect) = s.get("effect") {
            let clauses = f(s, "clauses").as_arr().unwrap_or(&[]).to_vec();
            self.apply(effect, &clauses)?;
        } else if let (Some(name), None, None) = (
            f(s, "checkpoint").as_str(),
            s.get("on_death_in"),
            s.get("on_death"),
        ) {
            self.reach_checkpoint(name);
        } else if f(s, "setting").as_str() == Some("next") {
            return Ok(f(s, "value").as_str().map(str::to_string));
        } else if let Some(check) = s.get("expect") {
            if !self.eval(check)?.truthy() {
                let why = f(s, "else").as_str().unwrap_or("an expect: check failed");
                self.failures.push(format!("{}: {why}", self.here()));
            }
        }
        Ok(None)
    }

    // ------------------------------------------------------------ rendering

    /// Show a passage's body and return its Links. With `quiet`, nothing is
    /// shown and nothing is used up: this only works out which Links are on
    /// offer now.
    fn render(&mut self, passage: &str, quiet: bool) -> R<Vec<Value>> {
        let story = Arc::clone(&self.story);
        let p = story
            .passages
            .get(passage)
            .ok_or_else(|| format!("there is no passage `{passage}`"))?;
        let first_visit = self.visits.get(passage).copied().unwrap_or(0) <= 1;
        // Whose words the engine writes here: the passage's own
        // `narration:` (a sub-Nib's is its passage's), else the embedding
        // passage's, else the config's.
        let before = self.telling.clone();
        self.telling = story
            .narration_of(passage)
            .or_else(|| before.clone())
            .or_else(|| story.narration.clone());
        let result = self.render_body(p, first_visit, quiet);
        self.telling = before;
        result
    }

    /// The body of a passage, block by block. An `[if]` chain is flat: a
    /// second `[if]` in the same chain starts it over, and `[else]` is the
    /// chain's. A `[quote]` or a `[redacted]` opens a block. `[end]` closes
    /// whatever opened last, the chain or the block, so an `[if]` inside a
    /// quote ends before the quote does, and a quote inside an `[if]`
    /// before the `[if]` does. Nothing inside a block or chain not shown is
    /// shown.
    fn render_body(&mut self, p: &Passage, first_visit: bool, quiet: bool) -> R<Vec<Value>> {
        /// What an open chain or block puts back when `[end]` closes it.
        struct Outside {
            chain: bool,
            outer: bool,
            show: bool,
            last_if: bool,
            quote: Option<prose::Quote>,
            hidden: bool,
        }
        let mut links = Vec::new();
        // Is the innermost block shown at all, and within it, is this part?
        let mut outer = true;
        let mut show = true;
        let mut last_if = true;
        let mut blocks: Vec<Outside> = Vec::new();
        // The quote being shown, and whether text is redacted here.
        let mut quote: Option<prose::Quote> = None;
        let mut hidden = false;
        let mut append = false;
        // `[after 2s]`, `[beat 2s]`: waits for the next paragraph shown. A
        // block that is not shown takes its pause with it.
        let mut pause: Option<prose::Pause> = None;
        let mut verse = false;
        for node in &p.body {
            match f(node, "type").as_str() {
                Some("modifier") => {
                    append = false;
                    verse = false;
                    for part in f(node, "parts").as_arr().unwrap_or(&[]) {
                        let when = f(part, "when");
                        let name = f(part, "name").as_str().unwrap_or("");
                        // An `[if]` begins a chain, unless one is open here.
                        let in_chain = blocks.last().is_some_and(|o| o.chain);
                        if matches!(name, "if" | "ifalways" | "unless" | "ifnever") && !in_chain {
                            blocks.push(Outside {
                                chain: true,
                                outer,
                                show,
                                last_if,
                                quote: quote.clone(),
                                hidden,
                            });
                            outer = show;
                        }
                        match name {
                            "if" | "ifalways" => {
                                last_if = self.eval(when)?.truthy();
                                show = outer && last_if;
                            }
                            "unless" | "ifnever" => {
                                last_if = !self.eval(when)?.truthy();
                                show = outer && last_if;
                            }
                            "else" => show = outer && !last_if,
                            "end" | "continue" | "cont" => match blocks.pop() {
                                Some(o) => {
                                    (outer, show, last_if) = (o.outer, o.show, o.last_if);
                                    (quote, hidden) = (o.quote, o.hidden);
                                }
                                None => {
                                    show = outer;
                                    last_if = true;
                                }
                            },
                            // `[if c; then e]`: e happens when the block is shown.
                            "then" if show && !quiet => self.apply(f(part, "effect"), &[])?,
                            "quote" => {
                                blocks.push(Outside {
                                    chain: false,
                                    outer,
                                    show,
                                    last_if,
                                    quote: quote.clone(),
                                    hidden,
                                });
                                (outer, last_if) = (show, true);
                                let by = match f(part, "by") {
                                    Value::Null => None,
                                    by => self.text_now(by),
                                };
                                quote = Some(prose::Quote {
                                    kind: f(part, "kind").as_str().unwrap_or("").to_string(),
                                    by,
                                    first: true,
                                });
                            }
                            "redacted" => {
                                let revealed = self.eval(f(part, "until"))?.truthy();
                                blocks.push(Outside {
                                    chain: false,
                                    outer,
                                    show,
                                    last_if,
                                    quote: quote.clone(),
                                    hidden,
                                });
                                (outer, last_if) = (show, true);
                                hidden = hidden || !revealed;
                            }
                            "once" => show = show && first_visit,
                            "append" => append = true,
                            name @ ("after" | "beat") => {
                                let kind = if name == "after" { "after" } else { "beat" };
                                // A bare `[beat]` is a beat of the runtime's own length.
                                pause = match f(part, "time").as_str() {
                                    Some(t) => prose::Pause::parse(t, kind),
                                    None => Some(prose::Pause { ms: 0, kind }),
                                };
                            }
                            "verse" => verse = true,
                            _ => {} // reveal: the runtime's, by its mode
                        }
                    }
                }
                Some("link") if show => links.extend(self.expand(node)?),
                Some("prose") | Some("speech") if show => {
                    let (lead, speech) = match f(node, "who").as_str() {
                        Some(who) => {
                            let (lead, speech) = self.cue(who, f(node, "direction").as_str())?;
                            (lead, Some(speech))
                        }
                        None => (Para::default(), None),
                    };
                    for (i, para) in f(node, "paragraphs")
                        .as_arr()
                        .unwrap_or(&[])
                        .iter()
                        .enumerate()
                    {
                        let mut text = Para::default();
                        if i == 0 {
                            text.extend(lead.clone());
                        }
                        // Every paragraph of a speech is the speaker's.
                        text.speech = speech.clone();
                        let kept = text.len();
                        self.line_start = kept;
                        let mut more = Vec::new();
                        self.parts(para, &[], quiet, &mut text, &mut more)?;
                        self.line_start = 0;
                        links.extend(more);
                        if quiet || text.is_blank() {
                            continue;
                        }
                        if hidden {
                            text.redact_from(kept);
                        }
                        text.pause = pause.take();
                        text.verse = verse;
                        match self.output.last_mut() {
                            Some(last) if append && i == 0 => {
                                last.push(" ", &[]);
                                if last.speech.is_none() {
                                    last.speech = text.speech.take();
                                }
                                last.extend(text);
                            }
                            _ => {
                                text.quote = quote.clone();
                                if let Some(q) = &mut quote {
                                    q.first = false;
                                }
                                self.output.push(text)
                            }
                        }
                    }
                    append = false;
                }
                // Not shown: its pause goes with it.
                Some("prose") | Some("speech") => pause = None,
                _ => {}
            }
        }
        Ok(links)
    }

    /// A speech cue: `Fenwick (to you): `, styled as `cue names:` and `cue
    /// directions:` say, every run of it `cue` (the direction `direction`
    /// too); and who speaks, for the paragraph's `speech`. A cue always names the speaker, the pov too: a
    /// witness's line reads "Martha Rudd: …" in a testimony told in the
    /// first person (decided 21 Nov 2026); `narration:` changes the words
    /// in prose only. A name is capitalised, being at the start of a line,
    /// unless it is `~ keep case`.
    fn cue(&mut self, who: &str, direction: Option<&str>) -> R<(Para, prose::Speech)> {
        let story = Arc::clone(&self.story);
        let id = if syntax_pov(who) {
            self.pov.clone()
        } else {
            who.to_string()
        };
        let styles = |of: &str| -> Vec<String> { strs(f(&story.cue, of)) };
        let (names, directions) = (styles("names"), styles("directions"));
        let marks = |list: &[String]| -> Vec<&'static str> {
            list.iter()
                .filter_map(|s| match s.as_str() {
                    "bold" => Some("bold"),
                    "italic" => Some("italic"),
                    _ => None,
                })
                .chain(["cue"])
                .collect()
        };
        let cased = |text: String, list: &[String]| -> String {
            if list.iter().any(|s| s == "upper") {
                text.to_uppercase()
            } else if list.iter().any(|s| s == "capital") {
                capital_first(&text)
            } else {
                text
            }
        };
        let mut lead = Para::default();
        let mut speech = prose::Speech {
            who: None,
            name: None,
            direction: direction.map(str::to_string),
        };
        if self.is_redacted(&id)? {
            let n = self.label(&id).chars().count();
            lead.push_bar(n, &marks(&names));
        } else {
            let name = self.label(&id);
            let name = if self.keeps_case(&id) {
                name
            } else {
                capital_first(&name)
            };
            lead.push(&cased(name.clone(), &names), &marks(&names));
            speech.who = Some(id.clone());
            speech.name = Some(name);
        }
        if let Some(d) = direction {
            lead.push(" ", &["cue"]);
            let mut style = marks(&directions);
            style.push("direction");
            lead.push(&cased(format!("({d})"), &directions), &style);
        }
        lead.push(": ", &["cue"]);
        Ok((lead, speech))
    }

    /// Is this thing's name redacted now: `~ redacted until c`, and not c?
    fn is_redacted(&mut self, id: &str) -> R<bool> {
        let until = self.story.field(id, "redacted_until").clone();
        Ok(until != Value::Null && !self.eval(&until)?.truthy())
    }

    /// `~ keep case`: never capitalised.
    fn keeps_case(&self, id: &str) -> bool {
        self.story.field(id, "keep_case") == &Value::Bool(true)
    }

    /// The pov, in the words `narration:` asks for: "you", or "I" at the
    /// start of a sentence and "me" elsewhere. `None` in the third person,
    /// or for anyone else: then the name.
    fn pov_word(&self, id: &str, at_start: bool) -> Option<String> {
        if id != self.pov {
            return None;
        }
        match self.telling.as_deref() {
            Some("second") => Some("you".into()),
            Some("first") if at_start => Some("I".into()),
            Some("first") => Some("me".into()),
            _ => None,
        }
    }

    /// One paragraph as text, and the Links of any passage it embeds.
    fn paragraph(&mut self, para: &Value, quiet: bool) -> R<(Para, Vec<Value>)> {
        let mut text = Para::default();
        let mut links = Vec::new();
        self.parts(para, &[], quiet, &mut text, &mut links)?;
        Ok((text, links))
    }

    /// Render parts into `text` in `style`: words, styled runs, values and
    /// inserts.
    fn parts(
        &mut self,
        parts: &Value,
        style: &[&'static str],
        quiet: bool,
        text: &mut Para,
        links: &mut Vec<Value>,
    ) -> R<()> {
        for part in parts.as_arr().unwrap_or(&[]) {
            if let Some(s) = part.as_str() {
                text.push(s, style);
                continue;
            }
            if let Some(styles) = part.get("style").and_then(Value::as_arr) {
                let mut inner: Vec<&'static str> = style.to_vec();
                for s in styles {
                    match s.as_str() {
                        Some("italic") => inner.push("italic"),
                        Some("bold") => inner.push("bold"),
                        _ => {}
                    }
                }
                self.parts(f(part, "parts"), &inner, quiet, text, links)?;
                continue;
            }
            if let Some(v) = part.get("value") {
                // `{all leo.aka}`: every name, not one picked.
                let all = f(part, "all") == &Value::Bool(true);
                let v = match (quiet, all, v.get("get").and_then(Value::as_arr)) {
                    (true, ..) => V::Null,
                    (false, true, Some([who, aka])) if aka.as_str() == Some("aka") => {
                        let who = self.who(who)?;
                        V::List(
                            strs(self.story.field(&who, "aka"))
                                .into_iter()
                                .map(V::Str)
                                .collect(),
                        )
                    }
                    _ => self.eval(v)?,
                };
                let at_start = text.at_sentence_start(self.line_start);
                if let V::Id(id) = &v {
                    if self.is_redacted(id)? {
                        let n = self.label(id).chars().count();
                        text.push_bar(n, style);
                        continue;
                    }
                }
                let (shown, keep) = match &v {
                    V::Id(id) => (
                        self.pov_word(id, at_start).unwrap_or_else(|| self.show(&v)),
                        self.keeps_case(id),
                    ),
                    _ => (self.show(&v), false),
                };
                // A name at the start of a sentence is capitalised.
                let named = matches!(v, V::Id(_) | V::List(_) | V::Str(_));
                let shown = if at_start && named && !keep {
                    capital_first(&shown)
                } else {
                    shown
                };
                text.push(&shown, style);
                continue;
            }
            match f(part, "insert").as_str().unwrap_or("") {
                // `{redacted "TEN" until telegram.dry}`: a bar until c.
                "redacted" => {
                    let revealed = self.eval(f(part, "until"))?.truthy();
                    let mut inner = Para::default();
                    let mut more = Vec::new();
                    self.parts(f(part, "text"), style, quiet, &mut inner, &mut more)?;
                    links.extend(more);
                    if revealed {
                        text.extend(inner);
                    } else {
                        text.push_bar(inner.len(), style);
                    }
                }
                "embed" => {
                    let nib = f(part, "nib").as_str().unwrap_or("").to_string();
                    // An embedded passage brings its own `let`s with it.
                    self.lets_of(&nib)?;
                    let more = self.render(&nib, quiet)?;
                    links.extend(more);
                }
                // `{present linker}`: the name of whoever is reading.
                "present linker" => {
                    let name = self.label(&self.pov.clone());
                    text.push(&name, style);
                }
                "present" => {
                    let here = place_of(self.here()).to_string();
                    let who: Vec<String> = self
                        .story
                        .ids_of("npc")
                        .into_iter()
                        .filter(|n| self.place.get(n).is_some_and(|p| *p == here))
                        .map(|n| self.label(&n))
                        .collect();
                    // The Linkers here, then the NPCs.
                    let mut linkers: Vec<String> = self
                        .linkers_here(&here)
                        .iter()
                        .map(|l| self.label(l))
                        .collect();
                    linkers.extend(who);
                    text.push(&linkers.join(", "), style);
                }
                "passers" => {
                    let key = (self.when(), place_of(self.here()).to_string());
                    let names: Vec<String> = self
                        .passed
                        .get(&key)
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .map(|w| self.label(w))
                        .collect();
                    text.push(&names.join(" and "), style);
                }
                kind if kind == "accuse" || kind == "ballot" || kind.ends_with(" input") => {
                    let prompt = self.meet_input(part)?;
                    if !quiet {
                        text.push(&prompt, style);
                    }
                }
                "ballots" => {
                    let tally = self.ballots_text();
                    text.push(&tally, style);
                }
                // `{known about: you ~ in dossier ~ with times}`,
                // `{contradictions ~ in notebook}`: a line each.
                "known about" | "contradictions" => {
                    let base = f(part, "in").as_str().unwrap_or("knows").to_string();
                    let lines = if f(part, "insert").as_str() == Some("contradictions") {
                        self.contradiction_lines(&base)?
                    } else {
                        let about = f(part, "about").clone();
                        let times = f(part, "with_times") == &Value::Bool(true);
                        self.known_about(&about, &base, times)?
                    };
                    if !quiet {
                        let lines = lines.iter().map(String::as_str).map(Para::plain_text);
                        self.block_out(text, lines.collect());
                    }
                }
                "note" => {
                    let prompt = self.meet_input(part)?;
                    if !quiet {
                        text.push(&prompt, style);
                    }
                }
                // `{retold}`: the retelling, a paragraph each.
                "retold" => {
                    if !quiet {
                        let lines = self.retelling();
                        let lines = lines.iter().map(String::as_str).map(Para::plain_text);
                        self.block_out(text, lines.collect());
                    }
                }
                "claimants" => {
                    let names = if self.claimants.is_empty() {
                        String::from("Someone")
                    } else {
                        self.claimants.clone()
                    };
                    text.push(&names, style);
                }
                // `{list hand of each guest}`: everyone's pile, a line each.
                "list" if part.get("of_each").is_some() => {
                    let pile = f(part, "list").as_str().unwrap_or("").to_string();
                    let kind = f(part, "of_each").as_str().unwrap_or("").to_string();
                    let lines = self.piles_text(&pile, &kind);
                    if !quiet {
                        let lines = lines.iter().map(String::as_str).map(Para::plain_text);
                        self.block_out(text, lines.collect());
                    }
                }
                "list" => {
                    let name = f(part, "list").as_str().unwrap_or("");
                    // `{list burning_near}`: a `let` that holds a list.
                    let entries = match self.lists.get(name).cloned() {
                        Some(entries) => entries,
                        None => match self.name(name)? {
                            V::List(items) => items
                                .iter()
                                .filter_map(|i| i.name())
                                .map(|id| Entry {
                                    id: id.to_string(),
                                    label: None,
                                    mark: None,
                                    struck: false,
                                })
                                .collect(),
                            _ => Vec::new(),
                        },
                    };
                    let mut lines: Vec<Para> = Vec::new();
                    let list = name.to_string();
                    for e in entries {
                        let mut label = match &e.label {
                            Some(text) => self.text_para(text)?,
                            None if self.is_redacted(&e.id)? => {
                                let mut bar = Para::default();
                                bar.push_bar(self.label(&e.id).chars().count(), &[]);
                                bar
                            }
                            // A list's entries are shown as written, not as sentences.
                            None => Para::plain_text(self.label(&e.id)),
                        };
                        if let Some(mark) = &e.mark {
                            label.push(&format!(" ({mark})"), &[]);
                        }
                        // A struck entry is struck all through.
                        let mut line = Para {
                            item: Some(prose::Item {
                                list: list.clone(),
                                mark: e.mark.clone(),
                                struck: e.struck,
                            }),
                            ..Para::default()
                        };
                        for span in label.runs {
                            let mut style = span.style.clone();
                            if e.struck {
                                style.push("strikethrough");
                            }
                            line.push(&span.text, &style);
                        }
                        lines.push(line);
                    }
                    if !quiet {
                        self.block_out(text, lines);
                    }
                }
                // Sounds, images, inputs and the like have no text of their own.
                _ => {}
            }
        }
        Ok(())
    }

    /// Paragraphs an insert shows whole (`{list …}`, `{retold}`): the
    /// words before it in its paragraph come first, as a paragraph of their
    /// own, and the rest of the paragraph after.
    fn block_out(&mut self, text: &mut Para, lines: Vec<Para>) {
        if !text.is_blank() {
            let keep = Para {
                speech: text.speech.clone(),
                ..Para::default()
            };
            let mut before = std::mem::replace(text, keep);
            before.trim_end();
            self.output.push(before);
        }
        self.output.extend(lines);
    }

    /// How a value reads in the story: an id reads as its label, a list as
    /// "a, b and c", and a number of a thousand or more with `'` marks.
    fn show(&self, v: &V) -> String {
        match v {
            V::Id(id) => self.label(id),
            V::List(items) => {
                // Several of a counted item read as one: "two staves".
                let mut shown: Vec<String> = Vec::new();
                let mut done: Vec<&str> = Vec::new();
                for i in items {
                    let of = i.name().and_then(|id| self.story.of(id));
                    match of {
                        Some(of) if done.contains(&of) => continue,
                        Some(of) => {
                            done.push(of);
                            let n = items
                                .iter()
                                .filter(|j| j.name().and_then(|id| self.story.of(id)) == Some(of))
                                .count();
                            shown.push(if n == 1 {
                                self.show(i)
                            } else {
                                self.several(of, n)
                            });
                        }
                        None => shown.push(self.show(i)),
                    }
                }
                match shown.split_last() {
                    None => String::new(),
                    Some((last, [])) => last.clone(),
                    Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
                }
            }
            V::Num(n) if n.fract() == 0.0 && n.abs() >= 1000.0 && n.abs() < 1e15 => {
                let digits = (n.abs() as i64).to_string();
                let mut out = String::new();
                for (i, d) in digits.chars().enumerate() {
                    if i > 0 && (digits.len() - i).is_multiple_of(3) {
                        out.push('\'');
                    }
                    out.push(d);
                }
                if *n < 0.0 {
                    format!("-{out}")
                } else {
                    out
                }
            }
            other => other.to_string(),
        }
    }

    /// A thing's name as the reader knows it: what it is `shown as` until a
    /// `reveal`, then its name. `{marge}` and `@marge` read this.
    fn label(&self, id: &str) -> String {
        // `set first_voter.shown_as: victim.name`: a face worn.
        match self.vals.get(&format!("{id}.shown_as")) {
            // Someone else's face is their own name, never theirs in turn.
            Some(V::Id(other)) => return self.real_name(other),
            Some(V::Null) | None => {}
            Some(face) => return self.show(face),
        }
        let shown_as = self.story.field(id, "shown_as");
        let revealed = self
            .vals
            .get(&format!("{id}.revealed"))
            .is_some_and(V::truthy);
        if *shown_as != Value::Null && !revealed {
            return self.text_now(shown_as).unwrap_or_else(|| id.to_string());
        }
        self.real_name(id)
    }

    /// Text worked out on a copy of the run, for a `&self` caller: showing
    /// a name changes nothing.
    pub(super) fn text_now(&self, v: &Value) -> Option<String> {
        match v {
            Value::Str(s) => Some(s.clone()),
            other => self.clone().text_of(other).ok(),
        }
    }

    /// A thing's own name, revealed or not: `{marge.name}`.
    fn real_name(&self, id: &str) -> String {
        if let Some(name) = self.vals.get(&format!("{id}.name")) {
            return name.to_string();
        }
        match self.story.field(id, "label") {
            Value::Str(label) => label.clone(),
            // A label with braces is worked out each time it is shown; on a
            // copy, since showing a name changes nothing.
            text @ Value::Obj(_) => {
                let text = text.clone();
                self.clone()
                    .text_of(&text)
                    .unwrap_or_else(|_| id.to_string())
            }
            _ => id.to_string(),
        }
    }

    // ------------------------------------------------------------ effects

    /// Apply one effect. `clauses` are the `~` lines of a block form such as
    /// `add to charges:`.
    fn apply(&mut self, e: &Value, clauses: &[Value]) -> R<()> {
        if e.get("stretch").is_some() {
            return Ok(()); // a v0.6 effect, not run yet
        }
        if self.in_past() && !self.echo_may(e) {
            return Ok(()); // an echo changes nothing
        }
        let when = f(e, "when");
        if *when != Value::Null && !self.eval(when)?.truthy() {
            return Ok(());
        }
        if f(e, "once") == &Value::Bool(true) && !self.once.insert(e.to_string()) {
            return Ok(());
        }
        // `~ after 2 turns`, `~ for 4 turns`: see `timers.rs`.
        if let Some(n) = e.get("delay") {
            let turns = self.turns(n)?;
            self.delay(e, turns);
            return Ok(());
        }
        if let Some(n) = e.get("lasts") {
            let turns = self.turns(n)?;
            return self.last(e, turns, clauses);
        }
        let args = f(e, "args").as_arr().unwrap_or(&[]).to_vec();
        let word = |i: usize| {
            args.get(i)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let pov = self.pov.clone();
        match f(e, "do").as_str().unwrap_or("") {
            // `reveal marge`: from now on she reads as her name.
            "reveal" => {
                let who = self.who(args.first().unwrap_or(&Value::Null))?;
                self.vals.insert(format!("{who}.revealed"), V::Bool(true));
            }
            "learn" => {
                let clue = word(0);
                if self
                    .knows
                    .entry(pov.clone())
                    .or_default()
                    .insert(clue.clone())
                {
                    self.fire(Event {
                        on: "learn",
                        what: &clue,
                        actor: &pov,
                        before: false,
                    })?;
                }
            }
            // `teach you self.lore`: a fact by name, or a name for one.
            "teach" => {
                let who = self.who(&args[0])?;
                let what = match args.get(1).and_then(Value::as_str) {
                    Some(name) if !self.locals.contains_key(name) => name.to_string(),
                    _ => self
                        .eval(args.get(1).unwrap_or(&Value::Null))?
                        .name()
                        .unwrap_or("")
                        .to_string(),
                };
                if !what.is_empty() {
                    self.knows.entry(who).or_default().insert(what);
                }
            }
            // `heal target 4`: hp back, up to what it was at the start.
            "heal" => {
                let by = match args.get(1) {
                    Some(n) => self.eval(n)?.num().unwrap_or(1.0),
                    None => 1.0,
                };
                for who in self.targets(&args[..args.len().min(1)], &pov)? {
                    let key = format!("{who}.hp");
                    let have = self.vals.get(&key).and_then(V::num).unwrap_or(0.0);
                    let full = self.full.get(&key).copied().unwrap_or(have + by);
                    self.vals.insert(key, V::Num((have + by).min(full)));
                    self.vals.remove(&format!("{who}.dead"));
                }
            }
            // `revive target`: up again from down, with half their hp.
            "revive" => {
                for who in self.targets(&args[..args.len().min(1)], &pov)? {
                    let key = format!("{who}.hp");
                    let full = self.full.get(&key).copied().unwrap_or(2.0);
                    let have = self.vals.get(&key).and_then(V::num).unwrap_or(0.0);
                    self.vals
                        .insert(key, V::Num(have.max((full / 2.0).floor().max(1.0))));
                    self.vals.remove(&format!("{who}.dead"));
                }
            }
            // `lead ivo`: the lead passes to someone else; the pov changes,
            // and stays changed once the Link's effects are done.
            "lead" => {
                let who = self.who(args.first().unwrap_or(&Value::Null))?;
                if !self.story.povs.contains(&who) {
                    return Err(format!("`lead {who}`: `{who}` is not one of the povs"));
                }
                if !self.at.contains_key(&who) {
                    let here = self.here().to_string();
                    self.at.insert(who.clone(), here);
                }
                self.pov = who.clone();
                self.leading = Some(who);
            }
            // `gain salt 2`: a resource. `gain stave 2`: that many of a
            // counted item. `gain tally`: an item.
            "gain" if matches!(self.story.kind(&word(0)), Some("resource" | "stat")) => {
                let key = format!("{pov}.{}", word(0));
                self.change_one("raise", key, &args)?;
            }
            "gain" if self.story.counted(&word(0)) => {
                let n = match args.get(1) {
                    Some(n) => self.eval(n)?.num().unwrap_or(1.0) as usize,
                    None => 1,
                };
                for item in self.spare_of(&word(0), n) {
                    self.hold(&item, &pov);
                }
            }
            "gain" => {
                for item in self.items_named(args.first().unwrap_or(&Value::Null))? {
                    self.hold(&item, &pov);
                }
            }
            // `give one(item, in: here) to gleaner`, `give target to me`.
            "give" => {
                let who = self.who(args.last().unwrap_or(&Value::Null))?;
                for item in self.items_named(args.first().unwrap_or(&Value::Null))? {
                    self.hold(&item, &who);
                }
            }
            // `lose stave 2`: that many of a counted item the pov holds.
            "lose" if self.story.counted(&word(0)) => {
                let n = match args.get(1) {
                    Some(n) => self.eval(n)?.num().unwrap_or(1.0) as usize,
                    None => 1,
                };
                for item in self.held_of(&word(0), n) {
                    self.destroy_item(&item);
                }
            }
            // `lose pawl`: an item is used up.
            "lose" if self.story.kind(&word(0)) == Some("item") => self.destroy_item(&word(0)),
            "lose" => {
                let key = format!("{pov}.{}", word(0));
                let left = match args.get(1) {
                    Some(Value::Str(s)) if s == "rest" => 0.0,
                    Some(n) => {
                        self.vals.get(&key).and_then(V::num).unwrap_or(0.0)
                            - self.eval(n)?.num().unwrap_or(0.0)
                    }
                    None => 0.0,
                };
                self.vals.insert(key, V::Num(left.max(0.0)));
            }
            "set" => {
                let v = self.eval(f(e, "value"))?;
                // Setting a local pins it: a `get` set to 2 is 2 from then on,
                // and every `get` that reads it sees 2.
                if let Some(name) = f(e, "target")
                    .as_str()
                    .filter(|n| self.locals.contains_key(*n))
                {
                    self.locals.insert(name.to_string(), Local::Value(v));
                    return Ok(());
                }
                // `set due.alive: no`, where `due` is a list: each of them.
                for key in self.paths(f(e, "target"))? {
                    self.vals.insert(key.clone(), v.clone());
                    self.fire(Event {
                        on: "set",
                        what: &key,
                        actor: &pov,
                        before: false,
                    })?;
                }
            }
            "raise" | "lower" | "toggle" => {
                self.change(f(e, "do").as_str().unwrap_or(""), &args)?
            }
            "add" => self.add(&args, clauses)?,
            "remove" | "strikethrough" => {
                let (item, list) = (word(0), word(2));
                let entries = self
                    .lists
                    .get_mut(&list)
                    .ok_or_else(|| format!("there is no list `{list}`"))?;
                if f(e, "do").as_str() == Some("remove") {
                    entries.retain(|en| en.id != item);
                } else {
                    for en in entries.iter_mut().filter(|en| en.id == item) {
                        en.struck = true;
                    }
                }
            }
            // `move each found to it.owner.keepsake`.
            "move" if args.first().and_then(Value::as_str) == Some("each") => {
                let to = args.last().cloned().unwrap_or(Value::Null);
                self.move_each(&args.get(1).cloned().unwrap_or(Value::Null), &to)?;
            }
            // `move taken to first_voter.loot`: a card to a pile.
            "move"
                if args
                    .last()
                    .and_then(|a| a.get("get"))
                    .and_then(Value::as_arr)
                    .and_then(|p| p.last())
                    .and_then(Value::as_str)
                    .is_some_and(|p| self.story.kind(p) == Some("pile")) =>
            {
                let card = match self.eval(&args[0])? {
                    V::Null => return Ok(()),
                    v => v.name().unwrap_or("").to_string(),
                };
                self.move_card(&card, args.last().unwrap_or(&Value::Null))?;
            }
            // `shuffle roles`, `deal 1 from roles to each hand` (cards.rs).
            "shuffle" => self.shuffle(&word(0))?,
            "deal" => {
                let n = self
                    .eval(args.first().unwrap_or(&Value::Null))?
                    .num()
                    .unwrap_or(1.0) as usize;
                let deck = word(2);
                let pile = word(args.len() - 1);
                self.deal(n, &deck, &pile)?;
            }
            "move" => {
                let who = self.who(&args[0])?;
                // `move thwaite to nearest(…)`: measured from thwaite.
                let Some(to) = self.move_target(&who, args.last().unwrap_or(&Value::Null))? else {
                    return Ok(()); // nowhere to go
                };
                if self.story.kind(&who) == Some("character") {
                    self.at.insert(who, to);
                } else {
                    self.place.insert(who, to);
                }
            }
            "light" => {
                self.vals.insert(format!("{}.lit", word(0)), V::Bool(true));
                self.vals
                    .insert(format!("{}.ticking", word(0)), V::Bool(true));
            }
            "burn" => {
                let n = args
                    .get(1)
                    .map_or(Ok(V::Num(1.0)), |a| self.eval(a))?
                    .num()
                    .unwrap_or(1.0);
                self.burn(&word(0), n)?;
            }
            // `destroy all(item, in: ablaze, where: it.burns)`: each of them.
            "destroy" => {
                for item in self.items_named(args.first().unwrap_or(&Value::Null))? {
                    self.destroy_item(&item);
                }
            }
            // `answer ben`: the act being done answers his threat.
            "answer" => {
                let opp = self.who(args.first().unwrap_or(&Value::Null))?;
                let act = self.acting.clone();
                self.answer_threat(&opp, act.as_deref());
            }
            // `unleash klaxon`, `unleash carols_question ~ by carol ~
            // instead of ben`.
            "unleash" => {
                let by = f(e, "by").as_str().map(str::to_string);
                let instead = f(e, "instead_of").as_str().map(str::to_string);
                self.unleash(&word(0), by, instead)?;
            }
            // Counters, and what the Linkers do to the opponent (encounter.rs).
            "prevent" | "block" | "cover" | "absorb" | "pin" | "skip" | "end" => {
                self.counter(f(e, "do").as_str().unwrap_or(""), &args)?
            }
            // `take heart`: whoever acts, in a threat the opponent.
            // `take nearest(offering, …)`: by the opponent in an encounter,
            // the NPC in its own agenda, else the pov.
            "take" => {
                let taker = match (self.locals.get("actor"), self.locals.get("self")) {
                    (Some(Local::Value(V::Id(a))), _) => a.clone(),
                    (_, Some(Local::Value(V::Id(npc)))) if self.story.kind(npc) == Some("npc") => {
                        npc.clone()
                    }
                    _ => pov.clone(),
                };
                for item in self.items_named(args.first().unwrap_or(&Value::Null))? {
                    self.hold(&item, &taker);
                }
            }
            // `wound target 1`: with `hp`, it costs that many; none left is
            // death.
            // `wound target 3 ~ type ion`: hp, less what its resistances
            // take off. With `resource hp`, none left is death (Ex 2); an
            // `hp` stat that runs out is down, until healed or revived.
            "wound"
                if self.story.kind("hp") == Some("resource")
                    || self
                        .targets(&args[..args.len().min(1)], &pov)?
                        .iter()
                        .any(|w| self.vals.contains_key(&format!("{w}.hp"))) =>
            {
                let base = match args.get(1) {
                    Some(n) => self.eval(n)?.num().unwrap_or(1.0),
                    None => 1.0,
                };
                let types = strs(f(e, "type"));
                let deadly = self.story.kind("hp") == Some("resource");
                for who in self.targets(&args[..args.len().min(1)], &pov)? {
                    self.vals.insert(format!("{who}.wounded"), V::Bool(true));
                    let key = format!("{who}.hp");
                    let Some(hp) = self.vals.get(&key).and_then(V::num) else {
                        continue;
                    };
                    let by = self.harm(&who, base, &types)?;
                    self.vals.insert(key, V::Num((hp - by).max(0.0)));
                    if hp - by <= 0.0 && deadly {
                        let kill = Value::obj([
                            ("do", Value::str("kill")),
                            ("args", Value::Arr(vec![Value::str(&who)])),
                            ("when", Value::Null),
                        ]);
                        self.apply(&kill, &[])?;
                    }
                }
            }
            "kill" | "detain" | "wake" | "wound" => {
                let fact = match f(e, "do").as_str() {
                    Some("kill") => "dead",
                    Some("detain") => "detained",
                    Some("wake") => "woken",
                    _ => "wounded",
                };
                for who in self.targets(&args, &pov)? {
                    let already = self
                        .vals
                        .get(&format!("{who}.{fact}"))
                        .is_some_and(V::truthy);
                    self.vals.insert(format!("{who}.{fact}"), V::Bool(true));
                    if fact == "dead" && !already {
                        if self.story.kind(&who) == Some("character") {
                            let place = self.location(&who);
                            self.dying.push((who.clone(), place));
                        }
                        self.fire(Event {
                            on: "death",
                            what: "",
                            actor: &who,
                            before: false,
                        })?;
                    }
                }
            }
            // `play fire:turn`: its header runs, then it is shown, among
            // the names of whatever played it.
            "play" => {
                let passage = word(0);
                // An ending is not shown in passing: the pov goes there,
                // once the action is done.
                // An encounter, likewise: it begins where they stand.
                let ending = self.story.passages.get(&passage).is_some_and(|p| {
                    p.tags.iter().any(|t| {
                        matches!(t.as_str(), "ending" | "finale" | "epilogue" | "encounter")
                    })
                });
                // A scene at a place, with Links of its own (Ex 6's lights
                // going out in the cloakroom): gone to, once the action is
                // done, so its Links are what is offered.
                let scene = self.story.kind(place_of(&passage)) == Some("place")
                    && self.story.passages.get(&passage).is_some_and(|p| {
                        p.body.iter().any(|n| f(n, "type").as_str() == Some("link"))
                    });
                if ending || scene {
                    self.go_to.get_or_insert(passage);
                    return Ok(());
                }
                let saved = self.locals.clone();
                let header = self
                    .story
                    .passages
                    .get(&passage)
                    .map(|p| p.header.clone())
                    .unwrap_or_default();
                let result = header
                    .iter()
                    .filter(|s| !inputs::is_input(s))
                    .try_for_each(|s| self.statement(s).map(|_| ()))
                    .and_then(|()| self.render(&passage, false).map(|_| ()));
                self.locals = saved;
                result?;
            }
            // `roll standoff`: roll on a table.
            "roll" if self.story.tables.contains_key(&word(0)) => {
                self.draw_row(&word(0), f(e, "where"))?
            }
            "roll" => self.roll_table(&word(0))?,
            // `assert {{ target guilty }} in findings`: kept (`knowledge.rs`).
            "assert" => self.assert_fact(f(e, "fact"), f(e, "in").as_str().unwrap_or("world"))?,
            "retract" => self.retract_fact(f(e, "fact"), f(e, "in").as_str().unwrap_or("world"))?,
            "observe" => self.observe_fact(f(e, "fact"), f(e, "in").as_str().unwrap_or("knows"))?,
            "note" => self.note_fact(f(e, "fact"), f(e, "in").as_str().unwrap_or(""))?,
            "for each" => self.for_each(e)?,
            // `draw syndicate vampires`: that row, as if it had been drawn.
            "draw" => {
                let table = f(e, "table").as_str().unwrap_or("").to_string();
                let row = f(e, "row").as_str().unwrap_or("").to_string();
                if self.story.rows.get(&row).is_none_or(|(t, _)| *t != table) {
                    return Err(format!("`{row}` is not a row of the table `{table}`"));
                }
                self.vals.insert(table, V::Id(row));
            }
            // `fix actor`: it stays where it is from now on.
            "fix" => {
                let who = match args.first() {
                    Some(a) => self.who(a)?,
                    None => pov,
                };
                self.vals.insert(format!("{who}.fixed"), V::Bool(true));
            }
            // `dash toward self.heading`: an NPC runs, two places, loudly.
            "dash" => {
                let npc = match self.locals.get("self") {
                    Some(Local::Value(V::Id(id))) => id.clone(),
                    _ => return Err("only an NPC's reaction can `dash`".into()),
                };
                let target = args
                    .iter()
                    .find(|a| a.as_str() != Some("toward"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let place = match self.eval(&target)?.name() {
                    Some(id) => self.location(id),
                    None => return Ok(()), // toward nobody
                };
                if !place.is_empty() {
                    self.npc_dash(&npc, &place)?;
                }
            }
            // `feign sleep`: an NPC pretends; `x.asleep` believes it.
            "feign" => {
                let who = match self.locals.get("self") {
                    Some(Local::Value(V::Id(id))) => id.clone(),
                    _ => pov,
                };
                self.vals.insert(format!("{who}.feigning"), V::Bool(true));
            }
            "say" => {
                let who = f(e, "who").as_str().unwrap_or("");
                // `say self "…"`: self is the one whose margin the handler is in.
                let who = match self.name(who)? {
                    V::Id(id) => self.label(&id),
                    _ => self.label(who),
                };
                let mut line = Para::plain_text(format!("{who}: "));
                line.extend(self.text_para(f(e, "text"))?);
                self.output.push(line);
            }
            // `wait until night`: see `clock.rs`.
            "wait" => {
                let time = f(e, "until").as_str().unwrap_or("").to_string();
                self.wait_until(&time)?;
            }
            "stop" | "nothing" => {}
            other => {
                return Err(format!(
                    "the effect `{other}` is not supported by the interpreter yet"
                ))
            }
        }
        Ok(())
    }

    /// `raise trust 1`, `lower x 2`, `raise orrery.ember 1 mod 6`, `toggle x`.
    fn change(&mut self, verb: &str, args: &[Value]) -> R<()> {
        // `raise growing.heat 1`, where `growing` is a list: each of them.
        for key in self.paths(args.first().unwrap_or(&Value::Null))? {
            self.change_one(verb, key, args)?;
        }
        Ok(())
    }

    fn change_one(&mut self, verb: &str, key: String, args: &[Value]) -> R<()> {
        let now = self.vals.get(&key).cloned().unwrap_or(V::Null);
        let v = if verb == "toggle" {
            V::Bool(!now.truthy())
        } else {
            let by = args
                .get(1)
                .map_or(Ok(V::Num(1.0)), |a| self.eval(a))?
                .num()
                .unwrap_or(1.0);
            let mut n = now.num().unwrap_or(0.0) + if verb == "raise" { by } else { -by };
            if args.get(2).and_then(Value::as_str) == Some("mod") {
                let m = args
                    .get(3)
                    .map_or(Ok(V::Null), |a| self.eval(a))?
                    .num()
                    .unwrap_or(1.0);
                n = n.rem_euclid(m);
            }
            // A relation stays inside its declared range; a resource under its max.
            let decl = key.rsplit('.').next().unwrap_or(&key);
            if let V::Range { lo, hi, .. } = self.constant(self.story.field(decl, "range")) {
                n = n.max(lo.unwrap_or(f64::MIN)).min(hi.unwrap_or(f64::MAX));
            }
            if let Some(max) = self.constant(self.story.field(decl, "max")).num() {
                n = n.min(max);
            }
            V::Num(n)
        };
        let changed = self.vals.get(&key) != Some(&v);
        self.vals.insert(key.clone(), v);
        if changed && verb != "toggle" {
            let actor = self.pov.clone();
            self.fire(Event {
                on: verb,
                what: &key,
                actor: &actor,
                before: false,
            })?;
        }
        Ok(())
    }

    /// `add naming: "…" to charges`, `add skittles to the_list as pending`,
    /// or the block form `add to charges:` with one entry per clause.
    fn add(&mut self, args: &[Value], clauses: &[Value]) -> R<()> {
        let to = args
            .iter()
            .position(|a| a.as_str() == Some("to"))
            .ok_or("`add` needs `to list`")?;
        let list = args
            .get(to + 1)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mark = match args.iter().position(|a| a.as_str() == Some("as")) {
            Some(i) => args.get(i + 1).and_then(Value::as_str).map(str::to_string),
            None => None,
        };
        let mut entries = Vec::new();
        if to > 0 {
            entries.push(entry_from_words(&args[..to], mark.clone()));
        }
        for clause in clauses {
            entries.push(entry_from_words(
                f(clause, "words").as_arr().unwrap_or(&[]),
                None,
            ));
        }
        self.lists.entry(list).or_default().extend(entries);
        Ok(())
    }

    fn burn(&mut self, fuse: &str, by: f64) -> R<()> {
        let key = format!("{fuse}.left");
        let before = self.vals.get(&key).and_then(V::num).unwrap_or(0.0);
        let left = before - by;
        self.vals.insert(key, V::Num(left));
        if before > 0.0 && left <= 0.0 {
            let actor = self.pov.clone();
            self.fire(Event {
                on: "out",
                what: fuse,
                actor: &actor,
                before: false,
            })?;
            for effect in self
                .story
                .field(fuse, "then")
                .as_arr()
                .unwrap_or(&[])
                .to_vec()
            {
                self.apply(&effect, &[])?;
            }
        }
        Ok(())
    }

    /// `who` now holds `item`, wherever it was. Holding something teaches
    /// you it: a ghost can still cite what it once held.
    fn hold(&mut self, item: &str, who: &str) {
        self.holder.insert(item.to_string(), who.to_string());
        if matches!(self.story.kind(who), Some("character" | "npc")) {
            self.knows
                .entry(who.to_string())
                .or_default()
                .insert(item.to_string());
        }
    }

    /// The id an effect's argument names: `me` is the pov.
    /// Whom `kill`, `wound`, `wake` or `detain` means: `wound 1` the pov,
    /// `kill actor` one, `kill pov.all` every pov, `kill each in oubliette`
    /// every character and NPC there.
    fn targets(&mut self, args: &[Value], pov: &str) -> R<Vec<String>> {
        match args.first() {
            None | Some(Value::Num(_)) => Ok(vec![pov.to_string()]),
            Some(Value::Str(each)) if each == "each" => {
                let region = args.get(2).and_then(Value::as_str).unwrap_or("");
                let mut out = Vec::new();
                for id in self
                    .story
                    .ids_of("character")
                    .into_iter()
                    .chain(self.story.ids_of("npc"))
                {
                    let at = self.location(&id);
                    if !at.is_empty() && self.inside(&at, region) {
                        out.push(id);
                    }
                }
                Ok(out)
            }
            Some(a) => {
                let path = a.get("get").and_then(Value::as_arr);
                let pov_all = path.is_some_and(|p| {
                    p.len() == 2 && p[0].as_str() == Some("pov") && p[1].as_str() == Some("all")
                });
                if pov_all {
                    return Ok(self.story.povs.clone());
                }
                // A list worked out: `all(opponent, in: here)`.
                match self.eval(a)? {
                    V::List(items) => Ok(items
                        .iter()
                        .filter_map(|i| i.name().map(str::to_string))
                        .collect()),
                    V::Id(id) | V::Str(id) => Ok(vec![id]),
                    // `one(character, where: not it.down)` when none is left.
                    V::Null => Ok(Vec::new()),
                    other => Err(format!("expected someone or something, found `{other}`")),
                }
            }
        }
    }

    fn who(&mut self, arg: &Value) -> R<String> {
        match self.eval(arg)? {
            V::Id(id) | V::Str(id) => Ok(id),
            other => Err(format!("expected someone or something, found `{other}`")),
        }
    }

    /// The storage keys an expression names: one, or one for each member
    /// when its root is a list (`due.alive`, with `due` a list of guests).
    fn paths(&mut self, target: &Value) -> R<Vec<String>> {
        if let Some(parts) = target.get("get").and_then(Value::as_arr) {
            if let Some(root) = parts.first() {
                if let V::List(items) = self.eval(root)? {
                    let rest: Vec<&str> = parts[1..].iter().filter_map(Value::as_str).collect();
                    return Ok(items
                        .iter()
                        .filter_map(|i| i.name().map(str::to_string))
                        .map(|id| format!("{id}.{}", rest.join(".")))
                        .collect());
                }
            }
        }
        Ok(vec![self.path(target)?])
    }

    /// A thing's place: a place is its own; anything else is where it is.
    fn place_id(&self, id: &str) -> String {
        if self.story.kind(id) == Some("place") {
            id.to_string()
        } else {
            place_of(&self.location(id)).to_string()
        }
    }

    /// The storage key an expression names: `grate_up`, `me.grievance` →
    /// `skittles.grievance`, `vell.cornered`.
    fn path(&mut self, target: &Value) -> R<String> {
        match target {
            Value::Str(name) => Ok(match name.as_str() {
                "me" => self.pov.clone(),
                // A stat or resource of each character's own means the pov's:
                // `raise rewinds 1`.
                _ if matches!(self.story.kind(name), Some("stat" | "resource"))
                    && !self.story.has_tag(name, "shared") =>
                {
                    format!("{}.{name}", self.pov)
                }
                _ => name.clone(),
            }),
            _ => {
                let parts = target
                    .get("get")
                    .and_then(Value::as_arr)
                    .ok_or_else(|| format!("cannot set `{target}`"))?;
                let root = match parts.first() {
                    Some(Value::Str(root)) if root == "me" => self.pov.clone(),
                    Some(root) => self.who(root)?,
                    None => return Err("cannot set an empty path".into()),
                };
                let rest: Vec<&str> = parts[1..].iter().filter_map(Value::as_str).collect();
                // `gleaner.place.heat`: through a member that names a thing.
                if rest.len() > 1 {
                    let mut owner = V::Id(root.clone());
                    for m in &rest[..rest.len() - 1] {
                        owner = self.member(&owner, m)?;
                    }
                    if let Some(id) = owner.name().filter(|id| self.story.kind(id).is_some()) {
                        return Ok(format!("{id}.{}", rest[rest.len() - 1]));
                    }
                }
                Ok(format!("{root}.{}", rest.join(".")))
            }
        }
    }

    // ------------------------------------------------------------ expressions

    /// Evaluate a lowered expression.
    pub fn eval(&mut self, e: &Value) -> R<V> {
        self.work.steps += 1;
        if self.work.steps > MAX_STEPS {
            return Err(format!(
                "this action evaluated more than {MAX_STEPS} expressions, the step limit"
            ));
        }
        let Value::Obj(pairs) = e else {
            return Ok(match e {
                Value::Str(name) => self.name(name)?,
                other => self.constant(other),
            });
        };
        let (op, x) = pairs.first().ok_or("an empty expression")?;
        let items = x.as_arr().unwrap_or(&[]);
        let named = |key: &str| f(f(e, "with"), key);
        Ok(match op.as_str() {
            // `{{ ? is ashe }} in notebook`, `some P. …`: Inklog (`inklog.rs`).
            "fact" => self.ask_fact(e)?,
            "quant" => self.quantified(e)?,
            // A variable bound by a rule or a quantifier, kept as a name.
            "var" => match x.as_str().and_then(|v| self.locals.get(v)).cloned() {
                Some(Local::Value(v)) => v,
                _ => V::Null,
            },
            "str" => V::Str(x.as_str().unwrap_or("").to_string()),
            // `"Keeper of {here}"`: worked out now, each part shown as text.
            "text" => V::Str(self.text_para(e)?.plain()),
            "if" => {
                let pick = if self.eval(&items[0])?.truthy() { 1 } else { 2 };
                self.eval(&items[pick])?
            }
            // `plural(count tobin.hand, "card")`, or with the plural given:
            // `plural(n, "mouse", "mice")`.
            // `top of my hand`: the first of a list.
            "top" => match self.eval(x)? {
                V::List(items) => items.first().cloned().unwrap_or(V::Null),
                one => one,
            },
            // `first(victim.chosen_by)`, `last(targets)`.
            "first" | "last" => match self.eval(&items[0])? {
                V::List(l) if op == "first" => l.first().cloned().unwrap_or(V::Null),
                V::List(l) => l.last().cloned().unwrap_or(V::Null),
                one => one,
            },
            // `possessive(victim)`: "Ada’s", by the name the reader knows.
            "possessive" => {
                let v = self.eval(&items[0])?;
                let shown = self.show(&v);
                V::Str(if shown.is_empty() {
                    shown
                } else {
                    format!("{shown}’s")
                })
            }
            // `one(syndicate.deaths)`: one entry of a list, picked its way.
            "one" if items.first().is_some_and(|i| i.as_str().is_none()) => {
                match self.eval(&items[0])? {
                    V::Id(list) if self.lists.contains_key(&list) => self.pick_from(&list),
                    V::List(l) if !l.is_empty() => {
                        let i = self.roll(l.len() as u64) as usize - 1;
                        l[i].clone()
                    }
                    _ => V::Null,
                }
            }
            "max" => self.extreme(items, true)?,
            "min" => self.extreme(items, false)?,
            "plural" => {
                let n = self.eval(&items[0])?.num().unwrap_or(0.0);
                let one = self.eval(&items[1])?.to_string();
                if n == 1.0 {
                    V::Str(one)
                } else {
                    match items.get(2) {
                        Some(many) => V::Str(self.eval(many)?.to_string()),
                        None => V::Str(plural_of(&one)),
                    }
                }
            }
            "capital" => {
                let v = self.eval(&items[0])?;
                let s = self.show(&v);
                let mut chars = s.chars();
                V::Str(match chars.next() {
                    Some(c) => c.to_uppercase().chain(chars).collect(),
                    None => String::new(),
                })
            }
            // `roll d6`: under a `let`, rolled once; under a `get`, on every read.
            "roll" => {
                let sides = x
                    .as_str()
                    .unwrap_or("d6")
                    .trim_start_matches('d')
                    .parse()
                    .unwrap_or(6);
                V::Num(self.roll(sides) as f64)
            }
            "range" | "inclusive" => {
                let bound = |i: usize, run: &mut Self| match items.get(i) {
                    Some(Value::Null) | None => Ok(None),
                    Some(b) => run.eval(b).map(|v| v.num()),
                };
                let lo = bound(0, self)?;
                let hi = bound(1, self)?;
                V::Range {
                    lo,
                    hi,
                    inclusive: f(e, "inclusive") == &Value::Bool(true),
                }
            }
            "list" => V::List(items.iter().map(|i| self.eval(i)).collect::<R<_>>()?),
            "and" => V::Bool(self.eval(&items[0])?.truthy() && self.eval(&items[1])?.truthy()),
            "or" => V::Bool(self.eval(&items[0])?.truthy() || self.eval(&items[1])?.truthy()),
            "not" => V::Bool(!self.eval(x)?.truthy()),
            "neg" => V::Num(-self.eval(x)?.num().unwrap_or(0.0)),
            "==" | "!=" | "within" | "<" | ">" | "<=" | ">=" | "+" | "-" | "*" | "/" | "mod" => {
                let a = self.eval(&items[0])?;
                let b = self.eval(&items[1])?;
                // `clock.hour >= ten`: names of one period, in its order.
                match (op.as_str(), self.story.times_in_order(&a, &b)) {
                    ("<" | ">" | "<=" | ">=", Some((x, y))) => binary(op, &x, &y)?,
                    _ => binary(op, &a, &b)?,
                }
            }
            "get" => self.get(items)?,
            // `who.at(spot)`: is someone at a spot within their place?
            "at" => {
                let spot = items
                    .get(1)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let check = |run: &Self, who: &str| {
                    run.vals
                        .get(&format!("{who}.at"))
                        .and_then(V::name)
                        .is_some_and(|at| at == spot)
                };
                self.quantify(&items[0], check)?
            }
            "index" => match (self.eval(&items[0])?, self.eval(&items[1])?) {
                (V::List(list), V::Num(i)) => list.get(i as usize).cloned().unwrap_or(V::Null),
                _ => V::Null,
            },
            // `ivo.cooling(frostfall)`: the act is waiting out its cooldown.
            "cooling" => {
                let who = self.who(&items[0])?;
                let act = items
                    .get(1)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                V::Bool(self.cooling(&who, &act))
            }
            "knows" | "holds" => {
                // `you.knows(telegram_text)`, or a name in scope:
                // `you.knows(it)` among `count(fact, where: …)`.
                let arg = items.get(1).unwrap_or(&Value::Null);
                let thing = match arg.as_str() {
                    Some(name) if !self.locals.contains_key(name) => name.to_string(),
                    _ => self.eval(arg)?.name().unwrap_or("").to_string(),
                };
                let thing = thing.as_str();
                let check = |run: &Self, who: &str| {
                    if op == "knows" {
                        run.knows.get(who).is_some_and(|k| k.contains(thing))
                    } else if run.story.counted(thing) {
                        run.holder
                            .iter()
                            .any(|(i, h)| h == who && run.story.of(i) == Some(thing))
                    } else {
                        run.holder.get(thing).is_some_and(|h| h == who)
                    }
                };
                self.quantify(&items[0], check)?
            }
            // `nobody.is(rook)` is simply false.
            "is" => match self.eval(&items[0])? {
                V::Id(who) | V::Str(who) => {
                    let what = self.eval(&items[1])?;
                    let what = what.name().unwrap_or("");
                    V::Bool(who == what || self.tagged(&who, what))
                }
                _ => V::Bool(false),
            },
            "has" => {
                let target = self.eval(&items[0])?;
                let target = target.name().unwrap_or("").to_string();
                if let Some(entries) = self.lists.get(&target) {
                    let wanted: Vec<String> = items[1..]
                        .iter()
                        .map(|i| i.as_str().unwrap_or("").to_string())
                        .collect();
                    V::Bool(wanted.iter().all(|w| entries.iter().any(|en| en.id == *w)))
                } else {
                    let thing = self.who(&items[1])?;
                    let place = place_of(&target).to_string();
                    // `here.has(knight)` is one thing; `here.has(statue)`,
                    // anything of that kind.
                    if matches!(self.story.kind(&thing), Some("character" | "npc" | "item")) {
                        V::Bool(self.location(&thing) == place)
                    } else {
                        let any = self
                            .story
                            .decls
                            .keys()
                            .any(|id| self.is_kind(id, &thing) && self.location(id) == place);
                        V::Bool(any)
                    }
                }
            }
            "in" => {
                let place = items
                    .get(1)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let check = |run: &Self, who: &str| run.inside(&run.location(who), &place);
                self.quantify(&items[0], check)?
            }
            "any" => {
                // `who.holds.any(tag)`: holds something with that tag.
                let who = match items[0].get("get").and_then(Value::as_arr) {
                    Some(path) => self.who(&path[0])?,
                    None => self.who(&items[0])?,
                };
                let tag = items.get(1).and_then(Value::as_str).unwrap_or("");
                // A tag of its own or its archetype's, or the archetype:
                // `holds.any(sword)` for a thing `like sword`.
                V::Bool(self.holder.iter().any(|(item, h)| {
                    *h == who
                        && (self.tagged(item, tag)
                            || self.story.field(item, "like").as_str() == Some(tag))
                }))
            }
            "where" => {
                let list = self.who(&items[0])?;
                let mark = items.get(1).and_then(Value::as_str).unwrap_or("");
                let entries = self.lists.get(&list).cloned().unwrap_or_default();
                V::List(
                    entries
                        .into_iter()
                        .filter(|en| en.mark.as_deref() == Some(mark))
                        .map(|en| V::Id(en.id))
                        .collect(),
                )
            }
            // `count(it.keepsake)`: a list worked out, counted.
            "count" if items.first().is_some_and(|i| i.as_str().is_none()) => {
                match self.eval(&items[0])? {
                    V::List(l) => V::Num(l.len() as f64),
                    V::Null => V::Num(0.0),
                    _ => V::Num(1.0),
                }
            }
            // `count(record)`: the facts a shared knowledge base holds.
            "count"
                if items
                    .first()
                    .and_then(Value::as_str)
                    .is_some_and(|t| self.story.kind(t) == Some("knowledge")) =>
            {
                match self.eval(&items[0])? {
                    V::List(l) => V::Num(l.len() as f64),
                    _ => V::Num(0.0),
                }
            }
            "count" | "one" | "all" => {
                let tag = items
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                // `in: here`, or `in: ablaze`, a list of places.
                let places: Option<Vec<String>> = match named("in") {
                    Value::Null => None,
                    p => Some(match self.eval(p)? {
                        V::List(items) => items
                            .iter()
                            .filter_map(|i| i.name().map(|p| place_of(p).to_string()))
                            .collect(),
                        v => v
                            .name()
                            .map(|p| vec![place_of(p).to_string()])
                            .unwrap_or_default(),
                    }),
                };
                // `count(roles)`: a deck, or a declared list, is counted itself.
                let listed = matches!(self.story.kind(&tag), Some("deck" | "list"));
                // `count(burning)`: a `let` that holds a list is counted itself.
                let mut found = match self.locals.contains_key(&tag) {
                    _ if listed => self
                        .lists
                        .get(&tag)
                        .map(|l| l.iter().map(|e| e.id.clone()).collect())
                        .unwrap_or_default(),
                    true => match self.name(&tag)? {
                        V::List(items) => items
                            .iter()
                            .filter_map(|i| i.name().map(str::to_string))
                            .collect(),
                        v => v.name().map(|id| vec![id.to_string()]).unwrap_or_default(),
                    },
                    false => self.things(&tag, None),
                };
                if let Some(places) = places {
                    found.retain(|id| places.contains(&self.location(id)));
                }
                // `where: it.alive and it != me`: `it` is each in turn.
                let cond = named("where").clone();
                if cond != Value::Null {
                    found = self.where_filter(found, &cond)?;
                }
                match op.as_str() {
                    "count" => V::Num(found.len() as f64),
                    "all" => V::List(found.into_iter().map(V::Id).collect()),
                    // One of them, or nothing if there are none.
                    _ => found.first().map_or(V::Null, |id| V::Id(id.clone())),
                }
            }
            "asleep" => {
                let who = self.who(&items[1])?;
                V::Bool(self.is_asleep(&who))
            }
            // `it.next_to(here)`: a way joins the two places.
            "next_to" => {
                let a = self.who(&items[0])?;
                let b = self.who(&items[1])?;
                let (a, b) = (self.place_id(&a), self.place_id(&b));
                V::Bool(
                    a != b
                        && self
                            .story
                            .ways
                            .iter()
                            .any(|(_, from, to)| *from == a && *to == b),
                )
            }
            // `you.did(ask)`: did that act this turn.
            "did" => {
                let a = self.who(&items[0])?;
                let act = items.get(1).and_then(Value::as_str).unwrap_or("");
                V::Bool(self.did.get(&a).is_some_and(|d| d.contains(act)))
            }
            // `it.voted_with(cult)`: voted as one of them did, at the last jury.
            "voted_with" => {
                let a = self.who(&items[0])?;
                let side = self.eval(items.get(1).unwrap_or(&Value::Null))?;
                V::Bool(self.voted_with(&a, &side)?)
            }
            // `it.like(shaft)`: made from that archetype.
            "like" => {
                let a = self.who(&items[0])?;
                let arch = items.get(1).and_then(Value::as_str).unwrap_or("");
                V::Bool(self.story.field(&a, "like").as_str() == Some(arch))
            }
            // `it.held_by(me)`.
            "held_by" => {
                let a = self.who(&items[0])?;
                let b = self.who(&items[1])?;
                V::Bool(self.holder.get(&a) == Some(&b))
            }
            // `nearest(place, where: it.way_out)`: along the map (reach.rs).
            "nearest" if *named("where") != Value::Null => {
                let kind = items
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let cond = named("where").clone();
                let near = self.nearest_where(&kind, &cond, None)?;
                near.first().map_or(V::Null, |id| V::Id(id.clone()))
            }
            "nearest" => {
                let tag = items.first().and_then(Value::as_str).unwrap_or("");
                self.nearest(tag)?
            }
            // `here.toward(out)`: the next place on the way there.
            "toward" => {
                let a = self.who(&items[0])?;
                match self.eval(&items[1])?.name() {
                    Some(b) => self.toward(&a, b),
                    None => V::Null,
                }
            }
            "alone_with" => {
                let a = self.who(&items[0])?;
                match self.eval(&items[1])? {
                    V::Id(b) | V::Str(b) => V::Bool(self.alone_with(&a, &b)),
                    _ => V::Bool(false),
                }
            }
            "last_seen" => {
                let who = self.who(&items[0])?;
                let kind = items.get(1).and_then(Value::as_str);
                let tag = named("holding").as_str().unwrap_or("").to_string();
                self.last_seen(&who, kind, &tag)
            }
            // `self.saw(dash, toward: self.heading)`.
            "saw" => {
                let who = self.who(&items[0])?;
                let pace = items
                    .get(1)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let toward = match named("toward") {
                    Value::Null => None,
                    t => self.eval(&t.clone())?.name().map(str::to_string),
                };
                let toward = toward.map(|t| place_of(&t).to_string());
                V::Bool(self.saw(&who, &pace, toward.as_deref())?)
            }
            other => return Err(format!("`{other}` is not supported by the interpreter yet")),
        })
    }

    /// Apply `check` to a subject, which may be `pov.any` or `pov.all`.
    fn quantify(&mut self, subject: &Value, check: impl Fn(&Self, &str) -> bool) -> R<V> {
        if let Some(path) = subject.get("get").and_then(Value::as_arr) {
            if path.first().and_then(Value::as_str) == Some("pov") {
                let povs = self.story.povs.clone();
                return Ok(V::Bool(match path.get(1).and_then(Value::as_str) {
                    Some("all") => povs.iter().all(|p| check(self, p)),
                    _ => povs.iter().any(|p| check(self, p)),
                }));
            }
        }
        let who = self.who(subject)?;
        Ok(V::Bool(check(self, &who)))
    }

    /// The value of a bare name.
    fn name(&mut self, n: &str) -> R<V> {
        match self.locals.get(n).cloned() {
            Some(Local::Value(v)) => return Ok(v),
            Some(Local::Expr(e)) => {
                if self.evaluating.iter().any(|x| x == n) {
                    return Err(format!("the let `{n}` is defined in terms of itself"));
                }
                self.evaluating.push(n.to_string());
                let v = self.eval(&e);
                self.evaluating.pop();
                return v;
            }
            None => {}
        }
        // `table rank: score ~ 0..=19: "a lamp carrier"`: read as a value.
        if self.story.kind(n) == Some("table") {
            if let Some(v) = self.table_value(n)? {
                return Ok(v);
            }
        }
        // `d6`, `d20`: a die, rolled each time it is read.
        if let Some(sides) = n.strip_prefix('d').and_then(|s| s.parse().ok()) {
            if self.story.kind(n).is_none() {
                return Ok(V::Num(self.roll(sides) as f64));
            }
        }
        Ok(self.global(n))
    }

    /// The value of a bare name that is not a local.
    fn global(&self, n: &str) -> V {
        match n {
            "me" => return V::Id(self.pov.clone()),
            "here" if self.acting_in.is_some() || self.encounter_place(self.here()).is_some() => {
                return V::Id(self.stands(self.here()))
            }
            // `threat.outcome`: the last threat, in a `[resolve]` passage.
            "threat" if self.encounter.is_some() => return V::Id("threat".into()),
            "here" => return V::Id(self.here().to_string()),
            "nothing" | "nobody" => return V::Null,
            _ => {}
        }
        if let Some(v) = self.vals.get(n) {
            return v.clone();
        }
        // A stat or resource on its own means the pov's: `might >= 4`.
        if matches!(self.story.kind(n), Some("stat" | "resource")) {
            return self
                .vals
                .get(&format!("{}.{n}", self.pov))
                .cloned()
                .unwrap_or(V::Null);
        }
        V::Id(n.to_string())
    }

    /// `x.a.b`: walk a path of members.
    fn get(&mut self, path: &[Value]) -> R<V> {
        // `cohort.all.chose`: everyone seated has done something this turn.
        if path.len() == 3
            && path[0].as_str() == Some("cohort")
            && path[1].as_str() == Some("all")
            && path[2].as_str() == Some("chose")
        {
            return Ok(V::Bool(self.all_chose()));
        }
        // `pov.all.here`, `pov.any.blessed`: the rest of the path, for each pov.
        if path.first().and_then(Value::as_str) == Some("pov") && path.len() > 2 {
            let all = path[1].as_str() == Some("all");
            let mut results = Vec::new();
            for p in self.story.povs.clone() {
                let mut each = vec![Value::str(p)];
                each.extend(path[2..].iter().cloned());
                results.push(self.get(&each)?.truthy());
            }
            return Ok(V::Bool(if all {
                results.iter().all(|r| *r)
            } else {
                results.iter().any(|r| *r)
            }));
        }
        let mut v = self.eval(path.first().ok_or("an empty path")?)?;
        for member in path[1..].iter().filter_map(Value::as_str) {
            v = self.member(&v, member)?;
        }
        Ok(v)
    }

    fn member(&mut self, v: &V, m: &str) -> R<V> {
        let id = match v {
            V::Id(id) => id.clone(),
            V::List(items) if m == "count" => return Ok(V::Num(items.len() as f64)),
            V::List(fact) if Self::fact_member(fact, m).is_some() => {
                return Ok(Self::fact_member(fact, m).unwrap_or(V::Null))
            }
            // `all(guest, …).loot`: everyone's pile, together.
            V::List(items) if self.story.kind(m) == Some("pile") => {
                let mut all = Vec::new();
                for i in items.iter().filter_map(V::name) {
                    if let V::List(cards) = self.pile_of(i, m) {
                        all.extend(cards);
                    }
                }
                return Ok(V::List(all));
            }
            _ => return Ok(V::Null),
        };
        // `my hand`, `target.keepsake`: the cards in a pile.
        if self.story.kind(m) == Some("pile") {
            return Ok(self.pile_of(&id, m));
        }
        let story = Arc::clone(&self.story);
        Ok(match (id.as_str(), m) {
            ("threat", _) if self.encounter.is_some() => self.threat_member(m),
            ("encounter", _) => self.encounter_member(m),
            ("clock", "now") => V::Num(f64::from(self.when())),
            // `syndicate.mafia`: a column of the row drawn.
            (_, _) if story.column(&id, m).is_some() => {
                let v = story.column(&id, m).cloned().unwrap_or(Value::Null);
                match v {
                    t @ Value::Obj(_) if t.get("text").is_some() => V::Str(self.text_of(&t)?),
                    other => self.eval(&other)?,
                }
            }
            // `clock.phase`: the name of the period it is now, `night`.
            ("clock", p) if story.calendar.get(p).is_some() => story
                .calendar
                .at(self.when())
                .into_iter()
                .find(|(period, _)| period == p)
                .map_or(V::Null, |(_, name)| V::Id(name)),
            ("pov", _) => {
                return Err(format!(
                    "`pov.{m}` needs a method after it, such as `pov.{m}.in(place)`"
                ))
            }
            // A `custom` character has no name until one is typed in.
            (_, "name") => match self.vals.get(&format!("{id}.name")) {
                Some(name) => name.clone(),
                None if story.has_tag(&id, "custom") => V::Str(String::new()),
                None => V::Str(self.real_name(&id)),
            },
            // What the reader is told it is: `{marge.shown_as}`, or a face
            // it was given, `set x.shown_as: …`.
            (_, "shown_as")
                if self
                    .vals
                    .get(&format!("{id}.shown_as"))
                    .is_some_and(|v| *v != V::Null) =>
            {
                V::Str(self.label(&id))
            }
            (_, "shown_as") => match self.story.field(&id, "shown_as").clone() {
                Value::Null => V::Str(self.real_name(&id)),
                text => V::Str(self.text_of(&text)?),
            },
            // `cohort.size`, `cohort.alive`: the Linkers playing, and those alive.
            ("cohort", "size") => V::Num(self.voters_count(false)),
            ("cohort", "alive") => V::Num(self.voters_count(true)),
            (_, "aka") => self.aka(&id),
            // `notebook.contradicted`: a flagged `never` is broken.
            (_, "contradicted") if story.kind(&id) == Some("knowledge") => {
                V::Bool(self.contradicted(&id)?)
            }
            // `x.pronouns`, `x.they`, `x.them`, `x.their`, `x.theirs`,
            // `x.themself`: by the pronouns set, given, or `they`.
            (_, "pronouns") if matches!(story.kind(&id), Some("character" | "npc")) => {
                V::Id(self.pronouns(&id))
            }
            (_, "they" | "them" | "their" | "theirs" | "themself")
                if matches!(story.kind(&id), Some("character" | "npc")) =>
            {
                V::Str(pronoun(&self.pronouns(&id), m).to_string())
            }
            (_, "visits") => V::Num(f64::from(
                self.visits.get(self.here()).copied().unwrap_or(0),
            )),
            (_, "count") if self.lists.contains_key(&id) => V::Num(self.lists[&id].len() as f64),
            (_, "taken" | "secured") => V::Bool(
                self.holder
                    .get(&id)
                    .is_some_and(|h| matches!(story.kind(h), Some("character" | "npc"))),
            ),
            (_, "exists") => V::Bool(
                !self
                    .vals
                    .get(&format!("{id}.destroyed"))
                    .is_some_and(V::truthy),
            ),
            (_, "open") if story.kind(&id) == Some("way") => match story.field(&id, "open_when") {
                Value::Null => V::Bool(true),
                cond => {
                    let cond = cond.clone();
                    V::Bool(self.eval(&cond)?.truthy())
                }
            },
            // Alive: not dead, and not `set x.alive: no` by the story.
            (_, "alive") => V::Bool(
                !self.vals.get(&format!("{id}.dead")).is_some_and(V::truthy)
                    && self.vals.get(&format!("{id}.alive")).is_none_or(V::truthy),
            ),
            // `me.past`: re-living an earlier stop, as an echo.
            (_, "past") => V::Bool(self.past.contains_key(&id)),
            // `me.passed`: took a `pass` this turn. `x.spent`: has none left
            // of what Links cost.
            (_, "passed") if matches!(story.kind(&id), Some("character" | "npc")) => V::Bool(
                self.vals
                    .get(&format!("{id}.passed"))
                    .is_some_and(V::truthy),
            ),
            (_, "spent") if matches!(story.kind(&id), Some("character" | "npc")) => {
                V::Bool(self.spent(&id))
            }
            // `here.passed`: someone dashed through this stop.
            (_, "passed") => V::Bool(
                self.passed
                    .contains_key(&(self.when(), place_of(&id).to_string())),
            ),
            (_, "watched") => V::Bool(self.watched(&id)?),
            (_, "offstage") => V::Bool(self.offstage(&id)?),
            // `orrel.pattern`: whichever of hers is in play now.
            (_, "pattern") if story.kind(&id) == Some("npc") => match self.pattern_name(&id) {
                Some(name) => V::Id(format!("{id}.{name}")),
                None => V::Null,
            },
            // `hask.rhyme`: the opponent's pattern; `hask.rhyme.next`;
            // `ben.objections.done`.
            (_, _) if self.is_pattern(m) && story.kind(&id).is_some() => V::Id(format!("{id}.{m}")),
            (_, "done") if id.split_once('.').is_some_and(|(_, p)| self.is_pattern(p)) => {
                let opp = id.split_once('.').map(|(o, _)| o).unwrap_or_default();
                let opp = opp.to_string();
                V::Bool(self.pattern_done(&opp)?)
            }
            (_, "next") if id.split_once('.').is_some_and(|(_, p)| self.is_pattern(p)) => {
                let opp = id
                    .split_once('.')
                    .map(|(o, _)| o.to_string())
                    .unwrap_or_default();
                match self.pattern_next(&opp, false)? {
                    Some(t) => V::Id(t),
                    None => V::Null,
                }
            }
            // `me.down`: dead, or with no `hp` left; `me.up`, not.
            (_, "down" | "up") if matches!(story.kind(&id), Some("character" | "npc")) => {
                let dead = self.vals.get(&format!("{id}.dead")).is_some_and(V::truthy)
                    || self
                        .vals
                        .get(&format!("{id}.hp"))
                        .and_then(V::num)
                        .is_some_and(|hp| hp <= 0.0);
                V::Bool(if m == "down" { dead } else { !dead })
            }
            (_, "asked_hint") => V::Bool(self.hinted.contains(&id)),
            // `gleaner.place`: where someone or something is.
            (_, "place") if story.kind(&id) != Some("place") => V::Id(self.place_id(&id)),
            // `x.here`: is x where the pov is?
            (_, "here") => V::Bool(self.location(&id) == place_of(self.here())),
            // Not stored: a field of the thing's declaration, `knight.weight`.
            _ if !self.vals.contains_key(&format!("{id}.{m}"))
                && *story.field(&id, m) != Value::Null =>
            {
                self.constant(story.field(&id, m))
            }
            // Not stored: a tag it has, `it.timbered`, reads yes.
            _ if !self.vals.contains_key(&format!("{id}.{m}")) && self.tagged(&id, m) => {
                V::Bool(true)
            }
            _ => self
                .vals
                .get(&format!("{id}.{m}"))
                .cloned()
                .unwrap_or(V::Null),
        })
    }

    /// The next of a character's other names, in its declared order.
    fn aka(&mut self, id: &str) -> V {
        let names = strs(self.story.field(id, "aka"));
        if names.is_empty() {
            return V::Str(self.label(id));
        }
        let order = self
            .story
            .field(id, "aka_pick")
            .as_str()
            .unwrap_or("shuffled")
            .to_string();
        let i = self.pick_index(id, names.len(), &order);
        V::Str(names[i].clone())
    }

    /// `one(vampire_deaths)`: an entry of a list, picked by its `~ pick`
    /// (shuffled unless it says otherwise): its text, or its name.
    fn pick_from(&mut self, list: &str) -> V {
        let entries = self.lists.get(list).cloned().unwrap_or_default();
        if entries.is_empty() {
            return V::Null;
        }
        let order = self
            .story
            .field(list, "aka_pick")
            .as_str()
            .unwrap_or("shuffled")
            .to_string();
        let e = &entries[self.pick_index(list, entries.len(), &order)];
        match &e.label {
            Some(label) => V::Str(self.text_of(label).unwrap_or_default()),
            None => V::Id(e.id.clone()),
        }
    }

    /// Which of `n` to pick, by `first`, `random`, `cycle` or `shuffled`:
    /// a cycle goes round in order, a shuffle through every one, in an
    /// order of its own, before any comes again.
    pub(super) fn pick_index(&mut self, key: &str, n: usize, order: &str) -> usize {
        match order {
            "first" => return 0,
            "random" => return self.roll(n as u64) as usize - 1,
            _ => {}
        }
        let (mut bag, mut used) = self
            .aka
            .entry(key.to_string())
            .or_insert_with(|| (Vec::new(), 0))
            .clone();
        if bag.len() != n || used == n {
            bag = (0..n).collect();
            if order != "cycle" {
                // Fisher–Yates, from the run's seed.
                for i in (1..n).rev() {
                    let j = self.roll(i as u64 + 1) as usize - 1;
                    bag.swap(i, j);
                }
            }
            used = 0;
        }
        let pick = bag[used];
        self.aka.insert(key.to_string(), (bag, used + 1));
        pick
    }

    /// Where something is: a character's place, an NPC's, or an item's holder's.
    fn location(&self, id: &str) -> String {
        // An echo sees the NPCs where they were at the stop it re-lives.
        if self.in_past() && self.story.kind(id) == Some("npc") {
            if let Some(then) = self.place_then(id, self.when()) {
                return then;
            }
        }
        if let Some(at) = self.at.get(id) {
            return self.stands(at);
        }
        // A place, or a passage that is not someone's margin, is where it
        // is: `here.in(prison)`.
        let thing = matches!(self.story.kind(id), Some("character" | "npc" | "item"));
        if !thing && (self.story.passages.contains_key(id) || self.story.kind(id) == Some("place"))
        {
            return place_of(id).to_string();
        }
        if let Some(p) = self.place.get(id) {
            return p.clone();
        }
        // Held by someone or inside something: wherever that is. Otherwise
        // the holder is a place, or a passage in one.
        match self.holder.get(id) {
            Some(h)
                if h != id && matches!(self.story.kind(h), Some("character" | "npc" | "item")) =>
            {
                self.location(h)
            }
            Some(h) => place_of(h).to_string(),
            None => String::new(),
        }
    }

    /// Is `place` the same as `region`, or inside the map called `region`?
    fn inside(&self, place: &str, region: &str) -> bool {
        place == region
            || self
                .story
                .field(region, "rows")
                .as_arr()
                .is_some_and(|rows| {
                    rows.iter()
                        .flat_map(|r| r.as_arr().unwrap_or(&[]))
                        .any(|c| c.as_str() == Some(place))
                })
    }

    /// Everything with `tag`, in `place` if given.
    fn things(&self, tag: &str, place: Option<&str>) -> Vec<String> {
        let mut out: Vec<String> = self
            .story
            .decls
            .iter()
            .filter(|(id, d)| {
                let tagged = match tag {
                    "person" => matches!(d.kind.as_str(), "character" | "npc"),
                    // The encounter's opponents still standing (`~ at
                    // opponent here`).
                    "opponent" => {
                        self.encounter
                            .as_ref()
                            .is_some_and(|e| e.opponents.contains(*id))
                            && !self.vals.get(&format!("{id}.dead")).is_some_and(V::truthy)
                            && !self
                                .vals
                                .get(&format!("{id}.hp"))
                                .and_then(V::num)
                                .is_some_and(|hp| hp <= 0.0)
                    }
                    "linker" => self.story.povs.contains(id) || self.at.contains_key(*id),
                    "living" => {
                        matches!(d.kind.as_str(), "character" | "npc")
                            && !self.vals.get(&format!("{id}.dead")).is_some_and(V::truthy)
                            && !self.tagged(id, "lifeless")
                    }
                    _ if self.story.counted(id) => false,
                    // An archetype names everything made from it: `informant`.
                    _ => {
                        d.kind == tag
                            || self.tagged(id, tag)
                            || self.story.of(id) == Some(tag)
                            || self.story.field(id, "like").as_str() == Some(tag)
                    }
                };
                // A seat no Linker sits in is no one.
                let empty_seat = self.story.of(id).is_some_and(|base| {
                    self.story.field(base, "one_per_linker") == &Value::Bool(true)
                }) && !self.order.contains(id)
                    && self.pov != **id;
                let tagged = tagged && !empty_seat;
                tagged && place.is_none_or(|p| self.location(id) == p)
            })
            .map(|(id, _)| id.clone())
            .collect();
        out.sort();
        out
    }

    /// Has `id` the tag, itself or through what it is `like`?
    fn tagged(&self, id: &str, tag: &str) -> bool {
        let like = self.story.field(id, "like").as_str().unwrap_or("");
        self.story.has_tag(id, tag) || self.story.has_tag(like, tag)
    }

    /// A number from 1 to `sides`, from the run's seed (xorshift64).
    fn roll(&mut self, sides: u64) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        1 + self.rng % sides.max(1)
    }
}

/// The place a passage is in: `dining@1` and `dining_table:blueprint` are in
/// `dining` and `dining_table`; a room passage is its own place.
fn place_of(passage: &str) -> &str {
    passage.split(['@', ':']).next().unwrap_or(passage)
}

/// A list entry from a declaration's `holds`.
fn entry(v: &Value) -> Entry {
    Entry {
        id: f(v, "id").as_str().unwrap_or("").to_string(),
        label: v.get("label").cloned(),
        mark: f(v, "mark").as_str().map(str::to_string),
        struck: false,
    }
}

/// A list entry from an effect's words: `[id, {"str": label}?]`.
fn entry_from_words(words: &[Value], mark: Option<String>) -> Entry {
    let id = words
        .first()
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_end_matches(':')
        .to_string();
    // `{"str": "the vet"}`, or text with braces, `{"text": […]}`.
    let label = words.get(1).and_then(|w| match w.get("str") {
        Some(s) => Some(s.clone()),
        None => w.get("text").map(|_| w.clone()),
    });
    Entry {
        id,
        label,
        mark,
        struck: false,
    }
}

fn binary(op: &str, a: &V, b: &V) -> R<V> {
    let nums = || match (a.num(), b.num()) {
        (Some(x), Some(y)) => Ok((x, y)),
        _ => Err(format!("`{op}` needs numbers, found `{a}` and `{b}`")),
    };
    Ok(match op {
        "==" => V::Bool(a.same(b)),
        "!=" => V::Bool(!a.same(b)),
        "within" => V::Bool(a.within(b)),
        "<" => V::Bool(nums()?.0 < nums()?.1),
        ">" => V::Bool(nums()?.0 > nums()?.1),
        "<=" => V::Bool(nums()?.0 <= nums()?.1),
        ">=" => V::Bool(nums()?.0 >= nums()?.1),
        "+" => V::Num(nums()?.0 + nums()?.1),
        "-" => V::Num(nums()?.0 - nums()?.1),
        "*" => V::Num(nums()?.0 * nums()?.1),
        // Whole numbers divide into a whole number, rounded down: one in
        // four of five players is one (`players / 4`).
        "/" => {
            let (x, y) = nums()?;
            if x.fract() == 0.0 && y.fract() == 0.0 && y != 0.0 {
                V::Num((x / y).floor())
            } else {
                V::Num(x / y)
            }
        }
        _ => V::Num(nums()?.0.rem_euclid(nums()?.1)), // mod
    })
}
