//! The Inkjot engine as an Erlang NIF: `Inkjot.Native` on the Elixir side.
//!
//! A thin layer. Every call goes to `inkjot::engine`, which keeps the four
//! promises (states are values, a reading is its log, determinism within
//! an engine version, errors as data); this crate only turns Rust values
//! into terms and back.
//!
//! - An `Inklink` and a `State` cross as resources: the Elixir side holds
//!   a reference, never a copy, and the BEAM frees them when it drops it.
//! - Every call that plays the story (`start`, `act`, `take_link`,
//!   `replay`, `replay_all`) or reads a whole file (`build`, `load`) runs
//!   on a dirty CPU scheduler. A Link takes 0.2 to 0.6 ms on the examples,
//!   too close to the 1 ms a normal scheduler may be held, and it grows
//!   with a long game. The calls that only read a state (`view`, `events`,
//!   `meta`, `actions`, `retelling`) take microseconds and run on normal schedulers.
//! - A refusal is `{:error, {code, message, at}}`: `code` an atom
//!   (`:not_offered`), `at` the index of the refused action in a replay,
//!   else `nil`. A term of the wrong shape raises `ArgumentError`.

use inkjot::engine::{
    Action, Event, Inklink, Item, Para, Pause, Quote, Refused, Speech, Start, State, View,
    ENGINE_VERSION,
};
use inkjot::json::Value;
use rustler::{Atom, Binary, Encoder, Env, NifResult, ResourceArc, Term};

mod atoms {
    rustler::atoms! {
        ok,
        error,
        take_link,
        take_fork,
        wait,
        r#as = "as",
        seats,
        no_seat,
        answer,
        vote,
        nib,
        pov,
        hints,
        settings,
    }
}

// ------------------------------------------------------------- resources

pub struct InklinkResource(Inklink);
pub struct StateResource(State);

#[rustler::resource_impl]
impl rustler::Resource for InklinkResource {}

#[rustler::resource_impl]
impl rustler::Resource for StateResource {}

type InklinkRef = ResourceArc<InklinkResource>;
type StateRef = ResourceArc<StateResource>;

// ------------------------------------------------------------- encoding

/// An Elixir map with atom keys: `%{nib: "hall", now: 0}`.
fn atom_map<'a>(env: Env<'a>, pairs: &[(&str, Term<'a>)]) -> Term<'a> {
    let keys: Vec<Term<'a>> = pairs
        .iter()
        .map(|(k, _)| Atom::from_str(env, k).expect("an atom").encode(env))
        .collect();
    let values: Vec<Term<'a>> = pairs.iter().map(|(_, v)| *v).collect();
    Term::map_from_term_arrays(env, &keys, &values).expect("distinct keys")
}

/// A JSON value as a term: objects become maps with string keys, as the
/// platform's event log stores them; numbers become integers when whole.
fn json_term<'a>(env: Env<'a>, v: &Value) -> Term<'a> {
    match v {
        Value::Null => rustler::types::atom::nil().encode(env),
        Value::Bool(b) => b.encode(env),
        Value::Num(n) => match n.parse::<i64>() {
            Ok(i) => i.encode(env),
            Err(_) => n.parse::<f64>().unwrap_or(f64::NAN).encode(env),
        },
        Value::Str(s) => s.encode(env),
        Value::Arr(items) => items
            .iter()
            .map(|i| json_term(env, i))
            .collect::<Vec<_>>()
            .encode(env),
        Value::Obj(pairs) => {
            let keys: Vec<Term<'a>> = pairs.iter().map(|(k, _)| k.encode(env)).collect();
            let values: Vec<Term<'a>> = pairs.iter().map(|(_, v)| json_term(env, v)).collect();
            Term::map_from_term_arrays(env, &keys, &values).expect("distinct keys")
        }
    }
}

fn refused_term<'a>(env: Env<'a>, r: &Refused) -> Term<'a> {
    let code = Atom::from_str(env, r.kind.code()).expect("an atom");
    (atoms::error(), (code, r.message.as_str(), r.at)).encode(env)
}

fn ok<'a>(env: Env<'a>, t: Term<'a>) -> Term<'a> {
    (atoms::ok(), t).encode(env)
}

