# The engine

`inkjot::engine` is the interpreter as a program that plays Inklinks calls
it: the Inklinks platform, through the NIF (`Inkjot.Engine`, below), or a
test.
It sits on top of `inkjot::run` and adds four promises, each under a
property test in `tests/engine.rs`.

| Promise | What it means | Property |
|---|---|---|
| **States are values** | Nothing changes a `State`. Acting clones the run, plays on the clone and returns it. Keep any state you have seen; branch from it. | `states_are_values` |
| **A reading is its log** | A state is decided by the IR, the seed, the `Start` and the `Action`s, which it carries. `replay` rebuilds it, or any state before it. | `replay_equals_playing_step_by_step` |
| **Determinism within an engine version** | The same log reads the same way under the same `ENGINE_VERSION`. | `the_same_log_reads_the_same_way` |
| **Replay reports the same events** | Replaying a log with the engine alone reports exactly the reading's engine events, in order: the platform's own check against its log. | `replay_reports_exactly_the_readings_events` |
| **Errors are data** | Every call returns `Result<_, Refused>`. A refused call changes nothing. Panics are caught. | `what_is_not_offered_is_refused`, `a_panic_is_refused_not_raised` |

Every state also carries the **events** the action that made it caused,
for the platform's log (below).

It plays solo readings and cohorts (`Start.seats`, `Action::As`; A cohort,
below), and Inquests' forks (`forks`, `take_fork`). What it does not do yet
is at the end.

## Calls

```rust
use inkjot::engine::{Action, Inklink, Start};

let inklink = Inklink::load(&ir_json)?;                 // once per IR
let meta = inklink.meta();                              // title, kind, povs…
let state = inklink.start(seed, &Start::default())?;    // a reading begins
let view = state.view();                                // what the Linker sees
let state = state.take_link(&view.links[0].id)?;        // a new State
let state = state.answer(&["Ash".to_string()])?;       // an open input
let again = inklink.replay(seed, &Start::default(), state.actions(), None)?;
assert_eq!(again.view(), state.view());
```

