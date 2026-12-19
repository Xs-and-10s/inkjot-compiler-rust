# Running a story

`inkjot play` and `inkjot test` run a story through a small interpreter over
the IR (`src/run/`). It is the first piece of an Inklinks runtime: it plays one
Linker at a time, Link by Link.

```
inkjot play examples/ex3-the-fall-of-the-old-regime.twee
inkjot test examples/ex2-the-ninefold-cell.twee examples/tests/ex2-the-ninefold-cell.tests.twee
```

Both read every file given as one story, as Twine does with a story split
across files. Errors name the file and line they really came from.

## Writing tests

A test is a passage tagged `[test]`. Keep tests in their own file beside the
story, so the story file stays exactly what a Linker plays:

```
:: the_chin_comes_back_in_the_last_scene [test]
start: arrival
do: "“Nothing. They’re nice. One of them scratched my chin.”"
expect: the_list.has(skittles)
expect text: "Scratched. Your. Chin."
do: "Run"
do: "The cat flap bangs"
do: "Go and meet the Round One"
do: "Press the big button"
do: "The coup begins"
expect text: "I told you it was good."
```

| Statement | Meaning |
|---|---|
| `seed: n` | Seed the dice and shuffles. First line only; the default is 1 |
| `start: passage` | Begin at a passage. Add `~ as who` to say whose eyes |
| `as: who` | Look through someone else from here on |
| `given: effect` | Change the state directly: `given: learn two_hands`. If it sends the pov somewhere (a scene played as turns pass), they arrive |
| `do: "label"` | Take the available Link with this label |
| `do: hall#2` | Take a Link by its id |
| `do: wait 5m` | Real time passes: a Link timed `~ after 5m` is taken by itself |
| `expect: expression` | The expression holds now |
| `expect text: "…"` | The text shown since the last `do` contains this |
| `expect no text: "…"` | …does not contain this |
| `expect link: "…"` | A Link with this label is on offer |
| `expect no link: "…"` | …is not on offer |
| `expect at: passage` | The pov is at this passage |
| `start: passage ~ as a, b` | Begin with several Linkers, one playing each |
| `answer: "Mara"` | Answer the first open input with text |
| `answer: gust, spark, hush` | …or with the things chosen |
| `vote: vell ~ how device ~ proof cufflink` | Cast a ballot for the jury, citing proof |
| `expect events: ending_reached, died` | The engine reported these since the last action (`docs/engine.md`, Events); `not died`: it did not |
| `expect fork: "Suppose …" ~ for "Say …"` | An Inquest here would offer this fork, standing in for that Link |
| `take fork: "Suppose …"` | Take a fork, as an Inquest would. The Inquest itself is the platform's to spend |

`inkjot check` checks tests like any other passage, so a misspelled label's
passage, an undeclared name or a malformed effect is caught before anything
runs.

A failed `do` ends its test, because the rest of the script no longer
describes what is on screen; the failure lists the Links that were on offer.
A failed `expect` is reported and the test goes on, so one run shows every
broken expectation. The story's own `expect:` checks run too, and fail the
test that triggers them.

`[test]` passages are left out of the IR that `inkjot build` publishes.

## How the interpreter reads a story

These are the rules it follows where the spec leaves room. Each was settled by
running the three examples.

- **Arriving** at a passage runs its header (`let`, effects, `expect`,
  `next:`), shows its body, and offers its Links.
- **`let` and `get`.** A `let` is worked out on arrival and then fixed for
  that visit: `let before: me.vults` remembers what you had. A `get` is worked
  out each time it is read: `get aligned: orrery.ember == orrery.tide` is true
  the moment the planets line up, even later in the same passage. A `get` that
  reads another `get` reads it fresh too. A `let` that reads a `get` takes its
  value at that moment. `set` pins either one to a value; every `get` that
  reads it then sees the new value. `let stirs: roll d6` rolls once;
  `get die: roll d6` rolls on every read. `inkjot check` rejects a `get` that
  depends on itself.
- **A passage's `let`s run again** whenever its Links are worked out again:
  on returning to it after an act, and each time it is embedded.
- **A sub-Nib sees its parents' `let`s**: `orrery:crank` sees those of
  `orrery`, as `inkjot check` already assumes.
- **An `[act]` passage shows its result, then returns** the pov to where they
  were, with that passage's Links on offer again. If the act moved them
  (`move me to ossuary`), they arrive at the new place instead.
- **A `next:`** plays the passage and carries straight on to the next one.
- **Walking**: wherever a way leads from the pov's place and is open, a
  "Go to …" Link is offered at the `walk` act's cost. In a world of cells
  (`dining@1`), the walk arrives at the destination's cell for that time.
- **A cell is a time**: arriving at `dining@2` makes it stop 2.
- **A resource is each character's own** unless it is tagged `shared`.
- **A state declared in a passage** belongs to that passage's place, or to
  the character or NPC whose margin it is: `orrery.ember`, `vell.cornered`.
- **In reach**: a `take` Link is offered while the item lies in this place, or
  is held by an NPC who is here (that is how Wren lifts the letter).
- **Costs** spend the resource the config names, `default cost: vults`;
  without one, acts cost nothing (`inkjot check` says so). The last cost
  entry whose condition holds applies; `rest` takes everything left. A Link
  the pov cannot afford is not offered.
- **Reserved resource names.** Three resources belong to the player, not
  the world, and the engine reads them by name: `rewinds` (charges to go
  back), `hints` and `inquests`. A rewind does not restore them. Every
  other name is the Inker's.
- **`[lib everywhere]`** passages add their Links to every passage.
- **The config's `let`s and `get`s** are in scope in every passage, worked
  out on arrival like a passage's own (a `get` each time it is read).
- **Randomness** comes from the run's seed, so the same seed and the same
  choices always give the same story. A bare `d6` or `d20` rolls a die each
  time it is read, as in `table standoff: roll d6 + bonus`.

## Text

Prose, Link labels and every quoted string read the same way. Braces hold
an insert or an expression: `{present}`, `{coins}`, `"Keeper of {here}"`.
`\{` and `\}` are literal braces, `\"` a quote inside quoted text, `\\` a
backslash, and `\*` an asterisk that is not emphasis.

- **When it is worked out.** Prose and Link labels, each time they are
  shown. A `label`, `shown as`, a fact's text or a hint, each time it is
  shown. An effect's text (`set title: "Keeper of {here}"`, `say`), once,
  when the effect runs.
- **How values read.** An id reads as its name (below); a list as "a, b and
  c"; a number of a thousand or more with `'` marks (`1'000`); nothing as
  empty.
- **Inline choice:** `{if lied then "a liar" else "an honest girl"}`.
  Quotes nest inside braces.
- **Helpers:** `plural(n, "card")` is "card" when `n` is 1, else "cards"
  (`plural(n, "mouse", "mice")` for an irregular one); `capital(x)`
  capitalizes the first letter.
- **Emphasis** (`*italic*`, `**bold**`, `***both***`; a run of four or
  more asterisks is plain text) is kept as styles, in
  prose, Link labels, and quoted text that is read: a `say` line, a hint, a
  fact's text, a description, a list entry. A name (`label`, `shown as`) and
  a value (`set motto: "…"`) keep their asterisks. The terminal and `expect text:` see plain text; list
  entries struck through (`strikethrough x on list`, style `strikethrough`)
  read `~~like this~~`.

**Names, as the reader knows them.** `{marge}` and `@marge` show what she is
`shown as` until `reveal marge`, then her name. `{marge.name}` is always her
name and `{marge.shown_as}` always what she is shown as. Ex 3's widow is
"the Surviving Authority" to the cats from start to end.

