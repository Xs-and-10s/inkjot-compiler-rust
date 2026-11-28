//! End-to-end tests for `inkjot check`.

use inkjot::{check, Severity};

const BASE: &str = r#":: StoryTitle
A Small Hall

:: StoryData
{"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "hall"}

:: Inklink [config]
kind: story
mode: solo
pov: ann
place great_hall: "the hall"
place cellar: "the cellar"
way stair: great_hall - cellar ~ open when stair_clear
state stair_clear: no
character ann: "Ann" ~ selectable
npc bob: "Bob" ~ in great_hall
item key: "a key" ~ in great_hall
fact secret: "A secret." ~ clue
act examine: cost 1
list notes: "notes"

on enter cellar when not stair_clear
~ then say bob "Mind the step."
~ once

:: hall
learn secret
--
The hall is quiet. {present} are here.

@bob (softly) Hello, {ann.name}.
~ I have been waiting.

[if me.knows.secret but not stair_clear]
You know something.

[else]
You know nothing.

[end]
> [[Look around->hall:look]] ~ examine ~ when me.knows.secret
> [[Take the key->hall:look]]
~ take key
~ cost 2 when me.is(ann)

:: hall:look [act]
next: hall
--
You look.
"#;

/// The errors `check` reports for `src`, as (line, message).
fn errors(src: &str) -> Vec<(usize, String)> {
    check(src)
        .diags
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.line, d.msg))
        .collect()
}

/// Apply one edit to the base file and return the single error it must cause.
fn broken(from: &str, to: &str) -> (usize, String) {
    assert!(BASE.contains(from), "the base file has no `{from}`");
    let src = BASE.replacen(from, to, 1);
    let line = 1 + src[..src.find(to).unwrap()].matches('\n').count();
    let errs = errors(&src);
    assert_eq!(errs.len(), 1, "expected exactly one error, got {errs:#?}");
    assert_eq!(errs[0].0, line, "the error is on the wrong line: {errs:#?}");
    errs[0].clone()
}

fn assert_broken(from: &str, to: &str, expect: &str) {
    let (_, msg) = broken(from, to);
    assert!(
        msg.contains(expect),
        "expected an error mentioning `{expect}`, got: {msg}"
    );
}

/// Like `assert_broken`, for edits whose error is reported on a different line.
fn assert_broken_elsewhere(from: &str, to: &str, expect: &str) {
    let errs = errors(&BASE.replacen(from, to, 1));
    assert_eq!(errs.len(), 1, "expected exactly one error, got {errs:#?}");
    assert!(
        errs[0].1.contains(expect),
        "expected an error mentioning `{expect}`, got: {}",
        errs[0].1
    );
}

#[test]
fn the_base_file_passes() {
    assert_eq!(errors(BASE), vec![]);
}

#[test]
fn the_three_examples_pass() {
    for name in [
        "ex1-the-night-train",
        "ex2-the-ninefold-cell",
        "ex3-the-fall-of-the-old-regime",
    ] {
        let path = format!("{}/examples/{name}.twee", env!("CARGO_MANIFEST_DIR"));
        let src = std::fs::read_to_string(&path).unwrap();
        let report = check(&src);
        assert!(report.ok(), "{name} has errors: {:#?}", report.diags);
        assert!(report.stats.passages > 20, "{name} lost its passages");
    }
}

/// Ex 2's `retell` was the last stretch feature; since milestone 24a none
/// of the examples needs a notice.
#[test]
fn no_example_uses_stretch_features() {
    for (name, stretch) in [
        ("ex1-the-night-train", false),
        ("ex2-the-ninefold-cell", false),
        ("ex3-the-fall-of-the-old-regime", false),
    ] {
        let path = format!("{}/examples/{name}.twee", env!("CARGO_MANIFEST_DIR"));
        let report = check(&std::fs::read_to_string(&path).unwrap());
        let notices = report
            .diags
            .iter()
            .filter(|d| d.severity == Severity::Notice)
            .count();
        assert_eq!(notices > 0, stretch, "{name}");
    }
}

