//! Milestone 24a, the retelling: `retell:` lines kept as they happen, and
//! `{retold}` telling them by turn, in chapters, with deaths folded.

use inkjot::run::test::run_all;

const CELLAR: &str = r#":: StoryTitle
Cellar

:: StoryData
{"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "hall"}

:: Inklink [config]
kind: story
mode: solo
pov: ann
character ann: "Ann" ~ selectable ~ pronouns she
place hall: "the hall"
place cellar: "the cellar"
way stair: hall - cellar
checkpoint below ~ on death

:: hall
The hall.
> [[Light a candle->hall:candle]]
> [[Sing->hall:sing]]
> [[Go down->cellar]]

:: hall:candle [act]
retell: "{me} lit a candle in the hall."
--
You light it.

:: hall:sing [act]
retell: "She sang, to keep her nerve."
--
You sing.

:: cellar
checkpoint below
--
The cellar.
> [[Touch the wire->cellar:wire]]
> [[Cut the wire->cellar:cut]]
> [[Remember->retelling]]

:: cellar:wire [act]
retell: "In the cellar she touched the wire."
kill me
--
It is live.

:: cellar:cut [act]
retell: "She cut the wire instead."
--
Snip.

:: retelling [retell]
retell: past tense ~ third person ~ by turn
~ one chapter per room, on first visit
~ fold deaths into "Again, and again."
--
{retold}

:: a_retelling_in_chapters [test]
start: hall
do: "Light a candle"
do: "Sing"
do: "Go down"
do: "Touch the wire"
do: "Cut the wire"
do: "Remember"
expect text: "The hall"
expect text: "Ann lit a candle in the hall. She sang, to keep her nerve."
expect text: "The cellar"
expect text: "Again, and again."
expect text: "She cut the wire instead."
expect no text: "touched the wire"
"#;

fn errors(src: &str) -> Vec<String> {
    inkjot::check(src)
        .diags
        .into_iter()
        .filter(|d| d.severity == inkjot::Severity::Error)
        .map(|d| d.msg)
        .collect()
}

fn passes(src: &str) {
    let ir = inkjot::build(src).unwrap_or_else(|r| panic!("{:#?}", r.diags));
    for o in run_all(src, &ir).unwrap() {
        assert!(
            o.passed(),
            "`{}`: {:#?}\n{}",
            o.name,
            o.failures,
            o.transcript.join("\n")
        );
    }
}

#[test]
fn it_checks_clean() {
    assert_eq!(errors(CELLAR), Vec::<String>::new());
}

#[test]
fn its_tests_pass() {
    passes(CELLAR);
}

/// In order, paragraph by paragraph: a heading for each room on its first
/// line, one turn's lines together, and the attempt a death undid folded.
#[test]
fn the_paragraphs_in_order() {
    use inkjot::run::{Run, Story};
    let ir = inkjot::build(CELLAR).unwrap();
    let mut run = Run::new(std::sync::Arc::new(Story::new(&ir).unwrap()), 1);
    run.start(None, None).unwrap();
    for label in [
        "Light a candle",
        "Sing",
        "Go down",
        "Touch the wire",
        "Cut the wire",
    ] {
        let id = run
            .choices()
            .unwrap()
            .into_iter()
            .find(|(_, l)| l == label)
            .unwrap_or_else(|| panic!("no `{label}`"))
            .0;
        run.choose(&id).unwrap();
    }
    assert_eq!(
        run.retelling(),
        [
            "The hall",
            "Ann lit a candle in the hall. She sang, to keep her nerve.",
            "The cellar",
            "Again, and again.",
            "She cut the wire instead.",
        ]
    );
}

/// Without `fold deaths into`, what a death undid is left out, and without
/// `by turn` each line is its own paragraph.
#[test]
fn undone_lines_are_left_out_unless_folded() {
    let plain = CELLAR
        .replace("retell: past tense ~ third person ~ by turn\n~ one chapter per room, on first visit\n~ fold deaths into \"Again, and again.\"", "retell: past tense")
        .replace("expect text: \"The hall\"\n", "")
        .replace("expect text: \"Ann lit a candle in the hall. She sang, to keep her nerve.\"", "expect text: \"Ann lit a candle in the hall.\"")
        .replace("expect text: \"The cellar\"\n", "")
        .replace("expect text: \"Again, and again.\"", "expect no text: \"Again, and again.\"");
    assert_eq!(errors(&plain), Vec::<String>::new());
    passes(&plain);
}

#[test]
fn a_way_to_retell_is_checked() {
    let bad = CELLAR.replace("~ by turn", "~ by chapter");
    assert!(errors(&bad)
        .iter()
        .any(|e| e.contains("`by chapter` is not a way to retell")));
}

/// Through the engine, as the platform asks for it: each part with its
/// kind, so a page can set a chapter's heading apart; the same text as
/// `retelling()`; and a rewind's lines left out.
#[test]
fn the_engine_tells_each_part_with_its_kind() {
    use inkjot::engine::{Inklink, Start, State, ToldKind};
    let ir = inkjot::build(CELLAR).unwrap();
    let inklink = Inklink::load(&ir.to_string()).unwrap();
    let take = |state: &State, label: &str| -> State {
        let id = state
            .view()
            .links
            .iter()
            .find(|l| l.label.plain() == label)
            .unwrap_or_else(|| panic!("no `{label}`"))
            .id
            .clone();
        state.take_link(&id).unwrap()
    };
    let mut state = inklink.start(1, &Start::default()).unwrap();
    assert!(state.retelling_told().is_empty());
    for label in [
        "Light a candle",
        "Sing",
        "Go down",
        "Touch the wire",
        "Cut the wire",
    ] {
        state = take(&state, label);
    }
    let told = state.retelling_told();
    let kinds: Vec<ToldKind> = told.iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        [
            ToldKind::Chapter,
            ToldKind::Paragraph,
            ToldKind::Chapter,
            ToldKind::Folded,
            ToldKind::Paragraph,
        ]
    );
    let texts: Vec<String> = told.into_iter().map(|t| t.text).collect();
    assert_eq!(texts, state.retelling());
    assert_eq!(
        [ToldKind::Chapter, ToldKind::Paragraph, ToldKind::Folded].map(ToldKind::as_str),
        ["chapter", "paragraph", "folded"]
    );
    // A replay tells it the same way.
    let again = inklink
        .replay(1, &Start::default(), state.actions(), None)
        .unwrap();
    assert_eq!(again.retelling_told(), state.retelling_told());
}