/// A paragraph: `%{plain: "…", runs: [%{text: "…", style: ["italic"]}]}`.
fn para_term<'a>(env: Env<'a>, p: &Para) -> Term<'a> {
    atom_map(
        env,
        &[
            ("plain", p.plain().encode(env)),
            ("runs", runs_term(env, p)),
            ("pause", pause_term(env, p.pause)),
            ("verse", p.verse.encode(env)),
            ("quote", quote_term(env, p.quote.as_ref())),
            ("speech", speech_term(env, p.speech.as_ref())),
            ("item", item_term(env, p.item.as_ref())),
        ],
    )
}

/// Who speaks a line: `nil`, or `%{who: "leo", name: "Leo", direction:
/// "to you" | nil}` (`who` and `name` are `nil` while the name is redacted).
fn speech_term<'a>(env: Env<'a>, speech: Option<&Speech>) -> Term<'a> {
    match speech {
        Some(s) => atom_map(
            env,
            &[
                ("who", s.who.encode(env)),
                ("name", s.name.encode(env)),
                ("direction", s.direction.encode(env)),
            ],
        ),
        None => rustler::types::atom::nil().encode(env),
    }
}

/// A list's entry: `nil`, or `%{list: "the_list", mark: "pending" | nil,
/// struck: false}`.
fn item_term<'a>(env: Env<'a>, item: Option<&Item>) -> Term<'a> {
    match item {
        Some(i) => atom_map(
            env,
            &[
                ("list", i.list.encode(env)),
                ("mark", i.mark.encode(env)),
                ("struck", i.struck.encode(env)),
            ],
        ),
        None => rustler::types::atom::nil().encode(env),
    }
}

/// The blockquote a paragraph is part of: `nil`, or `%{kind: "letter", by:
/// "A. K.", first: true}`.
fn quote_term<'a>(env: Env<'a>, quote: Option<&Quote>) -> Term<'a> {
    match quote {
        Some(q) => atom_map(
            env,
            &[
                ("kind", q.kind.encode(env)),
                ("by", q.by.encode(env)),
                ("first", q.first.encode(env)),
            ],
        ),
        None => rustler::types::atom::nil().encode(env),
    }
}

/// A wait before a paragraph or run: `nil`, or `%{ms: 2000, kind: "after"}`.
fn pause_term<'a>(env: Env<'a>, pause: Option<Pause>) -> Term<'a> {
    match pause {
        Some(p) => atom_map(
            env,
            &[("ms", p.ms.encode(env)), ("kind", p.kind.encode(env))],
        ),
        None => rustler::types::atom::nil().encode(env),
    }
}

/// A paragraph's runs: `[%{text: "…", style: ["italic"]}]`.
fn runs_term<'a>(env: Env<'a>, p: &Para) -> Term<'a> {
    let runs: Vec<Term<'a>> = p
        .runs
        .iter()
        .map(|r| {
            atom_map(
                env,
                &[
                    ("text", r.text.encode(env)),
                    ("style", r.style.encode(env)),
                    ("pause", pause_term(env, r.pause)),
                ],
            )
        })
        .collect();
    runs.encode(env)
}