#[test]
fn link_target_must_exist() {
    assert_broken(
        "[[Look around->hall:look]]",
        "[[Look around->hall:lok]]",
        "`hall:lok` is not a passage",
    );
}

#[test]
fn link_clause_must_be_a_clause_or_an_act() {
    assert_broken(
        "~ examine ~ when",
        "~ examin ~ when",
        "neither a Link clause nor a declared act",
    );
}

#[test]
fn taken_item_must_be_declared() {
    assert_broken("~ take key", "~ take kee", "`kee` is not a declared item");
}

#[test]
fn expressions_are_parsed() {
    assert_broken(
        "~ cost 2 when me.is(ann)",
        "~ cost 2 when me.is(ann",
        "expected `)`",
    );
    assert_broken(
        "[if me.knows.secret but not stair_clear]",
        "[if me.knows.secret but]",
        "stops too soon",
    );
    assert_broken(
        "open when stair_clear",
        "open when stair_clear ==",
        "stops too soon",
    );
}

#[test]
fn speaker_must_be_declared() {
    assert_broken(
        "@bob (softly)",
        "@rob (softly)",
        "`rob` is not a declared character, NPC or voice",
    );
}

#[test]
fn a_learned_fact_must_be_declared() {
    assert_broken(
        "learn secret",
        "learn secrets",
        "`secrets` is not a declared fact",
    );
}

#[test]
fn unknown_statement_is_reported() {
    assert_broken("learn secret", "lern secret", "unknown statement `lern`");
}

#[test]
fn unknown_modifier_is_reported() {
    assert_broken("[end]", "[fin]", "unknown modifier `[fin]`");
}

#[test]
fn else_needs_an_if() {
    assert_broken_elsewhere(
        "[if me.knows.secret but not stair_clear]",
        "[note]",
        "`[else]` has no `[if …]`",
    );
}

#[test]
fn inserts_are_checked() {
    assert_broken("{present}", "{presnt here}", "not a known insert");
    assert_broken("{ann.name}", "{ann.name", "never closed");
}

#[test]
fn places_in_ways_must_be_declared() {
    assert_broken(
        "great_hall - cellar",
        "great_hall - celar",
        "`celar` is not a declared place",
    );
}

#[test]
fn events_are_checked() {
    assert_broken("on enter cellar", "on entr cellar", "is not an event");
    assert_broken(
        "on enter cellar",
        "on enter celar",
        "`celar` is not a declared place",
    );
    assert_broken("then say bob", "then sya bob", "`sya` is not an effect");
}

#[test]
fn next_must_name_a_passage() {
    assert_broken("next: hall", "next: hal", "`hal` is not a passage");
}

#[test]
fn config_rules() {
    assert_broken("kind: story", "kind: novel", "`kind` is one of");
    assert_broken(
        "pov: ann",
        "pov: anne",
        "`anne` is not a declared character",
    );
    let src = BASE.replacen("mode: solo", "mode: solo\ncohort: 2..=4", 1);
    let errs = errors(&src);
    assert!(
        errs.iter()
            .any(|(_, m)| m.contains("already means one Linker")),
        "{errs:#?}"
    );
}

#[test]
fn story_data_is_checked() {
    assert_broken_elsewhere(
        "\"format-version\": \"0.6.0\"",
        "\"format-version\": \"0.4.0\"",
        "targets Inkjot 0.4.0",
    );
    assert_broken_elsewhere(
        "\"start\": \"hall\"",
        "\"start\": \"hal\"",
        "`hal` is not a passage",
    );
}

