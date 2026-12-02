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

/// Ex 7's gathering asks a name and how the game is told. Each ask has an
/// id to answer it by; an answer marks it answered with its value; and an
/// answer without an id goes to the first not yet answered.
#[test]
fn a_nib_with_two_asks_answers_each() {
    let s = ex7().start(1, &seats(&["guest"; 5])).unwrap();
    let asks = &s.view_of("guest_1").unwrap().asks;
    let ids: Vec<&str> = asks.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["me.name", "moderator"]);
    assert!(asks.iter().all(|a| !a.answered && a.value.is_none()));

    // The name, then (no id) the next one not yet answered.
    let s = s
        .act_as("guest_1", &Action::Answer(words(&["Ann"])))
        .unwrap();
    let s = s
        .act_as("guest_1", &Action::Answer(words(&["engine"])))
        .unwrap();
    let asks = &s.view_of("guest_1").unwrap().asks;
    assert!(asks.iter().all(|a| a.answered));
    assert_eq!(asks[0].value, Some(words(&["Ann"])));
    assert_eq!(asks[1].value, Some(words(&["engine"])));
    assert_eq!(s.view_of("guest_1").unwrap().pov, "guest_1");

    // A changed name, by id; the other seats have answered nothing.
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

    // The log replays.
    let again = ex7()
        .replay(1, &seats(&["guest"; 5]), s.actions(), None)
        .unwrap();
    assert_eq!(again.view_of("guest_1"), s.view_of("guest_1"));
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
        .start(1, &seats(&["guest", "guest", "guest", "keeper"]))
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
    assert_eq!(text.len(), 5, "{text:?}");
    assert_eq!(text[4], "After the list.");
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