**Pacing.** The interpreter does not wait; it says where to. `[after 2s]`
and `[beat 2s]` put a `pause` on the next paragraph shown: a wait after the
paragraph before it, so two `[after 2s]` in a row show their paragraphs two
and four seconds in. With `append` the wait falls inside the paragraph,
on the run appended (Ex 1: "He winds it once, twice— *(two seconds)* The
lights die."). `after` simply waits; `beat` is a dramatic pause, which a
runtime that reveals on tap may let the reader skip; a bare `[beat]` is a
beat of the runtime's own length (`ms: 0`). Times are `2s`, `1.5s` or
`400ms`. A pause waits for the next paragraph that is shown: across a
modifier line with nothing under it (`[after 2s]` then `[quote …]`), but
not past a block that is not shown, which takes its pause with it. `[verse]`
marks its paragraphs as lines of verse. The runtime does the waiting, lets
a reader skip ahead, and shows everything at once for a reader who asks for
reduced motion.

**Names at the start of a sentence** are capitalised: "{foreman} stands"
reads "The foreman stands", and so does a speech cue, `@foreman`. A
sentence starts at the start of a paragraph or of a speaker's line, or
after `.`, `!` or `?` and a space, with any opening quote marks between (a
colon does not start one). `~ keep case` on a name
opts out (`npc poet: "ee cummings" ~ keep case`). A list's entries are
shown as written, being entries, not sentences.

**Speech cues** are styled by the config: `cue names: capital, bold` and
`cue directions: italic`, each a list of `capital`, `upper`, `bold` and
`italic`. Names are capitalised whatever the list says. A direction is
shown, in its parentheses: `@fenwick (to you)` reads "Mr. Fenwick (to
you): …". In the engine's view the cue's runs are styled `cue` (the
direction's `direction` too), and the paragraph says who speaks
(`speech`), so a page need not read the words to know (`engine.md`, Who
speaks). A `{list …}`'s entries likewise each say they are one (`item`).