#[test]
fn duplicates_are_reported() {
    let src = format!("{BASE}\n:: hall\nAgain.\n");
    assert!(errors(&src)
        .iter()
        .any(|(_, m)| m.contains("two passages named `hall`")));
    let src = BASE.replacen("fact secret:", "item key: \"another\"\nfact secret:", 1);
    assert!(errors(&src)
        .iter()
        .any(|(_, m)| m.contains("item `key` is declared twice")));
}

#[test]
fn a_stray_continuation_is_reported() {
    assert_broken_elsewhere("You look.", "\n~ cost 2", "nothing on the line before");
}

#[test]
fn columns_point_at_the_problem() {
    let src = BASE.replacen("[[Look around->hall:look]]", "[[Look around->nowhere]]", 1);
    let d = check(&src)
        .diags
        .into_iter()
        .find(|d| d.severity == Severity::Error)
        .unwrap();
    let line = src.lines().nth(d.line - 1).unwrap();
    let at: String = line.chars().skip(d.col - 1).collect();
    assert!(
        at.starts_with("nowhere"),
        "column {} points at `{at}`",
        d.col
    );
}

// ---- Bugs found by the property tests in `properties.rs`, pinned here. ----

#[test]
fn a_nameless_passage_reports_inside_the_line() {
    // Found by `diagnostics_point_inside_noise`: the column was hard-coded to 4,
    // which is past the end of a bare `::` line.
    let src = "::\n\n::\n\n";
    for d in check(src).diags.iter().filter(|d| d.line > 0) {
        let width = src.lines().nth(d.line - 1).unwrap().chars().count();
        assert!(
            d.col <= width + 1,
            "column {} on a line {width} wide",
            d.col
        );
    }
}

#[test]
fn a_lone_bracket_in_a_header_is_an_error_not_a_panic() {
    // Found by `diagnostics_point_inside_the_file`: slicing `text[1..len - 1]`
    // panicked when the header line was just `[`.
    let src = BASE.replacen("learn secret", "[", 1);
    let errs = errors(&src);
    assert!(
        errs.iter()
            .any(|(_, m)| m.contains("missing its closing `]`")),
        "{errs:#?}"
    );
}

#[test]
fn play_with_no_passage_reports_inside_the_line() {
    // Found by `diagnostics_point_inside_the_file`: `then play` with nothing
    // after it reported a column past the end of the line.
    let src = BASE.replacen("~ then say bob \"Mind the step.\"", "~ then play", 1);
    let d = check(&src)
        .diags
        .into_iter()
        .find(|d| d.severity == Severity::Error)
        .unwrap();
    assert!(d.msg.contains("`play` needs a passage name"), "{}", d.msg);
    let width = src.lines().nth(d.line - 1).unwrap().chars().count();
    assert!(d.col <= width + 1);
}

// ---- Names inside expressions ----

#[test]
fn names_in_expressions_must_resolve() {
    assert_broken(
        "open when stair_clear",
        "open when stair_cleer",
        "`stair_cleer` is not declared",
    );
    assert_broken(
        "[if me.knows.secret but",
        "[if me.knows.secrt but",
        "`secrt` is not a declared fact",
    );
    assert_broken(
        "when me.is(ann)",
        "when me.is(anne)",
        "`anne` is not declared",
    );
    assert_broken("{ann.name}", "{anne.name}", "`anne` is not declared");
    assert_broken(
        "when not stair_clear\n",
        "when nott(stair_clear)\n",
        "`nott` is not a function",
    );
}

#[test]
fn a_misspelling_gets_a_suggestion() {
    assert_broken(
        "open when stair_clear",
        "open when stair_cleer",
        "did you mean `stair_clear`?",
    );
    assert_broken(
        "[if me.knows.secret but",
        "[if me.knows.secrt but",
        "did you mean `secret`?",
    );
}

