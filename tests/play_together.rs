//! The platform's handoff 3, playing together: a Nib that asks two things,
//! votes the page can count, a consensus the voters can see and change,
//! a deck sized to the guests, and a cohort's events told as the actor's.

use inkjot::engine::{Action, Inklink, RefusedKind, Start, State};

fn load(src: &str) -> Inklink {
    let ir = inkjot::build(src).unwrap_or_else(|r| panic!("{:#?}", r.diags));
    Inklink::from_ir(&ir).unwrap()
}

fn ex7() -> Inklink {
    let dir = env!("CARGO_MANIFEST_DIR");
    load(&std::fs::read_to_string(format!("{dir}/examples/drafts/ex7-mafia.twee")).unwrap())
}

fn seats(seats: &[&str]) -> Start {
    Start {
        seats: seats.iter().map(|s| s.to_string()).collect(),
        ..Start::default()
    }
}

fn link(s: &State, seat: &str, label: &str) -> String {
    let view = s.view_of(seat).unwrap();
    view.links
        .iter()
        .find(|l| l.label.plain() == label)
        .unwrap_or_else(|| panic!("no Link `{label}` for {seat}: {:?}", view.links))
        .id
        .clone()
}

fn take(s: &State, seat: &str, label: &str) -> State {
    s.act_as(seat, &Action::TakeLink(link(s, seat, label)))
        .unwrap()
}

fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|w| w.to_string()).collect()
}

// ------------------------------------------------------------ two asks

const GATHERING: &str = r#":: StoryTitle
Gathering

:: StoryData
{"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "gathering"}

:: Inklink [config]
kind: game
mode: cohort
cohort: 2..=4
character guest: "a guest" ~ selectable ~ custom ~ one per linker
list drinks: "what to drink" ~ holds tea: "tea", gin: "gin"
state drink: tea ~ of drinks

:: gathering
{name input for: me.name, max: 24}

{choose input for: drink, from: drinks, length: 1}
> [[Sit down->sat]] ~ for cohort

:: sat
{me.name} has {drink}.
"#;

/// A Nib that asks a name and a drink: each ask has an id to answer it by;
/// an answer marks it answered with its value; and an answer without an id
/// goes to the first not yet answered (it once went to the first, so the
/// drink took the name).
#[test]
fn a_nib_with_two_asks_answers_each() {
    let inklink = load(GATHERING);
    let s = inklink.start(1, &seats(&["guest"; 2])).unwrap();
    let asks = &s.view_of("guest_1").unwrap().asks;
    let ids: Vec<&str> = asks.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["me.name", "drink"]);
    assert!(asks.iter().all(|a| !a.answered && a.value.is_none()));

    // The name, then (no id) the next one not yet answered.
    let s = s
        .act_as("guest_1", &Action::Answer(words(&["Ann"])))
        .unwrap();
    let s = s
        .act_as("guest_1", &Action::Answer(words(&["gin"])))
        .unwrap();
    let asks = &s.view_of("guest_1").unwrap().asks;
    assert!(asks.iter().all(|a| a.answered));
    assert_eq!(asks[0].value, Some(words(&["Ann"])));
    assert_eq!(asks[1].value, Some(words(&["gin"])));

    // A changed name, by id; the other seat has answered nothing.
    let s = s
        .act_as(
            "guest_1",
            &Action::AnswerTo {
                ask: "me.name".into(),
                words: words(&["Anna"]),
            },
        )
        .unwrap();
    assert_eq!(
        s.view_of("guest_1").unwrap().asks[0].value,
        Some(words(&["Anna"]))
    );
    assert!(s
        .view_of("guest_2")
        .unwrap()
        .asks
        .iter()
        .all(|a| !a.answered));

    // No such ask.
    let none = s
        .act_as(
            "guest_1",
            &Action::AnswerTo {
                ask: "me.age".into(),
                words: words(&["9"]),
            },
        )
        .unwrap_err();
    assert_eq!(none.kind, RefusedKind::NotAsking);

    let s = take(&s, "guest_1", "Sit down");
    let text = s.view_of("guest_1").unwrap().text[0].plain();
    assert_eq!(text, "Anna has gin.");

    // The log replays.
    let again = inklink
        .replay(1, &seats(&["guest"; 2]), s.actions(), None)
        .unwrap();
    assert_eq!(again.view_of("guest_1"), s.view_of("guest_1"));
}

