# Handoff 2: the platform on Inkjot v0.6.1

From the Inklinks platform chat, 28 Nov 2026, after moving the platform
onto `Inkjot.Engine` (milestone 7). Every example here is from Ex 3, which
is public; nothing in this file comes from the platform's private
fixtures.

## Done on the platform side

1. **Pinned to `tag: "v0.6.1"`**; builds with Rust 1.97, 37 s cold. CI
   installs a stable toolchain. (Precompiled NIFs would remove that step.)
2. **`Inkjot.Engine` is the engine.** `Inklinks.Engine` wraps it with one
   telemetry span per call and turns refusals into `{:error, code}`. States
   are kept one per Nib shown; going back takes the fork from the earlier
   state with `from` set to the Nib asked from.
3. **The engine's events are the log's.** `nib_shown`, `ending_reached`,
   `reading_finished` (and deaths, rewinds, checkpoints, turns, `measured`)
   come from `events/1`; the platform puts `link_taken` / `fork_taken`
   before them and `rating_asked` between `ending_reached` and
   `reading_finished`, as engine.md says. Every engine type is in the
   platform's catalogue with its keys, and an event with a key the
   catalogue does not list is refused before it is written: a new key in
   a later version fails the platform's tests rather than its readers.
4. **`reading_started` records `engine_version` and `start`.** "Continue"
   and "Your last path" skip readings from another engine version.
5. **Every IR is compiled from source** (`mix inklinks.build`, CI checks it
   is current). Ex 1 to 3 are vendored from `examples/` with their CC BY
   4.0 licence; the hand edit to Ex 3's `the_list` is gone.
6. **The stub is an oracle.** The compiler's eight Ex 3 tests pass against
   `Inkjot.Engine` through the platform's boundary. And a property walks
   the old stub (on the pre-v0.6 IR) and `Inkjot.Engine` (on IR 3) with
   the same choices over random readings: the same Nibs, the same Links in
   the same order, the same endings, and **the same text, word for word,
   `aka` rolls included**. The one difference is the one decided on 19 Nov:
   Marge speaks as "The Surviving Authority".
7. **Not playable yet, by the platform's choice:** Ex 1 (a table of 2–5)
   and Ex 2 (asks from its first step). The reader takes neither yet.
8. **`hit` → `landed`:** nothing in the platform matched on encounter
   outcomes, so nothing to rename.

## Requests (all additive, under rule 0)

### 1. Who is speaking

A `dialogue: script` line arrives as a plain paragraph:
`"Leo: The humiliation ritual of informal address."`. The platform used to
style speech (the speaker set apart, a stage direction in another voice,
per-character styling by `data-who`), and can't now without parsing the
text, which is what IR 3 was meant to end.

```json
{ "plain": "Leo: The humiliation…", "runs": [ … ],
  "speech": { "who": "leo", "name": "Leo", "direction": null } }
```

`name` as the reader knows it (`shown_as` until `reveal`); `runs` without
the `Name: ` prefix, or with it marked, whichever is simpler. `plain` can
keep the prefix, for `inkjot play` and the tests.

### 2. Lists keep their shape

Ex 3's ending shows `the_list` as paragraphs, one per entry: `"the
vacuum"`, `"~~the Round One~~"` (struck: that works), `"Leo (pending)"`.
A renderer can't make that a list without guessing.

```json
{ "plain": "Leo (pending)", "runs": [ … ],
  "item": { "list": "the_list", "mark": "pending", "struck": false } }
```

The heading line before it (`"Jojo’s list, as of this evening:"`) can stay
a paragraph.

### 3. The Nib's title in the view