#[test]
fn the_error_points_at_the_name() {
    let src = BASE.replacen("when me.is(ann)", "when me.is(anne)", 1);
    let d = check(&src)
        .diags
        .into_iter()
        .find(|d| d.severity == Severity::Error)
        .unwrap();
    let at: String = src
        .lines()
        .nth(d.line - 1)
        .unwrap()
        .chars()
        .skip(d.col - 1)
        .collect();
    assert!(at.starts_with("anne"), "column {} points at `{at}`", d.col);
}

#[test]
fn lets_are_in_scope_in_their_passage_and_its_sub_nibs() {
    // `ready` is declared in `hall`; `hall:look` is a sub-Nib, so it may use it.
    let src = BASE
        .replacen(
            "learn secret\n--",
            "learn secret\nlet ready: me.knows.secret\n--",
            1,
        )
        .replacen("You look.", "[if ready]\nYou look.", 1);
    assert_eq!(errors(&src), vec![]);
    // A passage that is not a sub-Nib of `hall` may not.
    let src = format!("{src}\n:: elsewhere\n[if ready]\nNo.\n");
    let errs = errors(&src);
    assert!(
        errs.iter()
            .any(|(_, m)| m.contains("`ready` is not declared")),
        "{errs:#?}"
    );
}

#[test]
fn a_bare_word_after_a_comparison_is_a_value() {
    let src = BASE.replacen("when me.knows.secret\n", "when me.mood == cheerful\n", 1);
    assert_eq!(errors(&src), vec![]);
}

#[test]
fn link_parameters_are_in_scope_in_the_target() {
    let src = BASE
        .replacen(
            "~ examine ~ when me.knows.secret",
            "~ examine ~ with {thing: key}",
            1,
        )
        .replacen("You look.", "You look at {thing.name}.", 1);
    assert_eq!(errors(&src), vec![]);
    let src = src.replacen("{thing.name}", "{thng.name}", 1);
    assert!(
        errors(&src)
            .iter()
            .any(|(_, m)| m.contains("did you mean `thing`?")),
        "{:#?}",
        errors(&src)
    );
}

/// Comments: `((…))` lines, `~ ((…))` at the end of a line, and `(((…)))`
/// blocks, the first of which documents its passage.
const COMMENTED: &str = r#":: StoryTitle
Comments

:: StoryData
{"ifid": "x", "format": "Inkjot", "format-version": "0.6.0", "start": "room"}

:: Inklink [config]
kind: story
mode: solo
pov: ann
character ann: "Ann" ~ selectable ~ ((the only one))
state lit: no ~ ((a line comment after a tilde))
((a whole-line comment, with an undeclared_name in it))

:: room
(((
The only room.
It has a lamp.
)))
let both: not ((lit or lit) and lit)
--
((this line is not shown))
A room. ~ ((nor is this))
(((
A block comment
in the body.
)))
The lamp is {both}.
> [[Light it->room:light]] ~ ((it costs nothing))

:: room:light [act]
set lit: yes
--
Light.
"#;