fn view_term<'a>(env: Env<'a>, v: &View) -> Term<'a> {
    let links: Vec<Term<'a>> = v
        .links
        .iter()
        .map(|l| {
            atom_map(
                env,
                &[
                    ("id", l.id.encode(env)),
                    ("label", l.label.plain().encode(env)),
                    ("runs", runs_term(env, &l.label)),
                    ("due_in", l.due_in.encode(env)),
                    (
                        "consensus",
                        match &l.consensus {
                            Some(c) => atom_map(
                                env,
                                &[
                                    ("chosen_by", c.chosen_by.encode(env)),
                                    ("mine", c.mine.encode(env)),
                                ],
                            ),
                            None => rustler::types::atom::nil().encode(env),
                        },
                    ),
                ],
            )
        })
        .collect();
    let asks: Vec<Term<'a>> = v
        .asks
        .iter()
        .map(|a| {
            atom_map(
                env,
                &[
                    ("id", a.id.encode(env)),
                    ("kind", a.kind.encode(env)),
                    ("prompt", a.prompt.encode(env)),
                    ("options", a.options.encode(env)),
                    ("labels", a.labels.encode(env)),
                    ("methods", a.methods.encode(env)),
                    ("method_labels", a.method_labels.encode(env)),
                    ("length", a.length.encode(env)),
                    ("max", a.max.encode(env)),
                    ("voted", a.voted.encode(env)),
                    ("answered", a.answered.encode(env)),
                    ("value", a.value.encode(env)),
                    (
                        "votes",
                        match &a.votes {
                            Some(v) => atom_map(
                                env,
                                &[
                                    ("voter", v.voter.encode(env)),
                                    ("cast", v.cast.encode(env)),
                                    ("of", v.of.encode(env)),
                                ],
                            ),
                            None => rustler::types::atom::nil().encode(env),
                        },
                    ),
                ],
            )
        })
        .collect();
    atom_map(
        env,
        &[
            ("nib", v.nib.encode(env)),
            ("tags", v.tags.encode(env)),
            ("title", v.title.encode(env)),
            ("pov", v.pov.encode(env)),
            ("now", v.now.encode(env)),
            (
                "text",
                v.text
                    .iter()
                    .map(|p| para_term(env, p))
                    .collect::<Vec<_>>()
                    .encode(env),
            ),
            ("links", links.encode(env)),
            ("asks", asks.encode(env)),
            (
                "talk",
                v.talk
                    .iter()
                    .map(|t| {
                        atom_map(
                            env,
                            &[
                                ("id", t.id.encode(env)),
                                ("label", t.label.encode(env)),
                                ("open", t.open.encode(env)),
                                ("speaks", t.speaks.encode(env)),
                                ("as", t.as_name.encode(env)),
                            ],
                        )
                    })
                    .collect::<Vec<_>>()
                    .encode(env),
            ),
            ("over", v.over.encode(env)),
        ],
    )
}

fn event_term<'a>(env: Env<'a>, e: &Event) -> Term<'a> {
    json_term(env, &e.to_json())
}

fn action_term<'a>(env: Env<'a>, a: &Action) -> Term<'a> {
    match a {
        Action::TakeLink(id) => (atoms::take_link(), id).encode(env),
        Action::Answer(words) => (atoms::answer(), words).encode(env),
        Action::AnswerTo { ask, words } => (atoms::answer(), ask, words).encode(env),
        Action::Vote { who, how, proof } => (atoms::vote(), who, how, proof).encode(env),
        Action::TakeFork { fork, from } => (atoms::take_fork(), fork, from).encode(env),
        Action::Wait(ms) => (atoms::wait(), ms).encode(env),
        Action::As { seat, action } => (atoms::r#as(), seat, action_term(env, action)).encode(env),
    }
}

// ------------------------------------------------------------- decoding

/// `%{nib: "dining@1", pov: "wren", hints: false}`; every key optional.
fn decode_start(t: Term) -> NifResult<Start> {
    let mut start = Start::default();
    let get = |key: Atom| t.map_get(key).ok();
    if let Some(nib) = get(atoms::nib()) {
        start.nib = nib.decode()?;
    }
    if let Some(pov) = get(atoms::pov()) {
        start.pov = pov.decode()?;
    }
    if let Some(hints) = get(atoms::hints()) {
        start.hints = hints.decode()?;
    }
    if let Some(seats) = get(atoms::seats()) {
        start.seats = seats.decode()?;
    }
    // `%{moderator: "storyteller"}`: names as atoms or strings, values as
    // strings or atoms.
    if let Some(settings) = get(atoms::settings()) {
        for (k, v) in
            rustler::types::map::MapIterator::new(settings).ok_or(rustler::Error::BadArg)?
        {
            start.settings.insert(name_of(k)?, name_of(v)?);
        }
    }
    Ok(start)
}

/// A name given as a string or an atom.
fn name_of(t: Term) -> NifResult<String> {
    if t.is_atom() {
        t.atom_to_string()
    } else {
        t.decode()
    }
}