// ------------------------------------------------------------ the lobby's settings

/// Ex 7's moderator is chosen in the lobby: `meta.settings` lists it, with
/// what the platform must provide; `Start::settings` sets it; a Storyteller
/// may sit only when a Storyteller tells it, and must when one does.
#[test]
fn how_the_game_is_told_is_chosen_before_the_start() {
    use std::collections::BTreeMap;
    let inklink = ex7();
    let setting = &inklink.meta().settings[0];
    assert_eq!(setting.name, "moderator");
    assert_eq!(setting.options, ["engine", "monkeypaw", "storyteller"]);
    assert_eq!(setting.labels[2], "a Storyteller at the table");
    assert_eq!(setting.default, "engine");
    assert_eq!(setting.needs_platform, ["monkeypaw"]);
    // What the lobby asks, and which seat each option opens.
    assert_eq!(setting.label, "how the game is told");
    assert_eq!(
        setting.opens,
        [vec![], vec![], vec!["storyteller".to_string()]]
    );

    let told_by = |who: &str| BTreeMap::from([("moderator".to_string(), who.to_string())]);
    let mut with_storyteller = seats(&["storyteller", "guest", "guest", "guest", "guest", "guest"]);

    // No Storyteller unless one tells it.
    let refused = inklink.start(1, &with_storyteller).unwrap_err();
    assert!(
        refused.message.contains("`storyteller` may not be played"),
        "{}",
        refused.message
    );

    // Told by a Storyteller: seated, and the gathering asks only names.
    with_storyteller.settings = told_by("storyteller");
    let s = inklink.start(1, &with_storyteller).unwrap();
    let asks = &s.view_of("guest_1").unwrap().asks;
    assert_eq!(
        asks.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["me.name"]
    );

    // Told by a Storyteller, with nobody to be one.
    let mut no_one = seats(&["guest"; 5]);
    no_one.settings = told_by("storyteller");
    let refused = inklink.start(1, &no_one).unwrap_err();
    assert!(
        refused
            .message
            .contains("needs someone to play `storyteller`"),
        "{}",
        refused.message
    );

    // Not a setting, or not one of its options.
    let mut odd = seats(&["guest"; 5]);
    odd.settings = told_by("a parrot");
    assert!(inklink.start(1, &odd).is_err());
    odd.settings = BTreeMap::from([("weather".to_string(), "rain".to_string())]);
    assert!(inklink.start(1, &odd).is_err());
}

// ------------------------------------------------------------ votes

const ROOST: &str = r#":: StoryTitle
Roost