#[test]
fn comments_are_left_out_and_doc_comments_kept() {
    let report = inkjot::check(COMMENTED);
    let errors: Vec<_> = report
        .diags
        .iter()
        .filter(|d| d.severity == inkjot::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let ir = inkjot::build(COMMENTED).unwrap_or_else(|r| panic!("{:#?}", r.diags));
    let room = ir
        .get("passages")
        .and_then(|p| p.as_arr())
        .unwrap()
        .iter()
        .find(|p| p.get("name").and_then(|n| n.as_str()) == Some("room"))
        .unwrap();
    assert_eq!(
        room.get("doc").and_then(|d| d.as_str()),
        Some("The only room.\nIt has a lamp.")
    );
    let body = room.get("body").unwrap().to_string();
    assert!(
        !body.contains("not shown")
            && !body.contains("nor is this")
            && !body.contains("block comment"),
        "{body}"
    );
    assert!(body.contains("A room."), "{body}");
    // `((lit or lit)` inside an expression is not a comment.
    let header = room.get("header").unwrap().to_string();
    assert!(header.contains("\"or\""), "{header}");
}

#[test]
fn an_unclosed_comment_block_is_an_error() {
    let src = COMMENTED.replace("in the body.\n)))", "in the body.");
    let report = inkjot::check(&src);
    assert!(
        report
            .diags
            .iter()
            .any(|d| d.msg.contains("never closed with `)))`")),
        "{:#?}",
        report.diags
    );
}

#[test]
fn a_choice_is_proactive_reactive_or_inactive() {
    let src = COMMENTED.replace(
        "> [[Light it->room:light]] ~ ((it costs nothing))",
        "> [[Light it->room:light]] ~ choice eager",
    );
    let report = inkjot::check(&src);
    assert!(
        report
            .diags
            .iter()
            .any(|d| d.msg.contains("`choice` is one of")),
        "{:#?}",
        report.diags
    );
    let fine = COMMENTED.replace(
        "> [[Light it->room:light]] ~ ((it costs nothing))",
        "> [[Light it->room:light]] ~ choice proactive",
    );
    let ir = inkjot::build(&fine).unwrap_or_else(|r| panic!("{:#?}", r.diags));
    assert!(ir.to_string().contains("\"choice\": \"proactive\""));
}

#[test]
fn text_takes_double_quotes_and_thousands_take_a_mark() {
    // `'` around text is refused, with a hint.
    let src = COMMENTED.replace(
        "The lamp is {both}.",
        "The lamp is {sound effect: 'click'}.",
    );
    let report = inkjot::check(&src);
    assert!(
        report
            .diags
            .iter()
            .any(|d| d.msg.contains("text takes double quotes")),
        "{:#?}",
        report.diags
    );
    // `"…"` is fine, and an apostrophe inside it is just an apostrophe.
    let src = COMMENTED.replace(
        "The lamp is {both}.",
        "The lamp is {sound effect: \"Ann's click\"}.",
    );
    let errors: Vec<_> = inkjot::check(&src)
        .diags
        .into_iter()
        .filter(|d| d.severity == inkjot::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    // `1'000'000` is a million, in a declaration and in an expression.
    let src = COMMENTED
        .replace("state lit: no", "state lit: no\nstate big: 1'000'000")
        .replace(
            "let both: not ((lit or lit) and lit)",
            "let both: big == 1'000'000",
        );
    let ir = inkjot::build(&src).unwrap_or_else(|r| panic!("{:#?}", r.diags));
    let text = ir.to_string();
    assert!(text.contains("\"value\": 1000000"), "{text}");
    assert!(text.contains("1000000]"), "{text}");
}

#[test]
fn a_hint_link_needs_hints_to_spend() {
    let ex2 = include_str!("../examples/ex2-the-ninefold-cell.twee");
    let without = ex2.replace("resource hints: 3 ~ shared\n", "");
    let report = inkjot::check(&without);
    assert!(
        report
            .diags
            .iter()
            .any(|d| d.msg.contains("declare `resource hints`")),
        "{:#?}",
        report.diags
    );
    assert!(inkjot::check(ex2)
        .diags
        .iter()
        .all(|d| !d.msg.contains("hints")));
}

#[test]
fn an_inquest_is_a_fork_not_a_hint() {
    let ex2 = include_str!("../examples/ex2-the-ninefold-cell.twee");
    let forked = ex2.replace(
        "> [[Ask for a hint->here]] ~ hint ~ when hints > 0",
        "> [[Ask for a hint->here]] ~ hint ~ when hints > 0\n> [[Run for it->gate]] ~ inquest",
    );
    let report = inkjot::check(&forked);
    assert!(report.ok(), "{:#?}", report.diags);
    // A fork with no `resource inquests` can never be asked for: noted.
    assert!(report
        .diags
        .iter()
        .any(|d| d.msg.contains("`resource inquests: n`")));
    // `inquest:` is no longer a header line: hints are `hint:`.
    let old = ex2.replacen("hint: ", "inquest: ", 1);
    assert!(!inkjot::check(&old).ok());
}

#[test]
fn once_per_day_needs_days_on_the_clock() {
    let ex2 = include_str!("../examples/ex2-the-ninefold-cell.twee");
    let per_day = ex2.replace("~ rewind ~ once per turn", "~ rewind ~ once per day");
    let report = inkjot::check(&per_day);
    assert!(
        report
            .diags
            .iter()
            .any(|d| d.msg.contains("needs days on the clock")),
        "{:#?}",
        report.diags
    );
    let with_days = per_day.replace(
        "clock: 0.. ~ shown as \"turn\"",
        "clock: 0.. ~ shown as \"turn\" ~ day 6",
    );
    assert!(inkjot::check(&with_days).ok());
    let odd = ex2.replace("~ rewind ~ once per turn", "~ rewind ~ once per fortnight");
    assert!(!inkjot::check(&odd).ok());
}

#[test]
fn a_v05_file_is_pointed_at_migrate() {
    let errs = errors(&BASE.replace("\"0.6.0\"", "\"0.5.0\""));
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].1.contains("`inkjot migrate`"), "{errs:?}");
}