/// `{:take_link, id}`, `{:answer, [words]}`, `{:answer, ask, [words]}`,
/// `{:vote, who, how | nil, [proof]}`, `{:take_fork, fork, from}`,
/// `{:wait, ms}`.
fn decode_action(t: Term) -> NifResult<Action> {
    let parts = rustler::types::tuple::get_tuple(t)?;
    let tag: Atom = parts.first().ok_or(rustler::Error::BadArg)?.decode()?;
    match (parts.len(), tag) {
        (2, a) if a == atoms::take_link() => Ok(Action::TakeLink(parts[1].decode()?)),
        (2, a) if a == atoms::answer() => Ok(Action::Answer(parts[1].decode()?)),
        (3, a) if a == atoms::answer() => Ok(Action::AnswerTo {
            ask: parts[1].decode()?,
            words: parts[2].decode()?,
        }),
        (2, a) if a == atoms::wait() => Ok(Action::Wait(parts[1].decode()?)),
        (3, a) if a == atoms::r#as() => Ok(Action::As {
            seat: parts[1].decode()?,
            action: Box::new(decode_action(parts[2])?),
        }),
        (2, a) if a == atoms::take_fork() => Ok(Action::TakeFork {
            fork: parts[1].decode()?,
            from: None,
        }),
        (3, a) if a == atoms::take_fork() => Ok(Action::TakeFork {
            fork: parts[1].decode()?,
            from: parts[2].decode()?,
        }),
        (4, a) if a == atoms::vote() => Ok(Action::Vote {
            who: parts[1].decode()?,
            // A jury with no methods: `nil` or `""`.
            how: parts[2].decode::<Option<String>>()?.unwrap_or_default(),
            proof: parts[3].decode()?,
        }),
        _ => Err(rustler::Error::BadArg),
    }
}

fn decode_actions(t: Term) -> NifResult<Vec<Action>> {
    let items: Vec<Term> = t.decode()?;
    items.into_iter().map(decode_action).collect()
}

// ------------------------------------------------------------- the calls

/// The engine's version: logs recorded under one replay the same under it.
#[rustler::nif]
fn engine_version() -> u32 {
    ENGINE_VERSION
}

/// Compile Inkjot source to IR JSON: `{:ok, json}`, or `{:error, [message]}`
/// with each problem as `inkjot check` would print it.
#[rustler::nif(schedule = "DirtyCpu")]
fn build<'a>(env: Env<'a>, source: String) -> Term<'a> {
    match inkjot::build(&source) {
        // The same bytes as `inkjot build` and `examples/ir/`.
        Ok(ir) => ok(env, format!("{ir}\n").encode(env)),
        Err(report) => {
            let messages: Vec<String> = report
                .diags
                .iter()
                .filter(|d| d.severity == inkjot::Severity::Error)
                .map(|d| inkjot::render(d, "source", &source))
                .collect();
            (atoms::error(), messages).encode(env)
        }
    }
}

/// Read an IR from its JSON text.
#[rustler::nif(schedule = "DirtyCpu")]
fn load<'a>(env: Env<'a>, ir: Binary) -> Term<'a> {
    let text = match std::str::from_utf8(ir.as_slice()) {
        Ok(text) => text,
        Err(_) => {
            let r = Refused {
                kind: inkjot::engine::RefusedKind::BadIr,
                message: "the IR is not UTF-8".into(),
                at: None,
            };
            return refused_term(env, &r);
        }
    };
    match Inklink::load(text) {
        Ok(inklink) => ok(env, ResourceArc::new(InklinkResource(inklink)).encode(env)),
        Err(r) => refused_term(env, &r),
    }
}

#[rustler::nif]
fn meta<'a>(env: Env<'a>, inklink: InklinkRef) -> Term<'a> {
    let m = inklink.0.meta();
    atom_map(
        env,
        &[
            ("title", m.title.encode(env)),
            ("ifid", m.ifid.encode(env)),
            ("ir", m.ir.encode(env)),
            ("inkjot", m.inkjot.encode(env)),
            ("kind", m.kind.encode(env)),
            ("mode", m.mode.encode(env)),
            ("start", m.start.encode(env)),
            ("povs", m.povs.encode(env)),
            ("selectable", m.selectable.encode(env)),
            ("one_per_linker", m.one_per_linker.encode(env)),
            ("tags", m.tags.encode(env)),
            ("engine", m.engine.encode(env)),
            ("inquests", m.inquests.encode(env)),
            ("cohort", m.cohort.encode(env)),
            (
                "talk",
                m.talk
                    .iter()
                    .map(|c| {
                        atom_map(
                            env,
                            &[("id", c.id.encode(env)), ("label", c.label.encode(env))],
                        )
                    })
                    .collect::<Vec<_>>()
                    .encode(env),
            ),
            (
                "settings",
                m.settings
                    .iter()
                    .map(|s| {
                        atom_map(
                            env,
                            &[
                                ("name", s.name.encode(env)),
                                ("options", s.options.encode(env)),
                                ("labels", s.labels.encode(env)),
                                ("default", s.default.encode(env)),
                                ("needs_platform", s.needs_platform.encode(env)),
                                ("label", s.label.encode(env)),
                                ("opens", s.opens.encode(env)),
                            ],
                        )
                    })
                    .collect::<Vec<_>>()
                    .encode(env),
            ),
        ],
    )
}