:: StoryData
{"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "night"}

:: Inklink [config]
kind: game
mode: cohort
cohort: 4..=6
character guest: "a guest" ~ selectable ~ custom ~ one per linker
~ state alive: yes
~ state team: town
character keeper: "the Keeper" ~ selectable
state victim: nobody ~ of guest
deck roles
~ card crow: 1
~ card town: rest
pile hand ~ per guest ~ private

:: night
> ~ for guest where: it.alive and it.team == crow ~ consensus
> [[Peck {target}->night:done]] ~ at guest where: it.alive and it.team != crow ~ then set victim: target

> [[Deal->dealt]] ~ for cohort ~ then shuffle roles ~ then deal 1 from roles to each hand

:: night:done
You wait.
> [[Change your mind->night]] ~ for guest where: it.team == crow
> [[Vote->vote]] ~ for cohort

:: dealt
The deck has {count(roles)} left. Everyone's: {list hand of each guest ~ one per line}
After the list.
> [[Vote->vote]] ~ for cohort

:: vote
{accuse who: all(guest, where: it.alive), voters: all(guest, where: it.alive)}
"#;

/// The crows see who has chosen each target, and whether they have; a
/// crow who comes back may change their vote, which replaces the first.
#[test]
fn a_consensus_shows_its_votes_and_a_vote_can_change() {
    // Two crows: guest_1 and guest_2.
    let roost = load(
        &ROOST
            .replace(
                "> ~ for guest where: it.alive and it.team == crow ~ consensus",
                "> ~ for guest where: it.alive and (it == guest_1 or it == guest_2) ~ consensus",
            )
            .replace(
                "~ at guest where: it.alive and it.team != crow",
                "~ at guest where: it.alive and it != guest_1 and it != guest_2",
            )
            .replace(
                "~ for guest where: it.team == crow",
                "~ for guest where: it == guest_1 or it == guest_2",
            ),
    );
    let s = roost.start(1, &seats(&["guest"; 4])).unwrap();
    // Name the guests by seat, as their labels.
    let peck = |s: &State, seat: &str, who: &str| -> State {
        let view = s.view_of(seat).unwrap();
        let id = view
            .links
            .iter()
            .find(|l| l.id.ends_with(&format!("@{who}")) && l.consensus.is_some())
            .unwrap_or_else(|| panic!("no vote on {who} for {seat}: {:?}", view.links))
            .id
            .clone();
        s.act_as(seat, &Action::TakeLink(id)).unwrap()
    };
    let on = |s: &State, seat: &str, who: &str| {
        s.view_of(seat)
            .unwrap()
            .links
            .iter()
            .find(|l| l.id.ends_with(&format!("@{who}")))
            .and_then(|l| l.consensus.clone())
            .unwrap()
    };
    // Only the crows see the votes.
    assert!(s
        .view_of("guest_3")
        .unwrap()
        .links
        .iter()
        .all(|l| l.consensus.is_none()));
    let c = on(&s, "guest_2", "guest_3");
    assert!(c.chosen_by.is_empty() && !c.mine);

    let s = peck(&s, "guest_1", "guest_3");
    assert_eq!(s.view_of("guest_1").unwrap().nib, "night:done");
    let c = on(&s, "guest_2", "guest_3");
    assert_eq!(
        (c.chosen_by.as_slice(), c.mine),
        (&["guest_1".to_string()][..], false)
    );

    // guest_1 changes their mind: back, and a vote for guest_4 replaces it.
    let s = take(&s, "guest_1", "Change your mind");
    assert!(on(&s, "guest_1", "guest_3").mine);
    let s = peck(&s, "guest_1", "guest_4");
    let s = take(&s, "guest_1", "Change your mind");
    assert!(on(&s, "guest_1", "guest_3").chosen_by.is_empty());
    let c = on(&s, "guest_1", "guest_4");
    assert_eq!((c.chosen_by.len(), c.mine), (1, true));
}

/// A deck's `rest` makes a card for each guest seated, not for a seat of
/// its own (the Keeper); and a list shown mid-paragraph comes after the
/// words before it.
#[test]
fn rest_counts_the_guests_and_a_list_keeps_its_place() {
    let s = load(ROOST)
        .start(1, &seats(&["guest", "guest", "guest", "guest", "keeper"]))
        .unwrap();
    let s = take(&s, "guest_1", "Deal");
    let text: Vec<String> = s
        .view_of("guest_1")
        .unwrap()
        .text
        .iter()
        .map(|p| p.plain())
        .collect();
    assert_eq!(text[0], "The deck has 0 left. Everyone's:");
    assert_eq!(text.len(), 6, "{text:?}");
    assert_eq!(text[5], "After the list.");
}

/// A vote's ask says whether the seat served may vote, and how many have,
/// without saying who.
#[test]
fn a_vote_says_who_may_and_how_many_have() {
    let s = load(ROOST).start(1, &seats(&["guest"; 4])).unwrap();
    let s = take(&s, "guest_1", "Deal");
    let s = take(&s, "guest_1", "Vote");
    let votes = |s: &State, seat: &str| {
        s.view_of(seat)
            .unwrap()
            .asks
            .iter()
            .find(|a| a.kind == "accuse")
            .and_then(|a| a.votes)
            .unwrap()
    };
    let v = votes(&s, "guest_2");
    assert_eq!((v.voter, v.cast, v.of), (true, 0, 4));
    // A vote with no methods: an empty `how`.
    let s = s
        .act_as(
            "guest_2",
            &Action::Vote {
                who: "guest_3".into(),
                how: String::new(),
                proof: vec![],
            },
        )
        .unwrap();
    let v = votes(&s, "guest_4");
    assert_eq!((v.voter, v.cast, v.of), (true, 1, 4));
}

// ------------------------------------------------------------ the lobby, and events

/// `meta.selectable` lists the kind a seat is made of, not the seats; the
/// kinds one per Linker are named.
#[test]
fn the_lobby_sees_kinds_not_seats() {
    let meta = load(ROOST).meta().clone();
    assert_eq!(meta.selectable, ["guest", "keeper"]);
    assert_eq!(meta.one_per_linker, ["guest"]);
}

/// At a table, `nib_shown` is the actor's: `visit` counts the actor's own
/// arrivals, and `passed` lists only what the actor passed.
#[test]
fn a_cohorts_events_are_the_actors() {
    let s = load(ROOST).start(1, &seats(&["guest"; 4])).unwrap();
    let shown = |s: &State| {
        s.events()
            .iter()
            .find(|e| e.kind == "nib_shown")
            .unwrap()
            .data
            .clone()
    };
    let data = shown(&s);
    assert_eq!(
        data.get("visit").and_then(|v| v.as_u64()),
        Some(1),
        "{data}"
    );
    let s = take(&s, "guest_2", "Deal");
    let data = shown(&s);
    assert_eq!(data.get("nib").and_then(|v| v.as_str()), Some("dealt"));
    assert_eq!(
        data.get("visit").and_then(|v| v.as_u64()),
        Some(1),
        "{data}"
    );
    assert_eq!(
        data.get("passed").and_then(|v| v.as_arr()).map(<[_]>::len),
        Some(0),
        "{data}"
    );
}

/// A value chosen before the start says what it may be; only such a value
/// has options the platform must provide for.
#[test]
fn a_setting_is_checked() {
    let errors = |config: &str| -> Vec<String> {
        let src = GATHERING.replace("state drink: tea ~ of drinks", config);
        inkjot::check(&src)
            .diags
            .into_iter()
            .filter(|d| d.severity == inkjot::Severity::Error)
            .map(|d| d.msg)
            .collect()
    };
    assert!(
        errors("state drink: tea ~ of drinks ~ chosen before start ~ needs platform for gin")
            .is_empty()
    );
    assert!(errors("state drink: tea ~ chosen before start")[0].contains("says what it may be"));
    assert!(
        errors("state drink: tea ~ of drinks ~ needs platform for gin")[0]
            .contains("chosen before start")
    );
}

// ------------------------------------------------------------ handoff 4

fn ex7_at(nib: &str, seats_: &[&str], told_by: &str) -> State {
    let mut start = seats(seats_);
    start.nib = Some(nib.to_string());
    start.settings =
        std::collections::BTreeMap::from([("moderator".to_string(), told_by.to_string())]);
    ex7().start(3, &start).unwrap()
}

fn text_of(s: &State, seat: &str) -> Vec<String> {
    s.view_of(seat)
        .unwrap()
        .text
        .iter()
        .map(|p| p.plain())
        .collect()
}

/// Told by a Storyteller, the others wait for the morning until it is told
/// (or two minutes let the table's version stand), and then hear what the
/// Storyteller said, not the table's version.
#[test]
fn the_others_wait_for_the_storytellers_morning() {
    let s = ex7_at(
        "morning",
        &["storyteller", "guest", "guest", "guest", "guest", "guest"],
        "storyteller",
    );
    let guest = s.view_of("guest_1").unwrap();
    assert!(text_of(&s, "guest_1").contains(&"The Storyteller is thinking it over.".to_string()));
    let labels: Vec<String> = guest.links.iter().map(|l| l.label.plain()).collect();
    assert_eq!(labels, ["Let it stand"], "{labels:?}");
    assert!(guest.links[0].due_in.is_some());
    // The table's version, with one full stop.
    let mine = text_of(&s, "storyteller");
    assert!(
        mine.iter()
            .any(|p| p.starts_with("The table’s version: ") && !p.contains("..")),
        "{mine:?}"
    );
    let s = s
        .act_as(
            "storyteller",
            &Action::AnswerTo {
                ask: "report".into(),
                words: words(&["The", "lamp", "went", "out", "at", "three."]),
            },
        )
        .unwrap();
    let s = take(&s, "storyteller", "Tell it");
    assert_eq!(s.view_of("guest_1").unwrap().nib, "morning:heard");
    assert!(text_of(&s, "guest_1")
        .iter()
        .any(|p| p.ends_with("The lamp went out at three.")));
    let s = take(&s, "guest_2", "Talk it over");
    assert_eq!(s.view_of("guest_3").unwrap().nib, "day");

    // Or the table's version stands, after two minutes.
    let s = ex7_at(
        "morning",
        &["storyteller", "guest", "guest", "guest", "guest", "guest"],
        "storyteller",
    );
    let s = s.act(&Action::Wait(120_000)).unwrap();
    assert_eq!(s.view_of("guest_1").unwrap().nib, "morning:heard");
}

/// Told by the engine, the morning is told at once, as before.
#[test]
fn the_lamplighters_morning_is_told_at_once() {
    let s = ex7_at("morning", &["guest"; 5], "engine");
    let labels: Vec<String> = s
        .view_of("guest_1")
        .unwrap()
        .links
        .iter()
        .map(|l| l.label.plain())
        .collect();
    assert_eq!(labels, ["Talk it over"]);
}

/// `cohort: 5..=12` counts the guests: a Storyteller is over and above.
#[test]
fn the_cohort_counts_the_guests() {
    let try_ = |n: usize, storyteller: bool| {
        let mut who = vec!["guest"; n];
        if storyteller {
            who.insert(0, "storyteller");
        }
        let mut start = seats(&who);
        if storyteller {
            start.settings = std::collections::BTreeMap::from([(
                "moderator".to_string(),
                "storyteller".to_string(),
            )]);
        }
        ex7().start(1, &start).map(|_| ()).map_err(|e| e.message)
    };
    assert!(try_(4, true).unwrap_err().contains("a cohort of 4"));
    assert!(try_(5, true).is_ok());
    assert!(try_(12, true).is_ok());
    assert!(try_(13, false).is_err());
    assert!(try_(5, false).is_ok());
}

/// The one voted out is told so as themselves, not "You it is."
#[test]
fn the_one_voted_out_hears_its_them() {
    let s = ex7_at("vote", &["guest"; 5], "engine");
    let mut s = s;
    for seat in ["guest_1", "guest_2", "guest_3", "guest_4", "guest_5"] {
        let who = if seat == "guest_2" {
            "guest_1"
        } else {
            "guest_2"
        };
        s = s
            .act_as(
                seat,
                &Action::Vote {
                    who: who.into(),
                    how: String::new(),
                    proof: vec![],
                },
            )
            .unwrap();
    }
    let s = take(&s, "guest_1", "The vote is counted");
    let theirs = text_of(&s, "guest_2");
    assert!(
        theirs
            .iter()
            .any(|p| p.contains("It’s you. You turn over your card")),
        "{theirs:?}"
    );
    assert!(
        !theirs.iter().any(|p| p.contains("You it is")),
        "{theirs:?}"
    );
    let others = text_of(&s, "guest_1");
    assert!(others.iter().any(|p| p.contains(" it is. ")), "{others:?}");
}

// ------------------------------------------------------------ talk (handoff 4, #7)

const PARLOUR: &str = r#":: StoryTitle
Parlour

:: StoryData
{"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "evening"}

:: Inklink [config]
kind: game
mode: cohort
cohort: 3..=6
period phase: night 1, day 1
character guest: "a guest" ~ selectable ~ custom ~ one per linker
~ state alive: yes
~ state team: town
character warden: "the Warden" ~ selectable ~ sees all
talk table: "the table" ~ open when clock.phase == day ~ spoken by all(guest, where: it.alive) ~ heard by cohort
talk crows: "the crows" ~ open when clock.phase == night ~ spoken by all(guest, where: it.alive and it.team == crow) ~ heard by all(guest, where: it.team == crow)

:: evening
> [[Make crows->evening:crows]] ~ for cohort ~ then set guest_1.team: crow ~ then set guest_2.team: crow ~ then set guest_1.name: "Ann" ~ then set guest_3.name: "Cal"
> [[Day breaks->evening]] ~ for cohort ~ id day ~ then wait until day

:: evening:crows
The crows are made.
> [[Guest 1 wears Guest 3's face->evening:worn]] ~ for cohort ~ then set guest_1.shown_as: guest_3.name ~ then set guest_3.alive: no
> [[Day breaks->evening]] ~ for cohort ~ id day_after ~ then wait until day

:: evening:worn
A face is worn.
> [[Day breaks->evening]] ~ for cohort ~ id day_worn ~ then wait until day
"#;

fn talk_of(s: &State, seat: &str) -> Vec<(String, bool, bool, String)> {
    s.view_of(seat)
        .unwrap()
        .talk
        .iter()
        .map(|t| (t.id.clone(), t.open, t.speaks, t.as_name.clone()))
        .collect()
}

/// Who hears which channel, whether it is open, who may speak, and under
/// what name: the crows hear their own channel at night; the dead hear the
/// table but do not speak; the Warden (`~ sees all`) hears every channel;
/// a worn face is the name words appear under.
#[test]
fn talk_says_who_may_speak_and_hear_and_when() {
    let inklink = load(PARLOUR);
    let meta: Vec<(String, String)> = inklink
        .meta()
        .talk
        .iter()
        .map(|c| (c.id.clone(), c.label.clone()))
        .collect();
    assert_eq!(
        meta,
        [
            ("table".to_string(), "the table".to_string()),
            ("crows".to_string(), "the crows".to_string())
        ]
    );
    let s = inklink
        .start(1, &seats(&["guest", "guest", "guest", "guest", "warden"]))
        .unwrap();
    // Night: the table is shut; nobody is a crow yet.
    let t = talk_of(&s, "guest_1");
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].0.as_str(), t[0].1, t[0].2), ("table", false, true));
    // The Warden hears both, and may speak in neither.
    let w = talk_of(&s, "warden");
    assert_eq!(
        w.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(),
        ["table", "crows"]
    );
    assert!(w.iter().all(|t| !t.2));

    let s = take(&s, "guest_1", "Make crows");
    let crow = talk_of(&s, "guest_1");
    assert_eq!(
        crow.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(),
        ["table", "crows"]
    );
    assert!(crow[1].1 && crow[1].2, "the crows talk at night: {crow:?}");
    assert_eq!(talk_of(&s, "guest_4").len(), 1);

    // Guest 1 wears Guest 3's face; Guest 3 is dead. By day:
    let s = take(&s, "guest_2", "Guest 1 wears Guest 3's face");
    let s = take(&s, "guest_2", "Day breaks");
    let three = talk_of(&s, "guest_3");
    assert_eq!(
        (three[0].1, three[0].2),
        (true, false),
        "the dead listen: {three:?}"
    );
    let one = talk_of(&s, "guest_1");
    assert_eq!(one[0].3, "Cal", "a worn face: {one:?}");
    assert_eq!(talk_of(&s, "guest_2")[0].3, "a guest");
    assert!(!one[1].1, "the crows' channel is shut by day");
}

/// Ex 7's channels: the table by day for the living; the Storyteller hears
/// every channel.
#[test]
fn ex7_talks_at_the_table_by_day() {
    let s = ex7_at(
        "day",
        &["storyteller", "guest", "guest", "guest", "guest", "guest"],
        "storyteller",
    );
    let labels: Vec<String> = ex7().meta().talk.iter().map(|c| c.label.clone()).collect();
    assert_eq!(
        labels,
        ["the table", "the syndicate, at night", "the cult, at night"]
    );
    let g = talk_of(&s, "guest_1");
    assert_eq!(g.len(), 1);
    let st = talk_of(&s, "storyteller");
    assert_eq!(st.len(), 3);
    assert!(st.iter().all(|t| !t.2));
}

/// A channel's name is its own.
#[test]
fn a_talk_channel_is_named_apart() {
    let src = PARLOUR.replace("talk crows:", "talk warden:");
    let errors: Vec<String> = inkjot::check(&src)
        .diags
        .into_iter()
        .filter(|d| d.severity == inkjot::Severity::Error)
        .map(|d| d.msg)
        .collect();
    assert!(
        errors
            .iter()
            .any(|e| e.contains("the talk channel `warden` has the name of a character")),
        "{errors:?}"
    );
}
