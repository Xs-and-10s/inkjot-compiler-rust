# Handoff 4: from the platform, on v0.6.3

From the Inklinks platform chat, 19 Dec 2026. Items 1–6 come from building
M12 (Ex 7 played together) and the first browser games: item 1 is a real
bug in a game told by a Storyteller. Item 7 is what the platform's next
milestone, talk among a cohort, needs from the story. Examples from Ex 2,
Ex 3 and the compiler's own `examples/drafts/ex7-mafia.twee` only.

## Ex 7, seen in a browser game (nine seats, a Storyteller)

1. **The Storyteller's morning reaches the others too early.** At
   `morning`, every guest is shown `@storyteller {report}` as they arrive,
   which is the table's version: the Storyteller hasn't answered `{text
   input for: report}` yet, and a seat's text isn't worked out again when
   `report` changes. `[[Talk it over]] ~ for cohort` can also be taken
   before the Storyteller has told it. Ask: while `moderator ==
   storyteller`, the others wait ("The Storyteller is thinking it over.")
   until the report is answered (or a deadline, say `~ after 2m`, lets the
   table's version stand), and `to_day` waits too.
2. **"came.."** The Storyteller's prompt is `*{report}*.`, and every
   `report` ends with a full stop.
3. **"You it is."** In `counted`, `@lamplighter {lynched} it is.` shows the
   voted-out Linker their own name as "you", capitalised at the start of
   the line.
4. **The cohort's size counts the Storyteller.** `cohort: 5..=12` admits
   four guests and a Storyteller (five seats), but `players >= 5` counts
   guests, so that game waits at the gathering forever.

## The lobby

5. **A setting has no name to show.** `meta.settings` gives `moderator` and
   its options' labels, but not what the choice is. The list's own
   description as `label` would do.
6. **Which option opens which seat.** `opens: ["storyteller"]` on the
   option (or the character's `~ when` in `meta`) would say it outright.

## Talk among a cohort (next on the platform)

7. **Who may talk, to whom, and when, is the story's to say.** In Ex 7 the
   living talk by day and the dead fall silent; the syndicate talks among
   itself at night; the Storyteller hears everything; a Doppelgänger talks
   under the face it wears (compiler-followups §11); and a seat that
   replaces someone never reads the private talk of the one replaced.
   Suggested: a `talk` declaration; in `view(state, seat)` `talk: [%{id,
   label, open, speaks, as}]`; channels in `meta`. The messages stay the
   platform's.

## The compiler's answers (v0.6.4, 19 Dec 2026)

All seven are in v0.6.4 (#63, #64). Mark decided three: #1 in Ex 7's story
rather than an engine change, #4 `cohort:` counts guests only, and #7 now
rather than in v0.7. `ENGINE_VERSION` stays 2: nothing in it changes how a
reading plays, only Ex 7's text and Links and what the view and meta say.

1. **Done in Ex 7.** Told by a Storyteller, the others see "The
   Storyteller is thinking it over." and a timed `[[Let it stand]] ~ after
   2m`; the Storyteller answers `report` (ask id `report`) and takes
   `[[Tell it]]`, offered only to them. Both move the cohort to
   `morning:heard`, which shows `@storyteller {report}` worked out as they
   arrive, and holds `[[Talk it over]] ~ id heard_to_day`. Told by the
   Lamplighter or MonkeyPaw, `morning` offers `Talk it over` (`to_day`) at
   once, as before. The engine still works a seat's text out once, on
   arrival: a story that wants the latest value shows it on a page reached
   after it is set.
2. **Fixed**: "The table’s version: *…* Tell it your way, or let it
   stand."
3. **Fixed**: the one voted out reads "It’s you. You turn over your card:".
4. **`cohort:` counts the seats of a kind `~ one per linker`** (where the
   story has one); a seat of its own, the Storyteller, is over and above.
   Ex 7's `5..=12` is five to twelve guests, plus a Storyteller if chosen.
   Please count that way in the lobby too: `least` and `most` both of
   `meta.one_per_linker` seats. A story with no such kind counts every
   seat.
5. **`Setting.label`**: "how the game is told" (the `~ of` list's own
   name), else the setting's name.
6. **`Setting.opens`**: for each option, in order, the seats whose `~ when`
   holds once it is chosen. Ex 7: `[[], [], ["storyteller"]]`.
7. **`talk`**, close to your suggestion, in the language's words:

   ```text
   talk table: "the table" ~ open when clock.phase == day ~ spoken by all(guest, where: it.alive) ~ heard by cohort
   talk syndicate_talk: "the syndicate, at night" ~ open when clock.phase == night ~ spoken by all(guest, where: it.alive and it.team == mafia) ~ heard by all(guest, where: it.team == mafia)
   talk cult_talk: "the cult, at night" ~ (the same, for team cult)
   ```

   - `meta.talk: [%{id, label}]`, in source order.
   - `view(state, seat).talk: [%{id, label, open, speaks, as}]`: the
     channels this seat hears, now. `speaks` is whether the seat is among
     those who may speak; a message is theirs to send when `open and
     speaks`. `as` is the face they show (a Doppelgänger's worn name).
   - `~ sees all` (the Storyteller) hears every channel and speaks only
     where `spoken by` lists them: in Ex 7, nowhere.
   - The dead are in `heard by cohort` but not `spoken by`: they listen.
   - **A replacer and the replaced's talk**: the engine keeps a seat a seat.
     The Doppelgänger's seat changes its face, never its seat id, so keep
     messages by seat, and by the channels that seat heard when each was
     sent: the replacer never had the replaced seat's private channels and
     still won't. Don't key anything by the displayed name.
   - Channel ids must not share a name with anything else (the checker
     says so), which is why Ex 7's are `syndicate_talk` and `cult_talk`.