/// The passages whose forks may be asked for from `nib`.
#[rustler::nif]
fn asked_from(inklink: InklinkRef, nib: String) -> Vec<String> {
    inklink.0.asked_from(&nib)
}

/// The story as a graph: `%{nodes: [...], edges: [...]}`.
#[rustler::nif(schedule = "DirtyCpu")]
fn map<'a>(env: Env<'a>, inklink: InklinkRef) -> Term<'a> {
    let m = inklink.0.map();
    let nodes: Vec<Term<'a>> = m
        .nodes
        .iter()
        .map(|n| {
            atom_map(
                env,
                &[
                    ("id", n.id.encode(env)),
                    ("title", n.title.encode(env)),
                    ("tags", n.tags.encode(env)),
                ],
            )
        })
        .collect();
    let edges: Vec<Term<'a>> = m
        .edges
        .iter()
        .map(|e| {
            atom_map(
                env,
                &[
                    ("from", e.from.encode(env)),
                    ("to", e.to.encode(env)),
                    (
                        "kind",
                        Atom::from_str(env, e.kind).expect("an atom").encode(env),
                    ),
                    ("id", e.id.encode(env)),
                    ("label", e.label.encode(env)),
                    ("stands_in_for", e.stands_in_for.encode(env)),
                    ("conditional", e.conditional.encode(env)),
                ],
            )
        })
        .collect();
    atom_map(
        env,
        &[("nodes", nodes.encode(env)), ("edges", edges.encode(env))],
    )
}

#[rustler::nif(schedule = "DirtyCpu")]
fn start<'a>(env: Env<'a>, inklink: InklinkRef, seed: u64, from: Term<'a>) -> NifResult<Term<'a>> {
    let start = decode_start(from)?;
    Ok(state_result(env, inklink.0.start(seed, &start)))
}

fn state_result<'a>(env: Env<'a>, result: Result<State, Refused>) -> Term<'a> {
    match result {
        Ok(state) => ok(env, ResourceArc::new(StateResource(state)).encode(env)),
        Err(r) => refused_term(env, &r),
    }
}

#[rustler::nif]
fn view<'a>(env: Env<'a>, state: StateRef) -> Term<'a> {
    view_term(env, state.0.view())
}

/// In a cohort, what the Linker in `seat` sees: `{:ok, view}`, or
/// `{:error, :no_seat}`.
#[rustler::nif]
fn view_of<'a>(env: Env<'a>, state: StateRef, seat: String) -> Term<'a> {
    match state.0.view_of(&seat) {
        Some(v) => ok(env, view_term(env, v)),
        None => (atoms::error(), atoms::no_seat()).encode(env),
    }
}

/// The seats in a cohort, in the order they joined; `[]` alone.
#[rustler::nif]
fn seats(state: StateRef) -> Vec<String> {
    state.0.seats().to_vec()
}

/// The engine's events from the action that made this state.
#[rustler::nif]
fn events<'a>(env: Env<'a>, state: StateRef) -> Term<'a> {
    let events: Vec<Term<'a>> = state
        .0
        .events()
        .iter()
        .map(|e| event_term(env, e))
        .collect();
    events.encode(env)
}

/// The log: every action since the start.
#[rustler::nif]
fn actions<'a>(env: Env<'a>, state: StateRef) -> Term<'a> {
    let actions: Vec<Term<'a>> = state
        .0
        .actions()
        .iter()
        .map(|a| action_term(env, a))
        .collect();
    actions.encode(env)
}