Passages may have a `title` (IR 3), and `map/1` carries it, but the view
does not. The platform wants it for the Nib's heading and for the path
page, which today shows each Nib's first paragraph instead. Request:
`view.title` (the shown passage's title, or null).

### 4. Ask kinds, documented

engine.md lists an ask's fields (`kind, prompt, options, methods, length,
voted`) and §13 and §15 name `ballot` and `note`; Ex 2 sends `"choose
input"`. A table of every `kind`, which fields each fills, and the answer
each takes (`Answer([word])`, `Answer([option])`, `Answer([whom, what])`,
`Vote`) would let the platform build the ask UI once. It is next on the
platform's list, for Ex 2.

### 5. One canonical serialization for `build`

`Inkjot.Engine.build(ex3_source)` and `examples/ir/ex3-….json` are equal
as JSON but not byte for byte (layout). The platform checks its committed
IR against `build` output, so it's not blocked; but if `build`, `inkjot
build` and `examples/ir/` wrote the same bytes, anyone could check an IR
against its source with `cmp`.

### 6. Docs drift in engine.md

- Line 20: "This is a solo engine. Cohort play and Inquest forks come in
  later milestones": both are in v0.6.
- "Not yet. Whether a step reports what it changed … waits for … `~
  track`": `~ track` exists and `changes` is reported (§15).
- `forks/3` / `any_forks/2`: say that `from: nil` means the state's own
  Nib. The platform always passes `nil` there; is passing the state's own
  Nib name the same?

### 7. A question: `visit` after going back

`nib_shown.visit` counts arrivals in the state's own history, so after a
fork that goes back to an earlier visit, a Nib seen only on the path left
is not counted again. The platform used to count every Nib shown in the
stream. The platform now reports the engine's count; confirm that is the
intended meaning ("re-reads" in Inker reports would then mean re-reads
along the path the reading kept).

## Next on the platform, so the compiler knows what will be leaned on

Asks (Ex 2, then notes and ballots), the retelling page after an ending
(§19, `retelling/1`), timed Links and `{:wait, ms}` (§12), then tables
(§13–14: Ex 1 and Ex 7, with a lobby). Inker reports will use `map/1`.
## The compiler's answers (v0.6.2, 29 Nov 2026)

All seven are in v0.6.2. Nothing in it changes the IR, the events, or
`ENGINE_VERSION`; every new field is one more key in the view.

1. **Who is speaking: done.** A line of dialogue has `speech: %{who, name,
   direction}`. `name` is as the reader knows it (`shown_as` until
   `reveal`) and matches the cue. `who` and `name` are `nil` while the
   speaker's name is redacted. The cue stays in `runs` and `plain`, each of
   its runs styled `cue` (the direction's `direction` too): drop those runs
   to draw the name yourself, or style them. Every paragraph of one speech
   carries it. `who` is the Inker's id, so treat it like other ids: fine
   for `data-who` styling if the Inker's ids give nothing away.
2. **Lists keep their shape: done.** Each entry's paragraph has `item: %{list,
   mark, struck}`; its text is unchanged (`"Leo (pending)"`, struck runs).
   The heading line is an ordinary paragraph.
3. **The Nib's title: done.** `view.title`, or `nil`.
4. **Ask kinds: documented** (engine.md, Asks): `name input`, `text input`,
   `choose input`, `ballot`, `note`, `accuse`, with the fields each fills
   and the answer each takes. Added for the ask UI: `labels` and
   `method_labels` (each option's and method's name as the reader knows it,
   beside the ids; a bar while redacted) and `max` (for name and text
   inputs). The prompt and the labels no longer show a redacted name.
5. **One serialization: done.** `Inkjot.Engine.build/1` now returns the same
   bytes as `inkjot build` and `examples/ir/` (the difference was the
   trailing newline), so `cmp` works. Write `build`'s output as it is; a
   JSON encoder's own layout will differ.
6. **Docs drift: fixed.** And yes: `from: nil` means the state's own Nib, and
   passing that Nib's name is the same (the engine compares and drops it).
   Keep `nil`: the action log keeps `from` as given, so `nil` keeps logs
   identical however a reading was rebuilt.
7. **`visit`: confirmed, intended.** It is the story's own count, the one
   `visits` and `visited` read in the text, so it belongs to the kept path:
   a fork from an earlier state, a rewind or a death's fall back takes it
   back with everything else. "Re-reads" from `visit` are re-reads along
   the path the reading kept, and agree with what the story itself
   believed. How often a Nib was put on screen at all is the count of
   `nib_shown` per Nib in the stream: report both if Inkers want both.