/// Handoff 3: an act taken again tells its `~ once` line only the first
/// time; and a room where all that happened was undone by a death gets no
/// chapter, only the fold.
#[test]
fn once_and_no_chapter_holds_only_a_fold() {
    use inkjot::engine::{Inklink, Start, State, ToldKind};
    let src = CELLAR
        .replace(
            "retell: \"She sang, to keep her nerve.\"",
            "retell: \"She sang, to keep her nerve.\" ~ once",
        )
        .replace(
            "place cellar: \"the cellar\"",
            "place cellar: \"the cellar\"\nplace pit: \"the pit\"\nway drop: cellar - pit",
        )
        .replace("checkpoint below ~ on death", "checkpoint above ~ on death")
        .replace(
            ":: cellar\ncheckpoint below\n--",
            ":: cellar\n--",
        )
        .replace(
            ":: hall\nThe hall.",
            ":: hall\ncheckpoint above\n--\nThe hall.",
        )
        .replace(
            "> [[Remember->retelling]]",
            "> [[Jump->pit]]\n> [[Remember->retelling]]\n\n:: pit\nretell: \"She jumped into the pit.\"\nkill me\n--\nToo deep.",
        );
    assert_eq!(errors(&src), Vec::<String>::new());
    let ir = inkjot::build(&src).unwrap();
    let inklink = Inklink::load(&ir.to_string()).unwrap();
    let take = |state: &State, label: &str| -> State {
        let id = state
            .view()
            .links
            .iter()
            .find(|l| l.label.plain() == label)
            .unwrap_or_else(|| panic!("no `{label}` at {}", state.view().nib))
            .id
            .clone();
        state.take_link(&id).unwrap()
    };
    let parts = |s: &State| -> Vec<(ToldKind, String)> {
        s.retelling_told()
            .into_iter()
            .map(|t| (t.kind, t.text))
            .collect()
    };
    // Sung twice, told once.
    let mut s = inklink.start(1, &Start::default()).unwrap();
    for label in ["Sing", "Sing"] {
        s = take(&s, label);
    }
    assert_eq!(
        parts(&s),
        [
            (ToldKind::Chapter, "The hall".to_string()),
            (
                ToldKind::Paragraph,
                "She sang, to keep her nerve.".to_string()
            ),
        ]
    );
    // Down, and into the pit: a death, back to the hall. The pit holds
    // nothing that stands, so it has no chapter: its fold comes before
    // the hall's, which begins with what is told there.
    let mut s = inklink.start(1, &Start::default()).unwrap();
    for label in ["Go down", "Jump"] {
        s = take(&s, label);
    }
    assert_eq!(s.view().nib, "hall");
    s = take(&s, "Light a candle");
    assert_eq!(
        parts(&s),
        [
            (ToldKind::Folded, "Again, and again.".to_string()),
            (ToldKind::Chapter, "The hall".to_string()),
            (
                ToldKind::Paragraph,
                "Ann lit a candle in the hall.".to_string()
            ),
        ]
    );
}

#[test]
fn a_line_takes_only_once() {
    let bad = CELLAR.replace(
        "retell: \"She sang, to keep her nerve.\"",
        "retell: \"She sang, to keep her nerve.\" ~ twice",
    );
    assert!(errors(&bad)
        .iter()
        .any(|e| e.contains("takes only `~ once`")));
}