#[rustler::nif]
fn seed(state: StateRef) -> u64 {
    state.0.seed()
}

/// The last finale this reading reached, or `nil`.
#[rustler::nif]
fn ending(state: StateRef) -> Option<String> {
    state.0.ending().map(str::to_string)
}

/// The reading told back: `[%{kind: "chapter" | "paragraph" | "folded",
/// text: "…"}]`, as the story's `[retell]` passage tells it. It reads only
/// the lines kept so far, so it runs on a normal scheduler.
#[rustler::nif]
fn retelling<'a>(env: Env<'a>, state: StateRef) -> Term<'a> {
    let told: Vec<Term<'a>> = state
        .0
        .retelling_told()
        .iter()
        .map(|t| {
            atom_map(
                env,
                &[
                    ("kind", t.kind.as_str().encode(env)),
                    ("text", t.text.encode(env)),
                ],
            )
        })
        .collect();
    told.encode(env)
}

#[rustler::nif(schedule = "DirtyCpu")]
fn act<'a>(env: Env<'a>, state: StateRef, action: Term<'a>) -> NifResult<Term<'a>> {
    let action = decode_action(action)?;
    Ok(state_result(env, state.0.act(&action)))
}

#[rustler::nif(schedule = "DirtyCpu")]
fn take_link<'a>(env: Env<'a>, state: StateRef, id: String) -> Term<'a> {
    state_result(env, state.0.take_link(&id))
}

/// The forks behind one offered Link: `{:ok, [%{id, label, runs}]}`.
/// `from`: the passage asked from, when it is not this state's Nib.
#[rustler::nif]
fn forks<'a>(env: Env<'a>, state: StateRef, link: String, from: Option<String>) -> Term<'a> {
    match state.0.forks(&link, from.as_deref()) {
        Ok(found) => {
            let found: Vec<Term<'a>> = found
                .iter()
                .map(|l| {
                    atom_map(
                        env,
                        &[
                            ("id", l.id.encode(env)),
                            ("label", l.label.plain().encode(env)),
                            ("runs", runs_term(env, &l.label)),
                        ],
                    )
                })
                .collect();
            ok(env, found.encode(env))
        }
        Err(r) => refused_term(env, &r),
    }
}

/// May any fork be taken here, asking from `from`?
#[rustler::nif]
fn any_forks<'a>(env: Env<'a>, state: StateRef, from: Option<String>) -> Term<'a> {
    match state.0.any_forks(from.as_deref()) {
        Ok(any) => ok(env, any.encode(env)),
        Err(r) => refused_term(env, &r),
    }
}

#[rustler::nif(schedule = "DirtyCpu")]
fn take_fork<'a>(env: Env<'a>, state: StateRef, fork: String, from: Option<String>) -> Term<'a> {
    state_result(env, state.0.take_fork(&fork, from.as_deref()))
}

/// Rebuild a reading from its log: the state after the first `upto`
/// actions (`nil`: all of them).
#[rustler::nif(schedule = "DirtyCpu")]
fn replay<'a>(
    env: Env<'a>,
    inklink: InklinkRef,
    seed: u64,
    start: Term<'a>,
    actions: Term<'a>,
    upto: Option<usize>,
) -> NifResult<Term<'a>> {
    let start = decode_start(start)?;
    let actions = decode_actions(actions)?;
    Ok(state_result(
        env,
        inklink.0.replay(seed, &start, &actions, upto),
    ))
}

/// Every state of a reading: the start, then one per action.
#[rustler::nif(schedule = "DirtyCpu")]
fn replay_all<'a>(
    env: Env<'a>,
    inklink: InklinkRef,
    seed: u64,
    start: Term<'a>,
    actions: Term<'a>,
) -> NifResult<Term<'a>> {
    let start = decode_start(start)?;
    let actions = decode_actions(actions)?;
    Ok(match inklink.0.replay_all(seed, &start, &actions) {
        Ok(states) => {
            let states: Vec<Term<'a>> = states
                .into_iter()
                .map(|s| ResourceArc::new(StateResource(s)).encode(env))
                .collect();
            ok(env, states.encode(env))
        }
        Err(r) => refused_term(env, &r),
    })
}

rustler::init!("Elixir.Inkjot.Native");