| Call | Returns | Notes |
|---|---|---|
| `Inklink::load(json)` | `Inklink` | Parses the IR text. Unknown fields are ignored. Reads IR `"3"`. |
| `Inklink::from_ir(&value)` | `Inklink` | The same, from an IR already parsed (`inkjot::build`'s result). |
| `inklink.meta()` | `&Meta` | No reading needed. |
| `inklink.start(seed, &start)` | `State` | `Start { nib, pov, hints }`; the default is the story's own start and pov, hints on. |
| `state.view()` | `&View` | Worked out once, when the state was made. |
| `state.take_link(id)` | `State` | Only a Link in `view.links`. |
| `state.answer(words)` | `State` | Only while `view.asks` has an input that is not the jury: the first not yet answered. |
| `state.answer_to(ask, words)` | `State` | The input whose `id` is `ask`: one of several, or one answered before (a name changed). |
| `state.wait(ms)` | `State` | Real time passes: each Link timed `~ after 5m` whose time has come is taken by itself. |
| `state.act(&action)` | `State` | Any `Action`; the four above are shorthands. |
| `state.act_as(seat, &action)` | `State` | In a cohort: `Action::As`. |
| `state.seats()` | `&[String]` | The seats, in the order they joined (`guest_1`, …); empty alone. |
| `state.view_of(seat)` | `Option<&View>` | What the Linker in that seat sees. |
| `inklink.replay(seed, &start, &actions, upto)` | `State` | The state after the first `upto` actions, or all. A refused action has its index in `Refused.at`. |
| `inklink.replay_all(seed, &start, &actions)` | `Vec<State>` | Every state on the way: the start, then one per action. For going back, and for checking a log's engine events. |
| `state.events()` | `&[Event]` | What the action that made this state caused (below). |
| `state.ending()` | `Option<&str>` | The last finale this reading reached. |
| `state.retelling()` | `Vec<String>` | The reading told back, a paragraph each, as the story's `[retell]` passage says (`run.md`, The retelling). |
| `state.retelling_told()` | `Vec<Told>` | The same, each part with its kind (`ToldKind::Chapter`, `Paragraph`, `Folded`), so a page can set headings apart. |
| `state.actions()`, `state.seed()`, `state.started()` | the log | What to persist. |
| `state.forks(link, from)` | `Vec<Link>` | The forks behind one offered Link, in the order written. `from`: the passage asked from, when it is a later one (pass the earlier visit's state). `None` means this state's own Nib, and so does that Nib's name: the two are the same. Never part of the view |
| `state.any_forks(from)` | `bool` | Whether any fork may be taken here: flow D's "Noted" or Inquest mode. `from` as for `forks` |
| `state.take_fork(fork, from)` | `State` | Only a fork `forks` would show. `from` as for `forks`; the log keeps it as given, so pass `None` for "here" and the log stays the same however the reading is rebuilt. Spending an Inquest is the platform's |
| `inklink.asked_from(nib)` | `Vec<String>` | The passages whose forks may be asked for from `nib`. Static |
| `inklink.map()` | `StoryMap` | The story as a graph (below). Static |

An `Inklink` is cheap to clone (two `Arc`s); every state made from it shares
one indexed story.

## Types

**`Meta`**: `title`, `ifid`, `ir` (`"3"`), `inkjot` (the language version the source declared),
`kind` (`story`, `story-game`, `game`), `mode` (`solo`, `cohort`), `start`,
`povs` (the `pov:` setting, default first), `selectable` (characters marked
`~ selectable`, for a lobby), `tags` (the Inker's), `engine`, `inquests` (the
`inquests` resource when the Inklink declares it and hides a fork; else
none), `cohort` (`cohort: 5..=12` as `(5, Some(12))`: how many a cohort
seats; else none). `selectable` lists a kind `~ one per linker` (`guest`),
not the seats made of it (`guest_1` …); `one_per_linker` names those kinds.
`settings`: the values a lobby chooses before the start (`state moderator:
engine ~ of moderators ~ chosen before start`), each `Setting { name,
label, options, labels, default, needs_platform, opens }`: what the
choice is (the `~ of` list's own name, `"how the game is told"`), the
list's entries and their names, the declared value, the options the
platform must provide for (`~ needs platform for monkeypaw`), which a
lobby that cannot hides, and for each option the seats it opens: the
characters with a `~ when` that holds once that option is chosen
(`storyteller` opens `storyteller`). `talk`: the story's `talk` channels,
in source order, `Channel { id, label }`, so a lobby can say how a cohort
talks before play.

**`Start`**: `nib` (a Nib to start at), `pov` (a character from `povs` or
`selectable`), `hints` (offer hints; a Linker may turn them off), `settings`
(the lobby's choices, by name: `{"moderator": "storyteller"}`; each must be
one of `Meta::settings`' options, and the rest stay as declared), `seats`
(a cohort: the character each Linker plays, `guest` for a character `~ one
per linker`; empty for one Linker).

**`Action`**: `TakeLink(id)`, `Answer(words)` (the first open input not
yet answered, or the first), `AnswerTo { ask, words }` (the input whose
`Ask::id` is `ask`), `Vote { who, how, proof }`,
`TakeFork { fork, from }`, `Wait(ms)`, `As { seat, action }` (in a cohort:
the Linker in `seat` does `action`). A `Wait` is part of the log like any
other action, so a replay takes timed Links where the reading did: the
platform logs one when a timed Link's time runs out (or whenever it likes;
time that has passed is only ever counted once).

**`StoryMap`**: `nodes` (`{ id, title, tags }`, in source order) and
`edges` (`{ from, to, kind, id, label, stands_in_for, conditional }`, `kind`
one of `link`, `fork`, `next`, `way`). For the platform's path tree and the
Inker's path analytics; forks are edges marked as forks, so the platform
decides who sees them.

**`View`**:

| Field | |
|---|---|
| `nib` | The Nib the pov is at. |
| `tags` | Its tags: `finale`, `ending`, `epilogue`, `act`. |
| `title` | Its `title: "…"`, if the passage has one; else none. For a heading over the Nib, or a reading's path. |
| `pov` | Who the Linker looks through. |
| `now` | The clock's stop. |
| `text` | The paragraphs the last action (or the start) showed, in order: `Para`s, each a list of `Span { text, style, pause }` with `style` from `italic`, `bold`, `strikethrough`, `redacted`, `cue`, `direction`. A `redacted` span's text is `█`, one for each character hidden: redacted words never reach the view, only their length. A `Para` also has `pause` (a `Pause { ms, kind }` to wait after the paragraph before it, from `[after 2s]` or `[beat 2s]`), `verse`, `quote` (a `Quote { kind, by, first }` for a paragraph in a `[quote …]` block, `first` on the one that begins it), `speech` and `item` (below); a span's `pause` is set only on text appended after a wait. `Para::plain()` reads one as text. See `run.md`, Text. |
| `links` | The Links offered: `{ id, label, due_in, consensus }`, the label a `Para`. `due_in` is set on a Link timed in real time (`~ after 5m`): the milliseconds left before it is taken by itself. It cannot be taken (`not_offered`); its time runs from when it was first offered this turn, and the platform counts it down and sends `Wait`. `consensus` is set on a Link that is a vote (`~ consensus`): `{ chosen_by, mine }`, the seats that have chosen its target so far, in order, and whether the Linker seeing it is one. Only those the vote is for see those Links. |
| `asks` | The open inputs: `{ id, kind, prompt, options, labels, methods, method_labels, length, max, voted, answered, value, votes }` (Asks, below). |
| `talk` | The `talk` channels the Linker served hears, in source order: `Talk { id, label, open, speaks, as_name }` (the NIF says `as`). `open`: it may be spoken in now. `speaks`: they are among those who may speak in it. `as_name`: the name their words appear under, the face they show. A message is the Linker's to send when `open` and `speaks`; who reads it is everyone the channel is listed for. The messages are the platform's (`run.md`, Talk). |
| `over` | Nothing offered, nothing asked: the reading has ended. |

**Who speaks.** A line of dialogue (`@leo …`, under `dialogue: script` or
not) carries `speech: Speech { who, name, direction }`: the speaker's id,
their name as the reader knows it (`shown as` until `reveal`, then the
name, as the cue shows it), and the stage direction as written (`to you`).
While the speaker's name is redacted, `who` and `name` are none and the cue
is a bar. The cue stays at the front of the runs, so `plain()` reads
`Leo (to you): …`; each of its runs is styled `cue`, and the direction's
`direction` too, so a page can set the cue apart, restyle it per speaker,
or drop it and draw `name` itself. Every paragraph of one speech has the
same `speech`; other paragraphs have none.

**List entries.** `{list the_list}` shows a paragraph per entry, each with
`item: Item { list, mark, struck }`: the list, the entry's mark
(`pending`), and whether it is struck. The text is the entry as shown,
`Leo (pending)`, struck through when struck, so a page that ignores `item`
still reads right. A heading line before the list is an ordinary
paragraph.

**Asks.** Each open input, and how it is answered:

| `kind` | Asked by | Fields it fills | Answer |
|---|---|---|---|
| `name input` | `{name input for: me.name, max: 12}` | `prompt`, `max` | `Answer([name])`: one or more words, joined with spaces; not empty, at most `max` characters |
| `text input` | `{text input for: report, max: 600}` | `prompt`, `max` | `Answer([text])`: anything, at most `max` characters |
| `choose input` | `{choose input for: pick, from: cantrip, length: 3}` | `prompt`, `options`, `labels`, `length` | `Answer([option, …])`: options by id, in order; exactly `length` of them when it is set. With `length: 1` the story keeps one value, not a list |
| `ballot` | `{ballot for: chosen_special, from: specials, voters: all(guest)}` | `prompt`, `options`, `labels`, `voted` | `Answer([option])`, once per voter; refused (`bad_answer`) for anyone not among `voters:`. Not asked once decided |
| `note` | `{note who: cover, is: suspect ~ in notebook}` | `prompt`, `options` and `labels` (whom), `methods` and `method_labels` (what) | `Answer([whom, what])`. A note the story refuses is not an error: the text says why, and nothing is kept |
| `accuse` | `{accuse who: suspect, how: scenario.methods, …}`, the jury | `prompt`, `options` and `labels` (the suspects), `methods` and `method_labels` (how; empty when the jury asks no how), `voted` | `Vote { who, how, proof }` (`how` is `""` when there are no methods). Not asked once decided |

`id` names the input, to answer it by: its `for:` as written (`me.name`,
`moderator`), else its kind (`note`, `accuse`); a second input with the
same would be `moderator#2`. `options` and `methods` are ids; `labels` and
`method_labels` are their names as the reader knows them, in the same
order (a bar while redacted), for the buttons. `voted` says whether the
Linker being served has voted. `answered` and `value` say whether they
have answered it here, and with what (the words, last given): an answered
input stays open, so a page can show it done and let it be changed.
`votes`, for a `ballot` or the jury, is `{ voter, cast, of }`: whether the
Linker served has a vote, and how many of those who do have cast one, never
who.

Answer one input with `AnswerTo { ask, words }` (`{:answer, ask, words}`).
`Answer(words)` (`{:answer, words}`) answers the first not yet answered,
or the first if all are: enough for a Nib that asks one thing. A `Vote`'s
`how` is `""` (or `nil` through the NIF) when the jury has no methods.

**`Refused`**: `{ kind, message, at }`. `kind.code()` gives a stable name
for an Elixir atom:

| Code | When |
|---|---|
| `bad_ir` | Not JSON, not an Inklink, or an IR version this engine does not read |
| `not_offered` | No Link with that id is in the view |
| `not_asking` | An answer or vote with nothing asking for one |
| `bad_answer` | The answer or vote does not fit what is asked |
| `step_limit` | The action did more than one action may (below) |
| `unsupported` | The story uses something the interpreter does not run yet |
| `story_error` | The story went somewhere the interpreter could not follow: a missing passage, a pov nobody may play |
| `panic` | A bug in the engine, caught. Report it with the log. |

## Events

The platform keeps one log per reading
([`platform/events.md`](platform/events.md)). Some events are the Linker's
(`link_taken`), some the platform's (`rating_asked`), and some the
engine's: whatever follows from the story, the seed and the actions, so a
replay reports it again, exactly. `state.events()` holds those, for the
action that made the state. The platform wraps each in its envelope (ids,
stream, version, times); `event.to_json()` gives the part the engine
knows: `{"type", "type_version": 1, "origin": "engine", "data"}`.

The catalogue (`engine::CATALOGUE`; a test fails if this table differs):

| Type | `data` | When |
|---|---|---|
| `nib_shown` | `nib`, `passed`, `links`, `visit`, `changes` | After every action, and at the start: the Nib in front of the Linker, the passages the action went through on the way, the ids of the Links offered, how many times the Nib has been arrived at, and how the action changed the values marked `~ track` (`{"leo.trust": [2, 3]}`; empty when nothing tracked changed). |
| `ending_reached` | `ending` | The action arrived at a `[finale]` Nib. Its name is the ending's id. |
| `measured` | `ending`, `values` | With `ending_reached`, when the Inklink declares a `measure`: each measure's value, worked out at the ending (`{"players": 8, "special": "heist"}`), for tuning from real readings. |
| `reading_finished` | `ending` | Nothing is offered and nothing asked. `ending` is the last finale reached, or null. |
| `checkpoint_reached` | `checkpoint` | A passage says `checkpoint name`: the world is saved there. |
| `died` | `who`, `at` | A character died during the action, at that place. |
| `rewound` | `who`, `stop`, `checkpoint`, `echo`, `cause` | Someone went back: to the start of `stop`, or to `checkpoint` (else null); as an echo re-living it, or with the world going back; `cause` is `rewind` (a Link) or `death`. |
| `echo_ended` | `who` | An echo reached the present again. |
| `turn_ended` | `stop` | The clock's stop `stop` ended. |

**Order.** An action's events come in the order things happened: what the
interpreter met while playing it (a death, the fall back that caught it, a
checkpoint, a turn's end), then `nib_shown`, then `ending_reached` and `measured`, then
`reading_finished`. The platform puts the Linker's `link_taken` before
them, and its own `rating_asked` between `ending_reached` and
`reading_finished`.

**`measured`** is the Inker's own report of a game, for tuning it from
real readings: `measure players: players` in the config, worked out when
an ending is reached. The engine knows nothing of what the names mean; the
platform keeps the event like any other and can group readings by any of
the values (Ex 7: town wins by `special` and `players`, set beside the
rates its rules model predicts). Values are JSON: numbers, text, ids,
`true`/`false`, lists; one that cannot be worked out is `null`.

**`nib_shown`** comes once per action, answers included: a new view is a
Nib put in front of the Linker again. `passed` lists the passages the
action entered before the one shown (an act, a `next:` hop, a checkpoint's
fall back), oldest first. `visit` counts arrivals: it does not go up when
an act shows its result and leaves the pov where it was. It is the story's
own count, the one `visits` and `visited` read: it belongs to the path the
reading kept, so a rewind, a death's fall back, or a fork taken from an
earlier state takes it back with everything else. "Re-reads" from `visit`
are re-reads along the kept path; how often a Nib was put on screen at all
is the count of `nib_shown` events in the stream.

**Finales and endings.** A `[finale]` passage is an ending, and its name is
the ending's id. An Inklink may have many, reached by Links (Ex 2, Ex 3) or
by the clock (Ex 1's `terminus`). `[epilogue]` is a coda after one, and a
passage may be both (Ex 3's `the_list`). `ending_reached` is reported on
arriving at a finale; `reading_finished` names the last finale reached,
which the ratings box is about.

Epilogues are ordinary passages, joined by Links: each finale may lead to
its own, several may share one, and a finale may lead to a run of them
(how the hero's story ends, then that the villain lived, then a hint of
the next book). The ending stays the last `[finale]` passed, so tag only
the true ending `[finale]`, and the epilogues after it `[epilogue]`.

**What changed.** A step reports what it changed for the values marked
`~ track`, in `nib_shown.changes` (events.md §9.8). **Not yet:** at a
cohort, the engine's events are the actor's; locks, claims and clashes in a
stream of the shared world are still to come.

## The log, and what to persist

For each reading, persist: `ENGINE_VERSION`, which IR (the platform's own
id or hash for it), the seed, the `Start`, and the actions. That is enough
to rebuild every state of the reading. States themselves need not be
stored; keep the latest in memory for speed.

**Versions.** Under the same `ENGINE_VERSION`, a log replays exactly. The
version goes up whenever a change could make an old log read differently:
a different roll, a different order, a Link offered or not. A log from an
older version may still replay, but nothing promises the same text, and a
replay may be refused partway (`at` says where). The platform's own event
log keeps what the Linker actually saw, so nothing is lost either way.

Version 2 (v0.6.3): in a cohort, a deck's `rest` counts only the guests,
`nib_shown` counts the actor's own `visit` and `passed`, a consensus vote
may be changed, and `Answer` without an id goes to the first input not yet
answered. Alone, only an encounter reads differently: its passages are in
the place it began, so going into one fires no `leave` or `enter`, and
whoever follows the pov stays in that place.

**Why it is deterministic.** Every map in the interpreter is a `BTreeMap`
or `BTreeSet`, so nothing depends on a hasher's order. Every roll and
shuffle comes from the seed. Nothing reads the clock or the environment.
And a view is worked out exactly once per action, the same way whether the
action was taken live or replayed, so anything that looking costs (a `when`
that rolls) is spent the same number of times.

## The step limit

One action may enter at most `run::MAX_ENTERED` (64) passages and evaluate
at most `run::MAX_STEPS` (100,000) expressions. Past either, it is refused
with `step_limit`, and the state before it is untouched. The most any
action in Ex 1 to 3 does, over thousands of random readings, is 3 passages
and about 100 expressions.

The passage limit matters most. Two passages whose `next:` lead to each
other recurse, and a stack overflow ends the process: no Rust code can
catch it, and inside a NIF it would take down the BEAM. With the limit, a
`next:` loop needs under 64 KB of stack in a release build (about 256 KB in
a debug build). `a_next_loop_hits_the_step_limit` runs it on a 512 KB
thread.

## Costs

`take_link` clones the run and plays on the clone. The run keeps a
snapshot of the world at the start of every turn (for rewinds and echoes);
the snapshots sit behind `Arc`s, so a clone copies pointers to them, not
the snapshots. Measured through the NIF (release, a small cloud machine),
on the examples:

| Call | Ex 1 (109 KB IR) | Ex 2 (239 KB) | Ex 3 (71 KB) |
|---|---|---|---|
| `load` | 2.6 ms | 5.1 ms | 1.3 ms |
| `start` | 0.25 ms | 0.17 ms | 0.04 ms |
| `take_link`, 30 Links in | 0.22 ms | 0.20 ms | |
| `take_link`, 400 Links in | 0.51 ms | 0.25 ms | |
| `view` | 13 µs | 3 µs | 2 µs |
| `replay` of 30 actions | 8.2 ms | 6.7 ms | 0.4 ms (8) |

Before the snapshots were shared, a Link 300 in to Ex 1 took 25 ms. What
still grows is what NPCs have seen (Ex 1's sightings, one entry per person
per turn), copied into each new snapshot. Sharing it the same way is the
next step if a long game needs it.

## The NIF

`Inkjot.Engine` (in `elixir/`, with `mix.exs` at the root of this
repository) wraps `native/inkjot_nif`, a Rustler crate. The `inkjot` crate
itself stays dependency-free: Rustler is only in `inkjot_nif`.

```elixir
# The platform's mix.exs
{:inkjot, github: "Xs-and-10s/inkjot-compiler-rust", tag: "v0.6.4"}
```

It needs Elixir 1.15 or later and a Rust toolchain (1.91 or later) where it
is compiled: Rustler builds the crate in release mode with `mix compile`.

```elixir
{:ok, inklink} = Inkjot.Engine.load(File.read!("ex3.json"))
{:ok, state} = Inkjot.Engine.start(inklink, 42, %{})
%{nib: nib, links: links, text: text} = Inkjot.Engine.view(state)
# text: [%{plain: "…", runs: [%{text: "…", style: ["italic"], pause: nil}],
#         pause: nil | %{ms: 2000, kind: "after"}, verse: false,
#         quote: nil | %{kind: "letter", by: "A. K." | nil, first: true},
#         speech: nil | %{who: "leo" | nil, name: "Leo" | nil, direction: "to you" | nil},
#         item: nil | %{list: "the_list", mark: "pending" | nil, struck: false}}]
# title: nil | "The Far Bank"
# asks: [%{kind: "choose input", prompt: "…", options: ["frost"], labels: ["frost"],
#          methods: [], method_labels: [], length: 3, max: nil, voted: false}]
# links: [%{id: "…", label: "plain label", runs: [%{text, style}], due_in: nil | 300_000}]
# {:ok, later} = Inkjot.Engine.act(state, {:wait, 300_000})
{:ok, next} = Inkjot.Engine.take_link(state, hd(links).id)
[%{"type" => "nib_shown", "origin" => "engine", "data" => data} | _] = Inkjot.Engine.events(next)
{:ok, again} = Inkjot.Engine.replay(inklink, 42, %{}, Inkjot.Engine.actions(next))
```

| Call | Returns | Scheduler |
|---|---|---|
| `build(source)` | `{:ok, ir_json}` or `{:error, [message]}`; the same bytes as `inkjot build` writes and `examples/ir/` holds, so an IR can be checked against its source with `cmp` | dirty CPU |
| `load(ir_json)` | `{:ok, inklink}` | dirty CPU |
| `meta(inklink)` | a map with atom keys | normal |
| `start(inklink, seed, start \\ %{})` | `{:ok, state}` | dirty CPU |
| `view(state)` | a map with atom keys | normal |
| `events(state)` | a list of maps with string keys, as the platform's log stores them | normal |
| `actions(state)`, `seed(state)`, `ending(state)` | the log | normal |
| `retelling(state)` | `[%{kind: "chapter" \| "paragraph" \| "folded", text}]` | normal |
| `take_link(state, id)`, `act(state, action)` | `{:ok, state}` | dirty CPU |
| `forks(state, link, from \\ nil)` | `{:ok, [%{id, label, runs}]}` | normal |
| `any_forks(state, from \\ nil)` | `{:ok, boolean}` | normal |
| `take_fork(state, fork, from \\ nil)` | `{:ok, state}` | dirty CPU |
| `asked_from(inklink, nib)` | `[passage]` | normal |
| `map(inklink)` | `%{nodes: […], edges: […]}` | dirty CPU |
| `replay(inklink, seed, start, actions, upto \\ nil)` | `{:ok, state}` | dirty CPU |
| `replay_all(inklink, seed, start, actions)` | `{:ok, [state]}` | dirty CPU |
| `engine_version()` | `2` | normal |

- **Handles.** An `inklink` and a `state` are resources: references the
  Elixir side holds, never copies. The BEAM frees them when nothing holds
  them. Keep one state per Nib shown, if going back needs it.
- **Terms.** `start` is `%{nib: _, pov: _, hints: _}`, every key optional.
  An action is `{:take_link, id}`, `{:answer, [word]}`, `{:answer, ask,
  [word]}`, `{:vote, who, how | nil, [proof]}`, `{:take_fork, fork, from}`,
  `{:wait, ms}` or `{:as, seat, action}`. A refusal is
  `{:error, {code, message, at}}`. A term of the wrong shape raises
  `ArgumentError`.
- **Schedulers.** Every call that plays the story or reads a whole file runs
  on a dirty CPU scheduler. A Link takes 0.2 to 0.6 ms (above): under the
  1 ms a NIF may hold a normal scheduler, but too close, and it grows with
  a long game. A dirty call costs a few microseconds more. The calls that
  only read a state take microseconds and run on normal schedulers.
- **Stack.** The step limit keeps the engine's stack small in a release
  build, so a `next:` loop is refused on a scheduler thread too.
  `Inkjot.Native` always builds in release mode.
- **Tests** (`mix test`, `elixir/test/`): StreamData properties over
  random readings of Ex 1 to 3 (replay gives the same views and events;
  acting never changes a state; a Link not offered is refused; every event
  is in the catalogue), a `next:` loop refused with the VM alive, and a
  Link under a millisecond deep into Ex 1.

The platform's stub engine can serve as an oracle: run its Ex 3 scenarios
against `Inkjot.Engine`, and compare the two engines' views over random
readings.

## A cohort

`Start { seats: vec!["guest"; 7], .. }` seats a cohort of seven Linkers
at Ex 7's gathering, each a seat of `guest` (`guest_1` to `guest_7`), refused if the
Inklink's `cohort:` does not allow that many or a seat is no one a Linker
may play. `cohort:` counts the seats of a kind `~ one per linker` (Ex
7's guests), where the story has one: a seat of its own, such as the
Storyteller, is over and above, so `cohort: 5..=12` seats five to twelve
guests and a Storyteller too. The lobby's `settings` are set first; then a character with a
`~ when` may be played only when it holds (Ex 7's Storyteller, `~ when
moderator == storyteller`), and one also `~ needed` must be, whenever it
holds. Then:

- Every action is someone's: `Action::As { seat, action }`. A bare action
  is refused (`not_offered`), except `Wait`, which is the cohort's.
- Each seat has its own view, `state.view_of(seat)`, worked out after
  every action; `state.view()` is the one who acted. A seat the action
  showed nothing new to, at the same Nib, keeps the text it was reading.
- A Link `~ for cohort` moves everyone; a consensus or a ballot waits for
  the others (`run.md`, Votes in a cohort). Forks and Inquests are solo.
- The events are the actor's: `nib_shown` is the Nib in front of the one
  who acted, its `visit` their own arrivals there, and its `passed` what
  they passed (a `~ for cohort` Link moves the others too, but those are
  not the actor's). The other seats' views say where they are.
- A `rest` card in a deck (`card townsfolk: rest`) is one for each seated
  Linker of a kind `~ one per linker`: a seat of its own (a Storyteller)
  draws no card.
- The log is the actions, `As` and all; a replay seats the same cohort and
  plays them, every seat seeing what it saw.

In Elixir: `start(inklink, seed, %{seats: List.duplicate("guest", 7)})`,
or with a Storyteller, `start(inklink, seed, %{seats: ["storyteller" | guests],
settings: %{moderator: "storyteller"}})`;
`act(state, {:as, "guest_2", {:take_link, id}})`, `view(state, "guest_2")`
(`{:ok, view}` or `{:error, :no_seat}`), `seats(state)`.

## Not yet

- **Stops through the engine**: Ex 1's table of stops (everyone commits a
  move, then the stop resolves) is played by the interpreter and `inkjot
  test`; its claims and stops are not yet tested through `As`.
- **`snapshot`/`restore`**, once readings get long enough to need them.
- **Precompiled NIFs** (`rustler_precompiled`), so the platform's build
  needs no Rust toolchain.
