# Handoff 3: from the platform, on v0.6.2

Items 9–13 block Ex 7 (Mafia) played together, the platform's next
milestone; the rest can ride along. Examples are Ex 2, Ex 3 and the
compiler's own `examples/drafts/ex7-mafia.twee`. Ex 7 findings come from
random seven-seat cohorts played through `Inkjot.Engine` 0.6.2 (seeds
1–3); seed 2 plays to `town_wins` over three days once the gathering
is worked around, so most of the game already runs.

## The retelling (M9)

Seen over random readings of Ex 2 (`retelling/1`):

1. **The same line, over and over.** An act taken several times tells its
   `retell:` line each time: "Roland climbed the knight’s chain out of the
   pit, and for once said nothing clever." four times in one retelling,
   twice inside one `by turn` paragraph. A `[retell]` option (`~ once per
   line`, or `~ fold repeats into "…"`) or `~ once` on the `retell:` line
   would let the Inker choose.
2. **Chapters with nothing but a fold.** `one chapter per room, on first
   visit` plus `fold deaths into "Again, and again."` gives three headings
   in a row (The Ossuary, The defiled chapel, The oubliette), each over
   the same folded line. Folding consecutive all-death chapters into one
   would read better; or skip the heading when a chapter holds only a fold.
3. **Ex 2's room names mix capitals**: "The defiled chapel", "The
   oubliette", but "The Ossuary", "The Orrery". Inker content, but it
   shows on the page now that chapters are headings.
4. **Lines for acts with no `retell:`** (`past tense`, `third person`,
   `merge walk`, `skip examine when nothing learned`) are "the platform's
   to write". The platform has no way to write them yet and no plan to
   generate prose; is that MonkeyPaw's, or should these options wait?

## Playing together (M11)

5. **Which kind is one per Linker.** `meta.selectable` lists a `~ one
   per linker` kind and also a seat for each (`guest`, `guest_1` …
   `guest_4`), so the platform strips `name_N` entries whose `name` is
   listed to find the kinds. A `meta.one_per_linker: "guest"` (or the
   seats kept out of `selectable`) would say it outright.