#[test]
fn a_reserved_word_cannot_name_a_thing() {
    for word in ["you", "it", "period", "knowledge"] {
        assert_broken_elsewhere(
            "list notes: \"notes\"",
            &format!("list notes: \"notes\"\nlist {word}: \"x\""),
            &format!("`{word}` is a reserved word and cannot name a list"),
        );
    }
}

#[test]
fn a_statement_from_later_in_v06_says_so() {
    assert_broken_elsewhere(
        "act examine: cost 1",
        "act examine: cost 1\nbetween x: y",
        "`between` is reserved for a part of Inkjot v0.6 that is not built yet",
    );
}

/// `i`, `you`, `myself` and `yourself` are the pov, and the first person's
/// verbs are the third's: the IR says `me`, `knows`, `holds`, `is`.
#[test]
fn every_name_for_the_pov_is_me() {
    let src = BASE
        .replace(
            "[if me.knows.secret but not stair_clear]",
            "[if i.know.secret and you.knows.secret and not myself.hold.key and yourself.is(ann) and i.am(ann)]",
        );
    assert!(errors(&src).is_empty(), "{:?}", errors(&src));
    let ir = inkjot::build(&src).unwrap().to_string();
    let modifier = ir
        .lines()
        .find(|l| l.contains("\"if\""))
        .unwrap_or_default()
        .to_string();
    for word in [
        "\"i\"",
        "\"you\"",
        "\"myself\"",
        "\"yourself\"",
        "\"know\"",
        "\"hold\"",
        "\"am\"",
    ] {
        assert!(!ir.contains(word), "{word} reached the IR: {modifier}");
    }
}

#[test]
fn fix_is_an_authors_note() {
    let src = BASE.replace("[end]", "[end]\n[fix]\nA rough line.\n");
    assert!(errors(&src).is_empty(), "{:?}", errors(&src));
    let ir = inkjot::build(&src).unwrap().to_string();
    assert!(!ir.contains("A rough line."));
}

/// `~ then x ~ when c` on a Link: the `when` is the Link's, which reads as
/// the effect's. A notice, not an error: it means what it always meant.
#[test]
fn a_when_after_a_then_is_noticed() {
    let src = format!("{BASE}\n:: porch\n> [[Lock up->hall]] ~ then set stair_clear: no ~ when stair_clear\n> [[Leave->hall]] ~ when stair_clear ~ then set stair_clear: no\n");
    let notices: Vec<usize> = check(&src)
        .diags
        .into_iter()
        .filter(|d| d.severity == Severity::Notice && d.msg.contains("is the Link's condition"))
        .map(|d| d.line)
        .collect();
    assert_eq!(notices.len(), 1, "{notices:?}");
}
