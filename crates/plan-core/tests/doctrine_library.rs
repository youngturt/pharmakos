// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The doctrine files' reader (`pharmakos_plan_core::library::doctrine_file`;
//! S4's plan, section 8.4): every committed doctrine reads and is checked,
//! every way a file can fail is its own typed refusal, the size cap holds
//! the largest doctrine the check takes, and a seeded walk over changed texts
//! lets only the typed refusal escape (the decoder rule for outside input).

#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::disallowed_methods,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "a test: a panic is its failure report, its arithmetic is on small known numbers, \
              and its one read_dir listing is sorted before use (clippy.toml's own sanction)"
)]

use std::path::{Path, PathBuf};

use pharmakos_plan_core::library::{
    DoctrineRefusal, MAX_DOCTRINE_FILE_BYTES, Refusal, doctrine, doctrine_file, doctrine_text,
};
use pharmakos_proto::doctrine::{
    DoctrineError, MAX_LABEL_CHARS, MAX_NOTE_CHARS, MAX_STEWARD_CARDS, MAX_TITLE_CHARS,
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crates/plan-core sits two levels below the workspace root")
        .to_path_buf()
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("doctrine_library")
        .join(name);
    let _ignored = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

fn easy_text() -> String {
    std::fs::read_to_string(root().join("library/doctrines/easy.jsonc")).expect("Easy's doctrine")
}

#[test]
fn every_committed_doctrine_reads_and_is_checked() {
    let mut read = 0;
    for folder in ["library/doctrines", "scenarios/doctrines"] {
        let mut files: Vec<PathBuf> = std::fs::read_dir(root().join(folder))
            .expect("the folder")
            .map(|entry| entry.expect("an entry").path())
            .collect();
        files.sort();
        for path in files {
            let checked = doctrine_file(&path)
                .unwrap_or_else(|refused| panic!("{}: {refused:?}", path.display()))
                .checked;
            assert_eq!(
                Some(checked.id()),
                path.file_name()
                    .and_then(|name| name.to_str())
                    .and_then(|name| name.strip_suffix(".jsonc"))
            );
            read += 1;
        }
    }
    assert_eq!(
        read, 12,
        "the library's easy, first.watch, bastion, raider, network and sapper, and the arms \
         never_vouch, never_commission, never_prove, prove_early, prove_clear and prove_choice"
    );
    let by_id = doctrine(&root().join("library"), "easy").expect("Easy by its id");
    assert_eq!(by_id.checked.title(), "Easy");
    assert_eq!(
        by_id.canonical.get("id"),
        Some(&pharmakos_proto::json::Json::String(String::from("easy")))
    );
}

#[test]
fn every_way_a_file_fails_is_its_own_refusal() {
    let dir = scratch("refusals");
    let file = |name: &str, bytes: &[u8]| {
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("a scratch file");
        doctrine_file(&path)
    };
    let easy = easy_text();
    let file_refusal = |refused: Result<_, DoctrineRefusal>| match refused {
        Err(DoctrineRefusal::File(refusal)) => refusal,
        other => panic!("a file refusal, not {other:?}"),
    };
    assert_eq!(
        file_refusal(file("easy.json", easy.as_bytes())),
        Refusal::Unreadable,
        "a name that does not end in .jsonc"
    );
    assert_eq!(
        file_refusal(doctrine_file(&dir.join("missing.jsonc"))),
        Refusal::Unreadable
    );
    assert_eq!(
        file_refusal(file("easy.jsonc", &vec![b' '; MAX_DOCTRINE_FILE_BYTES + 1])),
        Refusal::TooLarge
    );
    assert_eq!(
        file_refusal(file("easy.jsonc", &[0xff, 0xfe, b'{', b'}'])),
        Refusal::NotADoctrine,
        "not UTF-8"
    );
    assert_eq!(
        file_refusal(file("easy.jsonc", b"{ \"id\": ")),
        Refusal::NotADoctrine,
        "not JSONC"
    );
    assert_eq!(
        file_refusal(file(
            "easy.jsonc",
            easy.replacen("\"title\"", "\"heading\": 1, \"title\"", 1)
                .as_bytes()
        )),
        Refusal::NotADoctrine,
        "a field this build does not name"
    );
    assert_eq!(
        file_refusal(file(
            "easy.jsonc",
            easy.replacen(
                "\"play\": {\"raise_spire\": {}}",
                "\"play\": {\"raise_spire\": {}}, \"pool\": {\"order\": \"BEST_WORTH_FOR_TIME\"}",
                1
            )
            .as_bytes()
        )),
        Refusal::NotADoctrine,
        "both a play and a pool"
    );
    assert_eq!(
        file_refusal(file("hard.jsonc", easy.as_bytes())),
        Refusal::DoctrineNamedOtherwise
    );
    assert_eq!(
        file(
            "easy.jsonc",
            easy.replacen("\"major\": 1", "\"major\": 2", 1).as_bytes()
        ),
        Err(DoctrineRefusal::Shape(DoctrineError::Version))
    );
    assert_eq!(
        DoctrineRefusal::Shape(DoctrineError::NoCard).reason(),
        Refusal::NotADoctrine
    );
    assert_eq!(
        doctrine(&root().join("library"), "../library/doctrines/easy").map(|_| ()),
        Err(DoctrineRefusal::File(Refusal::Unreadable)),
        "a name that is not a plain file name"
    );
}

/// The cap holds the largest doctrine the check takes, written at its
/// widest in its plain UTF-8 spelling, with 8 KiB to spare for its
/// comments: as many cards as the bound counts, a pool's own card among
/// them, each at its longest label of four-byte characters and its longest
/// reading (the treasury's), the one Sentry card and the one guns card a
/// doctrine may hold, each machine with `MAX_GRADE_ROTES` rotes of the
/// longest id, and the longest title and note likewise. Every shape the bound
/// allows is written: lone cards, pools of one card, and one pool of the
/// rest.
#[test]
fn the_file_cap_holds_the_largest_doctrine_the_check_takes() {
    let wide = |chars: usize| "\u{1f702}".repeat(chars);
    let label = wide(MAX_LABEL_CHARS);
    let when = "\"when\": {\"treasury\": {\"dollars\": {\"op\": \"LT\", \"value\": -2147483648}}}";
    // A machine's rotes at their widest: `MAX_GRADE_ROTES` rotes of the
    // longest id, five at each grade, none twice.
    let widest_rotes = || {
        let mut listed = Vec::new();
        for (grade, letters) in [
            ("UNKEYED", "abcde"),
            ("VOUCHED", "fghij"),
            ("COMMISSIONED", "klmno"),
        ] {
            for letter in letters.chars() {
                listed.push(format!(
                    "{{\"grade\": \"{grade}\", \"rote\": \"{}\"}}",
                    letter
                        .to_string()
                        .repeat(pharmakos_proto::library::MAX_ID_BYTES)
                ));
            }
        }
        assert_eq!(listed.len(), pharmakos_proto::doctrine::MAX_GRADE_ROTES);
        listed.join(", ")
    };
    let rotes = widest_rotes();
    // The one Sentry card and the one guns card a doctrine may hold, each at
    // its widest: every gun, each with its rotes at their widest.
    let sentry = format!(
        "{{\"label\": \"{label}\", {when}, \"play\": {{\"raise_sentry\": {{\"site\": \
         {{\"kind\": \"CORE\"}}, \"rotes\": [{rotes}]}}}}}}"
    );
    let guns = format!(
        "{{\"label\": \"{label}\", {when}, \"play\": {{\"arm_guns\": {{\"site\": \
         {{\"kind\": \"CORE\"}}, \"guns\": [{{\"machine\": \"autocannon\", \"rotes\": \
         [{rotes}]}}, {{\"machine\": \"mortar\", \"rotes\": [{rotes}]}}, {{\"machine\": \
         \"core\", \"rotes\": [{rotes}]}}]}}}}}}"
    );
    let lone = format!(
        "{{\"label\": \"{label}\", {when}, \"play\": {{\"stepping_stone\": {{\"choose\": \
         {{\"kind\": \"BEST_WORTH_FOR_TIME\"}}}}}}}}"
    );
    let member =
        format!("{{\"label\": \"{label}\", {when}, \"play\": {{\"stepping_stone\": {{}}}}}}");
    let pool = |members: usize| {
        format!(
            "{{\"label\": \"{label}\", {when}, \"pool\": {{\"order\": \"BEST_WORTH_FOR_TIME\", \
             \"cards\": [{}]}}}}",
            vec![member.clone(); members].join(", ")
        )
    };
    let with_engine = |rest: Vec<String>| {
        let mut cards = vec![sentry.clone(), guns.clone()];
        cards.extend(rest);
        cards
    };
    let half = MAX_STEWARD_CARDS.checked_div(2).expect("a half");
    let shapes = [
        (
            "lone cards",
            with_engine(vec![lone.clone(); MAX_STEWARD_CARDS - 2]),
        ),
        ("pools of one", with_engine(vec![pool(1); half - 1])),
        ("one pool", with_engine(vec![pool(MAX_STEWARD_CARDS - 3)])),
    ];
    for (shape, cards) in shapes {
        let listed = cards.len();
        let text = format!(
            "// A comment of a line.\n{{\n  \"schema_version\": {{\"major\": 1, \"minor\": 0}},\n  \
             \"id\": \"widest\",\n  \"title\": \"{}\",\n  \"note\": \"{}\",\n  \"cards\": [\n    {}\n  ]\n}}\n",
            wide(MAX_TITLE_CHARS),
            wide(MAX_NOTE_CHARS),
            cards.join(",\n    ")
        );
        let checked = doctrine_text("widest", &text)
            .unwrap_or_else(|refused| panic!("{shape}: the widest doctrine is taken: {refused:?}"))
            .checked;
        assert_eq!(checked.cards().len(), listed, "{shape}");
        println!("{shape}: the widest doctrine is {} bytes", text.len());
        assert!(
            text.len() + 8 * 1024 <= MAX_DOCTRINE_FILE_BYTES,
            "{shape}: {} bytes leave 8 KiB of the cap for comments",
            text.len()
        );
    }
}

/// The bound counts a pool's own card: one card past it, as an empty pool or
/// a pool's own card beside its full count, is refused at the bound.
#[test]
fn a_pools_own_card_counts_toward_the_bound() {
    let card = "{\"when\": {\"always\": {}}, \"play\": {\"raise_spire\": {}}}";
    let empty_pool = "{\"when\": {\"always\": {}}, \"pool\": {\"order\": \"BEST_WORTH_FOR_TIME\", \"cards\": []}}";
    let mut cards = vec![card.to_owned(); MAX_STEWARD_CARDS];
    cards.push(empty_pool.to_owned());
    let text = format!(
        "{{\"schema_version\": {{\"major\": 1}}, \"id\": \"over\", \"title\": \"Over\", \"cards\": [{}]}}",
        cards.join(", ")
    );
    assert_eq!(
        doctrine_text("over", &text).map(|_| ()),
        Err(DoctrineRefusal::Shape(DoctrineError::TooManyCards))
    );
}

/// A small seeded generator: the walk is the same on every run and every
/// system.
struct Seeded(u64);

impl Seeded {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % u64::try_from(bound.max(1)).expect("small"))
            .expect("small")
    }
}