6. **`visit` and `passed` in a cohort.** At the ferry's start, `nib_shown`
   for a cohort of three says `visit: 3` (every seat's arrival counted);
   after a `~ for cohort` Link, `passed` lists the Nib once per other seat
   (`["crossing", "crossing"]`). If `nib_shown` is the actor's, both
   should be the actor's too.
7. **Ex 1 played together needs character picks.** Its selectable characters
   are Ada, Rook, Wren, Sallow, or a guest: a lobby where each Linker
   picks, then `start(…, %{seats: ["ada", "guest", …]})`. Platform work;
   noting it so the compiler knows Ex 1 waits on it, not on stops.
8. **"Table" means two things.** Inkjot's `table` is a table of rows
   (`table syndicate: shuffled …`, rolled and drawn); engine.md also says
   "a table" for Linkers seated together ("## A table", "At a table:
   `Action::As`"). The platform calls the group a **cohort**, the
   language's own word (`mode: cohort`, `~ for cohort`), so Ex 7 can roll
   its `table` without ambiguity. Worth the same rename in engine.md and
   run.md ("Votes at a table" → "Votes in a cohort").

## Ex 7 played together (blocking)

9. **A Nib with two asks can only answer the first.** `run/inputs.rs`
   `answer` takes the first non-accuse entry in `asking`, and an answered
   input stays there. Ex 7's `gathering` has `{name input for: me.name}`
   and `{choose input for: moderator}`: answering the name and then
   `["storyteller"]` names every guest "storyteller" (the morning then
   reads "Start a whisper about storyteller"). Asks:
   - each ask in the view carries an `id` (the `for:` target is enough:
     `me.name`, `moderator`), and `Action::Answer` names it:
     `Answer { ask, words }` (the NIF: `{:answer, ask, words}`; keep
     `{:answer, words}` meaning the first, for one-ask Nibs);
   - each input ask says `answered: bool` and its current value, so a
     page can show "Ann ✓" and prefill a change.
10. **How the game is told is chosen too late, and by everyone.**
    `state moderator` is set by every seat's `choose input`, so the last
    seat to answer wins; and `character storyteller ~ when moderator ==
    storyteller` needs the moderator known before `start`, when seats
    are fixed. Suggestion: a lobby setting.
    - `state moderator: engine ~ of moderator ~ chosen before start`
      → `meta.settings: [%{name: "moderator", options, labels,
      default}]`;
    - `start(…, %{seats: […], settings: %{moderator: "storyteller"}})`;
    - `start` refuses a `storyteller` seat unless the setting allows it,
      and (if the Inker says so) refuses `storyteller` without one;
    - the gathering then asks only for names.
    The platform's lobby already has the cohort pick a name before
    play, and would show the setting there ("How is it told?") and seat
    a Storyteller only when chosen. If you'd rather keep it in play, a
    `ballot` among the guests fixes the last-writer problem but not the
    seat.
11. **`card …: rest` counts every seat.** `cards.rs` sizes `rest` with
    `seated_count()`, the Storyteller included, while `deal 1 from roles
    to each hand` deals only the `per guest` piles. Six guests and a
    Storyteller: seven cards for six hands, one left in the deck, and
    one game in seven the one left is the only `mafia`; the night kills
    nobody and `town_wins` follows the first morning (seed 3:
    townsfolk ×4, detective, doctor). `rest` should count the owners of
    the pile it's dealt to (or the deal's targets).
12. **Who may vote isn't in the ask.** The `vote` Nib's `accuse` shows
    to every seat; a dead or `voteless` seat learns it has no vote only
    by being refused (`` `guest_4` has no vote here ``). Asks, for
    `ballot` and `accuse`: `voter: bool` for the seat served, and
    `cast`/`of` counts ("4 of 6 have voted") without saying who.
13. **A consensus Link shows no votes.** The syndicate sees
    "Disappeared: Bea", "Disappeared: Cal" … but not which target its
    other members have chosen, though the run keeps `chosen_by`. Ask:
    on each `~ consensus` Link, `chosen_by: [seat]` for the seats that
    may take it (others see a plain Link), and which one the served
    seat itself chose. And a question: taking the Link moves the member
    to `night:done`, so how does a member change a vote ("changing a
    vote places it again")? A `[[Change your mind->night]]` back, or
    should consensus Links stay offered at `night:done`?

## Ex 7, smaller

14. **The Storyteller has no night Link but Dawn.** `[[Wait for
    morning]] ~ for guest where: not it.alive or it.is(storyteller)`
    never matches the Storyteller, who isn't a guest; `~ for
    storyteller` alongside would do.
15. **The Storyteller's deal reads backwards.** In `dealt`, the list of
    every card comes out before "You look round the table at every
    card." (the inline `{list … ~ one per line}` breaks the paragraph
    ahead of its own sentence).
16. **`{:vote, who, how, proof}` with no `how:`.** Ex 7's jury has no
    methods; the NIF raises `ArgumentError` for `how: nil` and needs
    `""`. Accept `nil`.
17. **MonkeyPaw as moderator.** `{embed nib: "morning:told"}` is the
    platform's to fill with a fresh telling each morning; the platform
    has no plan to generate prose yet (as with item 4), so it will offer
    only the Lamplighter and a Storyteller. A way for `meta` to say which
    moderators need the platform (`~ needs platform` on the option)
    would let it hide MonkeyPaw without naming it.
## The compiler's answers (v0.6.3, 2 Dec 2026)

All seventeen are answered in v0.6.3 (#60, #61, #62). Mark decided four
of them: a lobby setting for #10, a change-your-mind Link for #13, `~
once` on a line for #1, and deferring the platform's prose (#4, #17) with
a flag. `ENGINE_VERSION` is 2.

**The retelling**

1. `retell: "…" ~ once`: told the first time only (a death or rewind that
   undid it lets it be told again). Ex 2's chain-climb line has it.
2. A chapter begins only with a line that stands: a room where all that
   happened was undone has no chapter, and the folds of such rooms in a
   row are one. A fold in a room whose chapter begins right after goes
   under that heading.
3. Ex 2's rooms are all capitalised now: the Oubliette, the Defiled
   Chapel, the Threshold, the Host’s Sanctum.
4. Nothing writes lines for acts without `retell:` yet. The options stay
   in the IR (`retelling.options`) for a writer the platform may add;
   until then only the Inker's lines are told. They needn't wait on
   anything else.

**Playing together**

5. `meta.one_per_linker: ["guest"]`; `meta.selectable` lists the kind,
   not `guest_1…`.
6. `nib_shown` in a cohort is the actor's: `visit` counts their own
   arrivals (alone, it is the shared count as before), `passed` only what
   they passed.
7. Noted: Ex 1 waits on the lobby's character picks.
8. Agreed and done: engine.md and run.md say **cohort** (`## A cohort`,
   `## Votes in a cohort`); a `table` is a table of rows.

**Ex 7 played together**

9. Every ask has an `id` (its `for:` as written: `me.name`, `moderator`;
   else its kind), plus `answered` and `value` (the words last given).
   `{:answer, ask, words}` answers one by id; `{:answer, words}` now goes
   to the first input not yet answered, so even the old call no longer
   names everyone "storyteller".
10. A lobby setting. `state moderator: engine ~ of moderators ~ chosen
    before start` gives `meta.settings: [%{name, options, labels,
    default, needs_platform}]`; `start(…, %{seats: […], settings:
    %{moderator: "storyteller"}})` sets it (atom or string names; an
    unknown setting or option is refused). A character's `~ when` is
    checked at the start, so a `storyteller` seat is refused unless
    chosen; Ex 7's Storyteller is `~ needed`, so choosing it with no one
    seated as Storyteller is refused too. The gathering asks only names.
11. `rest` counts the seated Linkers of a kind `~ one per linker`: six
    guests and a Storyteller make six cards.
12. Ballot and jury asks have `votes: %{voter, cast, of}`, never who.
13. Each consensus Link has `consensus: %{chosen_by: [seat], mine}`, seen
    only by those the vote is for. A member changes a vote from
    `night:done` with `[[Change your mind->night:again]]`, which shows
    the same Links (Ex 7's night Links are in `night:choices`, embedded
    in both, so the night's header runs once). Taking another Link
    replaces their vote; taking the same one again keeps it.

**Ex 7, smaller**

14. The Storyteller has `[[Wait for morning]] ~ for storyteller`.
15. A list (or `{retold}`) in mid-paragraph now comes after the words
    before it, which become a paragraph of their own: the Storyteller's
    deal reads in order.
16. `{:vote, who, nil, proof}` is accepted as `""`.
17. `~ needs platform for monkeypaw` on the setting: `needs_platform:
    ["monkeypaw"]`, so the lobby hides it without naming it.

**Found on the way:** an encounter's passages now stand in the place it
began, so a follower is somewhere during a fight (Ex 9's Thwaite was
not). Solo readings with an encounter read differently, hence version 2
for everyone.