**`narration:`** says whose words the engine writes for the pov in prose:
`{me}`. `narration: second person` reads "you"; `first person` reads "I"
at the start of a sentence and "me" elsewhere; `third person`, or nothing
said, reads the pov's name. A speech cue always names its speaker, the
pov too: `@you` in a witness's first-person testimony reads "Martha Rudd:
…", and "I" belongs to the prose (decided 21 Nov 2026). Prose is written by hand in whatever
person it is. A passage may say its own (`narration: first person` in its
header, for a witness's testimony), and its sub-Nibs (`martha:tom_out`) are
told as it is. `~ omniscient` may follow, for analysis; play ignores it.

**`[if c; then e]`** shows its block when c holds, and does e when the
block is shown; `[unless c; then e]` is its mirror. Effects in a passage
happen top to bottom as it is shown, so one block may unlock the next:

```
[if not rang; then set rang: yes]
The bell rings.
[if rang; then raise counted 1]
Someone counts.
```

Nothing is done while the interpreter only works out which Links are on
offer.

**Blocks.** An `[if]` chain is flat: another `[if]` in the same chain starts
it over, and `[else]` is the chain's. `[quote …]` and `[redacted until …]`
open blocks. `[end]` closes whatever opened last, the chain or the block,
so an `[if]` inside a quote ends before the quote does, and a quote inside
an `[if]` before the `[if]` does (Ex 8's struck letter). Nothing inside a
chain or block that is not shown is shown. A block left open is an error.

**Blockquotes:** `[quote letter ~ by "E. Garrard"]` … `[end]`, of kind
`sign`, `letter`, `poster` or `edict`. Each paragraph inside carries its
quote (`kind`, `by`, and `first` on the one that begins it), so a runtime
draws the letter or the edict as one block.

**Redaction**, three ways:

- `[redacted until record_closed]` … `[end]`: the paragraphs inside, while
  `record_closed` does not hold. A speaker's name is kept; what they said
  is not.
- `{redacted "TEN" until telegram.dry}`: a few words in a line.
- `npc organist: "the Organist" ~ redacted until telegram.dry`: the name,
  wherever it is shown (`{organist}`, `@organist`, a list entry).
  `{organist.name}` is still the name: asking for it is asking.

Redacted text never reaches the page. In its place is a run of `█`, one
for each character hidden, styled `redacted`, which a runtime draws as a
bar. Only the length is given away. When the condition holds, the text is
shown as written.

**`aka`.** `{leo.aka}` picks one of his names by his `~ pick` policy:
`shuffled` (the default: each name once, in a seeded order, then again),
`cycle` (in the order written), `random` (any, each time) or `first`.
`{all leo.aka}` shows every name.

## Targets and filters

**`where:` with `it`.** A kind filter may say which of the things it
counts: `count(guest, where: it.alive and it != me)`, `one(place, where:
it.next_to(here))`, and `all(…)`, the list of them. `it` is each candidate
in turn, and only inside `where:`. `in: here` still narrows to a place.

**Tags read as yes.** `it.timbered` is `yes` for a thing tagged `timbered`
(or made `like` an archetype that is), unless the thing stores a value of
that name. Three methods help filters: `x.next_to(y)` (a way joins their
places), `x.like(shaft)` (made from that archetype), `x.held_by(who)`.

**`~ at`: one Link per target.** `> [[Kindle {target}->spell:kindle]] ~ at
item here where: it.catches and not it.lit` is one Link for each item here
that fits, labelled with it, and `target` is that thing in the Link's
conditions, its effects, and the passage it goes to. `here` narrows to the
pov's place; `where:` filters with `it`. With no target, no Link. Each
Link's id is the Link's with `@target` added: `room->spell:kindle@lamp`.

**An act carries itself.** An `act` declaration's `~ at`, `~ when`, `~
learned from x` (as `me.knows.x`) and `~ then` go to every Link that names
it, so a spell is written once:

```
act kindle: cost 1 ~ learned from primer
~ at item here where: it.catches and not it.lit
~ then set target.lit: yes
```

A combo needs each of its acts known as well as itself, and costs their
sum unless it says.

**Link groups.** A `>` line with clauses and no Link lends its clauses to
every Link below it, up to the next blank line: `> ~ for eldric ~ when not
eldric.frozen`.

**Effects on a set.** Where a path starts with a list, the effect is done
to each member: `let due: all(guest, where: it.marked)` then `set
due.alive: no`, `raise growing.heat 1`.

## Measures

`measure name: expression` in the config is a value the Inklink reports
when a reading reaches an ending, in the engine's `measured` event, so its
Inker can tune it from real readings:

```
measure players: players
measure special: syndicate.special
measure nights: nights
measure saves: saves
```

A measure is about the whole reading, so it cannot say `me` or `you`.
Measures are worked out in the order written, at the ending; counters an
Inklink wants reported are ordinary `state`s it raises as it goes. A test
can check the event: `expect events: ending_reached, measured`.

## `on` handlers

The interpreter fires these events. Every handler for an event runs, in the
order written. Inside one, `actor` is who did it and `self` is the character
or NPC whose margin holds the handler (so `say self "…"` is the Host).

A handler names what its event happened to: one thing (`on enter marrow`),
or a kind, a tag or an archetype, for every thing of it (`on enter place`,
`on enter shaft`). Inside, the thing itself is `entered`, `left`,
`crossed`, `moved` or `taken`, by the event:

```text
on enter shaft by me when entered.burnt
~ then lower entered.crossings 1
```

`by me` keeps a handler to what the pov does; without it, an NPC walking
into a shaft would count too. `on turn ends` is `on turn`; `on turn
begins`, `on phase begins night` and `on hour ends eleven` are in "The
clock's names", below.

| Event | When | `what` |
|---|---|---|
| `start` | the run begins | — |
| `enter`, `leave` | anyone (a pov or an NPC) changes place | the place |
| `act` | a pov arrives at an `[act]` passage | the passage |
| `cross` | a pov walks along a way | the way |
| `take` | a pov takes an item | the item |
| `learn` | a pov learns a fact they did not know | the fact |
| `raise`, `lower`, `set` | a value changes | the value, `cleverness` or `glyph.broken` |
| `move` | anyone changes place, after `leave` and `enter` | who moved |
| `turn` | a turn ends | — |
| `begins`, `ends` | a turn, or a period's name: `on turn begins`, `on phase begins night` | the name, or nothing for any of them |
| `death` | anyone dies | — (`actor` is who died) |
| `loud` | a pov does a `loud` act, or takes a Link marked `~ loud` | the act |
| `out` | a fuse burns down | the fuse |

A `before` handler (`on before cross glyph_door`) runs first and may cancel
a walk or a take with `~ then stop`. `once` and `at most N` count the times a
handler actually ran. Handlers that set each other off more than eight deep
are stopped with an error, since that is almost always a loop.

## NPC agendas

At the end of each turn, after the `turn` handlers, every NPC with an agenda
(its own `[npc]` margin, and the `[archetype]` passage of what it is `like`)
takes one move. Dead, detained and `fix`ed NPCs sit it out.

1. Its margin `let`s are worked out, with `self` as the NPC and `here` as its
   place.
2. **It picks a goal**: the heaviest whose `when` holds and whose `toward`
   names somewhere. A goal toward nobody (no one holds the evidence) is passed
   over. Equal weights go to the one written first.
3. **It plans a route**: the shortest along the ways it may use. NPCs know the
   hidden ways but must respect `one way` and `open when`; `via wide` keeps to
   ways tagged `wide`. Toward a person means toward where they are.
4. **Reactions come first.** The first reaction whose `when` holds runs its
   `then`, and that is the NPC's whole turn. `self.heading` is the place its
   goal leads to (while there is a way there), and `self.leaving` means that
   place is `offstage`.
5. **Otherwise it walks**: one place a turn, two at `pace dash`, or what its
   `moves N per chronon` says (`moves none`: never). Each step fires `leave`,
   `enter` and `move`. On arriving it runs the goal's `then`.

`play` of a passage usually shows it where the pov stands. A passage of a
place that has Links of its own is a scene instead: the pov goes there,
once the action (or the turn) is done, as to an ending, and its Links are
what is offered. Keller's `then play cloakroom:dark` puts the lights out.

A goal may also say how it goes:

```text
:: warden [npc]
goal chase:
~ toward me
~ when self.roused and not self.paid
~ every 2 turns
~ where: it.salted and it.heat == 0

:: gleaner [npc]
goal glean:
~ wanders
~ where: it.salted and it.depth < 300
```

- `~ every 2 turns`: it walks only when the clock is a multiple of 2. The
  goal is still its goal on the other turns, and its reactions still run.
- `~ where: E`: it only goes through places where `E` holds, with `it` as
  the place. If the place it heads for fails `E` too (the pov is on
  unsalted ground), there is no way there, and it waits.
- `~ wanders`, in place of `~ toward`: each move is to a place next to it,
  picked at random from those it may go to. A goal with nowhere to wander
  to is passed over.

The words agendas lean on:

- `self.watched`: the pov is in the NPC's place, or something there watches,
  as a mirror does: `archetype mirror: ~ watches here when self.open`. In solo
  play, the character you are not looking through is unwatched.
- `nearest(living)`: the nearest living thing the NPC can reach (by its
  goal's `via`), other than itself and its own kind.
- `person`: any character or NPC, living or not. Built in, like `linker`
  and `living`; an Inklink does not declare it.
- `living`: characters and NPCs not dead and not tagged `lifeless`. A tag on
  an archetype counts for everything like it: `archetype statue: ~ lifeless`.
- `alone_with(a, b)`: the two share a place, and no other Linker or awake
  witness is there. Sleepers and NPCs who are not witnesses do not count.
- `x.last_seen(character, holding: evidence)`: whoever of that kind `x`
  last saw holding a thing with that tag, from the sightings NPCs take at the
  end of each turn.
- `x.offstage`: in a place marked `offstage`, or `offstage until` a passage
  not yet seen.
- `roll standoff`: roll a table and run every row the result falls in.
- `feign sleep`: `x.asleep` holds while the NPC pretends. A pretender still
  sees everything.
- `self.saw(dash, toward: self.heading)`: this turn, the NPC saw a dash that
  reached or passed that place, or ended nearer to it. See below.
- `dash toward p`, in a reaction: the NPC runs up to two places toward `p`,
  loudly. Vell's `chase` races a Linker to where she is going.
- `kill pov.all` kills every pov; `kill each in oubliette` everyone there.

## Time and motion

**A turn for each action.** `clock: 0.. ~ each action` makes every Link the
Linker takes a turn: after the act is done and shown, the turn ends (the
`turn` handlers, the clock, what was waiting on it, the NPCs' moves), and
the Links are offered again for the world as it is now. Not a turn: a hint,
switching pov, going back (`[[Undo->rewind]]` and the menu it opens), a
`pass` (which ends the turn itself), or a Link that leads to an ending.
Without `each action`, turns end as before: on a `pass`, or on a walk in a
world of stops, or when `turn ends when` says (below). Under `each action`,
what a Link shows is told before its turn ends.

**Effects on the clock.** A timing clause belongs to the effect before it,
on a header line, after a Link's or an act's `~ then`, or in a handler:

```text
set planks_out: yes ~ after 2 turns
> [[Whistle->here]] ~ then set hushed: yes ~ for 2 turns
~ then set gleaner.candle_lit: yes ~ after 3 turns when not gleaner.candle_lit
```

- `after N turns`: the effect's `when` is checked now, and the effect is
  done when the clock has gone on N turns, with the names it was written
  among (`target`) as they were. Asked again while it waits, it still
  happens once, when first asked.
- `for N turns`: the effect is done now, and N turns later what it changed
  is put back. Only `set`, `raise`, `lower` and `toggle` can last. Done
  again while it lasts, it lasts N turns from then, and still puts back
  what was there before the first.

N is a number or a name that holds one. Effects done on turn 0 `for 3
turns` hold on turns 0, 1 and 2. The waiting effects are part of the
world: a rewind or a checkpoint that resets `world` puts them back as they
were.

**Following.** `npc thwaite ~ follows me when self.with_me and way_free`:
when the pov changes place, an NPC that follows and was with them, and whose
`when` holds (`self` is the NPC), comes along: after the pov's `leave`,
before their `enter`, so `thwaite.here` already holds in the pov's `enter`
handlers. An act does not move the pov, wherever its passage is kept: a
spellbook's act is done where they stand.

`x.place` is where a person or thing is: `{gleaner.place}`.

## The clock's names

```text
period phase: night 1, day 1
period watch: dawn 1, day 2, dusk 1
period weekday: monday, tuesday ~ of watch
clock: monday.dawn ..= tuesday.dusk

on phase begins day
~ then say lamplighter "Morning."
> [[Night falls->night]] ~ for cohort ~ then wait until night
> [[To the vote->vote]] ~ for cohort ~ after 5m
```

**Periods.** A `period` names stretches of the clock: its names, and how
many turns each lasts (`dawn 1, day 2`), the same for all (`~ 3 each`), or
one round of another period (`~ of watch`). A time is a name, `night`, or a
path from an outer period in, `tuesday.dusk`. The clock's range may be
written in them: `clock: monday.dawn ..= tuesday.dusk` is `0..=7`, and the
clock starts at its first stop.

**Reading it.** `clock.weekday` and `clock.watch` are the names it is now;
`clock.now` is still the turn. Names of one period compare in its order:
`clock.watch >= day`, `clock.hour in [eight, midnight]`. `once per hour`
is once in each hour.

**Beginnings and ends.** When a turn ends, each name that ends with it fires
`on watch ends day`, innermost first; the clock moves on; then each name
that begins fires `on weekday begins tuesday` and `on watch begins dawn`,
outermost first, then `on turn begins`. A name with no name after it (`on
watch begins`) fires for each. The first turn is the start, not a
beginning: `on start` is for it. A clock at its last stop does not move,
and nothing ends or begins.

**`wait until night`** ends turns, each as usual, until a night begins. If
one begins on this turn, there is nothing to wait for. A clock with a last
stop stops there, whatever is still to come. Under `each action`, the turns
waited are the action's: it does not end one more.

**`turn ends when`.** `clock: 0.. ~ turn ends when pov.all.spent or
pov.all.passed` ends a turn when its condition holds after an action,
rather than on each `pass`. A `pass` says the pov is done for the turn
(`me.passed`, until the turn ends); `x.spent` says x has none left of what
Links cost (`default cost: vults`). In Ex 2, the turn ends when both heroes
have passed, or both have spent their vults. A Link `~ ends turn` still
ends it at once. In Ex 6, `turn ends when me.spent` ends each turn once the
attendant's four quarter-hours are gone; `refill each turn` (the same as
`refill each chronon`) fills them again.

**Real time.** A Link `~ after 5m` (or `30s`, `400ms`, `2h`) is timed: it
is offered, with the time it has left, but cannot be taken; when its time
has passed, it is taken by itself, by whoever it is offered to (a `~ for
cohort` Link once, for the whole table). Its time runs from when it was
first offered in this turn, by its id, and starts again when the turn ends.
The interpreter has no clock of its own: the platform says how much time
has passed (`Action::Wait`, `docs/engine.md`), and a test says `do: wait
5m`. Ex 7's day lasts five minutes this way, and its night has a deadline:
Dawn, on the night's first page, is taken two minutes after nightfall.

## Things in the hand

**Taking and dropping.** `default takes: take, drop` offers, beside the
walks, a Link to take each item lying here (not `fixed`, not `hidden
until` something not yet so) and to drop each item held: "Take a pick",
"Drop a pick". The acts named must be declared or built in (`take` and
`drop` are). Taking fires `take`, dropping `drop`.

**Counted items.** `item stave: "a pit prop" ~ plural "staves" ~ count 4`
is four items, `stave#1` to `stave#4`, each held, dropped and burnt on its
own. The name stands for all of them: `count(stave, where: it.held_by(me))`,
`me.holds.stave` (any), `lose stave 2`, `gain stave 2` (from those nowhere
yet). One Link takes or drops one of them, and a list shows them together:
"two staves", by `plural`, or the label made plural.

**Recipes.** `recipe stretcher: stave, stave, sacking ~ make ~ "…"` is
offered as a Link named by its verb ("Make a stretcher") when the pov holds
every part (a part named twice, twice), every tool `~ using` is held or
lying here, and the thing made is not already in the world. Making uses up
the parts, gives the pov the thing, shows the recipe's text, and fires
`make`.

**Tools.** A Link `~ uses pick`, or a recipe `~ using hammer`, uses the
tool when it succeeds. `~ breaks 1 in 6` on the tool: one time in six it
breaks, `pick.broken` is set, and the pov reads "The pick breaks." Tools
do not break unless they say so.

**Effects on what an expression names.** `give one(item, in: here, where:
…) to gleaner`, `give target to me`, `destroy all(item, in: ablaze, where:
it.burns)`: the effect is done to each, and to nothing if there is none.
`gain salt 2` raises a resource, up to its `max`. `lose pawl` uses an item
up.

**Tables read as values.** `table rank: score` with rows `~ 0..=19: "a lamp
carrier"` reads, wherever `{rank}` is named, as the first row the value
falls in. A table whose rows are effects is rolled with `roll`, as before.

## Near and far

`nearest(place, where: it.way_out)` is the nearest thing of that kind for
which `where:` holds, counted in ways along the map, open or not, one-way
ways in their direction only. It measures from the thing being moved
(`move thwaite to nearest(…)`), each place a `spreads` starts from, the NPC
whose agenda it is, or else the pov. Its own place counts; ties go to the
first by name. A statement's `~ along way` says how it measures (the only
measure built), and may carry the statement's `when`.

`here.toward(out)` is the place next to `here` on a shortest way to `out`:
Dowse's "by the Long Gallery".

```text
spreads 1 from ablaze to nearest(place, where: it.timbered and it.heat == 0)
~ along way ~ within 1 ~ then set it.heat: 1
```

From each of the set, to the nearest that fit, no further than `within`
ways; each reached once, as `it` in the effects. `along seat` (Ex 7's
whispers) is milestone 21.

`count`, `one` and `all` take `in:` a list of places too (`in: ablaze`),
and count a `let` that holds a list (`count(burning)`).

**Where the pov stands.** In an act kept in a lib, not a place (a
spellbook's `spell:kindle`), `here` is still the place the pov is in. Links
offered everywhere, walks, takes and recipes are not offered in an
ending, or in a prologue that is not a place: those have only their own
Links.

## Cards and seats

**One per Linker.** `character guest: "a guest" ~ selectable ~ custom ~ one
per linker` is a character for each seat: `guest_1`, `guest_2`, … up to
the cohort's largest size (twelve if it does not say), each with its own
state (`~ state alive: yes`) and name. Seating a Linker as `guest` gives
them the next free seat. The name stands for those seated: `count(guest)`,
`all(guest, where: …)`, `~ at guest`; a seat nobody sits in is no one.
Tests name a seat: `set guest_2.alive: no`.

**Decks.** `deck roles` with `~ card mafia: members`, `~ card doctor: 1`,
`~ card townsfolk: rest` (as many as make one card for each player
seated: each Linker of a kind `~ one per linker`, so a Storyteller in a
seat of their own draws none), or `~ card locket, compass` (one of each). A deck is built the
first time it is shuffled; `shuffle roles` builds it if need be and
shuffles it, from the run's own dice.

**Piles.** `pile hand ~ per guest ~ private ~ face down ~ shown as "your
card"`: a pile for each guest. `deal 1 from roles to each hand` deals from
the top of the deck, in seat order, until it runs out. `my hand` and
`target.keepsake` are the cards in a pile; over a list, everyone's
together (`all(guest, …).loot`). `top of …` is the first card of a pile
or any list; `count(…)` counts a pile, a deck, a declared list or a list
worked out. `move locket to me.loot` moves a card from wherever it is;
`move each found to it.owner.keepsake` moves each of a list, `it` each in
turn. A card is a name and may carry facts (`set taken.owner: target`).
`{list hand of each guest}` shows everyone's pile, a line each.
`~ private`, `~ face down` and `~ face up` are kept for the platform,
which decides who sees what.

**Together.** A Link `~ for cohort` is offered to everyone seated; when
one Linker takes it, its effects run once and every seated Linker goes to
its passage. `{present linker}` is the name of whoever is reading.

`max(a, b, …)` and `min(…)` are the largest and smallest.

## Talk

```text
talk table: "the table" ~ open when clock.phase == day ~ spoken by all(guest, where: it.alive) ~ heard by cohort
talk syndicate_talk: "the syndicate, at night" ~ open when clock.phase == night ~ spoken by all(guest, where: it.alive and it.team == mafia) ~ heard by all(guest, where: it.team == mafia)
```

A `talk` channel says who may talk, to whom, and when; the messages are the
platform's, outside the run. `heard by` is a list of characters, worked out
as it is asked, or `cohort` for everyone seated (the default). `spoken by`
is the same, and `heard by` unless it says otherwise. `open when` is a
condition (always open, unless it says). A character `~ sees all` (Ex 7's
Storyteller) hears every channel, and speaks only where `spoken by` says.
Words appear under the face a seat shows: its name as the others know it
(`shown as`, or a face worn), so a Doppelgänger talks as whom it wears. A
channel's name is its own: `inkjot check` refuses one named like anything
else.

## Chosen before the start

```text
state moderator: engine ~ of moderators ~ chosen before start ~ needs platform for monkeypaw
character storyteller: "the Storyteller" ~ selectable ~ when moderator == storyteller ~ needed
```

A value `~ chosen before start` is a lobby's to ask, once, for the whole
reading: one of its `~ of` list's entries (or kind's things), its declared
value unless chosen. Nothing in the story asks it. `~ needs platform for`
names the options the platform must provide for (MonkeyPaw, who writes
each morning fresh), so a lobby that cannot hides them. A character's `~
when` says when a Linker may play it, worked out with the settings before
anyone is seated; `~ needed` says someone must, whenever it holds. (In a
test, `given: set moderator: storyteller`.)

## Votes in a cohort

A **cohort** is the Linkers playing together (`mode: cohort`); a `table`
is something else, a table of rows to roll or draw. `cohort: 5..=12`
counts the seats of a kind `~ one per linker` (the guests), where there is
one; a seat of its own, such as Ex 7's Storyteller, is over and above.

```text
> ~ for guest where: it.alive and it.team == mafia ~ consensus
> [[Kill {target}->night:done]] ~ at guest where: it.alive and it.team != mafia ~ then set victim: target
> [[Morning->morning]] ~ for cohort ~ when cohort.all.chose ~ then wait until day
```

**Who may take a Link.** `~ for guest where: it.alive` offers it only to
those of that kind (a seat's `guest`) for whom the condition holds, `it`
being each.

**Consensus.** The Links of a group marked `~ consensus` are a vote among
those the group is for. Taking one casts a vote for its target, and the
voter goes on where it leads; what it says to do is not done yet. When the
turn ends, the votes cast count (all of them, or as many as came before a
deadline: none, and nothing happens). The target most chosen wins, a tie
going to the one chosen first; then the first vote placed on the winner is
done, by its voter (`me`), with `target` the winner. `x.chosen_by` lists who
voted for x, first to last. `~ consensus 2`: each chooses two, staying
until they have, and `targets` is the two most chosen, most first.

**Changing a vote.** A voter who comes back to the Links (Ex 7's
`[[Change your mind->night:again]]`, a passage that embeds the night's
Links without running the night's header again) may vote again: a vote
for a target they have already chosen stands as it was; one more than they
may cast replaces their earliest, so changing a vote places it again, last.
The engine shows each voter, on each Link of the vote, who has chosen its
target so far and whether they have (`engine.md`, `consensus`).

**`cohort.all.chose`**: everyone seated has taken a Link this turn (not a
hint or a switch).

**A ballot** (`{ballot for: …, from: list, voters: …, ties: draw}`) asks
each voter (everyone seated, unless `voters:` says) for one entry of a list,
answered like any input. When all have, the most chosen is kept in `for:`
and `ballot.done` holds; a tie is drawn by lot (`ballot.drawn`), or with
`ties: hung` left undecided (`ballot.hung`). Met on a later turn, it is a
new ballot.

**One value for each.** `relation trust: gardener, each gnome ~ 0..=3`
keeps one value for each gnome: `sorrel.trust`, `raise self.trust 1`,
`lower all(gnome).trust 1`, `count(gnome, where: it.trust == 3)`. A
relation between two (Ex 2's `trust: roland, eldric`) keeps one, `trust`.

**Around the table.** `relation seat: each guest ~ ring ~ in order joined`
seats the cohort in a ring, in the order they joined; `spreads 1 from
all(guest, where: it.heard) to nearest(guest, where: not it.heard) ~ along
seat` goes round it to the next seat that fits.

**Arriving together.** A Link `~ for cohort` runs its passage's header
once, for the one who took it; the others arrive with its `let`s as they
were. A statement about `me` (`set me.role: top of my hand`) is each
Linker's, and is done again for each.

**The game ends** with `finale when:` in a `[finale]` passage: as each turn
begins, the first (in source order) whose condition holds sends the cohort
there, once the action in hand is done, and the Link it was taking leads
nowhere else.

**Tables with named columns.** `table syndicate: shuffled ~ one per game ~
columns name, mafia, special ~ row vampires: "the Vampires", "Vampire",
none`: `roll syndicate` draws a row (`shuffled`: every row once before any
again; `random`; `cycle`) among those `where:` holds for (`roll syndicate
where: it.special == chosen_special`), and sets the value of the table's
name to it; `syndicate.mafia` reads its column. `~ one per game`: it is
drawn once. A test chooses: `given: draw syndicate vampires`. A list may
hold text alone (`list deaths ~ pick shuffled ~ holds "found in the snow",
"…"`), and `one(list)` picks an entry its way.

**Reading people.** `no guest where: …`, `some guest where: …`, `every
guest where: …` (the condition runs to the end); `first(x)`, `last(x)`;
`possessive(x)` ("Ada’s"); `x.pronouns` and `x.they`, `x.them`, `x.their`,
`x.theirs`, `x.themself` (`~ pronouns she`, or `they` until set; `~
pronouns chosen` is the Linker's to set); `set x.shown_as: …` gives x a face
to be shown by, while `x.name` stays theirs. Whole numbers divide into a
whole number, rounded down (`players / 4`).

## Inklog: facts, bases and rules

```text
knowledge world ~ truth
~ starts with {{ nw soil clay }}, {{ e soil sand }}
knowledge notebook ~ per character ~ manual ~ reads knows
fact beds: "…" ~ means {{ nw soil clay }}, {{ e soil sand }}
rule wet: {{ sky rains }} and {{ B soil S }} => {{ B watered }}
rule slugs: {{ B watered }} and {{ B soil clay }} and not {{ B guarded }} => {{ B slugged }} ~ in world
rule hopes: {{ B soil S }} => {{ B hoped }} ~ in knows ~ learned from beds
> [[Rain->garden]] ~ then assert {{ sky rains }}
[if some B. {{ B slugged }}]
```

**Facts.** A fact is a subject, a verb (one word), perhaps an object, and
perhaps a time after `@`: `{{ hale is ashe }}`, `{{ lark at room_nine @
new_years_eve.ten }}`. Its terms are atoms: a bare word is itself (`{{
sky rains }}`, `{{ arrow hit target }}`), even when the same name is in
scope. `^name` is what a name in scope names: `{{ arrow hit ^target }}`
is the NPC the Link was aimed at. `you`, `me`, `here`, `self` and `it` are
always what they name, without `^`. A capitalised name is a variable
(`P`); `?` is anything. The checker gives a notice for a bare word that is
also in scope, in case `^` was meant.

**Bases.** `world` (the truth, shared) and `knows` (what each character
knows: the meanings, `~ means`, of every fact they have learned, and any
fact asserted into it) are built in. A declared base is the story's, one
each (`~ per character`, `~ per linker`), or someone's (`~ for keller`).
`~ starts with {{ … }}, …` gives it facts at the start; `~ reads knows`
lets it see what its owner knows. `~ truth` closes it: what it does not
hold is false, so `not` may ask it. `learned` and `manual` say how facts
come in (by the story, or written by the Linker).

**Keeping.** `assert {{ … }} in base` keeps a fact (once), in whoever's
base it is: the pov's, for one each; `retract {{ … }} in base` lets go of
every fact that matches. With no `in`, the world. `assert story in
dossier` keeps a fact a value holds.

**Asking.** `{{ … }} in base` (with no `in`, the world) is the list of
facts that match, so it holds when there are any, and `count(…)` counts
them. `me.findings` is the list a base of the pov's keeps.

**Rules** make facts from facts in the bases they hold in: `~ in base`;
with no `in`, the world, and each character's `knows` once they know the
rule (`~ known`: from the start; `~ learned from fact`: once they know
that fact). A body joins facts by their variables, compares (`P != Q`),
and may ask another base (`{{ N is P }} in notebook`). `not {{ … }}` is
only for a closed base: the world, or one `~ truth`. Rules run to a fixed
point, those that ask `not` of a verb after every rule that makes it (a
loop through `not` is refused). What rules make is worked out when asked,
never kept, so retracting a fact takes what followed from it with it.
Rules may be kept in a passage tagged `[rules]`, as in the config.

**Quantifiers** end with a dot, the dot followed by a space: `some P.
{{ it is P }} in notebook`, `no B. {{ B slugged }}`, `some B, S. {{ B
soil S }} and S != clay`. (`no guest where: …`, without a dot, counts a
kind; see "Votes in a cohort".)

### Truth, seeing, and one value

```text
verb soil ~ one value
fact soil_w: "The west bed is clay, cold and slow." ~ means {{ w soil clay }}
fact rose_wants: "Rose: loam, full sun, regular water." ~ known ~ means {{ rose likes loam }}
:: bed_work:observe [act]
observe {{ here gets ? }}
```

**What a fact means is true.** The meanings of every declared fact are
kept in the world from the start: `{{ w soil clay }}` holds there whether
or not anyone has learned `soil_w`. A character's `knows` holds them once
they learn the fact. A fact `~ known` is known by every character from the
start (Ex 5's seed packets).

**`verb soil ~ one value`**: a subject has one at a time. Asserting `{{ w
soil loam }}` lets go of `{{ w soil clay }}` (at the same `@` time, if the
fact has one).

**`observe {{ here gets ? }}`**: what the pov knew that matches is
forgotten, and what matches in the world now, rules and all, is known
instead. `observe … in base` does the same to another base of the pov's.
What was seen in spring may be wrong by summer, until it is looked at
again: Ex 5's almanac.

**A fact's terms.** `one({{ ? prizewinning }}).subject` is the subject of
one of the facts that match; `.verb`, `.object` and `.at` likewise.

**`{known about: garden}`** names a map: what is known about each place
in it.

Inklog remembers what it worked out, and works it out again only when a
base's facts, or what someone knows, has changed: Ex 5's gnomes ask the
garden dozens of questions a night. A rule whose body looks something up
(`you`, `^x`, `x.y`) is worked out again whenever anything changes.

### What the Linker writes

```text
knowledge notebook ~ per linker ~ manual ~ reads knows
never {{ N is A }} and {{ N is B }} and A != B ~ in notebook ~ on contradiction refuse
~ "A name is worn by one person."
never {{ P at A @ W }} and {{ P at B @ W }} and A != B ~ in notebook ~ on contradiction flag
~ "Nobody is in two places in one hour."

:: notebook
{note who: cover, is: suspect ~ in notebook}
[if notebook.contradicted]
{contradictions ~ in notebook}
[end]
{known about: covers ~ in notebook}
```

**`never`** says what a base may not hold at once: a body, as a rule's,
that must have no solution, and a line saying why. It reads the base as
its rules (and, with `~ reads knows`, its owner's knowledge and the rules
they know) make it.

**`note {{ … }} in base`** is the Linker writing a fact, where `assert` is
the story keeping one. A note that would break a `never ~ on
contradiction refuse` that held before is not kept, and the Linker is told
why: "(You can’t write that. A name is worn by one person.)". One that
breaks a `~ on contradiction flag` is kept: `notebook.contradicted` holds,
and `{contradictions ~ in notebook}` shows each broken `never`, with the
notes that break it.

**`{note who: cover, is: suspect ~ in notebook}`** asks the Linker for a
note: whom (anything of the first kind) and what (anything of the second,
with the verb between). Its ask is kind `"note"` (see `docs/engine.md`).

**`{known about: covers ~ in notebook}`** shows the facts a base holds
about each thing named, one line each; `~ with times` adds when each was
learned (`at nine`).

**`for each P in all(person, in: here, where: it != self): assert {{ P
seen_at here }} in dossier`** runs an effect once for each thing in a list,
with the variable as that thing.

**What the pov did.** In an NPC's or archetype's reactions, `you.did(ask)`
holds when the pov's last action this turn was that act, and the Link's
parameters are names (`~ with {topic: orme}` gives `^topic`). A parameter
may be a fact: `~ with {story: {{ you leaving @ new_years_eve.eleven }}}`,
which `assert story in dossier` keeps.

**A base `~ per linker`** belongs to whoever plays, not to the story: a
checkpoint's fall-back and a rewind leave it as it is. Ex 6's notebook
comes back from a death with everything written in it.

## Encounters

An encounter is a fight, a chase, a standoff: an opponent who does
something each round, and Linkers who answer it.

```text
:: hask_duel [npc]
stat wards: 3
stat wards: 2 when heart.cracked
pattern rhyme: flame, frost, blink, sunfall ~ repeat ~ one per round
~ recall first when hask.saw_heart and holder != nobody
~ falter instead of sunfall when holder != nobody
threat flame: fire ~ at roland ~ answered by prevent, block, cover, absorb
~ then wound target 1
threat blink ~ fails when count(mirror, in: here, where: it.open) == 0
~ then set hask.grounded: yes next round
~ on fail: set hask.grounded: yes

:: sanctum [encounter]
encounter hask ~ round by round ~ acts last ~ until hask.wards == 0 or pov.all.down
```

**Beginning.** Entering an `[encounter]` passage, or a `play` of one (it
sends the pov there, like an ending), begins it. The opponent's `stat`s in
its own passage (one named for it, `hask_duel`) are set, the last whose
`when` holds winning. The encounter's passages are its family: the
passage's sub-Nibs (`sanctum:round`), or its siblings (`warden:round`
beside `warden:fight`). While the pov is in them, `here` is the place the
encounter began in, and only the round's Links, and Links offered
everywhere, are offered: no walks, takes or recipes.

**Any exchange in rounds, not only a fight.** `encounter ben ~ as fight`
says what kind it is to begin with: `fight`, `negotiation`, `seduction`,
`discovery` or `other`, or a list of them. It is a label, for conditions
(`encounter.as == seduction`), the platform and the Inker's reports, not
separate rules. A move may carry its own (`act grant ~ concede ~ as
seduction`): made in the encounter, it is what the exchange is now. Ex 13's
argument turns friendly when you grant a point, and back when you draw a
distinction.

**Rounds are turns.** The Linkers act as the story lets them; when the
turn ends (a `~ pass ~ ends turn`, or each action under `clock: … ~ each
action`), the opponent acts, and the pov is shown the encounter's
`[resolve]` passage. A Link to the `[round]` or `[encounter]` passage only
reads the next round: it is not an action. `encounter.round` counts them
from 1, `on round begins` fires as each begins after the first (`on
round begins when encounter.round == 4`), and `encounter.over` holds once
it has ended.

**The threat a round brings is fixed as the round begins**, so the one
announced (`hask.rhyme.next`, shown in the `[round]` passage) is the one
that comes, whatever the Linkers do meanwhile. The first round's is fixed
when it is first asked for, so a test's `given:` can set the scene.

**The pattern** gives one threat a round, in order; `~ repeat` starts it
again. `x first when …` comes before the next step, while it holds,
without using it up; `x instead of y when …` takes y's place.
`hask.rhyme.next` is what comes next. `~ by weight` instead chooses: the
heaviest step whose own `~ when` holds (`threat sealed: … ~ weight 4 ~
when …`), the first of equals; `~ each once` uses each step up, and
`ben.objections.done` holds when none is left that may come.

**A threat** is `at` someone (`pov.all` for everyone), and `answered by`
the counters that may stop it: a fight's four, or any tags an act may
carry (`answered by distinction, scripture`). Its `then` effects run with `target` whom
it reached and `actor` the opponent (`take heart` is the opponent taking
it); `next round` on one waits a turn. In order:

1. `~ fails when …`: `fail`, and its `~ on fail:` effects.
2. `prevent hask` this round: `prevent`.
3. `answer ben` this round, done by an act with a tag the threat is
   `answered by`: `answered`, and `threat.answered_with` is that tag. A
   debate's counter: the answer is met, where a prevented threat never
   comes.
4. `absorb with lumen` this round: the item takes it (`absorb`), and `on
   absorb with lumen` fires.
5. For each target: someone did `block for` them: if the blocker holds an
   item that `~ deflects` the threat's tag, `deflect`; one that `~ absorbs
   any`, `absorb`; otherwise the blocker takes it, `block`. Else, a `cover`
   on the target is used up: `cover`. Else `landed` (once called `hit`).

In the `[resolve]` passage, `threat.name`, `threat.target` and
`threat.outcome` say what came of it; `landed` if it landed on anyone. What
the threat's effects said (a death handler) comes after the passage.
`skip hask this round`: the opponent does nothing (`skip`). `pin hask`
sets `hask.pinned` for the round.

**Counters last the round**, except `cover`, which lasts until a threat
uses it, or `~ for N turns`.

### A party, several opponents, and kinds of harm

```text
pov: ress, ivo, tam, quill
character ivo: "Ivo" ~ like arcanist ~ selectable ~ follows me
archetype sentry ~ resistance kinetic ~ weakness ion ~ immunity cold
npc orrel: "Prefect Orrel" ~ in lift ~ state armoured: yes
~ resistance kinetic when self.armoured

:: arcanist [archetype]
stat hp: 8
act frostfall ~ cooldown 2 rounds ~ then wound all(opponent, in: here) 2 ~ type cold

:: lift [encounter]
encounter orrel, sentry_a, sentry_b ~ as fight ~ round by round ~ one command each
```

**Several opponents.** `encounter orrel, sentry_a, sentry_b` names them
all; each takes its move every round, in the order named, while it stands
in the encounter's place and is not down (one with no place of its own is
always there). `opponent` is the kind of those still standing: `~ at
opponent here`, `all(opponent, in: here)`. `threat.*` tells of the first's.
A threat aimed at no one (`one(character, where: not it.down)` with
everyone down) comes to nothing: `fail`.

**A party.** The povs are the party; a pov with no start of its own
begins where the story does, and `~ follows me` keeps them with the lead.
`~ by ivo` on a Link makes it Ivo's command (as `~ order ivo` does).
Under `~ one command each`, every member not down gives one a round, and
the round goes on when all have, or when the lead says `end round`; a
member's commands are not offered once he has given his, nor while he is
down. `lead ivo` passes the lead: the pov is Ivo from then on.

**Classes.** An archetype's margin `stat hp: 14` gives everything like it
its own `hp` from the start. With `resource hp`, none left is death (Ex
2); an `hp` stat that runs out is `x.down`, until `heal target 4` (back up
to its start) or `revive target` (up again, with half).

**Kinds of harm.** `wound target 3 ~ type ion` (`~ type ion, electric`
for several). `~ resistance kinetic` halves it (rounded down), `~
weakness ion` doubles it, `~ immunity cold` stops it; each may say `when`,
asked with `self` as the one hurt, and an archetype's count for everything
like it.

**Cooldowns.** An act or threat `~ cooldown 3 rounds`, once used, waits
three rounds before it may come again; `ivo.cooling(frostfall)` holds
meanwhile, and the Link is not offered.

**Phases.** An opponent with several patterns follows the first whose `~
while` holds (`pattern unbound: … ~ by weight ~ while orrel.hp <= 15`);
`on pattern unbound begins` fires when it takes over, and `orrel.pattern`
is the one in play (`orrel.pattern.next`). A threat `~ once` comes once.

**`unleash`** lets a threat loose from outside the pattern. `unleash
klaxon` is the world's (its effects' `actor` is nobody); `unleash
carols_question ~ by carol` is Carol's. In an encounter, it joins the
round, coming before the opponent's own move; `~ instead of ben` makes it
take his move's place (it is then what `ben.objections.next` says, and an
`answer ben` answers it). Outside an encounter, it lands at once, on
whatever counters are already up.

**Ending.** When `until` holds after a round, or after `end encounter`,
the encounter is over: its `[resolve]` passage is still shown, and the
next Link to `here` returns the pov to the place. Leaving the family any
other way ends it too.

**Words for people:** `x.down` (dead, or no `hp` left) and `x.up`;
`me.asked_hint` (a hint this round). `wound x 1` costs `hp` when the story
has it, and none left is death. A death that sends the pov to an ending
(`on death ~ then play crushed`) stands: no checkpoint or charge brings
them back from it; the ending offers what comes next, an Undo for one.

The real-time clauses (`countdown 3s per act`, `plus 2s when …`, `timeout
stay`) are kept in the IR for the platform; the interpreter does not run
a clock.

## What an act asks first

An act's own clauses are checked before its Link is offered:

- `requires lockpick`: the actor holds that item, or one tagged so.
  `requires pov.all here`: every pov is alive and in the actor's place.
  `requires pov.all alive`: every pov is alive, wherever they are.
  `requires full vults`: the actor has as much of that resource as it
  holds when full.
- `cost 30 from each`: every pov pays, so every pov must be able to.
- `once`: each character may do it once a reading. `once per turn` (or
  `per chronon`, or the clock's own word): once a turn. `once per day`:
  once a day, where `clock: … ~ day 6` makes six turns a day; `inkjot
  check` refuses `once per day` on a clock without days.

The uses of an act that rewinds belong to the player, like its charges: going
back does not untie the knot that took you there. Other uses belong to the
world, so a rewind takes them back.

## Sight, sound and sleep

**Seeing a move.** Moves are simultaneous, so an NPC sees a Linker's move
from where it stood when the move was made, before any NPC moves:

| Move | Seen by NPCs in |
|---|---|
| a walk | the place left and the place reached |
| a loud move (a dash, or along a loud way) | every place left, passed and reached |
| a quiet move (a slip) | the place reached, and only by an awake `witness` |

A sleeper sees nothing; a pretender (`feign sleep`) sees it all.

**Noise.** A loud move is heard everywhere it went. A loud act (`force`, or
a Link marked `~ loud`) is heard in its place and the places next to it,
once its own passage has been shown. An NPC's dash, or its step along a
loud way (Vell leaving through the vestibule), is loud too.

**Sleep.** `asleep during 2..=4` is the NPC's hours. Noise wakes anyone who
`wakes on loud`, and the Linkers there read that they wake. Woken at one
stop, they stay awake through `stays awake n` more, then sleep again if it
is still their hour: the Colonel, woken at stop 2, is up at stop 3 and
asleep at stop 4. Without `stays awake`, and after a `wake` effect, they
stay up for good.

**A Nib's own `moves:`** cuts down how a Linker may leave that cell: `moves:
walk` in the mail car leaves Wren only her walk. The moves on offer are the
character's (or the `default moves:`) that the Nib also allows.

## Several Linkers at once

In a world of stops (where `walk` ends the turn, as in Ex 1) several
Linkers can play together, one per character. `start: lounge@0 ~ as ada,
rook` in a test, or `inkjot play --as ada,rook story.twee` at one keyboard.
Within a stop each acts in any order:

- **Private acts** (`examine`, `ask`) happen at once. Only the actor sees
  the result.
- **Shared acts with a capacity** (`take`, `force`) are *claims*. A claim is
  settled as soon as no one else in the place could still reach for the same
  thing (everyone else there has claimed it too, or locked in their move).
  If more reach than there is room for, they *clash*: `attempt.clashed`
  holds for all of them, and the Link's `clash` rule decides who succeeds.
  `random_winner` (the default) picks as many winners as there is room;
  `random` flips a coin for each; `all` and `none` mean what they say.
  `{claimants}` names the others who reached. Others in the place see the
  winner take it.
- **Moves end the turn**: `Go to`, `Dash to` and `Slip to` (as far as the
  act's `steps`, the character's `moves` and the Nib's `moves:` allow),
  `Stay`, `Observe`, or
  any act marked `ends turn` (which happens first, then the Linker stays).
  A Linker who has moved waits; their Links are gone until the stop
  resolves.

When everyone has moved, the stop resolves in the order the paper playtest
used:

1. Open claims are settled.
2. Everyone moves at the same moment. Who ends the stop where sees who came
   and went: a walk is seen leaving and arriving; a loud move (a dash) also
   by anyone in a place it passes through; a quiet one (a slip) only where
   it arrives.
3. The turn ends: `turn` handlers, the clock (which stops at its last stop),
   refills, fuses, then the NPCs' agendas. NPCs then note who is in their
   place and what they hold; `x.last_seen(holding: tag)` reads these
   sightings, so Vell hunts whoever she last saw holding evidence.
4. Each Linker arrives at their cell for the new stop.

A run with one Linker follows the same rules; its claims settle at once,
since no one else could reach.

## Inputs and the jury

An input asks the Linker for an answer rather than a pick. In a passage's
**body** it stays open while they are there: they may answer it, and answer
again, between Links (Ex 1's lobby: the Guest types a name, then boards). In a
**header** it comes before what follows, so arriving pauses there, with no
Links, until it is answered (Ex 2's mouth hears three cantrips, then decides).

| Input | Answer | Kept as |
|---|---|---|
| `{name input for: me.name, max: 24}` | text, not empty, at most `max` letters | text; `{me.name}` shows it, and a `custom` character's name is empty until then |
| `{choose input for: words, from: cantrip, length: 3}` | that many of the things of that kind (or entries of a list, `from: moderators`, or a list worked out when it is asked, `from: all(seed, where: me.holds(it))`), in order | a list: `words == [gust, spark, hush]`; with `length: 1`, the one chosen |
| `{text input for: report, max: 600}` | any text, at most `max` characters | text |
| `{ballot for: chosen_special, from: specials, voters: all(guest), ties: draw}` | one of the list's entries, once each voter | the most chosen, when every voter has answered; see "Votes in a cohort" |

The rest of the family (`pick`, `rank`, `number`, `secret`, …) is checked
but not run yet.

**The jury** (`{accuse who: suspect, how: scenario.methods, proof:
proof_who and proof_how, revote: 1}`) is a secret ballot. Every Linker votes,
the dead too, as ghosts: a suspect (anything tagged as `who:` says), a
method (one of `how:`), and any proof they can cite, which is only what they
hold or know. When all have voted, the ballots are shown to everyone
together. The pairing with the most votes wins; a tie is a hung jury, which
votes again as often as `revote:` allows and then stays hung, or, with
`ties: draw`, is drawn by lot among the tied (`accusation.drawn`).

In a cohort (Ex 7), `who:` may be a list worked out when the jury sits
(`who: all(guest, where: it.alive)`), `how:` may be left out, and
`voters:` says who votes (`all(guest, where: it.alive and not
it.voteless)`; `accusation.voters` keeps them): the others are not waited
for. A jury nobody may sit on decides at once, by lot. A jury met on a later
turn is a new one. Each voter's choice is kept until then, for
`it.voted_with(cult)`: x voted as one of that team (or that person) did.
Then:

| Lookup | Holds when |
|---|---|
| `accusation.done` | the jury has decided, or stayed hung |
| `accusation.hung` | no pairing won |
| `accusation.correct` | the winner is the scenario's culprit and method |
| `accusation.proven` | it is correct, and the proof cited by those who voted for it covers `proof:` (a tag needs something cited that has it; `and`, `or` and `not` combine) |
| `accusation.who`, `accusation.how` | the winning pairing |

**`{ballots}`** shows the last count, most votes first, ties in seating
order: "2 for Miss Edith Vell, by device; 1 for Mr. Crane, by poison". An
Inklink that shows `{ballots}` anywhere frames the tally itself, and the
interpreter then adds nothing but the prompt to vote again after a tie. One
that does not gets plain lines: the ballots, and whom the jury accuses.

**The dead hold nothing.** A Linker who dies for good drops what they carried
where they fell, for anyone to find, unless the item `survives death`.
Holding something teaches you it (`me.knows.cufflink`), so a ghost can still
cite it to the jury.

`scenario` is the scenario in play: the only one, or, with several, one the
dice pick at the start, so the culprit can change from run to run.
`cohort.size` and `cohort.alive` count the Linkers.

**The finale.** When the clock runs out, the last stop offers `Stay`, and when
everyone has moved, they all go to the `[finale]` passage no Link leads to
(Ex 1's `terminus`, not its `verdict`). In a world without stops, the turn
that ends at the clock's last stop goes there: Ex 5's Harvest Fair, after
the ninth month.

A `[finale]` is an ending, and its name is the ending's id. An Inklink may
have many, reached by Links (Ex 2's three, Ex 1's `verdict`) or by the clock
(Ex 1's `terminus`). An `[epilogue]` is a coda after one: each finale may lead
to its own, or to a run of them, and the ending stays the finale. A
passage may be both (Ex 3's `the_list`).

## Time: checkpoints and rewinds

The interpreter keeps a log, as the paper Conductor did: a snapshot of the
whole world at the start of every turn, and one for each checkpoint (taken
at the start, and again whenever a passage says `checkpoint name`, or, for
`checkpoint hour ~ each hour`, as each name of that period begins).

A state marked `survives death` (`state deaths: 0 ~ survives death`) is
never reset by a checkpoint.

**A death** is settled after the Link that caused it:

1. If a checkpoint covers the place (`checkpoint cells ~ on death in
   prison`, or `~ on death`, anywhere), the world falls back. What it
   `resets` comes from the checkpoint's snapshot; what it `keeps` stays,
   and keeps win over resets. A checkpoint that names nothing to reset
   resets everything, the clock too. The dead come back, resources that
   `refill on checkpoint` refill, and everyone goes where `to` says. The
   event is `rewound`, with `cause: "death"`.
2. Otherwise, a Linker with a charge left (`me.rewinds > 0`) is pulled back:
   the charge is spent and they re-live the stop they died in, as an echo.
3. Otherwise they stay dead.

**A Link to `rewind`** spends a charge and offers where to go back to:

- `rewind: undo` (Ex 2): the start of any turn in the log, or any checkpoint
  reached. Everything goes back except what the rewind `keeps` and what the
  player owns rather than the characters (charges and hints). Handlers of
  whoever the rewind is `unseen by` do not hear the `rewind` event. The
  dice go back too, so the same rolls come again.
- `rewind: echo` (Ex 1): back as many stops as `back 1..=2` allows. Only
  this Linker goes back; everyone else stays in the present.

**An echo** re-lives an earlier stop in their old cell: `me.past` holds and
`clock.now` is that stop. They may look, ask and learn, but take nothing,
reach for nothing, change nothing and spend nothing: only `learn`, `say` and
`play` happen. Each move takes them one stop forward, and the move that
reaches the present brings them back. The others wait for them, since they
have not moved yet this stop. An echo sees the NPCs where they stood at
that stop: Vell is in the dining car again, though she has since moved on.

What a checkpoint resets, or a rewind keeps, is a list of categories:

| Category | Means |
|---|---|
| `world` | every state, everyone's included (`eldric.chained`); NPCs' places; items lying anywhere; lists. Not resources |
| `held` | which character holds which item |
| `knows` | what everyone knows |
| a state, stat, resource or relation (`trust`, `hp`) | its value, for everyone |
| a place or map (`sanctum`, `prison`) | the states of the places in it, and the items lying there |
| a character or NPC (`hask`) | every state about them |

`here.passed` holds, and `{passers}` names them, when someone dashed
through this place on the way to the stop it is.

## Hints

A hint is help the player asks for. A Nib lists its hints in its header,
vaguest first; a Link with `~ hint` spends one hint request and tells the
next hint the pov has not heard:

```
resource hints: 3 ~ shared

:: oubliette [room]
hint: "The grate is too heavy for anything you can do from down here." ~ wits ..=2
hint: "Look past the grate. On the far door above, something only needs to slide." ~ wits 3..
--

:: party_bar [lib everywhere]
> [[Ask for a hint->here]] ~ hint ~ when hints > 0
```

- **Which hints.** Those of the Nib the pov is on, then of the Nibs it
  belongs to (`ossuary` for `ossuary:bolt`), then of its place. A hint
  applies when each stat it names is in its range for the pov (`~ wits 3..`)
  and its `~ when` holds. So Roland and Eldric hear different hints in the
  same room, and a list of hints is a ladder: one rung per request.
- **Never for nothing.** The Link is offered only when a request is left
  and a hint here applies that has not been heard. An echo spends nothing,
  so it cannot ask.
- **Off, if the Linker wants.** A Linker may turn hints off for an Inklink
  (`inkjot play --no-hints`); then no hint Link is offered.
- **The player's.** Requests and the hints they bought belong to the player,
  not the characters: a rewind or a checkpoint gives neither back. In solo
  play a hint is heard once, whichever character asks; in a cohort, each
  Linker hears their own.
- **Whose requests.** `~ shared` makes one pool; otherwise each character
  has their own and the pov spends from theirs. `inkjot check` refuses a
  `~ hint` Link in a story with no `resource hints`.

**Hints are not Inquests.** An Inquest is a Linker asking the story to
diverge from its canon at a point where the Inker hid a fork (`~ inquest`
on a Link). `inkjot check` accepts `~ inquest` with a notice; the
interpreter does not run it yet.

## The retelling

```text
:: oubliette:tug_bolt [act]
retell: "From the bottom of the pit, Roland drew a bolt across the room with a crook of two fingers."

:: retelling [retell]
retell: past tense ~ third person ~ by turn
~ one chapter per room, on first visit
~ fold deaths into "Again, and again."
--
{retold}
```

**Lines.** A `retell: "…"` in a passage's header is kept when the passage
happens, rendered then (`{me}`, names and pronouns as they are at that
moment), with the turn and the room it happened in. The retelling is the
Linker's, not the world's: a rewind or a death's fall-back does not take
lines away; it marks them undone. `retell: "…" ~ once` is told the first
time only: an act taken again (Roland climbing out of the pit) adds
nothing more, unless a death or a rewind undid the first.

**`{retold}`** tells the lines in order, as the `[retell]` passage's own
`retell:` says:

- `by turn`: the lines of one turn are one paragraph.
- `one chapter per room, on first visit`: the first line told in a room
  comes under a heading, the room's name. A chapter begins only with a
  line that stands: a room where all that happened was undone has no
  chapter, so its fold runs together with the folds before and after it,
  and a fold in a room whose chapter begins after it goes under that
  heading.
- `fold deaths into "Again, and again."`: each run of lines a death undid
  (a checkpoint caught it) is told as that one line. Without it, and
  always for what a rewind took back, undone lines are left out.

`past tense`, `third person`, `merge walk` and `skip examine when nothing
learned` are about lines for acts with no `retell:` of their own. Nothing
writes those yet: the options are kept, in the IR, for a writer the
platform may add (as with Ex 7's MonkeyPaw), and until then only the
Inker's own `retell:` lines are told.
`inkjot check` refuses any other. The engine's `State::retelling()` is the
same paragraphs, for a page after the ending.

## What it does not do yet

It says so, by name, if a story needs one of these. It never guesses.

- Several Linkers in a world without stops (Ex 2 and Ex 3 are solo).
- Talking between Linkers, and the `turn limit` timeout: both belong to the
  platform, which runs in real time.
- `span` and `quiet` on handlers (reserved).
- `plus 2s when hinted` on an encounter (encounters are v0.6).
- The rest of the input family: `pick`, `rank`, `allocate`, `number`,
  `target`, `secret`, `roll`, `act`.
- Lines for acts with no `retell:` of their own (`merge walk`, `skip
  examine when nothing learned`, `past tense`, `third person` in a
  `[retell]` passage): the platform's to write.