#[test]
fn only_the_typed_refusal_escapes_the_text_reader() {
    const PIECES: [&str; 16] = [
        "{", "}", "[", "]", ",", ":", "\"", "\\", "//", "/*", "\n", "1", "-", "pool", "\"play\"",
        "\u{0}",
    ];
    let easy = easy_text();
    let mut rng = Seeded(0xd0c7_7e57);
    let mut taken = 0_u32;
    let mut reasons = std::collections::BTreeSet::new();
    for _ in 0..20_000 {
        let mut text = easy.clone();
        for _ in 0..=rng.below(3) {
            let mut at = rng.below(text.len());
            while !text.is_char_boundary(at) {
                at -= 1;
            }
            match rng.below(3) {
                0 => text.insert_str(at, PIECES[rng.below(PIECES.len())]),
                1 => {
                    let mut end = (at + rng.below(12)).min(text.len());
                    while !text.is_char_boundary(end) {
                        end -= 1;
                    }
                    text.replace_range(at..end, "");
                }
                _ => {
                    let mut end = (at + 1).min(text.len());
                    while !text.is_char_boundary(end) {
                        end += 1;
                    }
                    text.replace_range(at..end, PIECES[rng.below(PIECES.len())]);
                }
            }
        }
        match doctrine_text("easy", &text) {
            Ok(_) => taken += 1,
            Err(refused) => {
                reasons.insert(format!("{:?}", refused.reason()));
            }
        }
    }
    assert!(taken > 0, "some changes leave a doctrine");
    assert!(reasons.contains("NotADoctrine"), "{reasons:?}");
}
