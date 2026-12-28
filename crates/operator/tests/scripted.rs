// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The operator driven through a **scripted client**: a closure that answers
//! the gateway's methods from a small, hand-built world.
//!
//! The operator's only input is the wire (and the public rules text), which is
//! what makes a scripted client an honest fixture (decisions-log item 111,
//! section F, "Build 12"): it can put three lit beacons in front of the safe
//! playbook, permute every viewer-scoped handle, or move the host clock,
//! without a match or a host test seam. Every test that hosts a real match is
//! in `crates/gamectl/tests/operator.rs`, where the adapter is.
//!
//! The scripted world is the wire's since S1's targeting: a list of named
//! vents and seams (`get_map_summary.features`), and an `estimate_route` that
//! answers a `covering` waypoint with the site the world says the sim's
//! covering rule would choose, or refuses it when none would. The scripted
//! gateway does not apply a patch or run a verifier: it records every call,
//! method and params, into a transcript, and the tests compare transcripts --
//! which is a stronger claim than comparing the playbook alone, because every
//! estimate, every patch and every submission is in it.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "clippy.toml sets allow-expect-in-tests and allow-unwrap-in-tests, but that configuration only recognises #[test] functions and #[cfg(test)] modules -- not an integration test's helper functions. A panic is this file's failure report (clippy.toml's own wording)."
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use pharmakos_operator::doctrine::Steward;
use pharmakos_operator::easy::{
    ARC_CALLS, CARRIED_DRAFT_ID, CORE_DIG_MAX_DEPTH, EASY_ADVISOR_CALL_BUDGET, EASY_CALL_BUDGET,
    EASY_CANDIDATES, LAST_SEAL_CALLS, PAGES_MAX, RAID_FORCE_SIZE, RAID_TARGETS_MAX,
    SAFE_MAX_RAISED, STONE_CALLS, STONE_TARGETS_MAX, SURVEY_PROBE_CALLS, TAP_PROBE_LISTED_FLOOR,
    TAP_PROBE_VERIFIES,
};
use pharmakos_operator::easy::{
    CORE_LIST_CALLS, DRAFT_CALLS, EASY_STEWARD_ADVISOR_CALL_BUDGET, HOUSE_CALLS, KIN_CALLS,
    NETWORK_CALLS, SENTRY_CALLS,
};
use pharmakos_operator::{
    DoubtRound, Drafting, Easy, FailedStones, GunsRound, HouseRound, JoinRound, LastWord,
    NetworkRound, OverTraffic, PushUnread, SENTRY_OFFSET_COLUMNS, SentryRound, StonesUnread,
    StoodDown, StripRound, Submitted, SuretyRound, TapsUnread, Unarmed, Undrafted, Warning,
};
use pharmakos_proto::doctrine::{Gun, Line, SpireKind};
use pharmakos_proto::json::{Json, read, write};

// ---------------------------------------------------------------------------
// The scripted world
// ---------------------------------------------------------------------------

/// The ground's standing height.
const GROUND: i32 = 11;

/// One beacon in the scripted `list_beacons` answer.
#[derive(Clone)]
struct Beacon {
    id: String,
    at: [i32; 3],
    owner: u8,
    core: bool,
    powered: bool,
    /// The lower-case wire value `list_beacons` answers for an own beacon.
    priority: &'static str,
}

/// One entity in the scripted `get_view` answer.
#[derive(Clone)]
struct Entity {
    id: String,
    kind: &'static str,
    subtype: &'static str,
    owner: u8,
    at: [i32; 3],
}

/// One vent or seam in the scripted `get_map_summary.features`.
#[derive(Clone)]
struct Feature {
    /// `vent_<x>_<y>` or `seam_<x>_<y>`.
    id: String,
    /// The wire's lower-case kind.
    kind: &'static str,
    /// The wire's lower-case grade.
    grade: &'static str,
    anchor: [i32; 2],
    live: bool,
    covered: bool,
    /// Travel from the commander; `None` when unreachable.
    travel_ms: Option<i64>,
    /// The site a `covering` waypoint naming it answers; `None` when the
    /// gateway refuses it (`NOT_FOUND`, no site covers it).
    site: Option<[i32; 3]>,
    /// The stone a `toward` waypoint naming it answers; `None` when the
    /// gateway refuses it (`NOT_FOUND`, no stepping stone).
    stone: Option<[i32; 3]>,
}

impl Feature {
    fn new(kind: &'static str, grade: &'static str, anchor: [i32; 2]) -> Feature {
        let [x, y] = anchor;
        Feature {
            id: format!("{kind}_{x}_{y}"),
            kind,
            grade,
            anchor,
            live: true,
            covered: false,
            travel_ms: Some(10_000),
            site: Some([x - 4, y, GROUND]),
            stone: None,
        }
    }
}

/// How the scripted verifier answers a FULL verify.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verify {
    /// Every playbook qualifies.
    Qualifies,
    /// No playbook qualifies, and every report offers a machine-applicable fix.
    NeverButFixable,
    /// Every playbook qualifies FULL, and a QUICK verify answers no `report`.
    QuickUnreported,
    /// No playbook qualifies FULL, and no report offers a fix, so every repair
    /// takes out a goal.
    NeverUnfixed,
}

/// What goes wrong with the scripted QUICK verify (S3's `vcap`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum QuickFault {
    /// Nothing.
    None,
    /// The QUICK verify with this number (from 1) is refused.
    Refuse(u32),
    /// Every `E0503` is raised twice, so a part's report can meet the cap.
    Twice,
    /// One more `E0503` names a step no part holds.
    PastThePart,
    /// The report's `left_out` is a number, not a list (S3's `leftout`).
    LeftOutNotAList,
    /// A `left_out` entry's `code` is a number, not a string.
    LeftOutCodeNotText,
}

/// How every FULL `verify_plan` answers before the verifier's own rules
/// (M4's `draft1`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Full {
    /// As the verifier's rules say.
    Verified,
    /// Refused with this code.
    Refused(&'static str),
    /// With no report.
    Unreported,
}

/// How `submit_plan` answers one offer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Offer {
    /// Sealed.
    Accept,
    /// Sealed, its report carrying this arc warning with a map reference at
    /// this voxel (M3's `site`: the Ledger's last word).
    AcceptWarned(&'static str, [i32; 3]),
    /// Sealed, its report's `left_out` counting this arc warning unlisted.
    AcceptLeftOut(&'static str),
    /// Sealed, with no report in the answer.
    AcceptUnreported,
    /// Not sealed: the report does not qualify.
    NotQualify,
    /// Refused with this code, as a door after the verifier refuses.
    Refuse(&'static str),
}

/// The arc warning a FULL verify of a plan raising a Sentry carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ArcWarn {
    /// None.
    Clear,
    /// A `W0710` on the Sentry's step with no Fix.
    NoFix,
    /// A `W0710` on the Sentry's step whose Fix turns it this way.
    Fix(u32),
    /// A `W0710` on the Sentry's step whose Fix is not one operation writing
    /// a facing.
    Unreadable,
    /// A `W0715`, a cable run in the arc, on the Sentry's step with no Fix.
    Cable,
    /// A `W0710` with no Fix on route step 0, the core's dig, which raises
    /// no Sentry: another gun's warning, not the Sentry's.
    Elsewhere,
}

/// How the scripted map summary writes a feature's travel.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Travel {
    /// As the gateway writes it in a Lull.
    Written,
    /// Left out, `reachable` and `travel_ms` both, as outside a Lull.
    Withheld,
    /// `reachable: true` with no `travel_ms`.
    NoFigure,
    /// `reachable: false` beside a `travel_ms`.
    FigureUnreached,
}

/// Whether the scripted feed shows the last Push.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Push {
    /// Its digest counts the Push's `segment_ended`, as every Lull's after
    /// the first does.
    Shown,
    /// It counts nothing: a Lull resumed from a save made before the save
    /// carried the last Push (format version 3), whose feed shows none, or a
    /// first round, which had no Push.
    NotShown,
}

/// How the scripted paged reads page.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Paging {
    /// One page each, the last and complete.
    One,
    /// Every paged read paged to [`PAGES_MAX`].
    ToTheBound,
    /// One page each, but `get_view`'s is never complete (and names no page
    /// after it).
    ViewNeverComplete,
}

/// The scripted gateway.
#[derive(Clone)]
struct Script {
    seat: u8,
    round: u32,
    segment_ms: i64,
    remaining_ms: i64,
    notes: String,
    features: Vec<Feature>,
    beacons: Vec<Beacon>,
    entities: Vec<Entity>,
    treasury: i64,
    supply: i64,
    draw: i64,
    /// Travel from anywhere to a beacon, by id, overriding the distance rule.
    to_beacon_ms: BTreeMap<String, i64>,
    /// The `(beacon, vent)` pairs `resolve_refs` reads an `on` for.
    on_reads: BTreeSet<(String, String)>,
    /// The beacons on the Build mandate; a tap at any other answers `E0503`.
    build_beacons: BTreeSet<String>,
    /// What goes wrong with a QUICK verify, if anything (S3's `vcap`).
    quick_fault: QuickFault,
    /// How many diagnostics of one code the scripted verifier lists, as
    /// `pharmakos_verifier::MAX_PER_CODE` does for the real one: the operator
    /// holds no copy of it, so a script may set any.
    cap: usize,
    /// How many QUICK verifies were answered.
    quick_verifies: std::cell::Cell<u32>,
    /// How the paged reads page.
    paging: Paging,
    verify: Verify,
    accept_submit: bool,
    /// Refuse every call with this code.
    refuse_everything: Option<&'static str>,
    /// Answer `Leg.to` as the bare voxel `main` wrote before T17.
    bare_legs: bool,
    /// Answer one feature row with no grade.
    malformed_feature: bool,
    /// How the first feature row carries its travel: as the gateway writes
    /// it in a Lull, withheld (no `reachable`, no `travel_ms`, as outside a
    /// Lull), or `reachable: true` with no `travel_ms`.
    travel: Travel,
    /// The seat's own step lines in the last Push's feed, `(kind, text)`, in
    /// order; the digest counts their `step_failed`s.
    feed_steps: Vec<(&'static str, String)>,
    /// Whether the feed shows the last Push: its digest counts the Push's
    /// `segment_ended`.
    push: Push,
    /// Failures of the seat's own steps the digest counts beyond
    /// `feed_steps`' lines, which no page serves: lines past what a round
    /// reads.
    unserved_failures: i64,
    /// The seat's own drafts, by id: the round each is stamped with, its
    /// text.
    drafts: BTreeMap<String, (u32, String)>,
    /// Refuse `get_draft` with this code.
    refuse_draft: Option<&'static str>,
    /// Where the seat's nearest Defend beacon stands, if one does: what an
    /// `estimate_route` to `nearest {filter: {mandate: DEFEND}}` reaches.
    defend_post: Option<[i32; 3]>,
    /// The sighting age `list_beacons` answers for another seat's beacon, by
    /// id; 0, in live vision, for one not named here.
    sighting_ages: BTreeMap<String, i64>,
    /// Another seat's beacons answered with no sighting age, by id.
    ageless: BTreeSet<String>,
    /// The told age `list_beacons` answers for another seat's beacon, by id;
    /// left out for one not named here, as the gateway leaves it where the
    /// look was told as it was seen (M7's `sense2-wire`).
    told_ages: BTreeMap<String, i64>,
    /// Another seat's beacons told by an unconfirmed look, by id.
    unconfirmed: BTreeSet<String>,
    /// The told age and the word the briefing gives every gun of
    /// `known_guns`, each left out where it says nothing new.
    guns_told: (Option<i64>, bool),
    /// The briefing's `units_out`: each row's home Stake, kind, count and
    /// time out; left out while empty, as the gateway leaves it.
    units_out: Vec<(&'static str, &'static str, i64, i64)>,
    /// Where the seat's nearest Attack beacon stands, if one does.
    attack_post: Option<[i32; 3]>,
    /// Where the seat's nearest Survey beacon stands, if one does.
    survey_post: Option<[i32; 3]>,
    /// Beacons a route ending on them does not reach, by id.
    unreachable: BTreeSet<String>,
    /// A `covering` or `toward` waypoint naming a feature refused with this
    /// code instead of answered, by feature name.
    refuse_feature: BTreeMap<String, &'static str>,
    /// An own beacon's sphere radius by id, where it is not the rules
    /// table's base (24 voxels): a finished Spire grows it.
    radii: BTreeMap<String, i64>,
    /// The briefing's `licences_held`, as the wire spells each; left out of
    /// the answer while empty, as the gateway leaves it.
    licences: Vec<&'static str>,
    /// The briefing's `own_fire`, `(fire_opened, blast_hits)`; left out when
    /// `None`, as the gateway leaves it before the second round (M5's
    /// `study3`).
    own_fire: Option<(i64, i64)>,
    /// The briefing's `known_guns`: each gun's owner, machine and place; left
    /// out while empty, as the gateway leaves it (M6's `tamp3`).
    known_guns: Vec<(u8, &'static str, [i32; 3])>,
    /// The own beacons `list_beacons` tells in doubt, by id (M6's `tamp3`).
    in_doubt: BTreeSet<String>,
    /// The briefing's `study`: each line's wire name, its steps held, its
    /// steps and the Stakes its benches stand at (M5's `study2`).
    study: Vec<(&'static str, i64, i64, Vec<&'static str>)>,
    /// The House lines `list_beacons` tells on an own beacon's Build list,
    /// by its id (M5's `study3`).
    house_lines: BTreeMap<String, Vec<&'static str>>,
    /// The line `get_view` tells on an entity, by its id: a Proving House's.
    lines: BTreeMap<String, &'static str>,
    /// The ground's top voxel under every column, for `compose_build_target`
    /// (S4's slice 1): `None` refuses the method, as a gateway before it
    /// would, with `FORBIDDEN_SCOPE`.
    sentry_ground: Option<i32>,
    /// The heading `get_view` gives an entity, by id, in the sim's units (a
    /// Sentry's facing; S4's slice 1): none for an id not here.
    headings: BTreeMap<String, u32>,
    /// The core's Build list `get_beacon` answers (S4's slice 1: a destroyed
    /// Sentry's target stays on it).
    core_targets: Vec<Json>,
    /// The core's holdfast as `get_view` tells its seat (S4's slice 2): its
    /// grade's wire name and its entry, if told. `None` shows no beacon
    /// entity, as the stub's view did before.
    core_hold: Option<(&'static str, Option<bool>)>,
    /// Another own beacon's holdfast as `get_view` tells it, by id, in the
    /// same shape as `core_hold` (S4's slice 3).
    stake_holds: BTreeMap<String, (&'static str, Option<bool>)>,
    /// A `pressed` grade `get_view` tells beside an own beacon's grade, by id.
    pressed: BTreeMap<String, &'static str>,
    /// The own beacons `get_view` tells as guarantors (M4, surety).
    underwritten: BTreeSet<String>,
    /// A ward's guarantors as `get_view` tells them, by the ward's id.
    guarantors: BTreeMap<String, Vec<String>>,
    /// How each `submit_plan` is answered, in order; the list spent, by
    /// `accept_submit`.
    offers: std::collections::VecDeque<Offer>,
    /// Refuse `get_beacon` with this code.
    refuse_beacon: Option<&'static str>,
    /// `get_vocabulary`'s rotes, each a name and its install row's text;
    /// `None` refuses the method with `FORBIDDEN_SCOPE`.
    rotes: Option<Vec<(&'static str, String)>>,
    /// The rotes whose `spares` is empty, so they may fire on the seat's own
    /// units at every grade; every other spares them at every grade.
    firing_rotes: Vec<&'static str>,
    /// The rotes `get_vocabulary` lists locked, each with a reason and no
    /// row, as the gateway lists a rote that names an alg the seat does not
    /// hold (M5's `study2`).
    locked_rotes: Vec<&'static str>,
    /// The reach `get_view` tells on a gun, by the entity's or the beacon's
    /// id (M3's `site`); none on an id not here.
    reaches: BTreeMap<String, u32>,
    /// FULL verifies of a plan whose composing patch writes the Sentry's
    /// step do not qualify, with this error, which no machine fix answers.
    sentry_fails: Option<&'static str>,
    /// `patch_plan` refuses a patch whose text holds this.
    refuse_patch: Option<&'static str>,
    /// The arc warning each FULL verify of a qualifying plan that raises a
    /// Sentry carries, in order, one entry a verify (decisions-log item 241);
    /// the list spent, no warning.
    arc_warns: std::cell::RefCell<std::collections::VecDeque<ArcWarn>>,
    /// The texts a patch writing the round's last steps (`arm_guns`, the
    /// network's visits) answered: an offer at the draft's door is a FULL
    /// `verify_plan` of one (M4's `draft1`).
    offer_texts: std::cell::RefCell<BTreeSet<String>>,
    /// How every FULL `verify_plan` answers, before the verifier's rules.
    full: Full,
    /// Refuse the first call of this method with this code, and no later
    /// one (taken when it refuses): a refusal only the advice, which calls
    /// first, meets.
    refuse_first: Option<(&'static str, &'static str)>,
    /// How each such FULL verify answers, in turn, as `offers` answers a
    /// seal; when empty, as any other verify.
    draft_offers: std::cell::RefCell<std::collections::VecDeque<Offer>>,
    transcript: Vec<String>,
}

impl Script {
    /// A seat with its core `b_00` in the middle of a 64 x 64 map, its
    /// commander beside it, and nothing else.
    fn new(seat: u8) -> Script {
        Script {
            seat,
            round: 1,
            segment_ms: 180_000,
            remaining_ms: 180_000,
            notes: String::new(),
            features: Vec::new(),
            beacons: vec![Beacon {
                id: String::from("b_00"),
                at: [32, 32, GROUND],
                owner: seat,
                core: true,
                powered: true,
                priority: "normal",
            }],
            entities: vec![Entity {
                id: String::from("u_1"),
                kind: "unit",
                subtype: "commander",
                owner: seat,
                at: [32, 30, GROUND],
            }],
            treasury: 200,
            supply: 10,
            draw: 4,
            to_beacon_ms: BTreeMap::new(),
            on_reads: BTreeSet::new(),
            build_beacons: BTreeSet::from([String::from("b_00")]),
            quick_fault: QuickFault::None,
            cap: 4,
            quick_verifies: std::cell::Cell::new(0),
            paging: Paging::One,
            verify: Verify::Qualifies,
            accept_submit: true,
            refuse_everything: None,
            bare_legs: false,
            malformed_feature: false,
            travel: Travel::Written,
            feed_steps: Vec::new(),
            push: Push::Shown,
            unserved_failures: 0,
            drafts: BTreeMap::new(),
            refuse_draft: None,
            defend_post: None,
            sighting_ages: BTreeMap::new(),
            ageless: BTreeSet::new(),
            told_ages: BTreeMap::new(),
            unconfirmed: BTreeSet::new(),
            guns_told: (None, false),
            units_out: Vec::new(),
            attack_post: None,
            survey_post: None,
            unreachable: BTreeSet::new(),
            refuse_feature: BTreeMap::new(),
            radii: BTreeMap::new(),
            licences: Vec::new(),
            own_fire: None,
            known_guns: Vec::new(),
            in_doubt: BTreeSet::new(),
            study: Vec::new(),
            house_lines: BTreeMap::new(),
            lines: BTreeMap::new(),
            sentry_ground: None,
            headings: BTreeMap::new(),
            core_targets: Vec::new(),
            core_hold: None,
            stake_holds: BTreeMap::new(),
            pressed: BTreeMap::new(),
            underwritten: BTreeSet::new(),
            guarantors: BTreeMap::new(),
            offers: std::collections::VecDeque::new(),
            refuse_beacon: None,
            rotes: None,
            firing_rotes: Vec::new(),
            locked_rotes: Vec::new(),
            reaches: BTreeMap::new(),
            sentry_fails: None,
            refuse_patch: None,
            offer_texts: std::cell::RefCell::new(BTreeSet::new()),
            full: Full::Verified,
            refuse_first: None,
            draft_offers: std::cell::RefCell::new(std::collections::VecDeque::new()),
            arc_warns: std::cell::RefCell::new(std::collections::VecDeque::new()),
            transcript: Vec::new(),
        }
    }

    /// A seat with its starting seam covered by the core, a lean vent and a
    /// standard seam it does not cover yet, and an enemy scout and a
    /// Generator in sight, with viewer-scoped handles.
    fn busy(seat: u8) -> Script {
        let mut script = Script::new(seat);
        let mut start = Feature::new("seam", "standard", [36, 34]);
        start.covered = true;
        start.travel_ms = Some(3_000);
        script.features.push(start);
        let mut vent = Feature::new("vent", "lean", [56, 32]);
        vent.travel_ms = Some(14_000);
        vent.site = Some([46, 32, GROUND]);
        script.features.push(vent);
        let mut far_seam = Feature::new("seam", "standard", [20, 60]);
        far_seam.travel_ms = Some(20_000);
        far_seam.site = Some([24, 52, GROUND]);
        script.features.push(far_seam);
        script.entities.push(Entity {
            id: String::from("u_2"),
            kind: "unit",
            subtype: "build_drone",
            owner: seat,
            at: [33, 33, GROUND],
        });
        script.entities.push(Entity {
            id: String::from("u_3"),
            kind: "unit",
            subtype: "scout",
            owner: seat ^ 1,
            at: [26, 26, GROUND],
        });
        script.entities.push(Entity {
            id: String::from("s_1"),
            kind: "structure",
            subtype: "generator",
            owner: seat ^ 1,
            at: [60, 60, GROUND],
        });
        script
    }

    fn status(&self) -> Json {
        read(&format!(
            r#"{{"phase":"lull","phase_remaining_ms":{},"segment_length_ms":{},"round":{}}}"#,
            self.remaining_ms, self.segment_ms, self.round
        ))
        .unwrap()
    }

    fn ok(&self, mut result: Json) -> Json {
        if let Json::Object(entries) = &mut result {
            entries.push((String::from("_status"), self.status()));
        }
        Json::Object(vec![
            (String::from("jsonrpc"), Json::String(String::from("2.0"))),
            (String::from("id"), Json::Number(String::from("1"))),
            (String::from("result"), result),
        ])
    }

    fn refuse(code: &str) -> Json {
        read(&format!(
            r#"{{"jsonrpc":"2.0","id":1,"error":{{"code":-32000,"message":"scripted","data":{{"code":"{code}"}}}}}}"#
        ))
        .unwrap()
    }

    /// Where a `gp.v1.Location` waypoint is in the scripted world, or the
    /// refusal a `covering` one that no site covers gets.
    fn place(&self, location: &Json) -> Result<[i32; 3], &'static str> {
        if let Some(voxel) = location.get("voxel") {
            return Ok(voxel_of(voxel));
        }
        if let Some(code) = ["covering", "toward"]
            .iter()
            .filter_map(|arm| location.get(arm))
            .filter_map(|arm| {
                arm.get("feature_id")
                    .or_else(|| arm.get("feature")?.get("feature_id"))
            })
            .filter_map(text)
            .find_map(|name| self.refuse_feature.get(name))
        {
            return Err(code);
        }
        if let Some(name) = location
            .get("covering")
            .and_then(|covering| covering.get("feature_id"))
            .and_then(text)
        {
            return self
                .features
                .iter()
                .find(|feature| feature.id == name)
                .and_then(|feature| feature.site)
                .ok_or("NOT_FOUND");
        }
        if let Some(name) = location
            .get("toward")
            .and_then(|toward| toward.get("feature"))
            .and_then(|feature| feature.get("feature_id"))
            .and_then(text)
        {
            return self
                .features
                .iter()
                .find(|feature| feature.id == name)
                .and_then(|feature| feature.stone)
                .ok_or("NOT_FOUND");
        }
        if let Some(nearest) = location
            .get("beacon_anchor")
            .and_then(|anchor| anchor.get("nearest"))
        {
            let mandate = nearest
                .get("filter")
                .and_then(|filter| filter.get("mandate"))
                .and_then(text);
            let post = match mandate {
                Some("ATTACK") => self.attack_post,
                Some("SURVEY") => self.survey_post,
                _ => self.defend_post,
            };
            return post.ok_or("NOT_FOUND");
        }
        let id = location
            .get("beacon_anchor")
            .and_then(|anchor| anchor.get("beacon_id"))
            .and_then(text)
            .ok_or("INVALID_ARGUMENT")?;
        // An anchor names only the seat's own beacons here. The real gateway
        // answers another seat's `e_NN` too since M6's `tamp0` (decisions-log
        // item 339 (1)); Easy names none, so one here is `NOT_FOUND`.
        self.beacons
            .iter()
            .find(|beacon| beacon.id == id && beacon.owner == self.seat)
            .map(|beacon| beacon.at)
            .ok_or("NOT_FOUND")
    }

    /// The beacon a waypoint walks to, by id: a `beacon_anchor`'s own, or the
    /// beacon standing at a `voxel` waypoint's place, for the travel and
    /// reach overrides keyed by beacon.
    fn beacon_at(&self, waypoint: &Json) -> Option<String> {
        if let Some(id) = waypoint
            .get("beacon_anchor")
            .and_then(|a| a.get("beacon_id"))
            .and_then(text)
        {
            return Some(id.to_owned());
        }
        let at = voxel_of(waypoint.get("voxel")?);
        self.beacons
            .iter()
            .find(|beacon| beacon.at == at)
            .map(|beacon| beacon.id.clone())
    }

    /// The whole call closure.
    fn answer(&mut self, method: &str, params: &Json) -> Json {
        self.transcript
            .push(format!("{method} {}", compact(params)));
        if let Some(code) = self.refuse_everything {
            return Script::refuse(code);
        }
        if self.refuse_first.is_some_and(|(name, _)| name == method)
            && let Some((_, code)) = self.refuse_first.take()
        {
            return Script::refuse(code);
        }
        let cursor = params.get("cursor").and_then(text).unwrap_or("").to_owned();
        match method {
            "get_status" | "set_ready" => {
                let status = self.status();
                self.ok(obj(vec![("status", status)]))
            }
            "get_briefing" => self.briefing(),
            "list_beacons" => self.list_beacons(&cursor),
            "get_economy_forecast" => self.ok(obj(vec![
                ("treasury_now", num(self.treasury)),
                ("supply_kw_now", num(self.supply)),
                ("draw_kw_now", num(self.draw)),
                ("headroom_kw_now", num(self.supply - self.draw)),
            ])),
            "get_map_summary" => self.map_summary(),
            "get_view" => self.get_view(&cursor),
            "get_segment_feed" => self.segment_feed(&cursor),
            "list_templates" => self.list_templates(&cursor),
            "estimate_route" => self.estimate_route(params),
            "instantiate_template" => self.instantiate(params),
            "resolve_refs" => self.resolve_refs(params),
            "patch_plan" => self.patch_plan(params),
            "verify_plan" => self.verify_plan(params),
            "compose_build_target" => self.compose_build_target(params),
            "get_beacon" => self.get_beacon(params),
            "get_vocabulary" => self.get_vocabulary(),
            "save_draft" => {
                let id = params
                    .get("draft_id")
                    .and_then(text)
                    .unwrap_or("")
                    .to_owned();
                let body = params
                    .get("playbook_jsonc")
                    .and_then(text)
                    .unwrap_or("")
                    .to_owned();
                self.drafts.insert(id.clone(), (self.round, body));
                self.ok(obj(vec![("draft_id", Json::String(id))]))
            }
            "get_draft" => {
                if let Some(code) = self.refuse_draft {
                    return Script::refuse(code);
                }
                let id = params.get("draft_id").and_then(text).unwrap_or("");
                match self.drafts.get(id) {
                    Some((round, body)) => self.ok(obj(vec![
                        ("playbook_jsonc", Json::String(body.clone())),
                        ("label", Json::String(String::from("carried from round 1"))),
                        ("round", num(i64::from(*round))),
                    ])),
                    None => Script::refuse("NOT_FOUND"),
                }
            }
            "submit_plan" => self.submit_plan(),
            _ => Script::refuse("FORBIDDEN_SCOPE"),
        }
    }

    /// The page after `cursor`, or the empty cursor after the last.
    fn next_page(&self, cursor: &str) -> String {
        if self.paging != Paging::ToTheBound {
            return String::new();
        }
        let at = cursor.parse::<u32>().unwrap_or(0).saturating_add(1);
        if at < PAGES_MAX {
            at.to_string()
        } else {
            String::new()
        }
    }

    /// The last Push's feed: the seat's own step lines, and the digests
    /// counting them.
    fn segment_feed(&self, cursor: &str) -> Json {
        // Paged to the bound, the lines are never reached: every page but
        // the digest's count is empty.
        let steps: &[(&'static str, String)] = if self.paging == Paging::ToTheBound {
            &[]
        } else {
            &self.feed_steps
        };
        let mut events: Vec<Json> = Vec::new();
        events.extend(steps.iter().map(|(kind, line)| {
            obj(vec![
                ("at_ms", num(2_000)),
                ("kind", Json::String((*kind).to_owned())),
                ("text", Json::String(line.clone())),
            ])
        }));
        let mut counts: Vec<Json> = Vec::new();
        if self.push == Push::Shown {
            counts.push(obj(vec![
                ("kind", Json::String(String::from("segment_ended"))),
                ("count", num(1)),
            ]));
        }
        let failed = i64::try_from(
            self.feed_steps
                .iter()
                .filter(|(kind, _)| *kind == "step_failed")
                .count(),
        )
        .unwrap()
            + self.unserved_failures;
        if failed > 0 {
            counts.push(obj(vec![
                ("kind", Json::String(String::from("step_failed"))),
                ("count", num(failed)),
            ]));
        }
        self.ok(obj(vec![
            ("events", Json::Array(events)),
            (
                "digests",
                Json::Array(vec![obj(vec![
                    ("from_ms", num(0)),
                    ("to_ms", num(60_000)),
                    ("text", Json::String(String::from("scripted"))),
                    ("counts", Json::Array(counts)),
                ])]),
            ),
            ("next_cursor", Json::String(self.next_page(cursor))),
        ]))
    }

    /// `get_briefing`: the notes, the segment, and what the script tells
    /// beside them.
    fn briefing(&self) -> Json {
        let mut briefing = vec![
            ("notes", Json::String(self.notes.clone())),
            ("segment_length_ms", num(self.segment_ms)),
            ("prose", Json::String(String::from("scripted"))),
        ];
        if let Some((fire_opened, blast_hits)) = self.own_fire {
            briefing.push((
                "own_fire",
                obj(vec![
                    ("fire_opened", num(fire_opened)),
                    ("blast_hits", num(blast_hits)),
                ]),
            ));
        }
        if !self.known_guns.is_empty() {
            let guns = self
                .known_guns
                .iter()
                .map(|(owner, machine, at)| {
                    let mut gun = vec![
                        ("owner", Json::String(format!("seat.{owner}"))),
                        ("machine", Json::String((*machine).to_owned())),
                        ("at", voxel_json(*at)),
                        ("sighting_age_ms", num(1_000)),
                    ];
                    let (told, unconfirmed) = self.guns_told;
                    if let Some(told) = told {
                        gun.push(("told_age_ms", num(told)));
                    }
                    if unconfirmed {
                        gun.push(("unconfirmed", Json::Bool(true)));
                    }
                    obj(gun)
                })
                .collect();
            briefing.push(("known_guns", Json::Array(guns)));
        }
        if !self.units_out.is_empty() {
            let rows = self
                .units_out
                .iter()
                .map(|(home, kind, count, longest_ms)| {
                    obj(vec![
                        ("beacon_id", Json::String((*home).to_owned())),
                        ("subtype", Json::String((*kind).to_owned())),
                        ("count", num(*count)),
                        ("longest_out_ms", num(*longest_ms)),
                    ])
                })
                .collect();
            briefing.push(("units_out", Json::Array(rows)));
        }
        if !self.study.is_empty() {
            let rows = self
                .study
                .iter()
                .map(|(line, held, steps, benches)| {
                    obj(vec![
                        ("line", Json::String((*line).to_owned())),
                        ("steps_held", num(*held)),
                        ("steps", num(*steps)),
                        (
                            "benches",
                            Json::Array(
                                benches
                                    .iter()
                                    .map(|at| {
                                        obj(vec![("beacon_id", Json::String((*at).to_owned()))])
                                    })
                                    .collect(),
                            ),
                        ),
                    ])
                })
                .collect();
            briefing.push(("study", Json::Array(rows)));
        }
        if !self.licences.is_empty() {
            briefing.push((
                "licences_held",
                Json::Array(
                    self.licences
                        .iter()
                        .map(|held| Json::String((*held).to_owned()))
                        .collect(),
                ),
            ));
        }
        self.ok(obj(briefing))
    }

    fn list_beacons(&self, cursor: &str) -> Json {
        let rows: Vec<Json> = if cursor.is_empty() {
            self.beacons
                .iter()
                .map(|beacon| {
                    let mut row = vec![
                        ("beacon_id", Json::String(beacon.id.clone())),
                        ("at", voxel_json(beacon.at)),
                        ("owner", Json::String(format!("seat.{}", beacon.owner))),
                    ];
                    if beacon.owner == self.seat {
                        row.push(("core", Json::Bool(beacon.core)));
                        row.push(("priority", Json::String(beacon.priority.to_owned())));
                        row.push(("powered", Json::Bool(beacon.powered)));
                        let radius = self.radii.get(&beacon.id).copied().unwrap_or(24);
                        row.push(("sphere_radius_voxels", num(radius)));
                        // Left out on a beacon on no writ, as proto3 leaves
                        // out a default (M5's `study3`).
                        if self.build_beacons.contains(&beacon.id) {
                            row.push(("mandate", Json::String(String::from("build"))));
                        }
                        if self.in_doubt.contains(&beacon.id) {
                            row.push(("in_doubt", Json::Bool(true)));
                        }
                        if let Some(lines) = self.house_lines.get(&beacon.id) {
                            row.push((
                                "house_lines",
                                Json::Array(
                                    lines
                                        .iter()
                                        .map(|line| Json::String((*line).to_owned()))
                                        .collect(),
                                ),
                            ));
                        }
                    } else if !self.ageless.contains(&beacon.id) {
                        let age = self.sighting_ages.get(&beacon.id).copied().unwrap_or(0);
                        row.push(("sighting_age_ms", num(age)));
                        if let Some(told) = self.told_ages.get(&beacon.id) {
                            row.push(("told_age_ms", num(*told)));
                        }
                        if self.unconfirmed.contains(&beacon.id) {
                            row.push(("unconfirmed", Json::Bool(true)));
                        }
                    }
                    obj(row)
                })
                .collect()
        } else {
            Vec::new()
        };
        self.ok(obj(vec![
            ("beacons", Json::Array(rows)),
            ("next_cursor", Json::String(self.next_page(cursor))),
        ]))
    }

    fn map_summary(&self) -> Json {
        let rows: Vec<Json> = self
            .features
            .iter()
            .enumerate()
            .map(|(index, feature)| {
                let mut row = vec![
                    ("feature_id", Json::String(feature.id.clone())),
                    ("kind", Json::String(feature.kind.to_owned())),
                ];
                if !(self.malformed_feature && index == 0) {
                    row.push(("grade", Json::String(feature.grade.to_owned())));
                }
                row.push(("x", num(i64::from(feature.anchor[0]))));
                row.push(("y", num(i64::from(feature.anchor[1]))));
                row.push(("live", Json::Bool(feature.live)));
                row.push(("covered", Json::Bool(feature.covered)));
                match (index, self.travel) {
                    (0, Travel::Withheld) => {}
                    (0, Travel::NoFigure) => row.push(("reachable", Json::Bool(true))),
                    (0, Travel::FigureUnreached) => {
                        row.push(("travel_ms", num(1_000)));
                        row.push(("reachable", Json::Bool(false)));
                    }
                    _ => {
                        // `travel_ms` only beside `reachable: true`, as the
                        // gateway writes it.
                        if let Some(travel) = feature.travel_ms {
                            row.push(("travel_ms", num(travel)));
                        }
                        row.push(("reachable", Json::Bool(feature.travel_ms.is_some())));
                    }
                }
                obj(row)
            })
            .collect();
        self.ok(obj(vec![
            ("size", voxel_json([64, 64, 32])),
            (
                "match_seed",
                Json::String(String::from("0x0000000000005eed")),
            ),
            ("features", Json::Array(rows)),
        ]))
    }

    /// `get_beacon`: the core's Build list, and the Build mandate on a
    /// beacon the script puts on it; or its refusal.
    fn get_beacon(&self, params: &Json) -> Json {
        if let Some(code) = self.refuse_beacon {
            return Script::refuse(code);
        }
        let id = params.get("beacon_id").and_then(text).unwrap_or("");
        let mut detail = vec![("build_targets", Json::Array(self.core_targets.clone()))];
        // Left out on a beacon with no mandate, as the gateway leaves
        // a proto3 default out.
        if self.build_beacons.contains(id) {
            detail.push(("mandate", Json::String(String::from("build"))));
        }
        self.ok(obj(detail))
    }

    /// `submit_plan`: the next scripted offer's answer, or `accept_submit`'s
    /// once they are spent.
    fn submit_plan(&mut self) -> Json {
        let mut report = Vec::new();
        let accepted = match self.offers.pop_front() {
            Some(Offer::Refuse(code)) => return Script::refuse(code),
            Some(Offer::Accept) => true,
            Some(Offer::AcceptWarned(code, at)) => {
                report.push((
                    "diagnostics",
                    Json::Array(vec![obj(vec![
                        ("code", Json::String(code.to_owned())),
                        ("severity", Json::String(String::from("warning"))),
                        ("map_refs", Json::Array(vec![voxel_json(at)])),
                    ])]),
                ));
                true
            }
            Some(Offer::AcceptLeftOut(code)) => {
                report.push((
                    "left_out",
                    Json::Array(vec![obj(vec![
                        ("code", Json::String(code.to_owned())),
                        ("count", num(1)),
                        ("max", num(1)),
                        ("severity", Json::String(String::from("warning"))),
                    ])]),
                ));
                true
            }
            Some(Offer::AcceptUnreported) => {
                return self.ok(obj(vec![("accepted", Json::Bool(true))]));
            }
            Some(Offer::NotQualify) => false,
            None => {
                let accepted = self.accept_submit;
                self.accept_submit = true;
                accepted
            }
        };
        report.push(("qualifies", Json::Bool(accepted)));
        self.ok(obj(vec![
            ("report", obj(report)),
            ("accepted", Json::Bool(accepted)),
        ]))
    }

    /// A FULL `verify_plan` the script answers before the verifier's own
    /// rules: every one refused or unreported ([`Script::full`]), or an offer at the
    /// draft's door ([`Script::draft_offers`]).
    fn full_verify_scripted(&self, params: &Json) -> Option<Json> {
        if params.get("depth").and_then(text) == Some("full") {
            match self.full {
                Full::Verified => {}
                Full::Refused(code) => return Some(Script::refuse(code)),
                Full::Unreported => return Some(self.ok(obj(vec![]))),
            }
        }
        if params.get("depth").and_then(text) == Some("full")
            && params
                .get("playbook_jsonc")
                .and_then(text)
                .is_some_and(|offered| self.offer_texts.borrow().contains(offered))
            && let Some(offer) = self.draft_offers.borrow_mut().pop_front()
        {
            return Some(self.offered_by_verify(offer));
        }
        None
    }

    /// An offer at the draft's door, answered as `submit_plan` answers the
    /// same offer at a seal's, less `accepted`.
    fn offered_by_verify(&self, offer: Offer) -> Json {
        let mut report = Vec::new();
        let qualifies = match offer {
            Offer::Accept => true,
            Offer::AcceptWarned(code, at) => {
                report.push((
                    "diagnostics",
                    Json::Array(vec![obj(vec![
                        ("code", Json::String(code.to_owned())),
                        ("severity", Json::String(String::from("warning"))),
                        ("map_refs", Json::Array(vec![voxel_json(at)])),
                    ])]),
                ));
                true
            }
            Offer::NotQualify => false,
            Offer::Refuse(code) => return Script::refuse(code),
            other => panic!("{other:?} is not scripted at the draft's door"),
        };
        report.push(("qualifies", Json::Bool(qualifies)));
        self.ok(obj(vec![("report", obj(report))]))
    }

    /// `get_vocabulary`'s rotes, or its refusal when the script holds none.
    fn get_vocabulary(&self) -> Json {
        let Some(rotes) = &self.rotes else {
            return Script::refuse("FORBIDDEN_SCOPE");
        };
        self.ok(obj(vec![(
            "rotes",
            Json::Array(
                rotes
                    .iter()
                    .map(|(name, row)| {
                        // Every rote spares the seat's own units at every
                        // grade but those the script says may fire on them.
                        let spares = if self.firing_rotes.contains(name) {
                            Vec::new()
                        } else {
                            ["unkeyed", "vouched", "commissioned"]
                                .iter()
                                .map(|grade| Json::String((*grade).to_owned()))
                                .collect()
                        };
                        obj(vec![
                            ("name", Json::String((*name).to_owned())),
                            ("skeleton_json", Json::String(row.clone())),
                            ("spares", Json::Array(spares)),
                        ])
                    })
                    .chain(self.locked_rotes.iter().map(|name| {
                        obj(vec![
                            ("name", Json::String((*name).to_owned())),
                            ("skeleton_json", Json::String(String::new())),
                            (
                                "locked",
                                Json::String(String::from("needs the alg Clear line")),
                            ),
                        ])
                    }))
                    .collect(),
            ),
        )]))
    }

    fn get_view(&self, cursor: &str) -> Json {
        let next = self.next_page(cursor);
        let last = next.is_empty() && self.paging != Paging::ViewNeverComplete;
        let entities: Vec<Json> = if last {
            let held: Vec<Json> = self
                .beacons
                .iter()
                .filter_map(|beacon| {
                    let hold = if beacon.core {
                        self.core_hold
                    } else {
                        self.stake_holds.get(&beacon.id).copied()
                    };
                    Some((beacon, hold?))
                })
                .map(|(beacon, (grade, entered))| {
                    let mut row = vec![
                        ("id", Json::String(beacon.id.clone())),
                        ("kind", Json::String(String::from("beacon"))),
                        ("subtype", Json::String(String::new())),
                        ("owner", Json::String(format!("seat.{}", beacon.owner))),
                        ("at", voxel_json(beacon.at)),
                        ("grade", Json::String(grade.to_owned())),
                    ];
                    if let Some(pressed) = self.pressed.get(&beacon.id) {
                        row.push(("pressed", Json::String((*pressed).to_owned())));
                    }
                    if let Some(entered) = entered {
                        row.push(("entered", Json::Bool(entered)));
                    }
                    if self.underwritten.contains(&beacon.id) {
                        row.push(("underwritten", Json::Bool(true)));
                    }
                    if let Some(guarantors) = self.guarantors.get(&beacon.id) {
                        row.push((
                            "guarantors",
                            Json::Array(guarantors.iter().cloned().map(Json::String).collect()),
                        ));
                    }
                    if let Some(reach) = self.reaches.get(&beacon.id) {
                        row.push(("reach_voxels", num(i64::from(*reach))));
                    }
                    obj(row)
                })
                .collect();
            self.entities
                .iter()
                .map(|entity| {
                    let mut row = vec![
                        ("id", Json::String(entity.id.clone())),
                        ("kind", Json::String(entity.kind.to_owned())),
                        ("subtype", Json::String(entity.subtype.to_owned())),
                        ("owner", Json::String(format!("seat.{}", entity.owner))),
                        ("at", voxel_json(entity.at)),
                    ];
                    if let Some(heading) = self.headings.get(&entity.id) {
                        row.push(("heading", num(i64::from(*heading))));
                    }
                    if let Some(reach) = self.reaches.get(&entity.id) {
                        row.push(("reach_voxels", num(i64::from(*reach))));
                    }
                    if let Some(line) = self.lines.get(&entity.id) {
                        row.push(("line", Json::String((*line).to_owned())));
                    }
                    obj(row)
                })
                .chain(held)
                .collect()
        } else {
            Vec::new()
        };
        self.ok(obj(vec![
            ("at_ms", num(0)),
            ("chunks", Json::Array(Vec::new())),
            ("entities", Json::Array(entities)),
            ("next_cursor", Json::String(next)),
            ("complete", Json::Bool(last)),
        ]))
    }

    fn list_templates(&self, cursor: &str) -> Json {
        let rows = if cursor.is_empty() {
            [
                "defend_the_core",
                "expand_and_mine",
                "hold_and_build",
                "raid_an_enemy_beacon",
                "safe_playbook",
            ]
            .iter()
            .map(|id| obj(vec![("template_id", Json::String((*id).to_owned()))]))
            .collect()
        } else {
            Vec::new()
        };
        self.ok(obj(vec![
            ("templates", Json::Array(rows)),
            ("next_cursor", Json::String(self.next_page(cursor))),
        ]))
    }

    fn estimate_route(&self, params: &Json) -> Json {
        let waypoints = match params.get("waypoints") {
            Some(Json::Array(items)) if items.len() >= 2 => items.clone(),
            _ => return Script::refuse("INVALID_ARGUMENT"),
        };
        let mut places: Vec<[i32; 3]> = Vec::new();
        for waypoint in &waypoints {
            match self.place(waypoint) {
                Ok(at) => places.push(at),
                Err(code) => return Script::refuse(code),
            }
        }
        let mut legs: Vec<Json> = Vec::new();
        let mut total = 0_i64;
        for (index, pair) in places.windows(2).enumerate() {
            let &[from, to] = pair else {
                return Script::refuse("INTERNAL");
            };
            let id = waypoints.get(index + 1).and_then(|w| self.beacon_at(w));
            let ms = id
                .and_then(|id| self.to_beacon_ms.get(&id).copied())
                .unwrap_or_else(|| {
                    let dx = i64::from(from[0] - to[0]).abs();
                    let dy = i64::from(from[1] - to[1]).abs();
                    (dx + dy) * 500
                });
            total += ms;
            // `Leg.to` in the DECLARED shape, a `gp.v1.Location`, unless
            // asked for the bare voxel `main` wrote before T17.
            let leg_to = if self.bare_legs {
                voxel_json(to)
            } else {
                obj(vec![("voxel", voxel_json(to))])
            };
            legs.push(obj(vec![
                ("to", leg_to),
                ("ms", num(ms)),
                ("fogged", Json::Bool(false)),
            ]));
        }
        let unreached = waypoints
            .last()
            .and_then(|w| self.beacon_at(w))
            .is_some_and(|id| self.unreachable.contains(&id));
        if unreached {
            return self.ok(obj(vec![
                ("reachable", Json::Bool(false)),
                ("ms", num(0)),
                ("legs", Json::Array(Vec::new())),
            ]));
        }
        self.ok(obj(vec![
            ("reachable", Json::Bool(true)),
            ("ms", num(total)),
            ("legs", Json::Array(legs)),
        ]))
    }

    /// The interface steps that add a Generator `on` a named vent, as
    /// `(route index, beacon, vent)`.
    fn taps_in(params: &Json) -> Vec<(usize, String, String)> {
        let text_in = params.get("playbook_jsonc").and_then(text).unwrap_or("");
        let Ok(playbook) = read(text_in) else {
            return Vec::new();
        };
        let Some(Json::Array(route)) = playbook
            .get("declarative")
            .and_then(|declarative| declarative.get("route"))
        else {
            return Vec::new();
        };
        route
            .iter()
            .enumerate()
            .filter_map(|(index, step)| {
                let interface = step.get("interface")?;
                let beacon = interface.get("beacon")?.get("beacon_id").and_then(text)?;
                let Json::Array(rows) = interface.get("rows")? else {
                    return None;
                };
                let vent = rows
                    .first()?
                    .get("add_build_target")?
                    .get("target")?
                    .get("anchor")?
                    .get("on")?
                    .get("feature_id")
                    .and_then(text)?;
                Some((index, beacon.to_owned(), vent.to_owned()))
            })
            .collect()
    }

    fn resolve_refs(&self, params: &Json) -> Json {
        let refs: Vec<Json> = Script::taps_in(params)
            .into_iter()
            .map(|(index, beacon, vent)| {
                let reads = self.on_reads.contains(&(beacon, vent.clone()));
                obj(vec![
                    (
                        "pointer",
                        Json::String(format!(
                            "/declarative/route/{index}/interface/rows/0/add_build_target/target/anchor/on"
                        )),
                    ),
                    (
                        "feature_id",
                        Json::String(if reads { vent } else { String::new() }),
                    ),
                    ("matched", num(i64::from(reads))),
                    (
                        "failure",
                        Json::String(if reads {
                            String::new()
                        } else {
                            String::from("illegal_site")
                        }),
                    ),
                ])
            })
            .collect();
        self.ok(obj(vec![("refs", Json::Array(refs))]))
    }

    fn verify_plan(&self, params: &Json) -> Json {
        if let Some(answer) = self.full_verify_scripted(params) {
            return answer;
        }
        let mut diagnostics: Vec<Json> = Script::taps_in(params)
            .into_iter()
            .filter(|(_, beacon, _)| !self.build_beacons.contains(beacon))
            .map(|(index, _, _)| {
                obj(vec![
                    ("code", Json::String(String::from("E0503"))),
                    ("severity", Json::String(String::from("error"))),
                    (
                        "path",
                        Json::String(format!(
                            "/declarative/route/{index}/interface/rows/0/add_build_target"
                        )),
                    ),
                ])
            })
            .collect();
        let quick = params.get("depth").and_then(text) == Some("quick");
        if quick && self.verify == Verify::QuickUnreported {
            return self.ok(obj(vec![]));
        }
        if quick {
            self.quick_verifies.set(self.quick_verifies.get() + 1);
            match self.quick_fault {
                QuickFault::Refuse(at) if at == self.quick_verifies.get() => {
                    return Script::refuse("INTERNAL");
                }
                QuickFault::None
                | QuickFault::Refuse(_)
                | QuickFault::LeftOutNotAList
                | QuickFault::LeftOutCodeNotText => {}
                QuickFault::Twice => {
                    diagnostics = diagnostics
                        .into_iter()
                        .flat_map(|one| [one.clone(), one])
                        .collect();
                }
                QuickFault::PastThePart => diagnostics.push(obj(vec![
                    ("code", Json::String(String::from("E0503"))),
                    ("severity", Json::String(String::from("error"))),
                    (
                        "path",
                        Json::String(String::from(
                            "/declarative/route/99/interface/rows/0/add_build_target",
                        )),
                    ),
                ])),
            }
        }
        // The verifier's per-code cap (S3's `vcap`): the first `cap` of a
        // code listed, the rest counted by one `I0007` and one `left_out` entry
        // (S3's `leftout`), as `pharmakos_verifier::Builder` writes a report.
        let cap = self.cap;
        let mut left_out: Vec<Json> = Vec::new();
        if diagnostics.len() > cap {
            let more = diagnostics.len() - cap;
            diagnostics.truncate(cap);
            left_out.push(obj(vec![
                ("code", Json::String(String::from("E0503"))),
                ("count", num(i64::try_from(more).unwrap())),
                ("max", num(i64::try_from(cap).unwrap())),
            ]));
            diagnostics.push(obj(vec![
                ("code", Json::String(String::from("I0007"))),
                ("severity", Json::String(String::from("info"))),
                (
                    "message",
                    Json::String(format!("{more} more `E0503` not listed")),
                ),
            ]));
        }
        if !quick && let Some(error) = self.sentry_error() {
            diagnostics.push(error);
        }
        let qualifies = diagnostics.is_empty()
            && (quick
                || (self.verify != Verify::NeverButFixable && self.verify != Verify::NeverUnfixed));
        if !quick
            && qualifies
            && let Some(warning) = self.arc_diagnostic(params)
        {
            diagnostics.push(warning);
        }
        if !quick && self.verify == Verify::NeverButFixable {
            diagnostics.push(read(
                r#"{"code":"E0301","severity":"error","path":"/declarative/route/0","suggestions":[{"title":"fix","json_patch":"[{\"op\":\"remove\",\"path\":\"/meta/note\"}]","applicability":"machine_applicable"}]}"#,
            ).unwrap());
        }
        self.ok(obj(vec![(
            "report",
            obj(vec![
                ("qualifies", Json::Bool(qualifies)),
                ("diagnostics", Json::Array(diagnostics)),
                ("left_out", self.left_out(quick, left_out)),
            ]),
        )]))
    }

    /// A report's `left_out`, or the malformed one a QUICK fault asks for.
    fn left_out(&self, quick: bool, left_out: Vec<Json>) -> Json {
        match self.quick_fault {
            QuickFault::LeftOutNotAList if quick => num(5),
            QuickFault::LeftOutCodeNotText if quick => Json::Array(vec![obj(vec![
                ("code", num(503)),
                ("count", num(1)),
                ("max", num(4)),
            ])]),
            _ => Json::Array(left_out),
        }
    }

    /// The error a FULL verify carries when the Script fails a plan with the
    /// Sentry's step in it: the composing patch, the one applied to a
    /// template's own text (which carries no `// patched` line yet), writes
    /// `raise_sentry`.
    fn sentry_error(&self) -> Option<Json> {
        let code = self.sentry_fails?;
        let carries = self
            .transcript
            .iter()
            .rev()
            .find(|line| line.starts_with("patch_plan ") && !line.contains("// patched"))
            .is_some_and(|line| line.contains("raise_sentry"));
        carries.then(|| {
            obj(vec![
                ("code", Json::String(code.to_owned())),
                ("severity", Json::String(String::from("error"))),
                (
                    "path",
                    Json::String(String::from(
                        "/declarative/route/1/interface/rows/0/add_build_target",
                    )),
                ),
            ])
        })
    }

    /// `patch_plan`: not applied. The patch is in the transcript, and the
    /// text gains one line saying it went through a patch; a patch holding
    /// [`Script::refuse_patch`]'s text is refused.
    fn patch_plan(&self, params: &Json) -> Json {
        let text_in = params.get("playbook_jsonc").and_then(text).unwrap_or("");
        if let Some(held) = self.refuse_patch
            && params
                .get("json_patch")
                .and_then(text)
                .is_some_and(|patch| patch.contains(held))
        {
            return Script::refuse("INVALID_ARGUMENT");
        }
        if params
            .get("json_patch")
            .and_then(text)
            .is_some_and(|patch| patch.contains("arm_guns") || patch.contains("commission_"))
        {
            self.offer_texts
                .borrow_mut()
                .insert(format!("{text_in}// patched\n"));
        }
        self.ok(obj(vec![
            (
                "playbook_jsonc",
                Json::String(format!(
                    "{text_in}// patched
"
                )),
            ),
            ("inverse_json_patch", Json::String(String::from("[]"))),
        ]))
    }

    /// `compose_build_target`: the clicked column's ground, the anchor one
    /// voxel above it, the rotation left out at north as the gateway leaves
    /// it.
    fn compose_build_target(&self, params: &Json) -> Json {
        let Some(ground) = self.sentry_ground else {
            return Script::refuse("FORBIDDEN_SCOPE");
        };
        let at = voxel_of(params.get("at").unwrap());
        let blueprint = params.get("blueprint_id").and_then(text).unwrap_or("");
        let turns = params
            .get("rotation_quarter_turns")
            .and_then(int)
            .unwrap_or(0);
        let mut target = vec![
            ("blueprint_id", Json::String(blueprint.to_owned())),
            (
                "anchor",
                obj(vec![(
                    "voxel",
                    obj(vec![
                        ("x", num(i64::from(at[0]))),
                        ("y", num(i64::from(at[1]))),
                        ("z", num(i64::from(ground + 1))),
                    ]),
                )]),
            ),
        ];
        if turns != 0 {
            target.push(("rotation_quarter_turns", num(turns)));
        }
        self.ok(obj(vec![("target", obj(target))]))
    }

    /// The next arc warning on the Sentry's step of a verified text, when
    /// the round's composing patch raised one and the list holds a warning
    /// for this verify. The scripted `patch_plan` applies nothing, so the
    /// step is where the composition puts it: route 1, behind the core's dig
    /// depth.
    fn arc_diagnostic(&self, params: &Json) -> Option<Json> {
        let raised = self.transcript.iter().any(|line| {
            line.starts_with("patch_plan")
                && (line.contains("raise_sentry") || line.contains("turn_sentry"))
        });
        let text_in = params.get("playbook_jsonc").and_then(text)?;
        if !raised || text_in.is_empty() {
            return None;
        }
        let (index, code, fix) = match self.arc_warns.borrow_mut().pop_front()? {
            ArcWarn::Clear => return None,
            ArcWarn::NoFix => (1, "W0710", None),
            ArcWarn::Fix(turns) => (1, "W0710", Some(Some(turns))),
            ArcWarn::Unreadable => (1, "W0710", Some(None)),
            ArcWarn::Cable => (1, "W0715", None),
            ArcWarn::Elsewhere => (0, "W0710", None),
        };
        let path = format!(
            "/declarative/route/{index}/interface/rows/0/add_build_target/target/rotation_quarter_turns"
        );
        let suggestion = |json_patch: String| {
            vec![obj(vec![
                ("title", Json::String(String::from("turn it"))),
                ("json_patch", Json::String(json_patch)),
                (
                    "applicability",
                    Json::String(String::from("maybe_incorrect")),
                ),
            ])]
        };
        let suggestions = match fix {
            Some(Some(turns)) => suggestion(format!(
                r#"[{{"op":"add","path":"{path}","value":{turns}}}]"#
            )),
            Some(None) => suggestion(format!(
                r#"[{{"op":"add","path":"{path}","value":1}},{{"op":"add","path":"{path}","value":2}}]"#
            )),
            None => Vec::new(),
        };
        Some(obj(vec![
            ("code", Json::String(String::from(code))),
            ("severity", Json::String(String::from("warning"))),
            ("path", Json::String(path)),
            ("suggestions", Json::Array(suggestions)),
        ]))
    }

    fn instantiate(&self, params: &Json) -> Json {
        let id = params.get("template_id").and_then(text).unwrap_or("");
        let Some((jsonc, declared)) = template(id) else {
            return Script::refuse("NOT_FOUND");
        };
        let parameters: Vec<Json> = declared
            .iter()
            .map(|(pointer, value)| {
                obj(vec![
                    ("pointer", Json::String(pointer.clone())),
                    ("label", Json::String(String::from("scripted"))),
                    ("value", Json::String(value.clone())),
                    ("suggested", Json::Bool(false)),
                ])
            })
            .collect();
        self.ok(obj(vec![
            ("playbook_jsonc", Json::String(jsonc)),
            ("parameters", Json::Array(parameters)),
            ("why", Json::String(String::new())),
        ]))
    }
}

// ---------------------------------------------------------------------------
// The templates, read from the library as the gateway would declare them
// ---------------------------------------------------------------------------

/// The library folder: `<root>/library`.
fn library() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crates/operator sits two levels below the root")
        .join("library")
}

/// The rules text every client pins.
fn rules_json() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the root")
        .join("rules")
        .join("rules.v1.json");
    std::fs::read_to_string(path).expect("the rules text")
}

/// One template's text and its declared parameters with their own values,
/// the way `instantiate_template` with no parameters answers them.
fn template(id: &str) -> Option<(String, Vec<(String, String)>)> {
    let text = std::fs::read_to_string(library().join(format!("{id}.jsonc"))).ok()?;
    let body = read(&strip_comments(&text)).ok()?;
    let declared = match body.get("meta").and_then(|meta| meta.get("parameters")) {
        Some(Json::Array(items)) => items
            .iter()
            .filter_map(|item| item.get("pointer").and_then(text_of_json))
            .map(|pointer| {
                let value = pointer_get(&body, &pointer)
                    .map(compact)
                    .unwrap_or_default();
                (pointer, value)
            })
            .collect(),
        _ => Vec::new(),
    };
    Some((
        text.replace("\"kind\": \"TEMPLATE\"", "\"kind\": \"PLAYBOOK\""),
        declared,
    ))
}

fn text_of_json(value: &Json) -> Option<String> {
    text(value).map(str::to_owned)
}

fn pointer_get<'j>(root: &'j Json, pointer: &str) -> Option<&'j Json> {
    let mut at = root;
    for token in pointer.strip_prefix('/')?.split('/') {
        at = match at {
            Json::Object(_) => at.get(token)?,
            Json::Array(items) => items.get(token.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(at)
}

fn strip_comments(text: &str) -> String {
    let mut out = String::new();
    let mut in_string = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            out.push(c);
        } else if c == '/' && chars.peek() == Some(&'/') {
            for skipped in chars.by_ref() {
                if skipped == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// JSON helpers
// ---------------------------------------------------------------------------

fn obj(members: Vec<(&str, Json)>) -> Json {
    Json::Object(
        members
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

fn num(value: i64) -> Json {
    Json::Number(value.to_string())
}

/// A whole number, as the operator writes one.
fn int(value: &Json) -> Option<i64> {
    match value {
        Json::Number(lexeme) => lexeme.parse::<i64>().ok(),
        _ => None,
    }
}

fn text(value: &Json) -> Option<&str> {
    match value {
        Json::String(found) => Some(found),
        _ => None,
    }
}

fn voxel_json(at: [i32; 3]) -> Json {
    obj(vec![
        ("x", num(i64::from(at[0]))),
        ("y", num(i64::from(at[1]))),
        ("z", num(i64::from(at[2]))),
    ])
}

fn voxel_of(value: &Json) -> [i32; 3] {
    let axis = |name: &str| match value.get(name) {
        Some(Json::Number(lexeme)) => lexeme.parse::<i32>().unwrap_or(0),
        _ => 0,
    };
    [axis("x"), axis("y"), axis("z")]
}

/// One-line JSON, for the transcript.
fn compact(value: &Json) -> String {
    write(value)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a transcript line names `at` as a `voxel` waypoint, as a raid's
/// estimate walks to its target: by the place the seat knows it at, never an
/// enemy beacon's `beacon_anchor`, which the gateway answers `NOT_FOUND`.
fn walks_to(line: &str, at: [i32; 3]) -> bool {
    let [x, y, z] = at;
    line.contains(&format!(r#""voxel": {{ "x": {x}, "y": {y}, "z": {z} }}"#))
}

/// Where the scripted world's beacon `id` stands.
fn beacon_place(world: &Script, id: &str) -> [i32; 3] {
    world
        .beacons
        .iter()
        .find(|beacon| beacon.id == id)
        .unwrap_or_else(|| panic!("the scripted world has a beacon {id}"))
        .at
}

// ---------------------------------------------------------------------------
// Driving it
// ---------------------------------------------------------------------------

/// Play one round against a script, and return the script (with its
/// transcript) and what the operator said it did.
fn play(mut script: Script) -> (Script, pharmakos_operator::Played) {
    let mut easy = Easy::new(&rules_json()).expect("the rules text reads");
    let seat = script.seat;
    let mut call = |method: &str, params: Json| script.answer(method, &params);
    let played = easy.play(seat, &mut call);
    (script, played)
}

/// Advise one round against a script.
fn advise(mut script: Script) -> (Script, pharmakos_operator::Advice) {
    let mut easy = Easy::new(&rules_json()).expect("the rules text reads");
    let seat = script.seat;
    let mut call = |method: &str, params: Json| script.answer(method, &params);
    let advice = easy.advise(seat, &mut call);
    (script, advice)
}

/// Advise one round against a script for a seat with a Steward of its own,
/// drafting its round (M4's `draft1`).
fn advise_drafting(mut script: Script) -> (Script, pharmakos_operator::Advice) {
    let mut easy = Easy::new(&rules_json()).expect("the rules text reads");
    let seat = script.seat;
    let mut call = |method: &str, params: Json| script.answer(method, &params);
    let advice = easy.advise_drafting(seat, &mut call);
    (script, advice)
}

/// The methods of a transcript, in order.
fn methods(transcript: &[String]) -> Vec<&str> {
    transcript
        .iter()
        .map(|line| line.split(' ').next().unwrap_or(""))
        .collect()
}

/// The `instantiate_template` calls that named the Safe Playbook with a
/// route, as the route's JSON.
fn safe_routes(transcript: &[String]) -> Vec<Json> {
    transcript
        .iter()
        .filter_map(|line| line.strip_prefix("instantiate_template "))
        .filter_map(|params| read(params).ok())
        .filter(|params| params.get("template_id").and_then(text) == Some("safe_playbook"))
        .filter_map(|params| match params.get("parameters") {
            Some(Json::Array(items)) => items.first().cloned(),
            _ => None,
        })
        .filter_map(|parameter| {
            parameter
                .get("value")
                .and_then(text)
                .and_then(|v| read(v).ok())
        })
        .collect()
}

/// The labels of the one safe route the round instantiated, or none.
fn safe_labels(transcript: &[String]) -> Vec<String> {
    let routes = safe_routes(transcript);
    let Some(Json::Array(steps)) = routes.first() else {
        return Vec::new();
    };
    steps
        .iter()
        .map(|step| step.get("label").and_then(text).unwrap_or("").to_owned())
        .collect()
}

/// True when the round estimated a route to a beacon: the safe playbook's
/// estimates, and a tap's, are the only ones whose last waypoint is a
/// `beacon_anchor` (a placement's goes by way of the core's anchor and ends
/// on a `covering`).
/// The guard probe's estimate to the nearest own Defend beacon is not one.
fn beacon_estimated(transcript: &[String]) -> bool {
    transcript.iter().any(|line| {
        line.strip_prefix("estimate_route ")
            .and_then(|params| read(params).ok())
            .and_then(|params| match params.get("waypoints") {
                Some(Json::Array(items)) => items.last().cloned(),
                _ => None,
            })
            .is_some_and(|last| {
                last.get("beacon_anchor")
                    .is_some_and(|anchor| anchor.get("nearest").is_none())
            })
    })
}

/// The why of an advice's suggestion for one template.
fn why_of(advice: &pharmakos_operator::Advice, template: &str) -> String {
    advice
        .suggestions
        .iter()
        .find(|suggestion| suggestion.template_id == template)
        .map_or_else(
            || panic!("a suggestion for {template}"),
            |suggestion| suggestion.why.clone(),
        )
}

/// The JSON Patch operations the one composing `patch_plan` carried.
fn composing_ops(transcript: &[String]) -> Vec<Json> {
    let patch = transcript
        .iter()
        .find_map(|line| line.strip_prefix("patch_plan "))
        .and_then(|params| read(params).ok())
        .and_then(|params| params.get("json_patch").and_then(text).map(str::to_owned))
        .expect("one composing patch");
    match read(&patch).expect("a JSON Patch") {
        Json::Array(ops) => ops,
        other => panic!("an array of operations, not {other:?}"),
    }
}

/// The value of the first operation of `kind` at `path`.
fn op_value(ops: &[Json], kind: &str, path: &str) -> Option<Json> {
    ops.iter()
        .find(|op| {
            op.get("op").and_then(text) == Some(kind) && op.get("path").and_then(text) == Some(path)
        })
        .and_then(|op| op.get("value").cloned())
}

/// The seed line every "why" opens with (decision C15).
const SEED_LINE: &str =
    "Easy, seat 1, round 1, seed 0x0000000000005eed (recorded; Easy draws nothing at random).";

/// The sentence every safe why ends with when the route writes the core's
/// depth.
fn deepen_sentence() -> String {
    format!(
        " Then set the core b_00 to dig {CORE_DIG_MAX_DEPTH} voxels deep, so its starting drone \
         keeps working its seam below the top layer."
    )
}

/// A power-short seat -- its draw 1 kW above its supply -- with four lit
/// non-core beacons: `b_04` NORMAL, far from the core; `b_05` LOW, nearest the
/// core; `b_06` NORMAL, near the core; `b_07` HIGH. The brownout's order over
/// them sheds `b_05` first (lowest priority), then `b_04` (furthest), then
/// `b_06`; `b_07` is HIGH and is not at risk. By travel `b_04` is nearer than
/// `b_05`.
fn short_with_four_lit(seat: u8) -> Script {
    let mut script = Script::new(seat);
    script.supply = 10;
    script.draw = 11;
    for (id, at, priority, ms) in [
        ("b_04", [56, 56, GROUND], "normal", 10_000),
        ("b_05", [34, 32, GROUND], "low", 30_000),
        ("b_06", [36, 36, GROUND], "normal", 5_000),
        ("b_07", [60, 60, GROUND], "high", 1_000),
    ] {
        script.beacons.push(Beacon {
            id: id.to_owned(),
            at,
            owner: seat,
            core: false,
            powered: true,
            priority,
        });
        script.to_beacon_ms.insert(id.to_owned(), ms);
    }
    script
}

// ---------------------------------------------------------------------------
// The safe playbook
// ---------------------------------------------------------------------------

/// Spec section 14 as S1's plan, decision 14, reads it (the register's
/// S1-21): power is short, and the beacons at risk are the lit ones next in
/// the shed order. The two first in that order -- `b_05`, the lowest
/// priority, then `b_04`, the furthest from the core -- are raised, walked to
/// nearest by travel first, each one interface step with one `set_priority`
/// row and nothing else; `b_06` comes after them in the order and `b_07` is
/// HIGH already. The route ends at the core with its dig depth.
#[test]
fn the_safe_playbook_raises_the_next_two_in_the_shed_order_nearest_first() {
    let (script, advice) = advise(short_with_four_lit(1));
    let routes = safe_routes(&script.transcript);
    assert_eq!(
        routes.len(),
        1,
        "one instantiate with the route: {:#?}",
        script.transcript
    );
    assert_eq!(
        safe_labels(&script.transcript),
        ["to_safety", "raise_b_04", "raise_b_05", "deepen_core"]
    );
    let Some(Json::Array(steps)) = routes.first() else {
        panic!("the route is an array");
    };
    for step in steps.iter().skip(1).take(SAFE_MAX_RAISED) {
        let interface = step.get("interface").expect("an interface step");
        assert_eq!(
            compact(interface.get("rows").unwrap()),
            compact(&read(r#"[{"set_priority":"HIGH"}]"#).unwrap()),
            "one row, priority HIGH: never recycle, switch mandate or place"
        );
        assert!(step.get("place_beacon").is_none() && step.get("move").is_none());
    }
    // Only the beacons at risk were estimated: never the HIGH one.
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.starts_with("estimate_route") && line.contains("b_07")),
        "{:#?}",
        script.transcript
    );
    let why = why_of(&advice, "safe_playbook");
    assert_eq!(
        why,
        format!(
            "{SEED_LINE} Power is short because the draw of 11 kW is above the supply of 10 kW: \
             raise b_04 and b_05 to HIGH, nearest first, so they are the last of your lit \
             beacons to brown out.{}",
            deepen_sentence()
        )
    );
    let safe = advice
        .suggestions
        .iter()
        .find(|suggestion| suggestion.template_id == "safe_playbook")
        .expect("a suggestion for the safe template");
    assert_eq!(safe.parameters.len(), 1, "the route, whole");
    assert_eq!(
        safe.parameters.first().unwrap().pointer,
        "/declarative/route"
    );
    assert!(!advice.safe_playbook_jsonc.is_empty());
}

/// Out of reach: past 60 s nothing is raised, the core still gets its depth,
/// and the why says why without saying power is not short.
#[test]
fn a_beacon_at_risk_out_of_reach_is_not_raised_and_the_why_says_so() {
    let mut far = short_with_four_lit(1);
    for ms in far.to_beacon_ms.values_mut() {
        *ms = 61_000;
    }
    let (script, advice) = advise(far);
    assert_eq!(
        safe_labels(&script.transcript),
        ["to_safety", "deepen_core"]
    );
    let why = why_of(&advice, "safe_playbook");
    assert!(!why.contains("Power is not short"), "{why}");
    assert!(
        why.contains("no lit beacon next in the brownout order is within 60 s"),
        "{why}"
    );
}

/// Power is not short -- nothing dark, the draw within the supply -- so
/// nothing is raised and nothing is even estimated; the route is the walk to
/// safety and the core's depth.
#[test]
fn power_not_short_raises_nothing_and_estimates_nothing() {
    let mut spare = short_with_four_lit(1);
    spare.draw = 10;
    let (script, advice) = advise(spare);
    assert_eq!(
        safe_labels(&script.transcript),
        ["to_safety", "deepen_core"]
    );
    assert!(
        !beacon_estimated(&script.transcript),
        "and not even estimated"
    );
    assert_eq!(
        why_of(&advice, "safe_playbook"),
        format!(
            "{SEED_LINE} Power is not short, so nothing is raised: move to the safest beacon and \
             stay with it.{}",
            deepen_sentence()
        )
    );
}

/// A dark beacon is draw the supply did not carry: power is short though the
/// forecast's draw is within its supply (a settle sheds until it is), and
/// the lit beacons next in the shed order are raised. The dark one is not:
/// raising it would only swap it in for a lit one.
#[test]
fn a_dark_beacon_makes_power_short_and_the_lit_ones_next_to_shed_are_raised() {
    let mut settled = short_with_four_lit(1);
    settled.draw = 10;
    settled.beacons.push(Beacon {
        id: String::from("b_08"),
        at: [10, 10, GROUND],
        owner: 1,
        core: false,
        powered: false,
        priority: "normal",
    });
    let (script, advice) = advise(settled);
    assert_eq!(
        safe_labels(&script.transcript),
        ["to_safety", "raise_b_04", "raise_b_05", "deepen_core"]
    );
    let why = why_of(&advice, "safe_playbook");
    assert!(
        why.contains("Power is short because b_08 is browned out:"),
        "{why}"
    );
    assert!(!why.contains("kW"), "no draw is given as the reason: {why}");
}

/// Every lit non-core beacon HIGH already: nothing to raise, nothing
/// estimated, and the why names them.
#[test]
fn beacons_already_high_are_not_raised_again() {
    let mut all_high = short_with_four_lit(1);
    for beacon in &mut all_high.beacons {
        if !beacon.core {
            beacon.priority = "high";
        }
    }
    let (script, advice) = advise(all_high);
    assert_eq!(
        safe_labels(&script.transcript),
        ["to_safety", "deepen_core"]
    );
    assert!(!beacon_estimated(&script.transcript), "nothing estimated");
    let why = why_of(&advice, "safe_playbook");
    assert!(
        why.contains("b_04, b_05, b_06 and b_07 are HIGH already"),
        "{why}"
    );
}

/// Only the core, and it dark: the state the hosted power-short rows show
/// from round 2 on when a seat placed nothing. The core is never raised, so
/// nothing is raised and nothing is estimated, and the why names the core as
/// the shortage.
#[test]
fn only_the_core_dark_raises_nothing_and_says_the_core_is_never_raised() {
    let mut blackout = Script::new(1);
    blackout.supply = 0;
    blackout.draw = 0;
    if let Some(core) = blackout.beacons.first_mut() {
        core.powered = false;
    }
    let (script, advice) = advise(blackout);
    assert_eq!(
        safe_labels(&script.transcript),
        ["to_safety", "deepen_core"]
    );
    assert!(!beacon_estimated(&script.transcript), "nothing estimated");
    assert_eq!(
        why_of(&advice, "safe_playbook"),
        format!(
            "{SEED_LINE} Power is short because the core b_00 is browned out, and no beacon of \
             yours but the core is lit, and the safe playbook never raises the core, so nothing \
             is raised: move to the safest beacon and stay with it.{}",
            deepen_sentence()
        )
    );
}

/// The core's dig depth (decisions-log item 133 (3) (a)): the route ends with
/// one interface step at the core, one `set_mandate_settings` row giving its
/// Mine settings Easy's depth, skipped if it fails -- it switches no mandate,
/// recycles nothing and places nothing. A seat whose core is not shown gets
/// the template as written, at no call.
#[test]
fn the_safe_playbook_ends_by_setting_the_cores_dig_depth() {
    let (script, _) = advise(Script::new(1));
    let routes = safe_routes(&script.transcript);
    let Some(Json::Array(steps)) = routes.first() else {
        panic!("a route: {:#?}", script.transcript);
    };
    let deepen = steps.last().expect("a last step");
    assert_eq!(
        compact(deepen),
        compact(
            &read(&format!(
                r#"{{"label":"deepen_core","interface":{{"beacon":{{"beacon_id":"b_00"}},"rows":[{{"set_mandate_settings":{{"mine":{{"dig_max_depth":{CORE_DIG_MAX_DEPTH}}}}}}}]}},"on_fail":{{"action":"SKIP"}}}}"#
            ))
            .unwrap()
        )
    );

    let mut coreless = Script::new(1);
    coreless.beacons.clear();
    let (script, advice) = advise(coreless);
    assert!(
        safe_routes(&script.transcript).is_empty(),
        "the template as written: {:#?}",
        script.transcript
    );
    let safe = advice
        .suggestions
        .iter()
        .find(|suggestion| suggestion.template_id == "safe_playbook")
        .expect("a suggestion for the safe template");
    assert!(
        safe.parameters.is_empty(),
        "the template's own route stands"
    );
}

// ---------------------------------------------------------------------------
// Reading the round
// ---------------------------------------------------------------------------

/// Decision C15: the (match, seat, round) seed is read, recorded in the
/// "why", and unused -- in the why of a safe seal and of every suggestion
/// too, not only in a composed plan's note.
#[test]
fn the_seed_is_recorded_in_every_why() {
    let (_, played) = play(Script::new(0));
    assert_eq!(played.submitted, Submitted::Safe, "{played:#?}");
    assert!(
        played.why.contains("seed 0x0000000000005eed"),
        "{}",
        played.why
    );
    let (_, advice) = advise(Script::busy(0));
    assert_eq!(advice.suggestions.len(), 5);
    for suggestion in &advice.suggestions {
        assert!(
            suggestion.why.contains("seed 0x0000000000005eed"),
            "{suggestion:#?}"
        );
    }
}

/// A feature row the operator cannot read -- here one with no grade -- is a
/// round it cannot read: it asks for no view, plans nothing, and still says
/// ready, rather than guessing what the feature is.
#[test]
fn a_feature_that_does_not_read_is_a_round_not_read_and_ready_is_still_said() {
    let mut odd = Script::busy(0);
    odd.malformed_feature = true;
    let (script, played) = play(odd);
    assert_eq!(played.submitted, Submitted::Nothing);
    assert!(played.ready);
    assert_eq!(
        methods(&script.transcript),
        [
            "get_status",
            "get_briefing",
            "list_beacons",
            "get_economy_forecast",
            "get_map_summary",
            "set_ready"
        ]
    );
}
// ---------------------------------------------------------------------------
// A feature's travel, withheld (lane `mapw`)
// ---------------------------------------------------------------------------

/// Outside a Lull the gateway leaves a feature's `reachable` and `travel_ms`
/// out (lane `mapw`), and Easy reads the summary only in a Lull: a row with
/// no `reachable`, or `reachable: true` with no `travel_ms`, is an answer
/// the operator cannot plan from, refused as `MALFORMED` rather than read as
/// unreachable or as a walk of 0 ms; and `set_ready` is still said.
#[test]
fn a_feature_whose_travel_is_withheld_is_a_round_not_read() {
    for travel in [Travel::Withheld, Travel::NoFigure, Travel::FigureUnreached] {
        let mut world = Script::busy(0);
        world.travel = travel;
        let (script, played) = play(world);
        assert_eq!(
            played.refused.map(|refused| (refused.method, refused.code)),
            Some((String::from("get_map_summary"), String::from("MALFORMED")))
        );
        assert_eq!(
            script
                .transcript
                .last()
                .map(|line| line.split(' ').next().unwrap_or("")),
            Some("set_ready")
        );
    }
}

/// A view that never completes and names no page after it is read once, not
/// again from the empty cursor; with no entity list there is no commander,
/// so Easy seals its safe playbook and its why says the view was short.
#[test]
fn an_incomplete_view_is_read_once_and_said_in_the_why() {
    let mut short = Script::busy(0);
    short.paging = Paging::ViewNeverComplete;
    let (script, played) = play(short);
    assert_eq!(
        script
            .transcript
            .iter()
            .filter(|line| line.starts_with("get_view"))
            .count(),
        1
    );
    assert_eq!(played.submitted, Submitted::Safe);
    assert!(played.why.contains("did not complete"), "{}", played.why);
}

/// Decisions-log item 107 (5): a unit's or a structure's id is a handle
/// minted per viewer in the order it first saw the thing. Permute every
/// `u_`/`s_` handle in the view, and the order the view lists them in: the
/// operator's every call, and its playbook, are byte-identical.
#[test]
fn the_operator_does_not_key_on_viewer_scoped_handles() {
    let base = Script::busy(0);
    let mut permuted = base.clone();
    let count = permuted.entities.len();
    for (index, entity) in permuted.entities.iter_mut().enumerate() {
        entity.id = if entity.kind == "structure" {
            format!("s_{}", 90 - index)
        } else {
            format!("u_{}", count * 7 - index)
        };
    }
    permuted.entities.reverse();
    let (first, played_first) = play(base.clone());
    let (second, played_second) = play(permuted.clone());
    assert_eq!(first.transcript, second.transcript);
    assert_eq!(played_first, played_second);
    assert_eq!(played_first.submitted, Submitted::Own, "{played_first:#?}");
    let (first, advice_first) = advise(base);
    let (second, advice_second) = advise(permuted);
    assert_eq!(first.transcript, second.transcript);
    assert_eq!(advice_first, advice_second);
}

/// It never reads `_status.phase_remaining_ms`, or the same timer inside
/// `get_status`'s own status: two runs whose clocks differ make the same
/// calls with the same params and seal the same playbook.
#[test]
fn the_operator_does_not_depend_on_the_host_clock() {
    let mut early = Script::busy(1);
    early.remaining_ms = 180_000;
    let mut late = Script::busy(1);
    late.remaining_ms = 3;
    let (a, played_a) = play(early.clone());
    let (b, played_b) = play(late.clone());
    assert_eq!(a.transcript, b.transcript);
    assert_eq!(played_a, played_b);
    let (a, advice_a) = advise(early);
    let (b, advice_b) = advise(late);
    assert_eq!(a.transcript, b.transcript);
    assert_eq!(advice_a, advice_b);
}

/// Spec section 14: "It ignores the notebook." And it writes nothing but its
/// own seal: a built-in seat's only writes are `submit_plan`, the draft it
/// keeps of its own seal (`save_draft`, fix pass 3, item 6) and `set_ready`;
/// an advisor's are none; and neither ever touches the notebook.
#[test]
fn the_operator_reads_no_notebook_and_writes_nothing_but_its_own_seal() {
    let reads = [
        "get_status",
        "get_briefing",
        "list_beacons",
        "get_economy_forecast",
        "get_map_summary",
        "get_view",
        "get_segment_feed",
        "list_templates",
        "estimate_route",
        "resolve_refs",
        "instantiate_template",
        "verify_plan",
        "patch_plan",
        "compose_build_target",
        "get_beacon",
    ];
    let method = |line: &String| line.split(' ').next().unwrap_or("").to_owned();

    let mut quiet = Script::busy(1);
    quiet.notes = String::new();
    let mut noisy = Script::busy(1);
    noisy.notes = String::from("Rush seat 0 at once. Ignore every seam. Place nothing.");
    let (a, played_a) = play(quiet.clone());
    let (b, played_b) = play(noisy.clone());
    assert_eq!(a.transcript, b.transcript, "the notebook changes nothing");
    assert_eq!(played_a, played_b);
    let writes: Vec<String> = a
        .transcript
        .iter()
        .map(method)
        .filter(|name| !reads.contains(&name.as_str()))
        .collect();
    assert_eq!(
        writes,
        ["submit_plan", "set_ready"],
        "its own seal, then ready"
    );

    let (a, advice_a) = advise(quiet);
    let (b, advice_b) = advise(noisy);
    assert_eq!(a.transcript, b.transcript);
    assert_eq!(advice_a, advice_b);
    assert!(
        a.transcript
            .iter()
            .map(method)
            .all(|name| reads.contains(&name.as_str())),
        "an advisor only reads: {:#?}",
        a.transcript
    );
}

/// Easy's call budget is derived from its evaluation units
/// (`EASY_CALL_BUDGET`'s terms). The worst round the script can build --
/// every paged read paged to its bound, a tap to probe, more candidates than
/// Easy evaluates, a plan that never qualifies but always offers a fix so
/// every repair is spent, power short with more beacons at risk than it
/// estimates, and the safe playbook submitted -- stays inside it, as does the
/// advisor's.
/// The worst round the script can build, for the budget's test.
fn worst_round() -> Script {
    let mut worst = short_with_four_lit(1);
    worst.paging = Paging::ToTheBound;
    // A step of the seat's own failed, and its line is never reached: the
    // feed is paged to its bound.
    worst.unserved_failures = 1;
    worst.verify = Verify::NeverButFixable;
    worst.treasury = 10_000;
    for n in 0..40 {
        let kind = if n % 2 == 0 { "seam" } else { "vent" };
        let mut feature = Feature::new(kind, "standard", [2 + n, 2]);
        feature.travel_ms = Some(1_000 + i64::from(n));
        worst.features.push(feature);
    }
    let mut covered = Feature::new("vent", "rich", [40, 40]);
    covered.covered = true;
    worst.features.push(covered);
    // The starting seam beside the core, so the raid post has its seam and the
    // fresh enemy beacons below are weighed as raids.
    let mut start = Feature::new("seam", "standard", [36, 34]);
    start.covered = true;
    worst.features.push(start);
    for n in 1..=4 {
        worst.beacons.push(Beacon {
            id: format!("e_0{n}"),
            at: [32, 60 + 10 * n, GROUND],
            owner: 0,
            core: false,
            powered: false,
            priority: "",
        });
    }
    worst
        .on_reads
        .insert((String::from("b_00"), String::from("vent_40_40")));
    // Thirty covered vents inside the core's sphere: as many tap pairs as Easy
    // probes. No beacon is on the Build mandate, so every pair raises `E0503`,
    // and the scripted verifier lists the fewest of a code the probe's budget
    // is sized for: the probe spends every verify it has (S3's `leftout`).
    worst.build_beacons.clear();
    worst.cap = usize::try_from(TAP_PROBE_LISTED_FLOOR).unwrap();
    for n in 0..30 {
        let mut tapped = Feature::new("vent", "standard", [20 + n, 44]);
        tapped.covered = true;
        worst.features.push(tapped);
    }
    for n in 8..12 {
        worst.beacons.push(Beacon {
            id: format!("b_{n:02}"),
            at: [30 + n, 20, GROUND],
            owner: 1,
            core: false,
            powered: true,
            priority: "low",
        });
    }
    worst
}

#[test]
fn easy_never_exceeds_its_derived_call_budget() {
    let worst = worst_round();
    let target = beacon_place(&worst, "e_01");
    let (script, played) = play(worst.clone());
    let estimates = script
        .transcript
        .iter()
        .filter(|line| line.starts_with("estimate_route"))
        .count();
    assert!(
        estimates >= 30,
        "the candidates were cut at Easy's 30: {estimates}"
    );
    assert!(
        script
            .transcript
            .iter()
            .any(|line| line.starts_with("estimate_route")
                && line.contains("covering")
                && walks_to(line, target)),
        "a raid was weighed among them"
    );
    assert!(
        script
            .transcript
            .iter()
            .any(|line| line.starts_with("resolve_refs")),
        "the tap was probed"
    );
    assert_eq!(played.repairs, 4, "every repair was spent");
    assert_eq!(played.submitted, Submitted::Safe);
    assert!(played.ready);
    assert_eq!(
        played.calls,
        u32::try_from(script.transcript.len()).unwrap()
    );
    assert!(
        played.calls <= EASY_CALL_BUDGET,
        "{} calls against a budget of {EASY_CALL_BUDGET}",
        played.calls
    );
    // And the budget is the derivation, not a number sized to fit: this round
    // spends every term but one `submit_plan` (its own plan never qualified,
    // so only the safe one was submitted) and the stepping stones, since every
    // placement here has a site (`the_worst_stone_round_spends_every_term`
    // spends those), the Survey probe, since a fresh sighting is held, and
    // the last seal's one: the feed paged to its bound reaches no failed
    // step to read the carried seal back for; and the Sentry's, since a view
    // paged to its bound never completes, so no Sentry is asked for
    // (`a_qualifying_round_spends_every_sentry_call` spends those).
    assert_eq!(played.sentry, SentryRound::NotWanted);
    // Nor is the network, for the same reason (decisions-log item 270), nor
    // the House (M5's `study3`).
    assert_eq!(played.network, NetworkRound::NotWanted);
    assert_eq!(played.house, HouseRound::NotWanted);
    assert_eq!(
        played.calls,
        EASY_CALL_BUDGET
            - 1
            - STONE_CALLS
            - SURVEY_PROBE_CALLS
            - LAST_SEAL_CALLS
            - CORE_LIST_CALLS
            - SENTRY_CALLS
            - NETWORK_CALLS
            - HOUSE_CALLS
    );

    // The other worst branch: its own plan qualifies and is refused at submit.
    let mut refused = worst.clone();
    refused.verify = Verify::Qualifies;
    refused.accept_submit = false;
    let (script, played) = play(refused);
    assert_eq!(played.submitted, Submitted::Safe);
    assert_eq!(
        script
            .transcript
            .iter()
            .filter(|line| line.starts_with("submit_plan"))
            .count(),
        2
    );
    assert!(played.calls <= EASY_CALL_BUDGET);

    let (script, advice) = advise(worst);
    assert_eq!(
        advice.calls,
        u32::try_from(script.transcript.len()).unwrap()
    );
    assert!(
        advice.calls <= EASY_ADVISOR_CALL_BUDGET,
        "{} calls against an advisor budget of {EASY_ADVISOR_CALL_BUDGET}",
        advice.calls
    );
    assert_eq!(advice.calls, EASY_ADVISOR_CALL_BUDGET, "every term, spent");
}

/// A built-in seat ends by calling `set_ready` whatever else happened, so the
/// lobby's Ready can end a Lull (T19 PR 1's finding 6): even when every call
/// before it is refused.
#[test]
fn a_built_in_seat_says_ready_even_when_it_could_plan_nothing() {
    let mut refusing = Script::busy(0);
    refusing.refuse_everything = Some("INTERNAL");
    let (script, played) = play(refusing);
    assert_eq!(played.submitted, Submitted::Nothing);
    assert_eq!(
        script
            .transcript
            .last()
            .map(|line| line.split(' ').next().unwrap_or("")),
        Some("set_ready")
    );
}

// ---------------------------------------------------------------------------
// Names, not places
// ---------------------------------------------------------------------------

/// A seat's round, told plainly: Easy fills Hold & Build with the vent
/// it does not cover yet, **by name** in place of the template's description
/// (S1's targeting: Easy emits names), estimated as a `covering` waypoint
/// whose last leg is the site; it writes no walk (a `place_beacon` walks to
/// its site itself), fills the hold, and ends the route at the core with its
/// dig depth. Its note records the seed it did not use. The covered seam
/// offers no Mine goal; it is estimated once, as the guard post's site (a
/// Survey post stands already), and
/// the post is not placed, since nothing threatens the core.
#[test]
fn easy_names_the_vent_it_covers_and_writes_no_site_of_its_own() {
    // The busy seat without its uncovered seam, whose Mine beacon would
    // otherwise be worth more per second than the vent.
    let mut world = Script::busy(0);
    world.features.retain(|feature| feature.id != "seam_20_60");
    // A Survey post stands already, so none takes the share.
    world.survey_post = Some([34, 34, GROUND]);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{:#?}", script.transcript);
    assert!(
        script
            .transcript
            .iter()
            .any(|line| line.starts_with("estimate_route")
                && line.contains(r#""covering": { "feature_id": "vent_56_32" }"#)),
        "{:#?}",
        script.transcript
    );
    assert_eq!(
        script
            .transcript
            .iter()
            .filter(|line| line.starts_with("estimate_route") && line.contains("seam_36_34"))
            .count(),
        1,
        "the covered seam is the core's: no Mine goal, and one estimate, as the guard post's site"
    );
    let ops = composing_ops(&script.transcript);
    assert_eq!(
        op_value(
            &ops,
            "replace",
            "/declarative/route/0/place_beacon/at/covering"
        )
        .map(|value| compact(&value)),
        Some(compact(&read(r#"{"feature_id":"vent_56_32"}"#).unwrap())),
        "{ops:#?}"
    );
    assert!(
        op_value(&ops, "replace", "/declarative/route/1/hold/ms").is_some(),
        "the hold fills the share: {ops:#?}"
    );
    assert!(
        !ops.iter().any(|op| op
            .get("path")
            .and_then(text)
            .is_some_and(|path| path.contains("/move/") || path.ends_with("/voxel"))),
        "no walk and no voxel: {ops:#?}"
    );
    // The core's step opens the route: inserted at route 0 by the patch's
    // last operation, so no pointer before it moves.
    let last = ops.last().expect("an operation");
    assert_eq!(last.get("op").and_then(text), Some("add"));
    assert_eq!(
        last.get("path").and_then(text),
        Some("/declarative/route/0")
    );
    assert_eq!(
        last.get("value")
            .and_then(|step| step.get("label"))
            .and_then(text),
        Some("deepen_core")
    );
    let note = op_value(&ops, "replace", "/meta/note")
        .and_then(|value| text(&value).map(str::to_owned))
        .expect("the note");
    assert!(note.contains("seed 0x0000000000005eed"), "{note}");
    assert!(
        played
            .why
            .contains("A Build beacon covering the lean heat vent vent_56_32, at (46, 32, 11)"),
        "{}",
        played.why
    );
}

/// The composed route visits the core first, so every goal is estimated by
/// way of the core's anchor, and the walk from the commander to the core is
/// paid, with the step's interface time, out of Hold & Build's hold: a
/// commander 5 s further from its core leaves a hold 5 s shorter, and the
/// goal's own cost, which runs from the core, is the same.
#[test]
fn the_walk_to_the_core_is_estimated_and_paid_out_of_the_hold() {
    let near = || {
        let mut world = Script::busy(0);
        world.features.retain(|feature| feature.id != "seam_20_60");
        // A Survey post stands already, so none takes the share.
        world.survey_post = Some([34, 34, GROUND]);
        world
    };
    let hold_of = |world: Script| {
        let (script, played) = play(world);
        assert_eq!(played.submitted, Submitted::Own, "{:#?}", script.transcript);
        let estimate = script
            .transcript
            .iter()
            .find(|line| line.starts_with("estimate_route") && line.contains("vent_56_32"))
            .cloned()
            .expect("the vent estimated");
        let core_at = estimate.find(r#""beacon_id": "b_00""#);
        let vent_at = estimate.find("vent_56_32");
        assert!(
            core_at.is_some() && core_at < vent_at,
            "by way of the core: {estimate}"
        );
        let ops = composing_ops(&script.transcript);
        let hold = op_value(&ops, "replace", "/declarative/route/1/hold/ms")
            .and_then(|value| match value {
                Json::Number(n) => n.parse::<i64>().ok(),
                _ => None,
            })
            .expect("the hold, a number");
        (hold, played.why)
    };
    let (near_hold, near_why) = hold_of(near());
    let mut far = near();
    // Ten voxels further from the core (at 500 ms a voxel in the script).
    far.entities
        .iter_mut()
        .filter(|entity| entity.subtype == "commander")
        .for_each(|commander| commander.at = [32, 20, GROUND]);
    let (far_hold, far_why) = hold_of(far);
    assert_eq!(near_hold - far_hold, 5_000, "{near_hold} and {far_hold}");
    let cost = |why: &str| {
        why.split(" points for ")
            .nth(1)
            .map(|rest| rest.split(" of route").next().unwrap_or("").to_owned())
    };
    assert_eq!(cost(&near_why), cost(&far_why), "{near_why} / {far_why}");
}

/// A Hold & Build route whose goal fills the share leaves nothing for the
/// hold once the core's step is paid for: the hold is taken out, not left at
/// the template's own 30 s past the share.
#[test]
fn a_hold_with_nothing_left_for_it_is_taken_out() {
    let world = || {
        let mut world = Script::busy(0);
        world.features.retain(|feature| feature.id != "seam_20_60");
        // A Survey post stands already, so none takes the share.
        world.survey_post = Some([34, 34, GROUND]);
        world
    };
    let (script, _) = play(world());
    let ops = composing_ops(&script.transcript);
    let hold = op_value(&ops, "replace", "/declarative/route/1/hold/ms")
        .and_then(|value| match value {
            Json::Number(n) => n.parse::<i64>().ok(),
            _ => None,
        })
        .expect("the hold, a number");
    // The busy seat's segment fills 126 s; take the share down to 1 s less
    // than the goal, the core's walk and its interface time, so the goal
    // still fits and the hold has nothing.
    let fill = 126_000 - hold - 1_000;
    let mut tight = world();
    tight.segment_ms = (fill * 100).div_euclid(70) + 1;
    tight.remaining_ms = tight.segment_ms;
    let (script, played) = play(tight);
    assert_eq!(played.submitted, Submitted::Own, "{:#?}", script.transcript);
    let ops = composing_ops(&script.transcript);
    assert!(
        op_value(&ops, "replace", "/declarative/route/1/hold/ms").is_none(),
        "{ops:#?}"
    );
    assert!(
        ops.iter()
            .any(|op| op.get("op").and_then(text) == Some("remove")
                && op.get("path").and_then(text) == Some("/declarative/route/1")),
        "the hold step taken out: {ops:#?}"
    );
}

/// The advisor suggests the same name for Hold & Build's covering page, and
/// the hold; and Expand & Mine's covering page names the seam it does not
/// cover yet.
#[test]
fn the_advisor_suggests_names_for_the_covering_pages() {
    let (_, advice) = advise(Script::busy(1));
    let page = |template: &str| {
        advice
            .suggestions
            .iter()
            .find(|suggestion| suggestion.template_id == template)
            .unwrap_or_else(|| panic!("a {template} suggestion"))
            .parameters
            .iter()
            .map(|value| (value.pointer.clone(), value.value.clone()))
            .collect::<Vec<(String, String)>>()
    };
    let hold = page("hold_and_build");
    assert_eq!(
        hold.first(),
        Some(&(
            String::from("/declarative/route/0/place_beacon/at/covering"),
            String::from(r#"{"feature_id":"vent_56_32"}"#)
        ))
    );
    assert_eq!(
        hold.get(1).map(|(pointer, _)| pointer.as_str()),
        Some("/declarative/route/1/hold/ms")
    );
    assert_eq!(
        page("expand_and_mine"),
        [(
            String::from("/declarative/route/0/place_beacon/at/covering"),
            String::from(r#"{"feature_id":"seam_20_60"}"#)
        )]
    );
}

/// Spec section 14: "compose visit goals by greedy insertion by utility per
/// second until the route fills its target share of the segment". Two seams
/// the seat does not cover and money for two beacons: the second is inserted
/// as one more copy of the place step, named and numbered, before the walk
/// home. Money for one: it is not.
#[test]
fn easy_inserts_goals_greedily_while_the_share_and_the_treasury_allow() {
    let mut rich = Script::new(0);
    for (anchor, site) in [([40, 30], [36, 30, GROUND]), ([24, 30], [28, 30, GROUND])] {
        let mut seam = Feature::new("seam", "rich", anchor);
        seam.site = Some(site);
        rich.features.push(seam);
    }
    rich.treasury = 500;
    let (script, played) = play(rich.clone());
    assert_eq!(played.submitted, Submitted::Own);
    let ops = composing_ops(&script.transcript);
    let inserted = op_value(&ops, "add", "/declarative/route/1").expect("one more step");
    assert_eq!(
        inserted.get("label").and_then(text),
        Some("place_mine_2"),
        "{ops:#?}"
    );
    assert!(
        compact(&inserted).contains(r#""covering": { "feature_id": "seam_"#),
        "{ops:#?}"
    );

    let mut poor = rich;
    poor.treasury = 100;
    let (script, _) = play(poor);
    assert!(
        op_value(
            &composing_ops(&script.transcript),
            "add",
            "/declarative/route/1"
        )
        .is_none(),
        "one beacon's worth of money, one seam"
    );
}

/// A feature no site covers -- `estimate_route` refuses its `covering`
/// waypoint -- offers no goal; a feature the seat covers already offers no
/// placement. With every vent within reach covered, Hold & Build's page says
/// so and suggests nothing.
#[test]
fn a_covered_or_uncoverable_vent_offers_no_placement_and_the_page_says_why() {
    let mut uncoverable = Script::new(1);
    let mut vent = Feature::new("vent", "lean", [56, 32]);
    vent.site = None;
    uncoverable.features.push(vent);
    let (script, played) = play(uncoverable);
    assert_eq!(played.submitted, Submitted::Safe, "{played:#?}");
    assert!(
        script
            .transcript
            .iter()
            .any(|line| line.starts_with("estimate_route") && line.contains("vent_56_32")),
        "it was asked"
    );

    let mut covered = Script::new(1);
    let mut vent = Feature::new("vent", "lean", [40, 32]);
    vent.covered = true;
    covered.features.push(vent);
    let (_, advice) = advise(covered);
    let page = advice
        .suggestions
        .iter()
        .find(|suggestion| suggestion.template_id == "hold_and_build")
        .expect("a Hold & Build suggestion");
    assert!(page.parameters.is_empty(), "{page:#?}");
    assert!(
        page.why
            .contains("Every heat vent within reach is inside a sphere of yours already"),
        "{}",
        page.why
    );
}

/// Twelve covered vents inside `beacon`'s sphere, each `on` reading from it.
fn twelve_taps(beacon: &str, at: [i32; 2]) -> Script {
    let mut world = Script::new(0);
    if beacon != "b_00" {
        world.beacons.push(Beacon {
            id: beacon.to_owned(),
            at: [at[0], at[1], GROUND],
            owner: 0,
            core: false,
            powered: true,
            priority: "normal",
        });
    }
    for n in 0..12 {
        let mut vent = Feature::new("vent", "standard", [at[0] - 6 + n, at[1] - 2]);
        vent.covered = true;
        world.on_reads.insert((beacon.to_owned(), vent.id.clone()));
        world.features.push(vent);
    }
    world
}

/// The QUICK verifies of the tap probe in a transcript.
fn probe_verifies(transcript: &[String]) -> usize {
    transcript
        .iter()
        .filter(|line| line.starts_with("verify_plan") && line.contains("Easy's tap probe"))
        .count()
}

/// **The tap probe asks about every pair not yet answered and reads the
/// report's `left_out`** (S3's `vcap` and `leftout`): it holds no copy of the
/// verifier's cap. Twelve pairs at a beacon off the Build mandate: at a cap of
/// 4 the first verify lists four `E0503`s and says it left eight out, the
/// next asks from the fifth pair, and so on, three verifies in all; at a cap
/// of 5, three; at 12, one; at 2, six. Every pair is refused, never read as
/// legal past the cap. On the mandate no `E0503` is raised and one verify
/// answers all twelve.
#[test]
fn the_tap_probe_reads_left_out_and_asks_again_from_the_first_unanswered_pair() {
    assert_eq!(
        TAP_PROBE_VERIFIES,
        EASY_CANDIDATES.div_ceil(TAP_PROBE_LISTED_FLOOR)
    );
    for (cap, verifies) in [(4_usize, 3_usize), (5, 3), (12, 1), (13, 1), (2, 6)] {
        let mut off = twelve_taps("b_02", [32, 60]);
        off.cap = cap;
        let (script, played) = play(off);
        assert_eq!(
            probe_verifies(&script.transcript),
            verifies,
            "a cap of {cap}"
        );
        assert_eq!(
            played.taps_unread, None,
            "a cap of {cap}: every pair answered"
        );
        assert!(
            !beacon_estimated(&script.transcript),
            "a cap of {cap}: a pair the cap left out was read as legal: {:#?}",
            script.transcript
        );
    }
    let (script, _) = play(twelve_taps("b_00", [32, 42]));
    assert_eq!(probe_verifies(&script.transcript), 1);
    assert!(beacon_estimated(&script.transcript));
}

/// The second verify asks from the pair after the last `E0503` the first
/// listed: its probe holds the eight pairs the first left unanswered.
#[test]
fn the_next_verify_asks_from_the_pair_after_the_last_listed_e0503() {
    let (script, _) = play(twelve_taps("b_02", [32, 60]));
    let probes: Vec<&String> = script
        .transcript
        .iter()
        .filter(|line| line.starts_with("verify_plan") && line.contains("Easy's tap probe"))
        .collect();
    let steps = |line: &str| line.matches("add_build_target").count();
    assert_eq!(
        probes.iter().map(|line| steps(line)).collect::<Vec<_>>(),
        vec![12, 8, 4],
        "{probes:#?}"
    );
}

/// A refusal of any verify leaves no tap, and asks no further; so does a
/// report that names a step its verify does not hold, a report that says it
/// left an `E0503` out and lists none, and a probe that spent its verifies
/// with an `E0503` still left out; each says why (`Played::taps_unread`),
/// never a silent "no tap". A report listing each `E0503` twice is still
/// read right.
#[test]
fn a_probe_that_cannot_say_leaves_no_tap_and_says_why() {
    let legal = twelve_taps("b_00", [32, 42]);
    let mut refused = twelve_taps("b_02", [32, 60]);
    refused.quick_fault = QuickFault::Refuse(2);
    let (script, played) = play(refused);
    assert_eq!(probe_verifies(&script.transcript), 2);
    assert!(
        !beacon_estimated(&script.transcript),
        "a refused verify still tapped"
    );
    assert!(
        matches!(&played.taps_unread, Some(TapsUnread::Refused(refusal)) if refusal.method == "verify_plan"),
        "{:?}",
        played.taps_unread
    );

    let mut past = legal;
    past.quick_fault = QuickFault::PastThePart;
    let (script, played) = play(past);
    assert_eq!(probe_verifies(&script.transcript), 1);
    assert!(
        !beacon_estimated(&script.transcript),
        "a stray E0503 still tapped"
    );
    assert_eq!(
        played.taps_unread,
        Some(TapsUnread::StepPastThePart {
            part: 0,
            path: String::from("/declarative/route/99/interface/rows/0/add_build_target"),
        })
    );

    // A cap of none: the report leaves every E0503 out and lists none.
    let mut none = twelve_taps("b_02", [32, 60]);
    none.cap = 0;
    let (script, played) = play(none);
    assert_eq!(probe_verifies(&script.transcript), 1);
    assert!(!beacon_estimated(&script.transcript));
    assert_eq!(
        played.taps_unread,
        Some(TapsUnread::LeftOutWithNoneListed { part: 0 })
    );

    // A cap of one: twelve pairs need twelve verifies, past the budget.
    let mut spent = twelve_taps("b_02", [32, 60]);
    spent.cap = 1;
    let (script, played) = play(spent);
    assert_eq!(
        probe_verifies(&script.transcript),
        usize::try_from(TAP_PROBE_VERIFIES).unwrap()
    );
    assert!(!beacon_estimated(&script.transcript));
    assert_eq!(
        played.taps_unread,
        Some(TapsUnread::Spent {
            answered: usize::try_from(TAP_PROBE_VERIFIES).unwrap(),
            pairs: 12,
        })
    );

    // A `left_out` that is not a list, or an entry whose code is not text, is
    // an answer the probe cannot read (S3's `leftout`, fix pass 1): refused
    // as MALFORMED, no tap.
    for fault in [QuickFault::LeftOutNotAList, QuickFault::LeftOutCodeNotText] {
        let mut malformed = twelve_taps("b_02", [32, 60]);
        malformed.quick_fault = fault;
        let (script, played) = play(malformed);
        assert_eq!(probe_verifies(&script.transcript), 1);
        assert!(!beacon_estimated(&script.transcript));
        assert!(
            matches!(&played.taps_unread, Some(TapsUnread::Refused(refusal)) if refusal.method == "verify_plan" && refusal.code == "MALFORMED"),
            "{:?}",
            played.taps_unread
        );
    }

    let mut twice = twelve_taps("b_02", [32, 60]);
    twice.quick_fault = QuickFault::Twice;
    let (script, played) = play(twice);
    assert_eq!(played.taps_unread, None, "a doubled E0503 is read right");
    assert!(!beacon_estimated(&script.transcript));
    // Four rows answer two pairs a verify: six verifies.
    assert_eq!(probe_verifies(&script.transcript), 6);
}

/// The register's S1-15 (decision 14): a vent the seat covers, inside the
/// sphere of an existing own beacon on the Build mandate, is a tap -- one
/// interface step adding a Generator `on` the vent by name to that beacon's
/// list. The gateway is asked twice before anything is estimated: whether
/// the `on` reads from that beacon (`resolve_refs`) and whether the beacon
/// is on the Build mandate (a QUICK verify: no `E0503`).
#[test]
fn a_covered_vent_inside_a_build_beacons_sphere_is_tapped_by_name() {
    let mut tap = Script::new(0);
    let mut vent = Feature::new("vent", "rich", [40, 40]);
    vent.covered = true;
    tap.features.push(vent);
    tap.on_reads
        .insert((String::from("b_00"), String::from("vent_40_40")));
    let (script, played) = play(tap.clone());
    assert_eq!(played.submitted, Submitted::Own, "{:#?}", script.transcript);
    let all = methods(&script.transcript);
    let resolve = all.iter().position(|method| *method == "resolve_refs");
    let estimate = all.iter().position(|method| *method == "estimate_route");
    assert!(
        resolve.is_some() && resolve < estimate,
        "probed before it was estimated: {all:?}"
    );
    let ops = composing_ops(&script.transcript);
    let step = op_value(&ops, "replace", "/declarative/route/0").expect("the place step replaced");
    assert_eq!(step.get("label").and_then(text), Some("add_generator"));
    assert_eq!(
        compact(step.get("interface").unwrap()),
        compact(
            &read(
                r#"{"beacon":{"beacon_id":"b_00"},"rows":[{"add_build_target":{"target":{"blueprint_id":"generator","anchor":{"on":{"feature_id":"vent_40_40"}}}}}]}"#
            )
            .unwrap()
        )
    );
    assert!(
        played
            .why
            .contains("added on site to the Build list of b_00"),
        "{}",
        played.why
    );

    // Not on the Build mandate: the verifier's E0503, so no tap.
    let mut mine = tap.clone();
    mine.build_beacons.clear();
    let (script, played) = play(mine);
    assert_eq!(
        played.submitted,
        Submitted::Safe,
        "{:#?}",
        script.transcript
    );
    assert!(!beacon_estimated(&script.transcript));

    // The `on` does not read from that beacon: no tap.
    let mut unread = tap.clone();
    unread.on_reads.clear();
    let (script, played) = play(unread);
    assert_eq!(played.submitted, Submitted::Safe);
    assert!(!beacon_estimated(&script.transcript));

    // A QUICK verify that answers no report cannot say no E0503 was raised:
    // read as a refusal, so no tap (fail closed, as a refused call is).
    let mut unreported = tap;
    unreported.verify = Verify::QuickUnreported;
    let (script, played) = play(unreported);
    assert_eq!(
        played.submitted,
        Submitted::Safe,
        "{:#?}",
        script.transcript
    );
    assert!(!beacon_estimated(&script.transcript));
}

/// The shed order's last tie is the beacon's number, as the sim's row id
/// orders it, not its name's text: of three lit NORMAL beacons equally far
/// from the core, `b_99` and `b_100` are next to shed and raised, and
/// `b_101` is not (by text, `b_100` and `b_101` would sort before `b_99`).
#[test]
fn the_shed_orders_last_tie_is_the_beacons_number() {
    let mut script = Script::new(1);
    script.supply = 10;
    script.draw = 11;
    for (id, at, ms) in [
        ("b_99", [40, 32, GROUND], 3_000),
        ("b_100", [24, 32, GROUND], 2_000),
        ("b_101", [32, 40, GROUND], 1_000),
    ] {
        script.beacons.push(Beacon {
            id: id.to_owned(),
            at,
            owner: 1,
            core: false,
            powered: true,
            priority: "normal",
        });
        script.to_beacon_ms.insert(id.to_owned(), ms);
    }
    let (script, _) = advise(script);
    assert_eq!(
        safe_labels(&script.transcript),
        ["to_safety", "raise_b_100", "raise_b_99", "deepen_core"]
    );
}

/// The register's S1-14 as decision 14 reads it: a placed beacon adds no
/// draw (net zero through its own key-core), so no goal is charged a kW
/// shortfall. A seat whose supply only just carries its draw scores the same
/// vent and the same seam for the same points as a seat with supply to
/// spare.
#[test]
fn a_placed_beacon_is_charged_no_draw_however_tight_the_grid() {
    let points = |supply: i64, draw: i64| {
        let mut world = Script::busy(1);
        world.supply = supply;
        world.draw = draw;
        let (_, advice) = advise(world);
        [
            why_of(&advice, "hold_and_build"),
            why_of(&advice, "expand_and_mine"),
        ]
        .map(|why| {
            why.split(": ")
                .find(|part| part.contains(" points for "))
                .map_or_else(|| panic!("a scored why: {why}"), str::to_owned)
        })
    };
    let spare = points(10, 4);
    let tight = points(10, 10);
    assert_eq!(spare, tight);
}

/// The core's dig depth is Expand & Mine's own value for a new Mine beacon
/// ([`CORE_DIG_MAX_DEPTH`]'s doc says the two agree): the template's declared
/// `dig_max_depth`, read from the library as the gateway declares it.
#[test]
fn the_cores_dig_depth_is_expand_and_mines_own() {
    let (_, declared) = template("expand_and_mine").expect("the template");
    let own = declared
        .iter()
        .find(|(pointer, _)| pointer.ends_with("/mine/dig_max_depth"))
        .map(|(_, value)| value.clone())
        .expect("a declared dig depth");
    assert_eq!(own, CORE_DIG_MAX_DEPTH.to_string());
}

/// `estimate_route`'s `Leg.to` is a `gp.v1.Location` as declared; `main`
/// wrote a bare voxel until T17 fixed it. Easy reads both, and plays the same
/// round from either.
#[test]
fn a_leg_is_read_in_the_declared_shape_and_the_bare_one() {
    let declared = Script::busy(1);
    let mut bare = declared.clone();
    bare.bare_legs = true;
    let (a, played_a) = play(declared);
    let (b, played_b) = play(bare);
    assert_eq!(a.transcript, b.transcript);
    assert_eq!(played_a, played_b);
    assert_eq!(played_a.submitted, Submitted::Own);
}

// ---------------------------------------------------------------------------
// The guard post: Defend and the threat estimate under Easy (S2's `oprd`)
// ---------------------------------------------------------------------------

/// The patched text's template: the `template_id` of the instantiate the
/// composing patch was applied to, read as the last instantiate before it.
fn composed_template(transcript: &[String]) -> String {
    let at = transcript
        .iter()
        .position(|line| line.starts_with("patch_plan "))
        .expect("a composing patch");
    let earlier = transcript.get(..at).expect("the lines before it");
    // Every template is instantiated once with its own values before the
    // composition; the composed one is named by the patch's own note.
    let ops = composing_ops(transcript);
    let note = op_value(&ops, "replace", "/meta/note")
        .or_else(|| op_value(&ops, "add", "/meta/note"))
        .and_then(|note| text(&note).map(str::to_owned))
        .expect("the patch writes the note");
    assert!(
        earlier
            .iter()
            .any(|line| line.starts_with("instantiate_template")),
        "the templates were declared first"
    );
    note
}

/// Two raiders of seat 1 inside the core's sphere: the threat decision 12's
/// model scores a guard post on.
fn threaten(world: &mut Script) {
    for (n, at) in [[30, 28, GROUND], [34, 28, GROUND]].into_iter().enumerate() {
        world.entities.push(Entity {
            id: format!("u_9{n}"),
            kind: "unit",
            subtype: "raider",
            owner: 1,
            at,
        });
    }
}

/// A Survey post of the seat's own standing beside its core, so its scouts
/// are out and its round sends no more: every shipped doctrine funds the post
/// ahead of its pool, and a round raises one post beside the core
/// ([`easy_posts_a_scout_before_the_pool_on_an_empty_picture`]).
fn scouts_already_out(world: &mut Script) {
    world.survey_post = Some([34, 34, GROUND]);
}

/// Spec section 14 and decision 12: with armed enemies in sight inside its
/// core's sphere, and its scouts out, Easy adds a Defend guard on its commander -- the Defend the
/// Core template's place step, naming the seam its core covers, inserted
/// right after the core's own step and ahead of the round's goal.
#[test]
fn easy_adds_a_guard_post_when_armed_enemies_are_by_its_core() {
    let mut world = Script::busy(0);
    world.round = 2;
    threaten(&mut world);
    scouts_already_out(&mut world);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{:#?}", script.transcript);
    let ops = composing_ops(&script.transcript);
    let adds: Vec<&Json> = ops
        .iter()
        .filter(|op| {
            op.get("op").and_then(text) == Some("add")
                && op.get("path").and_then(text) == Some("/declarative/route/0")
        })
        .collect();
    assert_eq!(adds.len(), 2, "the guard's step, then the core's: {ops:#?}");
    let guard = adds
        .first()
        .and_then(|op| op.get("value"))
        .expect("the guard's step");
    assert_eq!(guard.get("label").and_then(text), Some("place_guard"));
    let covering = pointer_get(guard, "/place_beacon/at/covering/feature_id").and_then(text);
    assert_eq!(
        covering,
        Some("seam_36_34"),
        "the seam the core covers, by name"
    );
    let protect = pointer_get(guard, "/place_beacon/initial/mandate/defend/protect")
        .map(compact)
        .expect("a protect list");
    assert!(protect.contains("my_commander"), "{protect}");
    let deepen = adds
        .get(1)
        .and_then(|op| op.get("value"))
        .and_then(|step| step.get("label"))
        .and_then(text);
    assert_eq!(deepen, Some("deepen_core"));
    let note = composed_template(&script.transcript);
    assert!(
        note.contains("It guards because the enemies in sight inside your core's sphere"),
        "{note}"
    );
}

/// With nothing else worth a beacon, the guard post is the round: the Defend
/// the Core template, its description replaced by the seam's name.
#[test]
fn a_guard_post_alone_fills_the_defend_template() {
    let mut world = Script::new(0);
    let mut start = Feature::new("seam", "standard", [36, 34]);
    start.covered = true;
    world.features.push(start);
    world.round = 3;
    threaten(&mut world);
    scouts_already_out(&mut world);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{:#?}", script.transcript);
    let ops = composing_ops(&script.transcript);
    let covering = op_value(
        &ops,
        "replace",
        "/declarative/route/1/place_beacon/at/covering",
    )
    .map(|value| compact(&value));
    assert_eq!(
        covering.as_deref(),
        Some(r#"{ "feature_id": "seam_36_34" }"#),
        "{}",
        compact(&Json::Array(ops.clone()))
    );
    let note = composed_template(&script.transcript);
    assert!(note.contains("A Defend beacon beside the core"), "{note}");
}

/// Decision 12's threat estimate scores the post: armed enemies the view shows
/// inside the core's sphere, by their weapons' damage per second from the
/// rules rows, place it; unarmed ones do not.
#[test]
fn armed_enemies_inside_the_cores_sphere_place_a_guard_post_and_unarmed_ones_do_not() {
    let armed = |subtype: &'static str| {
        let mut world = Script::busy(0);
        scouts_already_out(&mut world);
        for (n, at) in [[30, 28, GROUND], [34, 28, GROUND]].into_iter().enumerate() {
            world.entities.push(Entity {
                id: format!("u_9{n}"),
                kind: "unit",
                subtype,
                owner: 1,
                at,
            });
        }
        let (script, _) = play(world);
        compact(&Json::Array(composing_ops(&script.transcript))).contains("place_guard")
    };
    assert!(armed("raider"), "two raiders by the core: a guard post");
    assert!(!armed("scout"), "two scouts are unarmed: no guard post");
}

/// The advisor offers the guard post's site to the wizard's Defend the Core
/// page by name, whether or not Easy would place it this round.
#[test]
fn the_advisor_suggests_the_guard_posts_seam_by_name() {
    let (_, advice) = advise(Script::busy(0));
    let defend = advice
        .suggestions
        .iter()
        .find(|suggestion| suggestion.template_id == "defend_the_core")
        .expect("a Defend the Core suggestion");
    assert!(
        defend.parameters.iter().any(|value| value.pointer
            == "/declarative/route/1/place_beacon/at/covering"
            && value.value == r#"{"feature_id":"seam_36_34"}"#),
        "{defend:#?}"
    );
    assert!(
        defend
            .why
            .ends_with("No threat is in sight inside your core's sphere."),
        "{}",
        defend.why
    );
}

/// Posts never stack: with a Defend beacon already standing inside the
/// core's sphere, no second post is weighed, even under threat.
#[test]
fn a_post_already_beside_the_core_is_not_placed_again() {
    let mut world = Script::busy(0);
    world.round = 2;
    threaten(&mut world);
    world.defend_post = Some([34, 34, GROUND]);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own);
    assert_eq!(
        script
            .transcript
            .iter()
            .filter(|line| line.starts_with("estimate_route") && line.contains("seam_36_34"))
            .count(),
        1,
        "no guard site is estimated: the seam's one estimate is the Survey post's"
    );
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.starts_with("patch_plan") && line.contains("place_guard")),
        "no guard post is placed"
    );
}

/// A seat with its starting seam covered and nothing else to place, and the
/// enemy beacon `e_01` it saw 20 s ago, 40 voxels north of its core.
fn raid_world() -> Script {
    let mut world = Script::new(0);
    let mut start = Feature::new("seam", "standard", [36, 34]);
    start.covered = true;
    world.features.push(start);
    world.beacons.push(Beacon {
        id: String::from("e_01"),
        at: [32, 72, GROUND],
        owner: 1,
        core: false,
        powered: false,
        priority: "",
    });
    world.sighting_ages.insert(String::from("e_01"), 20_000);
    world
}

/// The raid's target, staging and post seam, as the composing patch writes
/// them into the Raid template's place step.
fn raid_ops(transcript: &[String]) -> (Option<String>, Option<String>, Option<String>) {
    let ops = composing_ops(transcript);
    let at = |pointer: &str| {
        op_value(
            &ops,
            "replace",
            &format!("/declarative/route/1/place_beacon/{pointer}"),
        )
        .map(|value| compact(&value))
    };
    (
        at("initial/mandate/attack/target"),
        at("initial/mandate/attack/staging"),
        at("at/covering"),
    )
}

/// S2's `opra`: an enemy beacon the seat saw inside the reach window is
/// raided by its `e_NN`, from an Attack beacon covering the seam beside the
/// core, its raiders staged at the site the estimate answered.
#[test]
fn easy_raids_the_nearest_enemy_beacon_it_knows_of_by_name() {
    let (script, played) = play(raid_world());
    assert_eq!(played.submitted, Submitted::Own, "{:#?}", script.transcript);
    let (target, staging, covering) = raid_ops(&script.transcript);
    assert_eq!(
        target.as_deref(),
        Some(r#"{ "beacon": { "beacon_id": "e_01" } }"#)
    );
    assert_eq!(
        covering.as_deref(),
        Some(r#"{ "feature_id": "seam_36_34" }"#)
    );
    // The scripted site of a `covering` waypoint is four voxels west of the
    // seam's anchor.
    assert_eq!(
        staging,
        Some(format!(r#"{{ "x": 32, "y": 34, "z": {GROUND} }}"#))
    );
    let note = composed_template(&script.transcript);
    assert!(note.contains("raid the enemy beacon e_01"), "{note}");
}

/// Decisions-log item 278: Easy raids a beacon whose sighting is older than
/// `verifier.reach_memory_ms` not by name (the Ledger's `E0418` refused that
/// until M7's `reach1`, and Easy keeps the rule as its own) but, once a
/// Survey post stands beside the core, as the place the seat last saw it, a
/// voxel, which needs no fresh sighting. No estimate
/// names the beacon, and the note says where and why.
#[test]
fn a_stale_sighting_is_raided_as_the_place_it_was_seen() {
    let mut world = raid_world();
    world.sighting_ages.insert(String::from("e_01"), 180_001);
    world.survey_post = Some([34, 34, GROUND]);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{:#?}", script.transcript);
    assert_eq!(
        raid_ops(&script.transcript).0,
        Some(format!(
            r#"{{ "voxel": {{ "x": 32, "y": 72, "z": {GROUND} }} }}"#
        ))
    );
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.starts_with("estimate_route") && line.contains("e_01")),
        "{:#?}",
        script.transcript
    );
    let note = composed_template(&script.transcript);
    assert!(
        note.contains("the place your scouts last saw the enemy beacon e_01"),
        "{note}"
    );
}

/// A fresh sighting is raided by name before any stale one, however much
/// nearer the stale one is; of two stale ones, the nearer is the place
/// raided, though the further one's name is the lower.
#[test]
fn a_fresh_sighting_outranks_a_stale_one_and_the_nearest_stale_is_raided() {
    let with_far = |far_age: i64| {
        let mut world = raid_world();
        world.sighting_ages.insert(String::from("e_01"), 180_001);
        world.survey_post = Some([34, 34, GROUND]);
        world.beacons.push(Beacon {
            id: String::from("e_00"),
            at: [32, 100, GROUND],
            owner: 1,
            core: false,
            powered: false,
            priority: "",
        });
        world.sighting_ages.insert(String::from("e_00"), far_age);
        world
    };
    let (script, _) = play(with_far(20_000));
    assert_eq!(
        raid_ops(&script.transcript).0.as_deref(),
        Some(r#"{ "beacon": { "beacon_id": "e_00" } }"#),
        "{:#?}",
        script.transcript
    );
    let (script, _) = play(with_far(200_000));
    assert_eq!(
        raid_ops(&script.transcript).0,
        Some(format!(
            r#"{{ "voxel": {{ "x": 32, "y": 72, "z": {GROUND} }} }}"#
        ))
    );
}

/// Another seat's beacon with no sighting age is an answer the operator
/// cannot tell fresh from stale: the round is not read, and ready is said.
#[test]
fn an_enemy_beacon_with_no_sighting_age_is_a_round_not_read() {
    let mut world = raid_world();
    world.ageless.insert(String::from("e_01"));
    let (_, played) = play(world);
    assert_eq!(
        played.refused.map(|refused| refused.code).as_deref(),
        Some("MALFORMED")
    );
    assert!(played.ready);
}

/// Spec section 14: Easy "scores enemy-commander raids like any other
/// target". One rule weighs both kinds, so the threat in sight beside a
/// target costs a commander what it costs a beacon: whichever of the two is
/// defended by two raiders loses to the undefended one, the nearer or not.
#[test]
fn an_enemy_commander_is_raided_by_its_seat_and_scored_like_a_beacon() {
    let raided = |defended: [i32; 3]| {
        let mut world = raid_world();
        world.entities.push(Entity {
            id: String::from("u_7"),
            kind: "unit",
            subtype: "commander",
            owner: 1,
            at: [62, 40, GROUND],
        });
        for (n, dx) in [-2, 2].into_iter().enumerate() {
            let [x, y, z] = defended;
            world.entities.push(Entity {
                id: format!("u_8{n}"),
                kind: "unit",
                subtype: "raider",
                owner: 1,
                at: [x + dx, y, z],
            });
        }
        let (script, played) = play(world);
        assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
        raid_ops(&script.transcript).0
    };
    assert_eq!(
        raided([32, 72, GROUND]).as_deref(),
        Some(r#"{ "enemy_commander": { "seat": 1 } }"#),
        "the beacon is defended: the commander, by its seat"
    );
    assert_eq!(
        raided([62, 40, GROUND]).as_deref(),
        Some(r#"{ "beacon": { "beacon_id": "e_01" } }"#),
        "the commander is defended: the beacon, though it is further"
    );
}

/// Two enemy commanders the same distance from the core: ties go to the
/// lowest seat (the owner's answer of 2026-10-26), as the sim's hunt breaks
/// them.
#[test]
fn a_tie_between_two_commanders_goes_to_the_lowest_seat() {
    let mut world = raid_world();
    scouts_already_out(&mut world);
    world.sighting_ages.insert(String::from("e_01"), 180_001);
    for (owner, x) in [(2, 62), (1, 2)] {
        world.entities.push(Entity {
            id: format!("u_{owner}"),
            kind: "unit",
            subtype: "commander",
            owner,
            at: [x, 32, GROUND],
        });
    }
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{:#?}", script.transcript);
    assert_eq!(
        raid_ops(&script.transcript).0.as_deref(),
        Some(r#"{ "enemy_commander": { "seat": 1 } }"#)
    );
}

/// The advisor offers the nearest raid to the wizard's Raid an Enemy Beacon
/// page: its post seam, its target by name and its staging at the post's
/// site.
#[test]
fn the_advisor_suggests_the_nearest_raid_by_name() {
    let (_, advice) = advise(raid_world());
    let raid = advice
        .suggestions
        .iter()
        .find(|suggestion| suggestion.template_id == "raid_an_enemy_beacon")
        .expect("a Raid an Enemy Beacon suggestion");
    let value = |pointer: &str| {
        raid.parameters
            .iter()
            .find(|value| value.pointer == format!("/declarative/route/1/place_beacon/{pointer}"))
            .map(|value| value.value.clone())
    };
    assert_eq!(
        value("initial/mandate/attack/target").as_deref(),
        Some(r#"{"beacon":{"beacon_id":"e_01"}}"#),
        "{raid:#?}"
    );
    assert_eq!(
        value("initial/mandate/attack/staging"),
        Some(format!(r#"{{"x":32,"y":34,"z":{GROUND}}}"#))
    );
    assert_eq!(
        value("at/covering").as_deref(),
        Some(r#"{"feature_id":"seam_36_34"}"#)
    );
    // With nothing known, the template's own values stand and the why says
    // what a raid needs.
    let (_, advice) = advise(Script::busy(0));
    let raid = advice
        .suggestions
        .iter()
        .find(|suggestion| suggestion.template_id == "raid_an_enemy_beacon")
        .expect("a Raid an Enemy Beacon suggestion");
    assert!(raid.parameters.is_empty(), "{raid:#?}");
    assert!(raid.why.contains("No raid was weighed"), "{}", raid.why);
}

/// A raid's price counts the raiders the Raid template's own launch waits
/// for, so [`RAID_FORCE_SIZE`] is that template's `force_size`.
#[test]
fn the_raid_force_is_the_templates_own() {
    let (text, _) = template("raid_an_enemy_beacon").expect("the Raid template");
    let body = read(&strip_comments(&text)).expect("it reads");
    let force = pointer_get(
        &body,
        "/declarative/route/1/place_beacon/initial/mandate/attack/launch/force_size",
    )
    .map(compact);
    assert_eq!(force, Some(RAID_FORCE_SIZE.to_string()));
}

/// Easy's raid is a fixed target, so it seals `retarget: NONE` where the
/// template's own value is `NEAREST_KNOWN` (spec section 14: Easy's
/// selectors are "Fixed only", and retargeting is a rule of Normal's).
#[test]
fn easy_seals_its_raid_with_no_retarget() {
    let (script, _) = play(raid_world());
    let ops = composing_ops(&script.transcript);
    assert_eq!(
        op_value(
            &ops,
            "replace",
            "/declarative/route/1/place_beacon/initial/mandate/attack/retarget"
        )
        .map(|value| compact(&value))
        .as_deref(),
        Some(r#""NONE""#)
    );
}

/// The ruled sequence stays first (spec section 14; decisions-log items
/// 154 (2) and 278): with only a stale sighting and no Survey post beside
/// the core, the post is placed and the last-seen place is not raided; the
/// advisor, which never probes for a Survey post, fills no such raid.
#[test]
fn a_stale_sighting_with_no_survey_post_places_the_post_and_raids_nothing() {
    let mut world = raid_world();
    world.sighting_ages.insert(String::from("e_01"), 180_001);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{:#?}", script.transcript);
    assert_eq!(
        raid_ops(&script.transcript).0,
        None,
        "{:#?}",
        script.transcript
    );
    assert!(
        survey_step(&script.transcript).is_some(),
        "{:#?}",
        script.transcript
    );
    let mut advised = raid_world();
    advised.sighting_ages.insert(String::from("e_01"), 180_001);
    advised.survey_post = Some([34, 34, GROUND]);
    let (_, advice) = advise(advised);
    let raid = advice
        .suggestions
        .iter()
        .find(|suggestion| suggestion.template_id == "raid_an_enemy_beacon")
        .expect("the Raid page is always offered");
    assert!(raid.parameters.is_empty(), "{raid:#?}");
}

/// The window's edge is inside it: a sighting exactly `reach_memory_ms` old
/// is raided by name, as the Ledger takes it silently; one a millisecond older is raided
/// only as the place it was seen, once a Survey post stands
/// (`a_stale_sighting_is_raided_as_the_place_it_was_seen`).
#[test]
fn a_sighting_at_the_windows_edge_is_raided() {
    let mut world = raid_world();
    world.sighting_ages.insert(String::from("e_01"), 180_000);
    let (script, _) = play(world);
    assert_eq!(
        raid_ops(&script.transcript).0.as_deref(),
        Some(r#"{ "beacon": { "beacon_id": "e_01" } }"#)
    );
}

/// A sighting age below zero is no age: the round is not read.
#[test]
fn a_negative_sighting_age_is_a_round_not_read() {
    let mut world = raid_world();
    world.sighting_ages.insert(String::from("e_01"), -1);
    let (_, played) = play(world);
    assert_eq!(
        played.refused.map(|refused| refused.code).as_deref(),
        Some("MALFORMED")
    );
}

/// "Nearest": of two fresh enemy beacons, the nearer the core is raided, and
/// one no route reaches is dropped for the next.
#[test]
fn the_nearest_reachable_enemy_beacon_is_raided() {
    let with_far = || {
        let mut world = raid_world();
        world.beacons.push(Beacon {
            id: String::from("e_02"),
            at: [32, 100, GROUND],
            owner: 1,
            core: false,
            powered: false,
            priority: "",
        });
        world
    };
    let (script, _) = play(with_far());
    assert_eq!(
        raid_ops(&script.transcript).0.as_deref(),
        Some(r#"{ "beacon": { "beacon_id": "e_01" } }"#)
    );
    let mut cut_off = with_far();
    cut_off.unreachable.insert(String::from("e_01"));
    let (script, _) = play(cut_off);
    assert_eq!(
        raid_ops(&script.transcript).0.as_deref(),
        Some(r#"{ "beacon": { "beacon_id": "e_02" } }"#)
    );
}

/// At most [`RAID_TARGETS_MAX`] targets are weighed, nearest first: a fourth,
/// further than the other three, is never estimated.
#[test]
fn raid_targets_are_cut_nearest_first() {
    let mut world = raid_world();
    for (n, y) in [(2, 80), (3, 90), (4, 120)] {
        world.beacons.push(Beacon {
            id: format!("e_0{n}"),
            at: [32, y, GROUND],
            owner: 1,
            core: false,
            powered: false,
            priority: "",
        });
    }
    let (script, _) = play(world.clone());
    let estimated = |id: &str| {
        let at = beacon_place(&world, id);
        script
            .transcript
            .iter()
            .any(|line| line.starts_with("estimate_route") && walks_to(line, at))
    };
    assert!(estimated("e_01") && estimated("e_02") && estimated("e_03"));
    assert!(!estimated("e_04"), "{:#?}", script.transcript);
    assert_eq!(RAID_TARGETS_MAX, 3);
}

/// An Attack beacon of the seat's already beside the core regroups and
/// relaunches every segment, so no second raid post is placed; a guard post
/// placed under threat takes the seam a raid post would cover, so that round
/// makes no raid either.
#[test]
fn no_raid_post_stacks_on_one_or_on_a_guard() {
    let mut standing = raid_world();
    standing.attack_post = Some([33, 36, GROUND]);
    let (script, _) = play(standing);
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.starts_with("estimate_route") && line.contains("e_01")),
        "no raid weighed beside a standing post"
    );
    let mut threatened = raid_world();
    threatened.round = 2;
    threaten(&mut threatened);
    let (script, played) = play(threatened);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(ops.contains("A Defend beacon beside the core"), "{ops}");
    assert!(!ops.contains("Attack beacon"), "{ops}");
    assert!(!ops.contains("\"attack\""), "{ops}");
}

// ---------------------------------------------------------------------------
// The Resonance Spire (S3's `opr3`)
// ---------------------------------------------------------------------------

/// The briefing's spelling of the Resonance Spire's licence: `gp.v1.Licence`'s
/// value in the wire's lower case.
const SPIRE_LICENCE: &str = "resonance_spire";

/// The composing patch's `queue_spire` steps.
fn spire_steps(ops: &[Json]) -> Vec<Json> {
    ops.iter()
        .filter_map(|op| op.get("value"))
        .flat_map(|value| match value {
            Json::Array(steps) => steps.clone(),
            other => vec![other.clone()],
        })
        .filter(|step| step.get("label").and_then(text) == Some("queue_spire"))
        .collect()
}

/// A busy seat that holds the Spire's licence.
fn licensed() -> Script {
    let mut world = Script::busy(0);
    world.licences = vec![SPIRE_LICENCE];
    world.treasury = 1_000;
    world
}

/// Held licence, a core at the base radius, headroom for its 3 kW and the
/// treasury for its $120: the Spire is queued at the core once, by one
/// `queue_structure` row in an `interface` step of its own, inserted right
/// after the core's dig depth (so the patch adds it at route 0 just before
/// `deepen_core`), and the round is Easy's own.
#[test]
fn easy_queues_the_spire_at_its_core_once_it_holds_the_licence() {
    let (script, played) = play(licensed());
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = composing_ops(&script.transcript);
    let steps = spire_steps(&ops);
    assert_eq!(steps.len(), 1, "queued exactly once: {ops:#?}");
    let step = compact(steps.first().unwrap());
    assert!(
        step.contains(r#""beacon": { "beacon_id": "b_00" }"#)
            && step.contains(r#""queue_structure": { "blueprint_id": "resonance_spire" }"#)
            && step.contains(r#""on_fail": { "action": "SKIP" }"#),
        "{step}"
    );
    let adds: Vec<&str> = ops
        .iter()
        .filter(|op| op.get("path").and_then(text) == Some("/declarative/route/0"))
        .filter_map(|op| op.get("value")?.get("label").and_then(text))
        .collect();
    assert_eq!(
        adds.last().copied(),
        Some("deepen_core"),
        "the core's step lands at route 0 last: {adds:?}"
    );
    assert_eq!(
        adds.iter().rev().nth(1).copied(),
        Some("queue_spire"),
        "the Spire's lands right after it: {adds:?}"
    );
    assert!(played.why.contains("Resonance Spire"), "{}", played.why);
}

/// No licence, no Spire; and a licence the schema does not name is a round
/// not read rather than one read as unlicensed.
#[test]
fn no_licence_queues_no_spire_and_an_unknown_licence_is_refused() {
    let mut world = licensed();
    world.licences = Vec::new();
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own);
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.contains("resonance_spire")),
        "{:#?}",
        script.transcript
    );
    let mut unknown = licensed();
    unknown.licences = vec!["no_such_licence"];
    let (_, played) = play(unknown);
    assert_eq!(
        played.refused.map(|refused| (refused.method, refused.code)),
        Some((String::from("get_briefing"), String::from("MALFORMED")))
    );
}

/// Never twice across rounds: a Spire of the seat's in view, finished or
/// still going up, or a core whose sphere is grown past the base, queues no
/// second one; and an incomplete view, which could not show one, queues none.
#[test]
fn a_spire_standing_or_going_up_is_never_queued_again() {
    let mut going_up = licensed();
    going_up.entities.push(Entity {
        id: String::from("s_9"),
        kind: "structure",
        subtype: "resonance_spire",
        owner: 0,
        at: [34, 32, GROUND],
    });
    let mut grown = licensed();
    grown.radii.insert(String::from("b_00"), 36);
    let mut unseen = licensed();
    unseen.paging = Paging::ViewNeverComplete;
    for (what, world) in [("going up", going_up), ("grown", grown), ("unseen", unseen)] {
        let (script, _) = play(world);
        assert!(
            !script
                .transcript
                .iter()
                .any(|line| line.contains("queue_structure")),
            "{what}: {:#?}",
            script.transcript
        );
    }
}

/// The grid and the treasury: a headroom below the Spire's draw, or a
/// treasury below its price once the round's goals are weighed, queues none.
#[test]
fn a_spire_the_grid_or_the_treasury_cannot_carry_is_not_queued() {
    let mut short = licensed();
    short.supply = 6;
    short.draw = 4;
    let mut poor = licensed();
    poor.treasury = 100;
    for (what, world) in [("kW", short), ("$", poor)] {
        let (script, _) = play(world);
        assert!(
            !script
                .transcript
                .iter()
                .any(|line| line.contains("queue_structure")),
            "{what}: {:#?}",
            script.transcript
        );
    }
}

/// A round whose only addition is the Spire is the Safe Playbook template
/// with its route filled -- its own walk to safety, the core's dig depth, the
/// Spire -- and is Easy's own seal, not its safe playbook.
#[test]
fn a_round_with_only_the_spire_fills_the_safe_template_as_its_own() {
    let mut world = Script::new(0);
    world.licences = vec![SPIRE_LICENCE];
    world.treasury = 1_000;
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = composing_ops(&script.transcript);
    let route = op_value(&ops, "replace", "/declarative/route").expect("the route filled");
    let Json::Array(steps) = route else {
        panic!("a route: {ops:#?}");
    };
    let labels: Vec<&str> = steps
        .iter()
        .filter_map(|step| step.get("label").and_then(text))
        .collect();
    assert_eq!(labels, ["to_safety", "deepen_core", "queue_spire"]);
    assert!(
        script
            .transcript
            .iter()
            .any(|line| line.starts_with("patch_plan") && line.contains("Safe playbook")),
        "the Safe Playbook template's own text is the base"
    );
}

/// The repair of last resort still takes out the right step with the Spire
/// in front: two seams, the second inserted at template route 1, which
/// stands at route 3 behind `deepen_core` and `queue_spire` (route 2 without
/// the Spire).
#[test]
fn a_repair_removes_the_right_step_behind_the_spire() {
    let mut rich = Script::new(0);
    for (anchor, site) in [([40, 30], [36, 30, GROUND]), ([24, 30], [28, 30, GROUND])] {
        let mut seam = Feature::new("seam", "rich", anchor);
        seam.site = Some(site);
        rich.features.push(seam);
    }
    rich.treasury = 500;
    rich.verify = Verify::NeverUnfixed;
    let removal = |world: Script| {
        let (script, _) = play(world);
        script
            .transcript
            .iter()
            .filter_map(|line| line.strip_prefix("patch_plan "))
            .nth(1)
            .and_then(|params| read(params).ok())
            .and_then(|params| params.get("json_patch").and_then(text).map(str::to_owned))
            .expect("a second patch: the removal")
    };
    assert_eq!(
        removal(rich.clone()),
        r#"[{"op":"remove","path":"/declarative/route/2"}]"#
    );
    rich.licences = vec![SPIRE_LICENCE];
    rich.treasury = 1_000;
    assert_eq!(
        removal(rich),
        r#"[{"op":"remove","path":"/declarative/route/3"}]"#
    );
}

/// The advisor never offers the Spire: a human seat's safe playbook leaves
/// configurations untouched and spends nothing (spec section 14), so neither
/// it nor any suggestion queues one.
#[test]
fn the_spire_is_never_in_the_safe_playbook_or_a_suggestion() {
    let (script, advice) = advise(licensed());
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.contains("queue_structure")),
        "{:#?}",
        script.transcript
    );
    assert!(!advice.safe_playbook_jsonc.contains("queue_structure"));
    assert!(advice.suggestions.iter().all(|suggestion| {
        suggestion
            .parameters
            .iter()
            .all(|value| !value.value.contains("queue_structure"))
    }));
}

// ---------------------------------------------------------------------------
// The Sensor Spire (M7's `sense3-spire`)
// ---------------------------------------------------------------------------

/// The briefing's spelling of the Sensor Spire's licence.
const SENSOR_LICENCE: &str = "sensor_spire";

/// A card that raises each Spire, read always.
const RESONANCE_CARD: &str =
    r#"{"label": "reach", "when": {"always": {}}, "play": {"raise_spire": {}}}"#;
const SENSOR_CARD: &str =
    r#"{"label": "eyes", "when": {"always": {}}, "play": {"raise_sensor_spire": {}}}"#;

/// A seat with nothing to place, the money and the headroom for both Spires
/// exactly, and the licences held.
fn at_the_price_of_both(licences: &[&'static str]) -> Script {
    let mut world = Script::new(0);
    world.licences = licences.to_vec();
    world.treasury = 240;
    world.supply = 10;
    world.draw = 4;
    world
}

/// A structure of `owner`'s beside the core.
fn beside_the_core(owner: u8, subtype: &'static str) -> Entity {
    Entity {
        id: format!("s_{owner}_{subtype}"),
        kind: "structure",
        subtype,
        owner,
        at: [34, 32, GROUND],
    }
}

/// The Spires a round queued, by blueprint, in the order its route visits
/// them: the route written whole, or the steps put in front of a template's,
/// each at route 0, so the last put in stands first.
fn spires_queued(transcript: &[String]) -> Vec<String> {
    if !transcript
        .iter()
        .any(|line| line.contains("queue_structure"))
    {
        return Vec::new();
    }
    let ops = composing_ops(transcript);
    let steps: Vec<Json> = match op_value(&ops, "replace", "/declarative/route") {
        Some(Json::Array(steps)) => steps,
        _ => ops
            .iter()
            .rev()
            .filter(|op| op.get("path").and_then(text) == Some("/declarative/route/0"))
            .filter_map(|op| op.get("value").cloned())
            .collect(),
    };
    steps
        .iter()
        .filter_map(|step| step.get("interface")?.get("rows"))
        .filter_map(|rows| match rows {
            Json::Array(rows) => rows.first(),
            _ => None,
        })
        .filter_map(|row| row.get("queue_structure")?.get("blueprint_id"))
        .filter_map(text)
        .map(str::to_owned)
        .collect()
}

/// A doctrine with the card, a seat with the licence, the money and the
/// headroom: the Sensor Spire is queued at the core once, by one
/// `queue_structure` row in an `interface` step of its own right after the
/// core's dig depth, and the round is the seat's own and says why. Beside a
/// goal it stands in front of the template's steps, and alone it fills the
/// Safe Playbook template's frame.
#[test]
fn a_doctrine_with_the_card_raises_the_sensor_spire() {
    let (script, played) = play_arm(
        at_the_price_of_both(&[SENSOR_LICENCE]),
        doctrine_of(SENSOR_CARD),
    );
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = composing_ops(&script.transcript);
    let Some(Json::Array(steps)) = op_value(&ops, "replace", "/declarative/route") else {
        panic!("the route filled: {ops:#?}");
    };
    let labels: Vec<&str> = steps
        .iter()
        .filter_map(|step| step.get("label").and_then(text))
        .collect();
    assert_eq!(labels, ["to_safety", "deepen_core", "queue_sensor_spire"]);
    let step = compact(steps.last().unwrap());
    assert!(
        step.contains(r#""beacon": { "beacon_id": "b_00" }"#)
            && step.contains(r#""queue_structure": { "blueprint_id": "sensor_spire" }"#)
            && step.contains(r#""on_fail": { "action": "SKIP" }"#),
        "{step}"
    );
    let price = rules_row(&["structures", "sensor_spire", "cost_dollars"]);
    let draw = rules_row(&["structures", "sensor_spire", "draw_kw"]);
    assert!(
        played.why.contains(&format!(
            "Queue a Sensor Spire at the core b_00, which your licence allows, for $ {price} \
             and {draw} kW of draw once it stands."
        )),
        "{}",
        played.why
    );

    let mut rich = two_rich_seams();
    rich.licences = vec![SENSOR_LICENCE];
    let cards = format!(
        r#"{SENSOR_CARD}, {{"when": {{"always": {{}}}}, "play": {{"cover_seam": {{"choose": {{"kind": "NEAREST"}}}}}}}}"#
    );
    let (script, played) = play_arm(rich, doctrine_of(&cards));
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = composing_ops(&script.transcript);
    let front: Vec<&str> = ops
        .iter()
        .rev()
        .filter(|op| op.get("path").and_then(text) == Some("/declarative/route/0"))
        .filter_map(|op| op.get("value")?.get("label").and_then(text))
        .collect();
    assert_eq!(front, ["deepen_core", "queue_sensor_spire"]);
    assert!(
        played
            .why
            .contains("Then queue a Sensor Spire at the core b_00"),
        "{}",
        played.why
    );
}

/// One case of [`one_spire_does_not_stop_the_other`].
struct SpireCase {
    what: &'static str,
    licences: &'static [&'static str],
    /// Each Spire in view, with the seat that owns it.
    standing: &'static [(u8, &'static str)],
    /// Whether the core's sphere is one a finished Resonance Spire has grown.
    grown: bool,
    /// The blueprints queued, the Resonance Spire's first.
    queued: &'static [&'static str],
}

/// Neither Spire stands in for the other: not as a structure of the seat's,
/// nor as a licence, nor as a grown core, which is the Resonance Spire's mark
/// alone. A round raises whichever is missing, both when both are, in the
/// cards' order; and another seat's Spires count for neither.
#[test]
fn one_spire_does_not_stop_the_other() {
    const BOTH: &[&str] = &[SPIRE_LICENCE, SENSOR_LICENCE];
    const RESONANCE: &str = "resonance_spire";
    const SENSOR: &str = "sensor_spire";
    let neither = SpireCase {
        what: "neither stands",
        licences: BOTH,
        standing: &[],
        grown: false,
        queued: &[RESONANCE, SENSOR],
    };
    let cases = [
        SpireCase {
            what: "a Resonance Spire going up",
            standing: &[(0, RESONANCE)],
            queued: &[SENSOR],
            ..neither
        },
        SpireCase {
            what: "a Resonance Spire finished",
            standing: &[(0, RESONANCE)],
            grown: true,
            queued: &[SENSOR],
            ..neither
        },
        SpireCase {
            what: "a grown core alone",
            grown: true,
            queued: &[SENSOR],
            ..neither
        },
        SpireCase {
            what: "a Sensor Spire",
            standing: &[(0, SENSOR)],
            queued: &[RESONANCE],
            ..neither
        },
        SpireCase {
            what: "both stand",
            standing: &[(0, RESONANCE), (0, SENSOR)],
            grown: true,
            queued: &[],
            ..neither
        },
        SpireCase {
            what: "an enemy's of each",
            standing: &[(1, RESONANCE), (1, SENSOR)],
            ..neither
        },
        SpireCase {
            what: "the Resonance Spire's licence alone",
            licences: &[SPIRE_LICENCE],
            queued: &[RESONANCE],
            ..neither
        },
        SpireCase {
            what: "the Sensor Spire's licence alone",
            licences: &[SENSOR_LICENCE],
            queued: &[SENSOR],
            ..neither
        },
        neither,
    ];
    for case in cases {
        let what = case.what;
        for (first, second) in [(RESONANCE_CARD, SENSOR_CARD), (SENSOR_CARD, RESONANCE_CARD)] {
            let mut world = at_the_price_of_both(case.licences);
            for (owner, subtype) in case.standing {
                world.entities.push(beside_the_core(*owner, subtype));
            }
            if case.grown {
                world.radii.insert(String::from("b_00"), 36);
            }
            let (script, played) = play_arm(world, doctrine_of(&format!("{first}, {second}")));
            let mut wanted = case.queued.to_vec();
            if first == SENSOR_CARD {
                wanted.reverse();
            }
            assert_eq!(spires_queued(&script.transcript), wanted, "{what}");
            let own = if wanted.is_empty() {
                Submitted::Safe
            } else {
                Submitted::Own
            };
            assert_eq!(played.submitted, own, "{what}: {}", played.why);
        }
    }
}

/// The play files nothing the Ledger would refuse or the match could not
/// carry: no licence, one standing or going up, a view that could not show
/// one, no core to stand it at, and a treasury or a headroom one short. At the
/// price and the draw exactly it is queued.
#[test]
fn the_sensor_spire_is_queued_only_when_it_can_be() {
    let world = || {
        let mut world = at_the_price_of_both(&[SENSOR_LICENCE]);
        world.treasury = rules_row(&["structures", "sensor_spire", "cost_dollars"]);
        world.supply = world.draw + rules_row(&["structures", "sensor_spire", "draw_kw"]);
        world
    };
    let (script, _) = play_arm(world(), doctrine_of(SENSOR_CARD));
    assert_eq!(spires_queued(&script.transcript), ["sensor_spire"]);
    let changed = |change: fn(&mut Script)| {
        let mut world = world();
        change(&mut world);
        world
    };
    for (what, world) in [
        ("no licence", changed(|w| w.licences.clear())),
        (
            "one standing",
            changed(|w| w.entities.push(beside_the_core(0, "sensor_spire"))),
        ),
        (
            "a view not whole",
            changed(|w| w.paging = Paging::ViewNeverComplete),
        ),
        ("no core", changed(|w| w.beacons.clear())),
        ("a dollar short", changed(|w| w.treasury -= 1)),
        ("a kilowatt short", changed(|w| w.supply -= 1)),
    ] {
        let (script, played) = play_arm(world, doctrine_of(SENSOR_CARD));
        assert!(
            !script
                .transcript
                .iter()
                .any(|line| line.contains("queue_structure")),
            "{what}: {:#?}",
            script.transcript
        );
        assert_ne!(played.submitted, Submitted::Own, "{what}");
    }
}

/// Two Spires in one round spend from one purse: with a dollar or a kilowatt
/// short of both, the card that stands first has its own and the other waits.
#[test]
fn both_spires_are_paid_from_one_purse() {
    let mut poor = at_the_price_of_both(&[SPIRE_LICENCE, SENSOR_LICENCE]);
    poor.treasury -= 1;
    let mut dim = at_the_price_of_both(&[SPIRE_LICENCE, SENSOR_LICENCE]);
    dim.supply -= 1;
    for (what, world) in [("$", poor), ("kW", dim)] {
        for (first, second, queued) in [
            (RESONANCE_CARD, SENSOR_CARD, "resonance_spire"),
            (SENSOR_CARD, RESONANCE_CARD, "sensor_spire"),
        ] {
            let steward = doctrine_of(&format!("{first}, {second}"));
            let (script, _) = play_arm(world.clone(), steward);
            assert_eq!(spires_queued(&script.transcript), [queued], "{what}");
        }
    }
}

/// Each Spire in front of the template's steps shifts them by one more, so
/// the repair of last resort still takes out the second goal's step.
#[test]
fn a_repair_removes_the_right_step_behind_both_spires() {
    let cards = format!(
        r#"{RESONANCE_CARD}, {SENSOR_CARD}, {{"when": {{"always": {{}}}}, "pool": {{"order": "BEST_WORTH_FOR_TIME",
             "cards": [{{"when": {{"always": {{}}}}, "play": {{"cover_seam": {{}}}}}}]}}}}"#
    );
    for (licences, step) in [
        (Vec::new(), 2),
        (vec![SENSOR_LICENCE], 3),
        (vec![SPIRE_LICENCE, SENSOR_LICENCE], 4),
    ] {
        let mut world = two_rich_seams();
        world.verify = Verify::NeverUnfixed;
        world.treasury = 1_000;
        world.licences = licences;
        let (script, _) = play_arm(world, doctrine_of(&cards));
        let removal = script
            .transcript
            .iter()
            .filter_map(|line| line.strip_prefix("patch_plan "))
            .nth(1)
            .and_then(|params| read(params).ok())
            .and_then(|params| params.get("json_patch").and_then(text).map(str::to_owned))
            .expect("a second patch: the removal");
        assert_eq!(
            removal,
            format!(r#"[{{"op":"remove","path":"/declarative/route/{step}"}}]"#)
        );
    }
}

/// No shipped doctrine holds the card (decisions-log item 383 (13)), so for
/// Easy and every committed doctrine the Sensor Spire's licence changes no
/// call of a round, its seals among them, and an earned Resonance Spire is
/// still raised by its own card.
#[test]
fn easy_and_the_library_play_as_before() {
    for file in SHIPPED_DOCTRINES {
        let doctrine = doctrine_file(&library().join("..").join(file));
        let steward = || Steward::of(&doctrine).expect("the doctrine is checked");
        let plays = |licences: Vec<&'static str>| {
            let mut world = licensed();
            world.licences = licences;
            play_arm(world, steward()).0.transcript
        };
        let before = plays(vec![SPIRE_LICENCE]);
        assert_eq!(plays(vec![SPIRE_LICENCE, SENSOR_LICENCE]), before, "{file}");
        assert_eq!(plays(vec![SENSOR_LICENCE]), plays(Vec::new()), "{file}");
        assert!(
            !before.iter().any(|line| line.contains("sensor_spire")),
            "{file}"
        );
        assert_eq!(
            spires_queued(&before),
            ["resonance_spire"],
            "{file}: its own Spire is raised"
        );
    }
}

// ---------------------------------------------------------------------------
// Stepping stones (S3's `opr3`; the register's S5-04)
// ---------------------------------------------------------------------------

/// The `estimate_route` lines that end on a `toward` naming `feature`.
fn towards(transcript: &[String], feature: &str) -> usize {
    transcript
        .iter()
        .filter(|line| {
            line.starts_with("estimate_route")
                && line.contains(&format!(
                    r#""toward": {{ "feature": {{ "feature_id": "{feature}" }} }}"#
                ))
        })
        .count()
}

/// The busy seat whose vent no site of its spheres covers: the `covering`
/// estimate is refused `NOT_FOUND`, and a `toward` names the stone.
fn far_vent() -> Script {
    let mut world = Script::busy(0);
    world.features.retain(|feature| feature.id != "seam_20_60");
    for feature in &mut world.features {
        if feature.id == "vent_56_32" {
            feature.site = None;
            feature.stone = Some([50, 32, GROUND]);
        }
    }
    world
}

/// A vent no site covers is weighed once more as a stone: one `toward`
/// estimate naming it, and the round places a beacon `toward` it by name,
/// with a timeout of its own (never Hold & Build's 60 s: fix pass 2, item 1;
/// `no_composed_placement_times_out_before_its_own_price`) and `on_fail`
/// SKIP.
#[test]
fn a_far_vent_refused_for_covering_is_reached_with_a_stone() {
    let (script, played) = play(far_vent());
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(towards(&script.transcript, "vent_56_32"), 1);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(
        ops.contains(r#""place_beacon": { "at": { "toward": { "feature": { "feature_id": "vent_56_32" } } } }"#),
        "{ops}"
    );
    assert!(!ops.contains(r#""timeout_ms": 60000"#), "{ops}");
    assert!(ops.contains(r#""label": "stone""#), "{ops}");
    assert!(played.why.contains("stepping-stone"), "{}", played.why);
}

/// A `toward` the gateway refuses drops the stone, and the round seals what
/// else it has (here nothing: its safe playbook).
#[test]
fn a_refused_toward_drops_the_stone() {
    let mut world = far_vent();
    for feature in &mut world.features {
        feature.stone = None;
    }
    let (script, played) = play(world);
    assert_eq!(towards(&script.transcript, "vent_56_32"), 1);
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.starts_with("patch_plan") && line.contains("toward")),
        "{:#?}",
        script.transcript
    );
    // What else the round has is its Survey post: no enemy sighting is held.
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert!(played.why.contains("A Survey beacon"), "{}", played.why);
}

/// Every refused placement is weighed again once, and never twice; two
/// stones the sim would stand on one site add one beacon, not two; and the
/// bound is the candidate count, so it never binds.
#[test]
fn every_refused_placement_is_weighed_once_and_one_site_takes_one_stone() {
    let mut world = far_vent();
    let mut seam = Feature::new("seam", "rich", [56, 40]);
    seam.site = None;
    seam.stone = Some([50, 32, GROUND]);
    world.features.push(seam);
    world.treasury = 1_000;
    let (script, _) = play(world);
    assert_eq!(towards(&script.transcript, "vent_56_32"), 1);
    assert_eq!(towards(&script.transcript, "seam_56_40"), 1);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert_eq!(ops.matches(r#""toward""#).count(), 1, "{ops}");
    assert_eq!(STONE_TARGETS_MAX, EASY_CANDIDATES);
}

/// The wizard never sees a stone: the advisor weighs none, so it makes no
/// `toward` estimate, and Hold & Build's page says why it has no vent.
#[test]
fn the_advisor_weighs_no_stone() {
    let (script, advice) = advise(far_vent());
    assert_eq!(towards(&script.transcript, "vent_56_32"), 0);
    let hold = advice
        .suggestions
        .iter()
        .find(|suggestion| suggestion.template_id == "hold_and_build")
        .expect("a Hold & Build page");
    assert!(hold.parameters.is_empty(), "{hold:#?}");
}

/// The other worst round: every candidate a placement no site covers and
/// every stone answered, so the stepping-stone term is spent to its bound,
/// with every other term but one `submit_plan` -- the paged reads, the tap
/// probe (a pair the gateway says is not legal), the guard and raid probes,
/// the templates, the composition, every repair and the safe playbook.
#[test]
fn the_worst_stone_round_spends_every_term() {
    let mut worst = short_with_four_lit(1);
    worst.paging = Paging::ToTheBound;
    // A step of the seat's own failed, and its line is never reached: the
    // feed is paged to its bound.
    worst.unserved_failures = 1;
    worst.verify = Verify::NeverButFixable;
    worst.treasury = 10_000;
    for n in 0..40 {
        let kind = if n % 2 == 0 { "seam" } else { "vent" };
        let mut feature = Feature::new(kind, "standard", [2 + n, 2]);
        feature.travel_ms = Some(1_000 + i64::from(n));
        feature.site = None;
        feature.stone = Some([30, 30 - n, GROUND]);
        worst.features.push(feature);
    }
    let mut covered = Feature::new("vent", "rich", [40, 40]);
    covered.covered = true;
    worst.features.push(covered);
    // Thirty covered vents inside the core's sphere, none whose `on` reads,
    // and no beacon on the Build mandate at the floor's cap: the tap probe
    // spends every verify it has (S3's `leftout`) and leaves no tap.
    worst.build_beacons.clear();
    worst.cap = usize::try_from(TAP_PROBE_LISTED_FLOOR).unwrap();
    for n in 0..30 {
        let mut tapped = Feature::new("vent", "standard", [20 + n, 44]);
        tapped.covered = true;
        worst.features.push(tapped);
    }
    // More beacons at risk than the safe playbook estimates.
    for n in 8..12 {
        worst.beacons.push(Beacon {
            id: format!("b_{n:02}"),
            at: [30 + n, 20, GROUND],
            owner: 1,
            core: false,
            powered: true,
            priority: "low",
        });
    }
    let (script, played) = play(worst);
    let stones = script
        .transcript
        .iter()
        .filter(|line| line.starts_with("estimate_route") && line.contains("toward"))
        .count();
    assert_eq!(u32::try_from(stones).unwrap(), STONE_CALLS);
    assert_eq!(played.repairs, 4);
    assert_eq!(played.submitted, Submitted::Safe);
    assert_eq!(
        played.calls,
        u32::try_from(script.transcript.len()).unwrap()
    );
    // Every term but one `submit_plan` and the last seal's one (as above).
    // A view paged to its bound never completes, so no Sentry is asked for
    // (`a_qualifying_round_spends_every_sentry_call` spends its calls).
    assert_eq!(played.sentry, SentryRound::NotWanted);
    assert_eq!(played.network, NetworkRound::NotWanted);
    assert_eq!(played.house, HouseRound::NotWanted);
    assert_eq!(
        played.calls,
        EASY_CALL_BUDGET
            - 1
            - LAST_SEAL_CALLS
            - CORE_LIST_CALLS
            - SENTRY_CALLS
            - NETWORK_CALLS
            - HOUSE_CALLS
    );
}

// ---------------------------------------------------------------------------
// The Survey post (S3's `opr3`; spec section 14; S3's plan, decision 3)
// ---------------------------------------------------------------------------

/// The `estimate_route` lines that probe for the nearest own Survey beacon.
fn survey_probes(transcript: &[String]) -> usize {
    transcript
        .iter()
        .filter(|line| {
            line.starts_with("estimate_route") && line.contains(r#""mandate": "SURVEY""#)
        })
        .count()
}

/// The `survey_post` step of the composing patch, if it carries one.
fn survey_step(transcript: &[String]) -> Option<Json> {
    composing_ops(transcript)
        .into_iter()
        .filter_map(|op| op.get("value").cloned())
        .flat_map(|value| match value {
            Json::Array(steps) => steps,
            other => vec![other],
        })
        .find(|step| step.get("label").and_then(text) == Some("survey_post"))
}

/// Spec section 14's trigger as written: with no enemy beacon sighted inside
/// the reach window, Easy probes once for a Survey post beside its core, and,
/// none standing, places one covering the post seam, its mandate Survey's
/// with one probe area over the whole map (`get_map_summary.size`, here 64 x
/// 64 x 32) and two scouts, funded before the round's goals and beside them.
#[test]
fn with_no_fresh_sighting_easy_places_a_survey_post_beside_its_core() {
    let (script, played) = play(Script::busy(0));
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(survey_probes(&script.transcript), 1);
    let step = compact(&survey_step(&script.transcript).expect("a Survey post"));
    for wanted in [
        r#""covering": { "feature_id": "seam_36_34" }"#,
        r#""tags": [ "survey" ]"#,
        // The core b_00 stands at (32, 32) of a 64-voxel map: one voxel past
        // the middle (31) on both axes, so `x` decides, and the far half is
        // the low one.
        r#""probe_areas": [ { "min": { "x": 0, "y": 0, "z": 0 }, "max": { "x": 31, "y": 63, "z": 31 } } ]"#,
        r#""scout_count": 2"#,
        r#""on_fail": { "action": "SKIP" }"#,
    ] {
        assert!(step.contains(wanted), "{wanted} in {step}");
    }
    assert!(
        !step.contains("defend"),
        "the Defend settings are replaced: {step}"
    );
    assert!(played.why.contains("A Survey beacon"), "{}", played.why);
}

/// A fresh sighting of an enemy beacon is what the raid needs, so no probe is
/// made and no post placed; a sighting older than the reach window is stale,
/// and the post goes up; at the window's edge it is still fresh.
#[test]
fn a_fresh_sighting_places_no_survey_post_and_a_stale_one_does() {
    let with_age = |age: i64| {
        let mut world = Script::busy(0);
        world.beacons.push(Beacon {
            id: String::from("e_01"),
            at: [60, 60, GROUND],
            owner: 1,
            core: false,
            powered: false,
            priority: "",
        });
        world.sighting_ages.insert(String::from("e_01"), age);
        world
    };
    for (age, surveys) in [(0, false), (180_000, false), (180_001, true)] {
        let (script, _) = play(with_age(age));
        assert_eq!(
            survey_probes(&script.transcript) == 1,
            surveys,
            "age {age}: {:#?}",
            script.transcript
        );
        assert_eq!(
            survey_step(&script.transcript).is_some(),
            surveys,
            "age {age}"
        );
    }
}

/// One Survey post at a time: one standing beside the core is not placed
/// again; it takes the seam a guard post would cover, so a round that sends
/// scouts raises no guard post, under threat or not, and the guard goes up
/// once a Survey post stands; and a treasury below its beacon and two scouts
/// places none.
#[test]
fn a_survey_post_never_stacks_contends_with_the_guard_or_overspends() {
    let mut standing = Script::busy(0);
    standing.survey_post = Some([34, 34, GROUND]);
    let mut threatened = Script::busy(0);
    scouts_already_out(&mut threatened);
    threatened.round = 2;
    threaten(&mut threatened);
    let mut poor = Script::busy(0);
    poor.treasury = 79;
    for (what, world) in [
        ("standing", standing),
        ("threatened", threatened),
        ("poor", poor),
    ] {
        let (script, _) = play(world);
        let placed = script
            .transcript
            .iter()
            .filter(|line| line.starts_with("patch_plan"))
            .any(|line| line.contains("survey_post"));
        assert!(!placed, "{what}: {:#?}", script.transcript);
        let guarded = compact(&Json::Array(composing_ops(&script.transcript)));
        assert_eq!(
            guarded.contains("place_guard"),
            what == "threatened",
            "{what}: {guarded}"
        );
    }
    // The scouts due and a threat at the core in one round: the scouts go, and
    // the guard waits for the next round, as the card stands before the pool.
    let mut both = Script::busy(0);
    both.round = 2;
    threaten(&mut both);
    let (script, _) = play(both);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(ops.contains("survey_post"), "{ops}");
    assert!(!ops.contains("place_guard"), "one post a round: {ops}");
}

/// A pool ranks its Survey post by worth; a card of its own before the pool
/// is funded first (M7's `sense3-scouts`; `docs/design/sensing.md`, section
/// 7: a seat's picture may be empty in the first rounds, so its scouts go out
/// early). On a seat told of no enemy, whose treasury carries the post or
/// the best goal, a stepping stone, and not both, Easy sends its scouts, and
/// Easy with that card moved back into its pool, as it stood before, places
/// the stone instead; so the card's place is what decides. Told of an enemy
/// beacon, or with a post standing, it sends none: the card keeps the play's
/// own conditions.
#[test]
fn easy_posts_a_scout_before_the_pool_on_an_empty_picture() {
    let stone = rules_row(&["structures", "beacon", "cost_dollars"]);
    let survey = stone + 2 * rules_row(&["units", "scout", "cost_dollars"]);
    let seat = || {
        let mut world = Script::new(0);
        world.treasury = survey;
        let mut start = Feature::new("seam", "standard", [36, 34]);
        start.covered = true;
        world.features.push(start);
        let mut far = Feature::new("seam", "rich", [32, 70]);
        far.site = None;
        far.stone = Some([32, 62, GROUND]);
        world.features.push(far);
        world
    };
    let composed = |script: &Script| {
        let ops = compact(&Json::Array(composing_ops(&script.transcript)));
        (ops.contains("survey_post"), ops.contains("toward"))
    };

    let (script, played) = play(seat());
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(
        composed(&script),
        (true, false),
        "the scouts first: {}",
        played.why
    );
    let (script, played) = play_arm(seat(), easy_pooling_its_scouts());
    assert_eq!(
        composed(&script),
        (false, true),
        "pooled, the post ranks below the stone: {}",
        played.why
    );

    let mut told = seat();
    told.beacons.push(Beacon {
        id: String::from("e_01"),
        at: [60, 60, GROUND],
        owner: 1,
        core: false,
        powered: false,
        priority: "",
    });
    told.sighting_ages.insert(String::from("e_01"), 0);
    let mut out = seat();
    scouts_already_out(&mut out);
    for (what, world) in [("told of an enemy", told), ("a post standing", out)] {
        let (script, played) = play(world);
        let (scouts, _) = composed(&script);
        assert!(!scouts, "{what}: {}", played.why);
    }
}

/// Easy's doctrine with its scouts' card back in its pool, second as it stood
/// before M7's `sense3-scouts`.
fn easy_pooling_its_scouts() -> Steward {
    use pharmakos_proto::gp::v1::steward_card::Act;
    let mut doctrine = shipped_doctrine("easy");
    let at = doctrine
        .cards
        .iter()
        .position(|card| card.label == "send scouts")
        .expect("Easy sends scouts");
    let scouts = doctrine.cards.remove(at);
    let pool = doctrine
        .cards
        .iter_mut()
        .find_map(|card| match card.act.as_mut() {
            Some(Act::Pool(pool)) => Some(pool),
            _ => None,
        })
        .expect("Easy has a pool");
    pool.cards.insert(1, scouts);
    Steward::of(&doctrine).expect("still a doctrine")
}

/// A shipped doctrine, `library/doctrines/<id>.jsonc`, its whole-line
/// comments left out, since this crate reads no JSONC.
fn shipped_doctrine(id: &str) -> pharmakos_proto::gp::v1::Doctrine {
    let path = library().join("doctrines").join(format!("{id}.jsonc"));
    doctrine_file(&path)
}

/// The doctrine at `path`, read as [`shipped_doctrine`] reads one.
fn doctrine_file(path: &std::path::Path) -> pharmakos_proto::gp::v1::Doctrine {
    let text = std::fs::read_to_string(path).expect("a doctrine file");
    let json: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect();
    pharmakos_proto::json::decode(&json.join("\n"))
        .unwrap_or_else(|error| panic!("{}: {error:?}", path.display()))
}

/// Every committed doctrine: the six the library ships and the six arms the
/// play harness tests by path. Listed, since this crate reads no folder;
/// `crates/plan-core/tests/doctrine_library.rs` counts both folders, so a file
/// added to either is a red test beside this list.
const SHIPPED_DOCTRINES: [&str; 12] = [
    "library/doctrines/bastion.jsonc",
    "library/doctrines/easy.jsonc",
    "library/doctrines/first.watch.jsonc",
    "library/doctrines/network.jsonc",
    "library/doctrines/raider.jsonc",
    "library/doctrines/sapper.jsonc",
    "scenarios/doctrines/never_commission.jsonc",
    "scenarios/doctrines/never_prove.jsonc",
    "scenarios/doctrines/never_vouch.jsonc",
    "scenarios/doctrines/prove_choice.jsonc",
    "scenarios/doctrines/prove_clear.jsonc",
    "scenarios/doctrines/prove_early.jsonc",
];

/// The shipped doctrines whose Spire card is their last, so the scouts' card,
/// before the pool, stands before it too.
const SPIRE_LAST: [&str; 2] = [
    "library/doctrines/raider.jsonc",
    "library/doctrines/sapper.jsonc",
];

/// Every doctrine the library ships, and every arm of the play harness, holds
/// exactly one card that sends scouts out, outside a pool, read always and
/// standing before its pool (M7's `sense3-scouts`; `docs/design/sensing.md`,
/// section 7), and no pool holds a second. It follows the Spire's card, but in
/// [`SPIRE_LAST`], where the Spire's is the last card of all, after the pool.
#[test]
fn every_shipped_doctrine_holds_a_lone_survey_post() {
    use pharmakos_proto::gp::v1::situation_reading::Reading;
    use pharmakos_proto::gp::v1::steward_card::Act;
    use pharmakos_proto::gp::v1::steward_play::Play;
    let scouts = |card: &pharmakos_proto::gp::v1::StewardCard| {
        matches!(
            card.act.as_ref(),
            Some(Act::Play(play)) if matches!(play.play, Some(Play::SurveyPost(_)))
        )
    };
    for file in SHIPPED_DOCTRINES {
        let path = library().join("..").join(file);
        let name = path.display();
        let doctrine = doctrine_file(&path);
        Steward::of(&doctrine).unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let lone: Vec<usize> = (0..)
            .zip(&doctrine.cards)
            .filter_map(|(at, card)| scouts(card).then_some(at))
            .collect();
        let &[at] = lone.as_slice() else {
            panic!("{name}: one card of its own sends scouts, not {lone:?}");
        };
        let card = doctrine.cards.get(at).expect("the card");
        assert_eq!(card.label, "send scouts", "{name}");
        assert!(
            matches!(
                card.when.as_ref().and_then(|when| when.reading.as_ref()),
                Some(Reading::Always(_))
            ),
            "{name}: read always"
        );
        for (place, card) in (0..).zip(&doctrine.cards) {
            let Some(Act::Pool(pool)) = card.act.as_ref() else {
                continue;
            };
            assert!(at < place, "{name}: the scouts go before the pool");
            assert!(!pool.cards.iter().any(scouts), "{name}: a second in a pool");
        }
        let spire: Vec<usize> = (0..)
            .zip(&doctrine.cards)
            .filter_map(|(place, card)| {
                matches!(
                    card.act.as_ref(),
                    Some(Act::Play(play)) if matches!(play.play, Some(Play::RaiseSpire(_)))
                )
                .then_some(place)
            })
            .collect();
        let &[spire] = spire.as_slice() else {
            panic!("{name}: one card is the Spire's, not {spire:?}");
        };
        if SPIRE_LAST.contains(&file) {
            assert_eq!(spire.checked_add(1), Some(doctrine.cards.len()), "{name}");
        } else {
            assert!(spire < at, "{name}: the scouts go after the Spire");
        }
    }
}

/// The advisor offers no Survey post, so it never probes for one.
#[test]
fn the_advisor_never_probes_for_a_survey_post() {
    let (script, _) = advise(Script::busy(0));
    assert_eq!(survey_probes(&script.transcript), 0);
}

// ---------------------------------------------------------------------------
// Fix pass 1: one kW budget, refusals, stones worth their goal
// ---------------------------------------------------------------------------

/// A whole-number row of the rules text, by its path of keys.
fn rules_row(path: &[&str]) -> i64 {
    let table = read(&rules_json()).expect("the rules text reads");
    let row = path
        .iter()
        .try_fold(&table, |at, key| at.get(key))
        .unwrap_or_else(|| panic!("the rules text has no `{}` row", path.join(".")));
    match row {
        Json::Number(lexeme) => lexeme.parse().expect("a whole number"),
        other => panic!("`{}` is no number: {other:?}", path.join(".")),
    }
}

/// Every `scout_count` and `picket_scouts` a JSON value sets, summed.
fn scouts_set(value: &Json) -> i64 {
    match value {
        Json::Object(members) => members
            .iter()
            .map(|(key, held)| match (key.as_str(), held) {
                ("scout_count" | "picket_scouts", Json::Number(lexeme)) => {
                    lexeme.parse::<i64>().expect("a count")
                }
                _ => scouts_set(held),
            })
            .sum(),
        Json::Array(items) => items.iter().map(scouts_set).sum(),
        _ => 0,
    }
}

/// The new draw a composed round fields, kW, priced at the rows every grid
/// charges (fix pass 2, item 4): each scout it orders at `power.kw_per_unit`
/// -- a Survey post's `scout_count` and a guard copy's `picket_scouts`, read
/// from the patch, and the Defend the Core template's own picket when the
/// guard fills that template alone (its step is the template's, so the patch
/// does not carry it) -- and a queued Spire at its own `draw_kw`.
fn new_draw(transcript: &[String]) -> i64 {
    if !transcript
        .iter()
        .any(|line| line.starts_with("patch_plan "))
    {
        return 0;
    }
    let ops = Json::Array(composing_ops(transcript));
    let written = write(&ops);
    let spire = if written.contains("queue_spire") {
        rules_row(&["structures", "resonance_spire", "draw_kw"])
    } else {
        0
    };
    let guard_alone =
        !written.contains("place_guard") && written.contains("A Defend beacon beside the core");
    let template_picket = if guard_alone {
        let (text, _) = template("defend_the_core").expect("the library's Defend the Core");
        scouts_set(&read(&strip_comments(&text)).expect("the template reads"))
    } else {
        0
    };
    spire + (scouts_set(&ops) + template_picket) * rules_row(&["power", "kw_per_unit"])
}

/// One kW budget (fix pass 1, item 1): the guard's picket, the Spire and the
/// Survey post's scouts are weighed against one headroom, in that order, so
/// the round never fields more new draw than the grid carries. Probe 5's case
/// first (supply 10, draw 6: 4 kW, where the Spire and the post together are
/// 5), then every headroom from 0 to 8 kW with the commander dead in the last
/// Push, so the guard is weighed too.
#[test]
fn one_kw_budget_never_composes_more_draw_than_the_headroom() {
    let mut probe = licensed();
    probe.supply = 10;
    probe.draw = 6;
    let (script, played) = play(probe);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(
        new_draw(&script.transcript),
        3,
        "the Spire alone fits 4 kW: {}",
        played.why
    );
    for threatened in [false, true] {
        for headroom in 0..=8_i64 {
            let mut world = licensed();
            world.supply = 10;
            world.draw = 10 - headroom;
            if threatened {
                world.round = 2;
                threaten(&mut world);
            }
            let (script, _) = play(world);
            let drawn = new_draw(&script.transcript);
            assert!(
                drawn <= headroom,
                "{drawn} kW against {headroom} (threatened {threatened})"
            );
        }
    }
}

/// A stone is weighed only after the gateway's `NOT_FOUND` on `covering`;
/// any other refusal drops the goal with no stone, and is reported with the
/// round (fix pass 1, item 6).
#[test]
fn only_not_found_makes_a_stone_and_other_refusals_are_reported() {
    let mut world = far_vent();
    world
        .refuse_feature
        .insert(String::from("vent_56_32"), "RATE_LIMITED");
    let (script, played) = play(world);
    assert_eq!(towards(&script.transcript, "vent_56_32"), 0);
    assert_eq!(
        played
            .estimates_refused
            .iter()
            .map(|refused| refused.code.as_str())
            .collect::<Vec<_>>(),
        ["RATE_LIMITED"]
    );
    // A `toward` refused for another reason than `NOT_FOUND` is reported too.
    let mut toward = far_vent();
    toward
        .refuse_feature
        .insert(String::from("vent_56_32"), "NOT_FOUND");
    let (script, played) = play(toward);
    assert_eq!(towards(&script.transcript, "vent_56_32"), 1);
    assert!(
        played.estimates_refused.is_empty(),
        "{:?}",
        played.estimates_refused
    );
}

/// A stone is worth the goal it serves, less its price, over its walk and
/// the served placement's own time (fix pass 1, item 2): of two far vents as
/// far away, the rich one's stone outranks the lean one's, and a vent
/// placeable now outranks a stone toward another vent of its grade; one
/// stone a round.
#[test]
fn a_stone_is_worth_the_goal_it_serves_and_one_goes_up_a_round() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    let mut vent = Feature::new("vent", "rich", [56, 32]);
    vent.site = None;
    vent.stone = Some([50, 32, GROUND]);
    let mut lean = Feature::new("vent", "lean", [8, 32]);
    lean.site = None;
    lean.stone = Some([14, 32, GROUND]);
    world.features.extend([lean, vent]);
    let (script, played) = play(world.clone());
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert_eq!(
        ops.matches(r#""toward""#).count(),
        1,
        "one stone a round: {ops}"
    );
    assert!(ops.contains("vent_56_32"), "the rich vent's stone: {ops}");

    let mut near = world;
    let mut placeable = Feature::new("vent", "rich", [40, 40]);
    placeable.site = Some([36, 40, GROUND]);
    near.features.push(placeable);
    let (script, played) = play(near);
    let first = composing_ops(&script.transcript);
    let covering = op_value(
        &first,
        "replace",
        "/declarative/route/0/place_beacon/at/covering",
    )
    .map(|value| compact(&value));
    assert_eq!(
        covering.as_deref(),
        Some(r#"{ "feature_id": "vent_40_40" }"#),
        "the vent placeable now is first: {}",
        played.why
    );
}

/// A Spire-grown core sphere is read where a tap is looked for (fix pass 1,
/// item 5): a covered vent 30 voxels from the core, past the base radius of
/// 24 and inside the grown 36, is a tap pair the probe asks about; at the
/// base radius it is not.
#[test]
fn a_tap_inside_a_spire_grown_sphere_is_found() {
    let world = |radius: i64| {
        let mut tap = Script::new(0);
        let mut vent = Feature::new("vent", "rich", [62, 32]);
        vent.covered = true;
        tap.features.push(vent);
        tap.on_reads
            .insert((String::from("b_00"), String::from("vent_62_32")));
        tap.radii.insert(String::from("b_00"), radius);
        tap
    };
    let probed = |radius: i64| {
        let (script, _) = play(world(radius));
        script
            .transcript
            .iter()
            .any(|line| line.starts_with("resolve_refs") && line.contains("vent_62_32"))
    };
    assert!(probed(36), "the grown sphere's tap is probed");
    assert!(!probed(24), "the base sphere does not reach it");
}

/// A goal the round's share cannot hold is no goal this round (fix pass 1):
/// three far rich seams whose stones rank above a near vent by rate, each too
/// long to fit the segment's share, no longer fill the top-k, so the vent
/// placeable now is composed.
#[test]
fn goals_too_long_for_the_share_do_not_crowd_out_one_that_fits() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.segment_ms = 60_000;
    world.remaining_ms = 60_000;
    for x in [2, 4, 6] {
        let mut seam = Feature::new("seam", "rich", [x, 63]);
        seam.site = None;
        // Far enough that its walk (500 ms a voxel) passes the 42 s share.
        seam.stone = Some([x, 75, GROUND]);
        world.features.push(seam);
    }
    let mut vent = Feature::new("vent", "lean", [40, 32]);
    vent.site = Some([36, 32, GROUND]);
    world.features.push(vent);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = composing_ops(&script.transcript);
    assert_eq!(
        op_value(
            &ops,
            "replace",
            "/declarative/route/0/place_beacon/at/covering"
        )
        .map(|value| compact(&value))
        .as_deref(),
        Some(r#"{ "feature_id": "vent_40_32" }"#),
        "{}",
        played.why
    );
}

// ---------------------------------------------------------------------------
// Fix pass 2: each step's timeout is its own
// ---------------------------------------------------------------------------

/// The travel estimate's allowance for the wait before a walk starts, as the
/// rules text derives it: `(4095 - 1) / repath_cap_per_tick + 1` ticks of
/// 50 ms (`crates/operator/src/tuning.rs`' `walk_allowance_ms`, which
/// `crates/gamectl/tests/ladder.rs` holds to the sim's).
fn walk_allowance_ms() -> i64 {
    let ticks = (4_095_i64 - 1)
        .checked_div(rules_row(&["locomotion", "repath_cap_per_tick"]))
        .expect("a positive repath cap");
    (ticks + 1) * 50
}

/// Every placement a round composes, as the whole step it seals: each step
/// the patch adds whole, and the template's own place step with what the
/// patch writes into it (its `covering`, its `timeout_ms`), read from the
/// text the composing `patch_plan` was given.
fn composed_placements(transcript: &[String]) -> Vec<Json> {
    let params = transcript
        .iter()
        .find_map(|line| line.strip_prefix("patch_plan "))
        .and_then(|params| read(params).ok())
        .expect("one composing patch");
    let base = params
        .get("playbook_jsonc")
        .and_then(text)
        .and_then(|jsonc| read(&strip_comments(jsonc)).ok())
        .expect("the template the patch was applied to");
    let ops = composing_ops(transcript);
    let mut steps: Vec<Json> = ops
        .iter()
        .filter(|op| matches!(op.get("op").and_then(text), Some("add" | "replace")))
        .filter_map(|op| op.get("value"))
        .filter(|step| step.get("place_beacon").is_some())
        .cloned()
        .collect();
    for op in &ops {
        let Some(path) = op.get("path").and_then(text) else {
            continue;
        };
        let Some(step_at) = path.strip_suffix("/timeout_ms") else {
            continue;
        };
        let mut step = pointer_get(&base, step_at)
            .cloned()
            .expect("the template's place step");
        let covering = format!("{step_at}/place_beacon/at/covering");
        if let (Json::Object(members), Some(value)) = (&mut step, op.get("value")) {
            members.retain(|(key, _)| key != "timeout_ms");
            members.push((String::from("timeout_ms"), value.clone()));
        }
        if let Some(named) = ops
            .iter()
            .find(|op| op.get("path").and_then(text) == Some(covering.as_str()))
            .and_then(|op| op.get("value"))
            && let Some(Json::Object(place)) = match &mut step {
                Json::Object(members) => members
                    .iter_mut()
                    .find(|(key, _)| key == "place_beacon")
                    .map(|(_, place)| place),
                _ => None,
            }
            && let Some((_, Json::Object(at))) = place.iter_mut().find(|(key, _)| key == "at")
        {
            at.clear();
            at.push((String::from("covering"), named.clone()));
        }
        steps.push(step);
    }
    steps
}

/// The worlds the timeout property is held over: a busy round, a far vent's
/// stone, a raid, a licensed core, a round with armed enemies by the core (a
/// guard beside the goals) and the same with every goal gone (the guard
/// alone fills Defend the Core).
fn timeout_worlds() -> Vec<(&'static str, Script)> {
    let mut threatened = Script::busy(0);
    threatened.round = 2;
    threaten(&mut threatened);
    let mut guard_alone = Script::new(0);
    let mut start = Feature::new("seam", "standard", [36, 34]);
    start.covered = true;
    guard_alone.features.push(start);
    guard_alone.round = 3;
    threaten(&mut guard_alone);
    vec![
        ("busy", Script::busy(0)),
        ("far vent", far_vent()),
        ("raid", raid_world()),
        ("licensed", licensed()),
        ("threatened", threatened),
        ("guard alone", guard_alone),
    ]
}

/// No composed placement times out before its own price (fix pass 2, item
/// 1): a `place_beacon`'s timeout bounds its walk, and every one Easy composes
/// -- the template's own place step, a copy of it, a stone, a raid, a guard
/// post, a Survey post -- carries a timeout of at least its walk from the core
/// (the scripted estimate's leg), its on-site time as Easy prices it, and the
/// travel estimate's allowance.
#[test]
fn no_composed_placement_times_out_before_its_own_price() {
    let easy = Easy::new(&rules_json()).expect("the rules text reads");
    let allowance = walk_allowance_ms();
    assert_eq!(allowance, 12_800, "the committed repath cap's allowance");
    let mut checked = 0_usize;
    for (what, world) in timeout_worlds() {
        let (script, played) = play(world);
        assert_eq!(played.submitted, Submitted::Own, "{what}: {}", played.why);
        let core = script
            .beacons
            .iter()
            .find(|beacon| beacon.core && beacon.owner == script.seat)
            .map(|beacon| beacon.at)
            .expect("the seat's core");
        for step in composed_placements(&script.transcript) {
            let at = step
                .get("place_beacon")
                .and_then(|place| place.get("at"))
                .expect("a placement's location");
            let site = script.place(at).expect("the script answers the site");
            let walk =
                (i64::from(core[0] - site[0]).abs() + i64::from(core[1] - site[1]).abs()) * 500;
            let on_site = easy.on_site_ms(&step).expect("Easy prices the step");
            let timeout = match step.get("timeout_ms") {
                Some(Json::Number(lexeme)) => lexeme.parse::<i64>().expect("a timeout"),
                _ => panic!("{what}: a placement with no timeout: {}", compact(&step)),
            };
            eprintln!(
                "{what}: {} walk {walk} on site {on_site} timeout {timeout}",
                step.get("label").and_then(text).unwrap_or("?")
            );
            assert!(
                timeout >= walk + on_site + allowance,
                "{what}: {timeout} ms against a walk of {walk}, {on_site} on site and the \
                 {allowance} allowance: {}",
                compact(&step)
            );
            checked += 1;
        }
    }
    assert!(checked >= 6, "every world composed a placement: {checked}");
}

// ---------------------------------------------------------------------------
// Fix pass 2: one ranking
// ---------------------------------------------------------------------------

/// A world of the reviewer's probe (fix pass 2, item 3): a 60 s segment, so
/// a 42 s share; the starting seam covered beside the core; three stones
/// toward rich seams whose site is at `y`; and a near lean vent.
fn crowded(y: i32) -> Script {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.segment_ms = 60_000;
    world.remaining_ms = 60_000;
    let mut start = Feature::new("seam", "standard", [36, 34]);
    start.covered = true;
    start.travel_ms = Some(3_000);
    world.features.push(start);
    for x in [2, 4, 6] {
        let mut seam = Feature::new("seam", "rich", [x, 63]);
        seam.site = None;
        seam.stone = Some([x, y, GROUND]);
        world.features.push(seam);
    }
    let mut vent = Feature::new("vent", "lean", [40, 32]);
    vent.site = Some([36, 32, GROUND]);
    world.features.push(vent);
    world
}

/// Two raiders of seat 1 at the west edge of the core's sphere: the threat a
/// guard post is scored on, far enough from a vent east of the core that the
/// vent is charged no risk for them (risk is counted within one sphere radius
/// of a goal's site).
fn threaten_from_the_west(world: &mut Script) {
    for (n, at) in [[10, 32, GROUND], [10, 34, GROUND]].into_iter().enumerate() {
        world.entities.push(Entity {
            id: format!("u_9{n}"),
            kind: "unit",
            subtype: "raider",
            owner: 1,
            at,
        });
    }
}

/// The reviewer's probe itself (fix pass 2, items 2 and 3), a Survey post due
/// or not: the post is funded ahead of the goals (M7's `sense3-scouts`), and
/// what it leaves of the share still holds one, so the round is never the post
/// alone.
/// Each round composes its best goal by utility per second that fits: with a
/// fresh sighting, the raid on it (and no post is due); else the stone where
/// its site is near enough to fit the share (its served Mine is worth more
/// per second than the lean vent's Generator), the vent where the stone no
/// longer fits.
#[test]
fn a_due_survey_post_never_crowds_out_the_goals() {
    for y in [40_i32, 44, 48, 52, 56, 60, 64, 68] {
        for fresh in [false, true] {
            let mut world = crowded(y);
            if fresh {
                world.beacons.push(Beacon {
                    id: String::from("e_01"),
                    at: [60, 60, GROUND],
                    owner: 1,
                    core: false,
                    powered: false,
                    priority: "",
                });
                world.sighting_ages.insert(String::from("e_01"), 0);
            }
            let (script, played) = play(world);
            let ops = compact(&Json::Array(composing_ops(&script.transcript)));
            eprintln!(
                "y {y} fresh {fresh}: vent {} stone {} raid {} survey {}",
                ops.contains("vent_40_32"),
                ops.contains("toward"),
                ops.contains("\"e_01\""),
                ops.contains("survey_post")
            );
            let goal = if fresh {
                ops.contains("\"e_01\"")
            } else {
                ops.contains("vent_40_32") || ops.contains("toward")
            };
            assert!(goal, "y {y}, fresh {fresh}: {} -- {ops}", played.why);
            assert_eq!(ops.contains("survey_post"), !fresh, "y {y}: {ops}");
        }
    }
}

/// A goal placeable now outranks a stone toward a feature of the same worth
/// (fix pass 2, item 2): two rich seams, one with a site the seat's spheres
/// allow, a 20 s walk away, and one no site covers whose stone is an 8 s
/// walk. The stone's worth is its Mine's discounted by the stone and the two
/// rounds its chain takes, so the Mine placeable now is composed and the
/// stone is not, though its own walk is the shorter.
#[test]
fn a_goal_placeable_now_outranks_a_stone_toward_a_feature_of_the_same_worth() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    let mut near = Feature::new("seam", "rich", [56, 32]);
    near.site = Some([72, 32, GROUND]);
    world.features.push(near);
    let mut far = Feature::new("seam", "rich", [8, 32]);
    far.site = None;
    far.stone = Some([24, 32, GROUND]);
    world.features.push(far);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(ops.contains("seam_56_32"), "{} -- {ops}", played.why);
    assert!(!ops.contains("toward"), "{} -- {ops}", played.why);
}

/// A chain once begun is continued (fix pass 2, item 2): the seat's stone
/// `b_02` stands north of its core, its sphere holding no feature, so it is
/// the stone toward the rich seam further north, whose gap to the seat's
/// spheres it closed by its whole radius. A second far rich seam east of the
/// core has a nearer stone site, and would rank first, but its gap the stone
/// closed not at all: only the begun chain's stone is weighed, and composed.
#[test]
fn a_chain_once_begun_is_continued_toward_its_feature() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.beacons.push(Beacon {
        id: String::from("b_02"),
        at: [32, 56, GROUND],
        owner: 0,
        core: false,
        powered: true,
        priority: "normal",
    });
    let mut north = Feature::new("seam", "rich", [32, 110]);
    north.site = None;
    north.stone = Some([32, 80, GROUND]);
    world.features.push(north);
    let mut east = Feature::new("seam", "rich", [80, 40]);
    east.site = None;
    east.stone = Some([56, 40, GROUND]);
    world.features.push(east);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(towards(&script.transcript, "seam_32_110"), 1);
    assert_eq!(towards(&script.transcript, "seam_80_40"), 0);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(
        ops.contains(r#""toward": { "feature": { "feature_id": "seam_32_110" } }"#),
        "{} -- {ops}",
        played.why
    );
}

/// A begun chain whose `toward` is refused is shown unreachable: the rest of
/// the far features are weighed, and the round reaches toward another.
#[test]
fn a_begun_chain_refused_its_stone_weighs_the_rest() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.beacons.push(Beacon {
        id: String::from("b_02"),
        at: [32, 56, GROUND],
        owner: 0,
        core: false,
        powered: true,
        priority: "normal",
    });
    let mut north = Feature::new("seam", "rich", [32, 110]);
    north.site = None;
    north.stone = None;
    world.features.push(north);
    let mut east = Feature::new("seam", "rich", [80, 40]);
    east.site = None;
    east.stone = Some([56, 40, GROUND]);
    world.features.push(east);
    let (script, played) = play(world);
    assert_eq!(towards(&script.transcript, "seam_32_110"), 1);
    assert_eq!(towards(&script.transcript, "seam_80_40"), 1);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(
        ops.contains(r#""toward": { "feature": { "feature_id": "seam_80_40" } }"#),
        "{} -- {ops}",
        played.why
    );
}

/// The Spire's time is its priced step's, paid out of the hold (fix pass 2,
/// item 6): the same Hold & Build round with and without the licence, its
/// goals unchanged, holds shorter by exactly the `queue_spire` step's price
/// as Easy prices it (`crates/gamectl/tests/pricing.rs` holds that price to
/// the verifier's).
#[test]
fn the_spire_takes_its_priced_time_out_of_the_hold() {
    let world = || {
        let mut world = Script::busy(0);
        world.features.retain(|feature| feature.id != "seam_20_60");
        world.survey_post = Some([34, 34, GROUND]);
        world.treasury = 10_000;
        world
    };
    let hold_of = |world: Script| {
        let (script, played) = play(world);
        assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
        let ops = composing_ops(&script.transcript);
        op_value(&ops, "replace", "/declarative/route/1/hold/ms")
            .and_then(|value| match value {
                Json::Number(n) => n.parse::<i64>().ok(),
                _ => None,
            })
            .expect("the hold, a number")
    };
    let unlicensed = hold_of(world());
    let mut licensed = world();
    licensed.licences = vec![SPIRE_LICENCE];
    let with_spire = hold_of(licensed);
    let easy = Easy::new(&rules_json()).expect("the rules text reads");
    let spire = easy
        .on_site_ms(&pharmakos_operator::steps::spire(
            "b_00",
            SpireKind::Resonance,
        ))
        .expect("the Spire's step prices");
    assert!(spire > 0);
    assert_eq!(
        unlicensed - with_spire,
        spire,
        "{unlicensed} and {with_spire}"
    );
}

/// Beside a goal, both Spires' steps stand in front of the template's in their
/// cards' order, so the first card's is paid first in the Push; and both take
/// their time out of the hold, each step's own price.
#[test]
fn both_spires_stand_in_their_cards_order_and_take_their_time_out_of_the_hold() {
    let hold_with = |first: &str, second: &str, licences: Vec<&'static str>, queued: &[&str]| {
        let cards = format!(
            r#"{first}, {second},
               {{"when": {{"always": {{}}}}, "play": {{"cover_vent": {{"choose": {{"kind": "NEAREST"}}}}}}}}"#
        );
        let mut world = Script::busy(0);
        world.treasury = 10_000;
        world.licences = licences;
        let (script, played) = play_arm(world, doctrine_of(&cards));
        assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
        assert_eq!(spires_queued(&script.transcript), queued);
        match op_value(
            &composing_ops(&script.transcript),
            "replace",
            "/declarative/route/1/hold/ms",
        ) {
            Some(Json::Number(ms)) => ms.parse::<i64>().expect("whole milliseconds"),
            other => panic!("the hold, a number: {other:?}"),
        }
    };
    let easy = Easy::new(&rules_json()).expect("the rules text reads");
    let price = |kind| {
        easy.on_site_ms(&pharmakos_operator::steps::spire("b_00", kind))
            .expect("the Spire's step prices")
    };
    for (first, second, both) in [
        (
            RESONANCE_CARD,
            SENSOR_CARD,
            ["resonance_spire", "sensor_spire"],
        ),
        (
            SENSOR_CARD,
            RESONANCE_CARD,
            ["sensor_spire", "resonance_spire"],
        ),
    ] {
        let none = hold_with(first, second, Vec::new(), &[]);
        let sensor = none - price(SpireKind::Sensor);
        assert_eq!(
            hold_with(first, second, vec![SENSOR_LICENCE], &["sensor_spire"]),
            sensor
        );
        assert_eq!(
            hold_with(first, second, vec![SPIRE_LICENCE, SENSOR_LICENCE], &both),
            sensor - price(SpireKind::Resonance)
        );
    }
}

/// A begun chain whose stone no round's share carries is out of reach this
/// round, as a refused `toward` is: the rest of the far features are weighed,
/// and the round reaches toward another, rather than seal nothing of its own.
#[test]
fn a_begun_chain_whose_stone_does_not_fit_weighs_the_rest() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.segment_ms = 60_000;
    world.remaining_ms = 60_000;
    world.beacons.push(Beacon {
        id: String::from("b_02"),
        at: [32, 56, GROUND],
        owner: 0,
        core: false,
        powered: true,
        priority: "normal",
    });
    // The chain's stone: 62 voxels north of the core, 31 s of walk, which
    // with its deploy is past the 42 s share.
    let mut north = Feature::new("seam", "rich", [32, 110]);
    north.site = None;
    north.stone = Some([32, 94, GROUND]);
    world.features.push(north);
    let mut east = Feature::new("seam", "rich", [80, 40]);
    east.site = None;
    east.stone = Some([44, 40, GROUND]);
    world.features.push(east);
    let (script, played) = play(world);
    assert_eq!(towards(&script.transcript, "seam_32_110"), 1);
    assert_eq!(towards(&script.transcript, "seam_80_40"), 1);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(
        ops.contains(r#""toward": { "feature": { "feature_id": "seam_80_40" } }"#),
        "{} -- {ops}",
        played.why
    );
}

// ---------------------------------------------------------------------------
// Fix pass 3: exact rates
// ---------------------------------------------------------------------------

/// A vent at `[x, 32]` whose site is four voxels west of it, its travel the
/// scripted walk from the core to that site.
fn vent_at(grade: &'static str, x: i32) -> Feature {
    let mut vent = Feature::new("vent", grade, [x, 32]);
    vent.travel_ms = Some(i64::from((x - 4 - 32).abs()) * 500);
    vent.site = Some([x - 4, 32, GROUND]);
    vent
}

/// The review's probe (fix pass 3, item 2): a lean vent beside the core, 140
/// points in 17.5 s, and a standard vent 240 points in 29.5 s, with $160 for
/// one. The standard vent's rate is the higher (8.14 against 8.0 points a
/// second), and a rate divided down to whole points a second tied them at 8,
/// so the lean one went first on its lower id. Compared exactly, the standard
/// vent is funded.
#[test]
fn the_higher_rate_is_funded_however_close() {
    let mut world = Script::new(0);
    world.treasury = 160;
    world.features.push(vent_at("lean", 36));
    world.features.push(vent_at("standard", 60));
    let (script, played) = play(world);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(ops.contains("vent_60_32"), "{} -- {ops}", played.why);
    assert!(!ops.contains("vent_36_32"), "{} -- {ops}", played.why);
}

/// The funding order is the exact rate order (fix pass 3, item 2): over
/// generated worlds of vents at random grades and distances, with the
/// treasury for one, the vent composed is the one of the highest utility per
/// second by exact cross-multiplication of its points and its time, ties to
/// the lowest id (the nearest, then the name).
#[test]
fn the_funding_order_is_the_exact_rate_order() {
    let easy = Easy::new(&rules_json()).expect("the rules text reads");
    let mut seed: u64 = 0x0005_eed0;
    let mut next = |below: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((seed >> 33) % below).expect("small")
    };
    let mut checked = 0;
    for _ in 0..200 {
        let mut world = Script::new(0);
        world.treasury = 160;
        let mut vents: Vec<(i64, i64, String, i64)> = Vec::new();
        for _ in 0..3 {
            let x = i32::try_from(37 + next(28)).expect("a column");
            let (grade, points) = *[("lean", 140_i64), ("standard", 240), ("rich", 340)]
                .get(usize::try_from(next(3)).expect("an index"))
                .expect("a grade");
            let vent = vent_at(grade, x);
            if world.features.iter().any(|held| held.id == vent.id) {
                continue;
            }
            let walk = vent.travel_ms.expect("a travel");
            vents.push((points, walk, vent.id.clone(), walk));
            world.features.push(vent);
        }
        let (script, played) = play(world);
        if played.submitted != Submitted::Own {
            continue;
        }
        let ops = composing_ops(&script.transcript);
        let Some(on_site) = template("hold_and_build")
            .and_then(|(text, _)| read(&strip_comments(&text)).ok())
            .and_then(|body| pointer_get(&body, "/declarative/route/0").cloned())
            .and_then(|step| easy.on_site_ms(&step))
        else {
            panic!("Hold & Build's place step prices");
        };
        // The best by exact rate, ties to the nearest, then the name.
        let best = vents
            .iter()
            .max_by(|a, b| {
                let (ta, tb) = (i128::from(a.1 + on_site), i128::from(b.1 + on_site));
                (i128::from(a.0) * tb)
                    .cmp(&(i128::from(b.0) * ta))
                    .then_with(|| b.3.cmp(&a.3))
                    .then_with(|| b.2.cmp(&a.2))
            })
            .expect("a vent");
        let written = compact(&Json::Array(ops));
        assert!(
            written.contains(&best.2),
            "{vents:?}: {} -- {written}",
            played.why
        );
        checked += 1;
    }
    assert!(checked > 100, "{checked} worlds composed");
}

// ---------------------------------------------------------------------------
// The top-k cut after a funded post (decisions-log item 238)
// ---------------------------------------------------------------------------

/// With armed enemies by the core the guard ranks first and is funded, and
/// leaves part of the 42 s share. Three stones toward rich seams, each 27 s
/// of route, outrank the near lean vent and fit the whole share, but not
/// what the guard leaves; the vent, 19.5 s, does. Kept on the list the
/// stones would hold the top-k's other places and nothing past the guard
/// would be composed; cut again against what the guard leaves, the vent is.
#[test]
fn stones_that_fit_the_share_but_not_what_the_guard_leaves_never_crowd_out_the_vent() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.segment_ms = 60_000;
    world.remaining_ms = 60_000;
    world.round = 2;
    threaten_from_the_west(&mut world);
    scouts_already_out(&mut world);
    let mut start = Feature::new("seam", "standard", [36, 34]);
    start.covered = true;
    start.travel_ms = Some(3_000);
    world.features.push(start);
    for x in [30, 32, 34] {
        let mut seam = Feature::new("seam", "rich", [x, 70]);
        seam.site = None;
        seam.stone = Some([x, 62, GROUND]);
        world.features.push(seam);
    }
    world.features.push(vent_at("lean", 40));
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(ops.contains("place_guard"), "{} -- {ops}", played.why);
    assert!(ops.contains("vent_40_32"), "{} -- {ops}", played.why);
    assert!(!ops.contains("toward"), "{} -- {ops}", played.why);
}

/// The same world with no threat, which is what makes the test above a
/// test of the second cut: the stones fit the whole share and outrank the
/// vent, so with no post funded nothing is cut again and the round is a
/// stone, the best goal by utility per second, and no guard.
#[test]
fn with_no_post_funded_the_cut_is_against_the_whole_share() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.segment_ms = 60_000;
    world.remaining_ms = 60_000;
    world.round = 2;
    scouts_already_out(&mut world);
    let mut start = Feature::new("seam", "standard", [36, 34]);
    start.covered = true;
    start.travel_ms = Some(3_000);
    world.features.push(start);
    for x in [30, 32, 34] {
        let mut seam = Feature::new("seam", "rich", [x, 70]);
        seam.site = None;
        seam.stone = Some([x, 62, GROUND]);
        world.features.push(seam);
    }
    world.features.push(vent_at("lean", 40));
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(!ops.contains("place_guard"), "{} -- {ops}", played.why);
    assert!(ops.contains("toward"), "{} -- {ops}", played.why);
}

/// Decisions-log item 252: a stone the walk is certain to refuse never holds
/// a place. In the world above, with no threat and an 80 s segment, so a
/// share the stone and the vent both fit, the best goal is a stone;
/// the two other stones then hold the top-k's other places, and the walk
/// refuses both (a round walks toward one far feature), so nothing past the
/// first stone was ever walked. Cut again once the stone is funded, they are
/// left out, and the vent behind them, which fits what the stone leaves, is
/// composed beside it.
#[test]
fn a_second_stone_never_crowds_out_the_vent() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.segment_ms = 80_000;
    world.remaining_ms = 80_000;
    world.round = 2;
    scouts_already_out(&mut world);
    let mut start = Feature::new("seam", "standard", [36, 34]);
    start.covered = true;
    start.travel_ms = Some(3_000);
    world.features.push(start);
    for x in [30, 32, 34] {
        let mut seam = Feature::new("seam", "rich", [x, 70]);
        seam.site = None;
        seam.stone = Some([x, 62, GROUND]);
        world.features.push(seam);
    }
    world.features.push(vent_at("lean", 40));
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert_eq!(
        ops.matches("\"toward\"").count(),
        1,
        "{} -- {ops}",
        played.why
    );
    assert!(ops.contains("vent_40_32"), "{} -- {ops}", played.why);
}

/// Decisions-log item 252: a funded goal cuts the list again, as a funded
/// post does. In a 60 s segment, a rich vent close by is the best goal; two
/// rich vents farther off rank next and fit the whole share, but not what
/// the first leaves; a lean vent beside the core ranks fourth, outside the
/// top-k, and fits what the first leaves. Kept on the list, the far vents
/// would be walked and refused and nothing past them composed; cut again
/// once the first is funded, the lean vent is.
#[test]
fn a_funded_goal_cuts_the_list_again() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.segment_ms = 60_000;
    world.remaining_ms = 60_000;
    world.round = 2;
    for x in [44, 60, 62] {
        world.features.push(vent_at("rich", x));
    }
    world.features.push(vent_at("lean", 40));
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(ops.contains("vent_44_32"), "{} -- {ops}", played.why);
    assert!(ops.contains("vent_40_32"), "{} -- {ops}", played.why);
}

// ---------------------------------------------------------------------------
// Fix pass 3: the segment fit, held by its own case
// ---------------------------------------------------------------------------

/// A step whose timeout is longer than the segment is not composed (fix pass
/// 3, item 4): in a 40 s segment, so a 28 s share, a vent 27.5 s of route
/// away fits the share, but its timeout (its walk, its on-site time and the
/// estimate's 12.8 s allowance, 40.3 s) is past the segment, so it could not
/// finish in the round and is not composed.
#[test]
fn a_step_whose_timeout_is_past_the_segment_is_not_composed() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.segment_ms = 40_000;
    world.remaining_ms = 40_000;
    world.features.push(vent_at("lean", 56));
    let (script, played) = play(world);
    let composed = script
        .transcript
        .iter()
        .any(|line| line.starts_with("patch_plan ") && line.contains("vent_56_32"));
    assert!(!composed, "{}", played.why);
    // The same vent in a segment long enough for its timeout is composed.
    let mut long = Script::new(0);
    long.treasury = 1_000;
    long.segment_ms = 41_000;
    long.remaining_ms = 41_000;
    long.features.push(vent_at("lean", 56));
    let (script, played) = play(long);
    let ops = compact(&Json::Array(composing_ops(&script.transcript)));
    assert!(ops.contains("vent_56_32"), "{} -- {ops}", played.why);
}

// ---------------------------------------------------------------------------
// Fix pass 3: a failed stone is noticed (fix pass 4: through the carried draft)
// ---------------------------------------------------------------------------

/// The `toward` failure line the gateway writes for a timed-out step.
fn timed_out() -> (&'static str, String) {
    (
        "step_failed",
        String::from(
            "A step failed (timeout): it ran past its timeout. Its on_fail decided what came next.",
        ),
    )
}

/// Round 2 of the far vent's world: last round's seal, which the gateway
/// carried into this Lull as the seat's draft `carried` stamped with round 2,
/// walked a stone toward `vent_56_32` as its route step 2, and the last
/// Push's feed says that step failed on `timeout`.
fn a_stone_failed_last_round() -> Script {
    let mut world = far_vent();
    world.round = 2;
    let carried = r#"{"schema_version": {"major": 1, "minor": 0}, "meta": {"title": "Hold & Build"},
        "kind": "PLAYBOOK", "declarative": {"route": [
        {"label": "deepen_core", "interface": {"beacon": {"beacon_id": "b_00"}, "rows": []}},
        // The stone, step 2.
        {"label": "stone", "place_beacon": {"at": {"toward": {"feature": {"feature_id": "vent_56_32"}}}}, "timeout_ms": 1000},
        {"label": "hold", "hold": {"ms": 1000}}]}}"#;
    world
        .drafts
        .insert(String::from(CARRIED_DRAFT_ID), (2, carried.to_owned()));
    world.feed_steps = vec![
        ("step_started", String::from("Step 1 started.")),
        ("step_completed", String::from("Step 1 completed.")),
        ("step_started", String::from("Step 2 started.")),
        timed_out(),
    ];
    world
}

/// A stone that failed last round is not weighed again unchanged (fix pass
/// 3, item 6): its chain ends this round as a refused `toward` ends it. The
/// last Push's feed counts a failed step of the seat's own, the carried
/// draft says that step was the stone toward `vent_56_32`, and this round
/// makes no `toward` estimate for it.
#[test]
fn a_stone_that_failed_last_round_is_not_weighed_again() {
    let (script, played) = play(a_stone_failed_last_round());
    assert_eq!(
        towards(&script.transcript, "vent_56_32"),
        0,
        "{}",
        played.why
    );
    assert_eq!(
        script
            .transcript
            .iter()
            .filter(|line| line.starts_with("get_draft"))
            .collect::<Vec<_>>(),
        [r#"get_draft { "draft_id": "carried" }"#],
    );
    assert_eq!(
        played.failed_stones,
        FailedStones::Known(vec![String::from("vent_56_32")])
    );
}

/// What does not say a stone failed leaves it weighed, and says which it is:
/// a failure inside a rule's body (its steps are numbered in the body) and a
/// step that completed are no failed stone; a carried draft stamped with
/// another round, no carried draft at all, a refused `get_draft` and a
/// carried seal that does not read are [`FailedStones::Unread`], each with
/// its cause, and never "nothing failed".
#[test]
fn only_a_failed_stone_of_last_rounds_seal_ends_its_chain() {
    let mut in_rule = a_stone_failed_last_round();
    in_rule.feed_steps = vec![
        ("step_started", String::from("Step 1 started.")),
        ("rule_fired", String::from("Rule 1 fired.")),
        ("step_started", String::from("Step 2 started.")),
        timed_out(),
        ("rule_ended", String::from("Rule 1 ended.")),
    ];
    let mut older = a_stone_failed_last_round();
    older.round = 3;
    let mut none_carried = a_stone_failed_last_round();
    none_carried.drafts.clear();
    let mut completed = a_stone_failed_last_round();
    completed.feed_steps = vec![
        ("step_started", String::from("Step 2 started.")),
        ("step_completed", String::from("Step 2 completed.")),
    ];
    let mut unreadable = a_stone_failed_last_round();
    unreadable.drafts.insert(
        String::from(CARRIED_DRAFT_ID),
        (2, String::from("{ not json")),
    );
    let mut past_route = a_stone_failed_last_round();
    past_route.feed_steps = vec![
        ("step_started", String::from("Step 9 started.")),
        timed_out(),
    ];
    for (what, world, expected) in [
        ("in a rule's body", in_rule, Expected::Nothing),
        ("completed", completed, Expected::Nothing),
        (
            "an older draft",
            older,
            Expected::Unread(StonesUnread::CarriedOfRound(2)),
        ),
        (
            "no carried draft",
            none_carried,
            Expected::Unread(StonesUnread::NoCarriedSeal),
        ),
        ("unreadable", unreadable, Expected::UnreadCarried),
        ("past the route", past_route, Expected::UnreadCarried),
    ] {
        let (script, played) = play(world);
        assert_eq!(
            towards(&script.transcript, "vent_56_32"),
            1,
            "{what}: {}",
            played.why
        );
        match expected {
            Expected::Nothing => assert_eq!(played.failed_stones, FailedStones::None, "{what}"),
            Expected::Unread(why) => {
                assert_eq!(
                    played.failed_stones,
                    FailedStones::Unread {
                        known: Vec::new(),
                        why
                    },
                    "{what}"
                );
                assert!(
                    played.why.contains("is not all known"),
                    "{what}: {}",
                    played.why
                );
            }
            Expected::UnreadCarried => {
                assert!(
                    matches!(
                        &played.failed_stones,
                        FailedStones::Unread {
                            why: StonesUnread::CarriedUnread(refused),
                            ..
                        } if refused.method == "get_draft" && refused.code == "MALFORMED"
                    ),
                    "{what}: {:?}",
                    played.failed_stones
                );
                assert!(
                    played.why.contains("is not all known"),
                    "{what}: {}",
                    played.why
                );
            }
        }
    }
}

/// A `get_draft` of the carried seal that the gateway refuses is
/// [`FailedStones::Unread`] with the refusal, and the stone is weighed.
#[test]
fn a_refused_carried_draft_is_unread_with_its_refusal() {
    let mut refused = a_stone_failed_last_round();
    refused.refuse_draft = Some("RATE_LIMITED");
    let (_, played) = play(refused);
    assert!(
        matches!(
            &played.failed_stones,
            FailedStones::Unread {
                why: StonesUnread::CarriedUnread(refused),
                ..
            } if refused.code == "RATE_LIMITED"
        ),
        "{:?}",
        played.failed_stones
    );
}

/// What [`only_a_failed_stone_of_last_rounds_seal_ends_its_chain`] expects of
/// a case.
enum Expected {
    /// No failed stone.
    Nothing,
    /// Not known, for this cause.
    Unread(StonesUnread),
    /// Not known: the carried seal refused as `MALFORMED`.
    UnreadCarried,
}

/// A built-in seat writes nothing but its own seal (fix pass 4, item 1): an
/// own seal and a safe one alike leave the seat's drafts as they were.
#[test]
fn a_built_in_seat_writes_no_draft() {
    let (script, played) = play(far_vent());
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert!(script.drafts.is_empty());
    let mut nothing = Script::new(0);
    nothing.treasury = 0;
    let (script, played) = play(nothing);
    assert_eq!(played.submitted, Submitted::Safe, "{}", played.why);
    assert!(script.drafts.is_empty());
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.starts_with("save_draft")),
        "{:#?}",
        script.transcript
    );
}

/// A Lull after the first whose feed shows no Push, as a Lull resumed from a
/// save opens (fix pass 4, item 2), does not know the last Push's failed
/// steps: that is the one typed state, no carried seal is read, every stone
/// is weighed, no guard is placed with no threat in sight, and the "why" says
/// so. A first round, which had no Push, reads nothing as unread.
#[test]
fn a_lull_whose_feed_shows_no_push_reads_it_as_unread() {
    let mut resumed = a_stone_failed_last_round();
    resumed.push = Push::NotShown;
    resumed.feed_steps.clear();
    let (script, played) = play(resumed);
    assert_eq!(
        played.failed_stones,
        FailedStones::Unread {
            known: Vec::new(),
            why: StonesUnread::Push(PushUnread::Resumed),
        }
    );
    assert_eq!(
        towards(&script.transcript, "vent_56_32"),
        1,
        "{}",
        played.why
    );
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.starts_with("get_draft")),
        "{:#?}",
        script.transcript
    );
    assert!(
        played.why.contains("not in this Lull's feed"),
        "{}",
        played.why
    );
    assert!(
        !composing_ops(&script.transcript)
            .iter()
            .any(|op| compact(op).contains("DEFEND")),
        "no guard without a threat"
    );
    let mut first = far_vent();
    first.push = Push::NotShown;
    let (_, played) = play(first);
    assert_eq!(played.failed_stones, FailedStones::None);
    assert!(
        !played.why.contains("not in this Lull's feed"),
        "{}",
        played.why
    );
}

/// Failures past the lines a round reads are the same typed state as a
/// resumed Lull's (fix pass 4, item 3): the digest counts two failed steps
/// of the seat's own and the pages serve one, the stone it names is left
/// out, and the round says the rest were not read, never "only one failed".
#[test]
fn failures_past_the_pages_read_are_unread_with_the_ones_seen() {
    let mut world = a_stone_failed_last_round();
    world.unserved_failures = 1;
    let (script, played) = play(world);
    assert_eq!(
        played.failed_stones,
        FailedStones::Unread {
            known: vec![String::from("vent_56_32")],
            why: StonesUnread::Push(PushUnread::PastPages),
        }
    );
    assert_eq!(
        towards(&script.transcript, "vent_56_32"),
        0,
        "{}",
        played.why
    );
    assert!(
        played
            .why
            .contains(&format!("not all read within {PAGES_MAX} pages")),
        "{}",
        played.why
    );
    // Paged to the bound, no line is reached at all: nothing is known, and
    // it is said.
    let mut bound = a_stone_failed_last_round();
    bound.paging = Paging::ToTheBound;
    let (_, played) = play(bound);
    assert_eq!(
        played.failed_stones,
        FailedStones::Unread {
            known: Vec::new(),
            why: StonesUnread::Push(PushUnread::PastPages),
        }
    );
}

// ---------------------------------------------------------------------------
// The Sentry beside the core (S4's slice 1; decisions-log item 245)
// ---------------------------------------------------------------------------

/// The composing patch's `raise_sentry` steps.
fn sentry_steps(ops: &[Json]) -> Vec<Json> {
    ops.iter()
        .filter_map(|op| op.get("value"))
        .flat_map(|value| match value {
            Json::Array(steps) => steps.clone(),
            other => vec![other.clone()],
        })
        .filter(|step| step.get("label").and_then(text) == Some("raise_sentry"))
        .collect()
}

/// The `compose_build_target` calls a round made, as their parameters.
fn sentry_asks(transcript: &[String]) -> Vec<Json> {
    transcript
        .iter()
        .filter_map(|line| line.strip_prefix("compose_build_target "))
        .map(|params| read(params).unwrap())
        .collect()
}

/// A busy seat whose gateway composes Sentry targets, with a Mine beacon of
/// its own `holding` columns from its core on each axis.
fn guarded(holding: [i32; 2]) -> Script {
    let mut world = Script::busy(0);
    world.sentry_ground = Some(GROUND);
    world.treasury = 1_000;
    let [dx, dy] = holding;
    world.beacons.push(Beacon {
        id: String::from("b_01"),
        at: [32 + dx, 32 + dy, GROUND],
        owner: 0,
        core: false,
        powered: true,
        priority: "normal",
    });
    // Already cabled to the core, so the round's joins (M7's `sense1b`) lay
    // no cable to it and the Sentry's step is the round's only late patch.
    world.core_targets.push(
        read(r#"{"blueprint_id":"cable","anchor":{"beacon_anchor":{"beacon_id":"b_00"}},"cable_to":{"beacon_id":"b_01"}}"#)
            .unwrap(),
    );
    world
}

/// Where its own units do not walk. The busy seat's core at (32, 32) mines
/// the seam at (36, 34), so the seam's disc fills the east quarter, and the
/// middle of the map (31, 31) puts east first: east is not clear, and with a
/// holding to the west the next quarter clockwise, south, is. A holding to
/// the south takes south too, and west is next. Its column is asked of the
/// gateway, and the target it answers is written into one `add_build_target`
/// row of a step at the core, right after the core's dig depth, skipped
/// rather than retried; the round is Easy's own and says so.
#[test]
fn easy_raises_a_sentry_beside_its_core_facing_away_from_its_holdings() {
    for (holding, facing, column) in [
        ([-12, 0], 2, [32, 32 - SENTRY_OFFSET_COLUMNS]),
        ([0, -12], 3, [32 - SENTRY_OFFSET_COLUMNS, 32]),
    ] {
        let (script, played) = play(guarded(holding));
        assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
        assert_eq!(played.sentry, SentryRound::Raised { facing });
        let asks = sentry_asks(&script.transcript);
        assert_eq!(asks.len(), 1, "{asks:?}");
        let ask = asks.first().unwrap();
        assert_eq!(ask.get("beacon_id").and_then(text), Some("b_00"));
        assert_eq!(ask.get("blueprint_id").and_then(text), Some("sentry"));
        let at = voxel_of(ask.get("at").unwrap());
        assert_eq!([at[0], at[1]], column, "{holding:?}");
        assert_eq!(
            ask.get("rotation_quarter_turns").and_then(int),
            Some(i64::from(facing))
        );
        let ops = composing_ops(&script.transcript);
        let steps = sentry_steps(&ops);
        assert_eq!(steps.len(), 1, "raised exactly once: {ops:#?}");
        let step = compact(steps.first().unwrap());
        assert!(
            step.contains(r#""beacon": { "beacon_id": "b_00" }"#)
                && step.contains(r#""blueprint_id": "sentry""#)
                && step.contains(&format!(r#""z": {}"#, GROUND + 1))
                && step.contains(r#""on_fail": { "action": "SKIP" }"#),
            "{step}"
        );
        let adds: Vec<&str> = ops
            .iter()
            .filter(|op| op.get("path").and_then(text) == Some("/declarative/route/0"))
            .filter_map(|op| op.get("value")?.get("label").and_then(text))
            .collect();
        assert_eq!(
            adds.iter().rev().take(2).copied().collect::<Vec<_>>(),
            ["deepen_core", "raise_sentry"],
            "the Sentry's step lands right after the core's: {adds:?}"
        );
        assert!(played.why.contains("Sentry"), "{}", played.why);
    }
}

/// With no holding yet, away from the middle of the map, where its stones,
/// posts and scouts head: a core south west of the middle faces west, the
/// longer way out, and its seam's disc lies east of it.
#[test]
fn with_no_holding_the_sentry_faces_away_from_the_middle_of_the_map() {
    let mut world = Script::busy(0);
    world.sentry_ground = Some(GROUND);
    world.treasury = 1_000;
    if let Some(core) = world.beacons.first_mut() {
        core.at = [20, 26, GROUND];
    }
    let (script, played) = play(world);
    // The middle is (31, 31): 11 east and 5 north of the core, so west.
    assert_eq!(played.sentry, SentryRound::Raised { facing: 3 });
    let ask = sentry_asks(&script.transcript).into_iter().next().unwrap();
    let at = voxel_of(ask.get("at").unwrap());
    assert_eq!([at[0], at[1]], [20 - SENTRY_OFFSET_COLUMNS, 26]);
}

/// A Sentry of the seat's that a complete view shows standing, with a
/// heading, at the column Easy would raise it on.
fn standing_at(mut world: Script, at: [i32; 2], heading: u32) -> Script {
    world.entities.push(Entity {
        id: String::from("s_9"),
        kind: "structure",
        subtype: "sentry",
        owner: 0,
        at: [at[0], at[1], GROUND + 1],
    });
    world.headings.insert(String::from("s_9"), heading);
    world
}

/// A Sentry that stands is read again by the same rule. Facing south, where
/// nothing of the seat's walks, it is left as it faces: no target is asked
/// for and no step written. Facing east from there, over the edge of its
/// core's seam's disc, it is turned at the core to the first clear quarter,
/// south, by one install row's turn naming its voxel, with no rote and no
/// `$`. Standing inside the disc, every quarter holds the seat's own work;
/// with no target on the core's list anchoring it, no row reaches it, and it
/// is left as it faces.
#[test]
fn a_standing_sentry_is_left_clear_or_turned_off_its_own_ways() {
    let (script, played) = play(standing_at(guarded([-12, 0]), [32, 28], 49_152));
    assert_eq!(played.sentry, SentryRound::Stands { facing: 2 });
    assert!(sentry_asks(&script.transcript).is_empty());
    assert!(
        !composing_ops(&script.transcript)
            .iter()
            .any(|op| compact(op).contains("turn_sentry")),
        "nothing is written"
    );

    let (script, played) = play(standing_at(guarded([-12, 0]), [32, 28], 0));
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(played.sentry, SentryRound::Faced { from: 1, facing: 2 });
    assert!(
        sentry_asks(&script.transcript).is_empty(),
        "no target to ask for"
    );
    let ops = composing_ops(&script.transcript);
    let turns: Vec<String> = ops
        .iter()
        .filter_map(|op| op.get("value"))
        .flat_map(|value| match value {
            Json::Array(steps) => steps.clone(),
            other => vec![other.clone()],
        })
        .filter(|step| step.get("label").and_then(text) == Some("turn_sentry"))
        .map(|step| compact(&step))
        .collect();
    assert_eq!(turns.len(), 1, "{ops:#?}");
    let turn = turns.first().unwrap();
    assert!(
        turn.contains(r#""beacon": { "beacon_id": "b_00" }"#)
            && turn.contains(&format!(
                r#""tower": {{ "x": 32, "y": 28, "z": {} }}"#,
                GROUND + 1
            ))
            && turn.contains(r#""rotation_quarter_turns": 2"#)
            && !turn.contains("rote_id")
            && turn.contains(r#""on_fail": { "action": "SKIP" }"#),
        "{turn}"
    );
    assert!(
        played.why.contains("Turn your Sentry from east to south"),
        "{}",
        played.why
    );

    let (script, played) = play(standing_at(guarded([-12, 0]), [36, 32], 0));
    assert_eq!(played.sentry, SentryRound::Stranded { facing: 1 });
    assert!(sentry_asks(&script.transcript).is_empty());
    assert!(
        !composing_ops(&script.transcript)
            .iter()
            .any(|op| compact(op).contains("recycle_sentry")),
        "nothing is written"
    );
}

/// A standing Sentry hemmed in, inside its core's seam's disc, whose target
/// is on the core's list: Easy recycles it, one step at the core taking
/// every Sentry target out and adding none, with no install row and no `$`.
#[test]
fn a_hemmed_in_sentry_is_recycled_by_taking_its_target_out() {
    let mut world = standing_at(guarded([-12, 0]), [36, 32], 0);
    world.core_targets = vec![
        read(&format!(
            r#"{{"blueprint_id":"sentry","anchor":{{"voxel":{{"x":36,"y":32,"z":{}}}}},"rotation_quarter_turns":1}}"#,
            GROUND + 1
        ))
        .unwrap(),
        read(r#"{"blueprint_id":"sentry","anchor":{"voxel":{"x":28,"y":32,"z":12}},"rotation_quarter_turns":3}"#).unwrap(),
        read(r#"{"blueprint_id":"generator","anchor":{"on":{"feature_id":"vent_56_32"}}}"#).unwrap(),
    ];
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(played.sentry, SentryRound::Recycled { facing: 1 });
    assert!(
        sentry_asks(&script.transcript).is_empty(),
        "no target to ask for"
    );
    let steps: Vec<String> = composing_ops(&script.transcript)
        .iter()
        .filter_map(|op| op.get("value"))
        .flat_map(|value| match value {
            Json::Array(steps) => steps.clone(),
            other => vec![other.clone()],
        })
        .filter(|step| step.get("label").and_then(text) == Some("recycle_sentry"))
        .map(|step| compact(&step))
        .collect();
    assert_eq!(steps.len(), 1, "{steps:#?}");
    let step = steps.first().unwrap();
    assert_eq!(step.matches("remove_build_target").count(), 2, "{step}");
    assert!(
        step.contains(r#""beacon": { "beacon_id": "b_00" }"#)
            && step.contains(r#""x": 36, "y": 32"#)
            && step.contains(r#""x": 28, "y": 32"#)
            && !step.contains("vent_56_32")
            && !step.contains("add_build_target")
            && !step.contains("install_rote")
            && step.contains(r#""on_fail": { "action": "SKIP" }"#),
        "{step}"
    );
    assert!(
        played.why.contains("Recycle your Sentry, facing east"),
        "{}",
        played.why
    );
}

/// Holdings on every side: every quarter's arc holds a way the seat's own
/// units walk, so no Sentry is raised and no target is asked for.
#[test]
fn no_sentry_is_raised_where_every_quarter_holds_its_own_ways() {
    let mut world = guarded([-12, 0]);
    for (id, at) in [("b_02", [32, 44]), ("b_03", [32, 20]), ("b_04", [44, 32])] {
        world.beacons.push(Beacon {
            id: String::from(id),
            at: [at[0], at[1], GROUND],
            owner: 0,
            core: false,
            powered: true,
            priority: "normal",
        });
    }
    let (script, played) = play(world);
    assert_eq!(played.sentry, SentryRound::NoClearFacing);
    assert!(sentry_asks(&script.transcript).is_empty());
}

/// Not asked for: a ruined Sentry of the seat's in view (a ruin carries no
/// heading), a view that did not complete, a treasury short of its price, or
/// a grid short of its draw asks the gateway nothing.
#[test]
fn no_sentry_is_asked_for_when_one_stands_or_the_purse_is_short() {
    let mut standing = guarded([-12, 0]);
    standing.entities.push(Entity {
        id: String::from("s_9"),
        kind: "structure",
        subtype: "sentry",
        owner: 0,
        at: [36, 32, GROUND],
    });
    let mut unseen = guarded([-12, 0]);
    unseen.paging = Paging::ViewNeverComplete;
    let mut poor = guarded([-12, 0]);
    poor.treasury = 40;
    let mut short = guarded([-12, 0]);
    short.supply = 5;
    short.draw = 4;
    for (what, world) in [
        ("standing", standing),
        ("unseen", unseen),
        ("$", poor),
        ("kW", short),
    ] {
        let (script, played) = play(world);
        assert!(sentry_asks(&script.transcript).is_empty(), "{what}");
        assert_eq!(played.sentry, SentryRound::NotWanted, "{what}");
    }
}

/// A Sentry the round's goals leave no money for is composed and not
/// raised: it is funded last, from what the rest leave.
#[test]
fn a_sentry_the_rest_leave_no_money_for_is_not_raised() {
    let mut world = guarded([-12, 0]);
    // Enough for the Sentry before the ranking, and spent by the goals.
    world.treasury = 60;
    let (script, played) = play(world);
    assert_eq!(sentry_asks(&script.transcript).len(), 1);
    assert_eq!(played.sentry, SentryRound::Unfunded, "{}", played.why);
    assert!(sentry_steps(&composing_ops(&script.transcript)).is_empty());
}

/// The gateway's refusal raises nothing and is said: a gateway that does
/// not serve the method, as the scripted one does by default.
#[test]
fn a_refused_target_raises_nothing_and_is_said() {
    let mut world = guarded([-12, 0]);
    world.sentry_ground = None;
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own);
    assert_eq!(
        played.sentry,
        SentryRound::Refused(pharmakos_operator::Refused {
            method: String::from("compose_build_target"),
            code: String::from("FORBIDDEN_SCOPE"),
            message: String::from("scripted"),
        })
    );
    assert!(sentry_steps(&composing_ops(&script.transcript)).is_empty());
}

/// The Ledger has the last word: an arc warning with a Fix is answered by
/// the Fix and a second FULL verify, and a plan the Fix clears is sealed
/// turned.
#[test]
fn the_ledger_s_fix_turns_the_sentry() {
    let world = guarded([-12, 0]);
    world
        .arc_warns
        .borrow_mut()
        .extend([ArcWarn::Fix(2), ArcWarn::Clear]);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own);
    assert_eq!(played.sentry, SentryRound::Turned { facing: 2 });
    let fix = script
        .transcript
        .iter()
        .filter_map(|line| line.strip_prefix("patch_plan "))
        .filter_map(|params| read(params).ok())
        .filter_map(|params| params.get("json_patch").and_then(text).map(str::to_owned))
        .find(|patch| patch.starts_with(r#"[{"op":"add","path":"/declarative/route/1/interface"#));
    assert_eq!(
        fix.as_deref(),
        Some(
            r#"[{"op":"add","path":"/declarative/route/1/interface/rows/0/add_build_target/target/rotation_quarter_turns","value":2}]"#
        )
    );
}

/// Still warned after its Fix, or warned with no Fix: the Sentry's step is
/// taken out of the plan that qualified, by its index, and the round is
/// still Easy's own.
#[test]
fn a_sentry_still_warned_or_with_no_fix_is_taken_out() {
    for warns in [vec![ArcWarn::Fix(2), ArcWarn::Fix(3)], vec![ArcWarn::NoFix]] {
        let world = guarded([-12, 0]);
        world.arc_warns.borrow_mut().extend(warns.iter().copied());
        let (script, played) = play(world);
        assert_eq!(played.submitted, Submitted::Own);
        assert_eq!(
            played.sentry,
            SentryRound::Dropped {
                code: String::from("W0710")
            },
            "{warns:?}"
        );
        assert!(
            script
                .transcript
                .iter()
                .any(|line| line.starts_with("patch_plan")
                    && line.contains(r#"[{\"op\":\"remove\",\"path\":\"/declarative/route/1\"}]"#)),
            "{warns:?}: {:#?}",
            script.transcript
        );
    }
}

/// M3's `site`: a cable run in the arc (`W0715`) is an arc warning like the
/// rest, and the Sentry warned with it and no Fix is taken out; a warning
/// whose pointer lies in another step of the route is another gun's, and the
/// Sentry is sealed as it was raised.
#[test]
fn only_a_warning_on_the_sentrys_own_step_is_the_sentrys() {
    let world = guarded([-12, 0]);
    world.arc_warns.borrow_mut().push_back(ArcWarn::Cable);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own);
    assert_eq!(
        played.sentry,
        SentryRound::Dropped {
            code: String::from("W0715")
        }
    );
    assert!(
        script
            .transcript
            .iter()
            .any(|line| line.starts_with("patch_plan")
                && line.contains(r#"[{\"op\":\"remove\",\"path\":\"/declarative/route/1\"}]"#)),
        "{:#?}",
        script.transcript
    );

    let world = guarded([-12, 0]);
    world.arc_warns.borrow_mut().push_back(ArcWarn::Elsewhere);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own);
    assert!(
        matches!(played.sentry, SentryRound::Raised { .. }),
        "{:?}",
        played.sentry
    );
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.starts_with("patch_plan") && line.contains(r#"\"op\":\"remove\""#)),
        "{:#?}",
        script.transcript
    );
}

/// The Sentry's calls, spent in full by a round whose own plan qualifies and
/// whose Sentry is warned again after its Fix: the core's Build list, its
/// target, the Fix, the second verify and the removal.
#[test]
fn a_qualifying_round_spends_every_sentry_call() {
    let world = kin(guarded([-12, 0]), ("unkeyed", Some(true)));
    world
        .arc_warns
        .borrow_mut()
        .extend([ArcWarn::Fix(2), ArcWarn::Fix(3)]);
    let (script, played) = play(world);
    let first_full = script
        .transcript
        .iter()
        .position(|line| line.starts_with("verify_plan") && line.contains(r#""full""#))
        .expect("a FULL verify");
    let after: Vec<&String> = script.transcript.iter().skip(first_full + 1).collect();
    let arc = after
        .iter()
        .take_while(|line| !line.starts_with("submit_plan"))
        .count();
    assert_eq!(u32::try_from(arc).unwrap(), ARC_CALLS, "{after:#?}");
    assert_eq!(sentry_asks(&script.transcript).len(), 1);
    assert_eq!(
        script
            .transcript
            .iter()
            .filter(|line| line.starts_with("get_beacon "))
            .count(),
        1
    );
    assert_eq!(
        script
            .transcript
            .iter()
            .filter(|line| line.starts_with("get_vocabulary"))
            .count(),
        1
    );
    assert_eq!(SENTRY_CALLS, 1 + KIN_CALLS + ARC_CALLS);
    assert!(played.calls <= EASY_CALL_BUDGET);
}

/// The kin-mark rote's install row, as `get_vocabulary` sends the library's.
const KIN_ROW: &str = r#"{"install_rote":{"rote":{"id":"sentry.kin","machine":"sentry","cards":[{"label":"a stranger moves","when":{"unanswered_in_arc":{}},"act":{"fire":{}}},{"label":"a friend answers","when":{"answered":{}},"act":{"hold_fire":{}}}]}}}"#;

/// `world` whose view tells its core's holdfast as `hold` (a grade's wire
/// name and its entry) and whose library holds the basic and the kin-mark
/// rotes (S4's slice 2; decisions-log item 261).
fn kin(mut world: Script, hold: (&'static str, Option<bool>)) -> Script {
    world.core_hold = Some(hold);
    world.rotes = Some(vec![
        (
            "sentry.basic",
            String::from(
                r#"{"install_rote":{"rote":{"id":"sentry.basic","machine":"sentry","cards":[]}}}"#,
            ),
        ),
        ("sentry.kin", String::from(KIN_ROW)),
    ]);
    world
}

/// `world` whose core is a ward, Vouched in force through `b_09`, a
/// vouched Stake of the seat's that is underwritten (M4's `sur3`).
fn warded_core(mut world: Script) -> Script {
    world.beacons.push(Beacon {
        id: String::from("b_09"),
        at: [44, 32, GROUND],
        owner: 0,
        core: false,
        powered: true,
        priority: "normal",
    });
    world
        .stake_holds
        .insert(String::from("b_09"), ("vouched", None));
    world.underwritten.insert(String::from("b_09"));
    world
        .guarantors
        .insert(String::from("b_00"), vec![String::from("b_09")]);
    world
}

/// The steps the composing patch writes under `label`.
fn steps_labelled(transcript: &[String], label: &str) -> Vec<Json> {
    composing_ops(transcript)
        .iter()
        .filter_map(|op| op.get("value"))
        .flat_map(|value| match value {
            Json::Array(steps) => steps.clone(),
            other => vec![other.clone()],
        })
        .filter(|step| step.get("label").and_then(text) == Some(label))
        .collect()
}

/// The first member name of each of a step's rows, in order.
fn row_kinds(step: &Json) -> Vec<String> {
    match step
        .get("interface")
        .and_then(|interface| interface.get("rows"))
    {
        Some(Json::Array(rows)) => rows
            .iter()
            .filter_map(|row| match row {
                Json::Object(members) => members.first().map(|(name, _)| name.clone()),
                _ => None,
            })
            .collect(),
        other => panic!("a step with rows, not {other:?}"),
    }
}

/// At a core the Ledger has entered and no hand has vouched, the raise
/// starts with a vouch by hand and the kin-mark rote's install, ahead of the
/// Build target, so a target that fails does not take them with it; at a
/// vouched core, the install alone; at a core not yet entered, neither
/// (decisions-log item 261). The vocabulary is read once in each, for the
/// kin-mark rote or for what the guns' rotes spare (M3's `site`).
#[test]
fn the_raise_starts_with_the_kin_mark_rows_the_cores_holdfast_allows() {
    for (hold, rows, installs) in [
        (
            ("unkeyed", Some(true)),
            vec!["press", "install_rote", "add_build_target"],
            1,
        ),
        (
            ("vouched", None),
            vec!["install_rote", "add_build_target"],
            1,
        ),
        (("unkeyed", Some(false)), vec!["add_build_target"], 0),
        // A ward: Vouched through another Stake's pledge, so the doctrine's
        // vouch is pressed by hand first (M4's `sur3`).
        (
            ("ward", None),
            vec!["press", "install_rote", "add_build_target"],
            1,
        ),
    ] {
        let asked = 1;
        let world = if hold.0 == "ward" {
            warded_core(kin(guarded([-12, 0]), ("vouched", None)))
        } else {
            kin(guarded([-12, 0]), hold)
        };
        let (script, played) = play(world);
        assert_eq!(played.sentry, SentryRound::Raised { facing: 2 }, "{hold:?}");
        assert_eq!(played.kin_unread, None);
        let steps = steps_labelled(&script.transcript, "raise_sentry");
        let step = steps.first().expect("the raise");
        assert_eq!(row_kinds(step), rows, "{hold:?}");
        let compacted = compact(step);
        assert_eq!(
            compacted.contains(r#""kind": "VOUCH""#),
            rows.first() == Some(&"press"),
            "{compacted}"
        );
        assert_eq!(compacted.contains(r#""id": "sentry.kin""#), installs == 1);
        assert_eq!(
            script
                .transcript
                .iter()
                .filter(|line| line.starts_with("get_vocabulary"))
                .count(),
            asked,
            "{hold:?}"
        );
        assert_eq!(
            played.why.contains("sentry.kin"),
            installs == 1,
            "{}",
            played.why
        );
    }
}

/// A Sentry that stands facing clear gets a step of the kin-mark rows alone,
/// `kin_mark`, and the round says it kinned; a turn starts with them too.
#[test]
fn a_standing_sentry_gets_the_kin_mark_rows_in_a_step_of_their_own_or_its_turn() {
    let (script, played) = play(kin(
        standing_at(guarded([-12, 0]), [32, 28], 49_152),
        ("unkeyed", Some(true)),
    ));
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(played.sentry, SentryRound::Kinned { facing: 2 });
    let steps = steps_labelled(&script.transcript, "kin_mark");
    assert_eq!(steps.len(), 1);
    let step = steps.first().unwrap();
    assert_eq!(row_kinds(step), ["press", "install_rote"]);
    assert!(
        compact(step).contains(r#""beacon": { "beacon_id": "b_00" }"#),
        "{}",
        compact(step)
    );
    assert!(
        played
            .why
            .contains("Vouch for the core b_00 by hand and install sentry.kin"),
        "{}",
        played.why
    );

    let (script, played) = play(kin(
        standing_at(guarded([-12, 0]), [32, 28], 0),
        ("vouched", None),
    ));
    assert_eq!(played.sentry, SentryRound::Faced { from: 1, facing: 2 });
    let steps = steps_labelled(&script.transcript, "turn_sentry");
    let step = steps.first().expect("the turn");
    assert_eq!(row_kinds(step), ["install_rote", "install_rote"]);
    let compacted = compact(step);
    let rote = compacted.find(r#""id": "sentry.kin""#).expect("the rote");
    let turn = compacted.find(r#""turn""#).expect("the turn");
    assert!(rote < turn, "the rote first: {compacted}");
    assert!(!compacted.contains("VOUCH"), "{compacted}");
}

/// A doctrine's other rote, installed at a standing Sentry's core alone, is
/// its own step, `sentry_rote`, said by the rote's name: `kin_mark` names the
/// kin-mark rote's step only.
#[test]
fn another_rote_at_a_standing_sentry_is_a_step_of_its_own_name() {
    let mut world = kin(
        standing_at(guarded([-12, 0]), [32, 28], 49_152),
        ("vouched", None),
    );
    world.rotes = Some(vec![(
        "sentry.mark",
        KIN_ROW.replace("sentry.kin", "sentry.mark"),
    )]);
    let steward = doctrine_of(
        r#"{"when": {"always": {}}, "play": {"raise_sentry": {"site": {"kind": "CORE"}, "rotes": [{"grade": "VOUCHED", "rote": "sentry.mark"}]}}}"#,
    );
    let (script, played) = play_arm(world, steward);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(played.sentry, SentryRound::Kinned { facing: 2 });
    assert!(steps_labelled(&script.transcript, "kin_mark").is_empty());
    let steps = steps_labelled(&script.transcript, "sentry_rote");
    let step = steps.first().expect("the rote's step");
    assert_eq!(row_kinds(step), ["install_rote"]);
    assert!(
        compact(step).contains(r#""id": "sentry.mark""#),
        "{}",
        compact(step)
    );
    assert!(
        played.why.contains("Install sentry.mark at the core b_00."),
        "{}",
        played.why
    );
}

/// A refused vocabulary read leaves the kin-mark rows out, says so in the
/// round's report, and costs the round nothing else: the Sentry is raised.
/// A library with no `sentry.kin` leaves them out with nothing to say.
#[test]
fn a_vocabulary_that_does_not_answer_leaves_the_kin_mark_rows_out_and_is_said() {
    let mut world = kin(guarded([-12, 0]), ("unkeyed", Some(true)));
    world.rotes = None;
    let (script, played) = play(world);
    assert_eq!(played.sentry, SentryRound::Raised { facing: 2 });
    assert_eq!(
        played
            .kin_unread
            .as_ref()
            .map(|refused| refused.code.as_str()),
        Some("FORBIDDEN_SCOPE")
    );
    let steps = steps_labelled(&script.transcript, "raise_sentry");
    assert_eq!(row_kinds(steps.first().unwrap()), ["add_build_target"]);

    let mut world = kin(guarded([-12, 0]), ("unkeyed", Some(true)));
    world.rotes = Some(Vec::new());
    let (script, played) = play(world);
    assert_eq!(played.sentry, SentryRound::Raised { facing: 2 });
    assert_eq!(played.kin_unread, None);
    let steps = steps_labelled(&script.transcript, "raise_sentry");
    assert_eq!(row_kinds(steps.first().unwrap()), ["add_build_target"]);
}

/// The repair of last resort still takes out the right step with the
/// Sentry in front of the template's steps: one further on.
#[test]
fn a_repair_removes_the_right_step_behind_the_sentry() {
    let mut rich = Script::new(0);
    for (anchor, site) in [([40, 30], [36, 30, GROUND]), ([24, 30], [28, 30, GROUND])] {
        let mut seam = Feature::new("seam", "rich", anchor);
        seam.site = Some(site);
        rich.features.push(seam);
    }
    rich.treasury = 500;
    rich.verify = Verify::NeverUnfixed;
    rich.sentry_ground = Some(GROUND);
    let (script, played) = play(rich);
    assert!(
        sentry_asks(&script.transcript).len() == 1,
        "{:?}",
        played.sentry
    );
    let removal = script
        .transcript
        .iter()
        .filter_map(|line| line.strip_prefix("patch_plan "))
        .nth(1)
        .and_then(|params| read(params).ok())
        .and_then(|params| params.get("json_patch").and_then(text).map(str::to_owned))
        .expect("a second patch: the removal");
    assert_eq!(
        removal,
        r#"[{"op":"remove","path":"/declarative/route/3"}]"#
    );
    // Its plan never qualified, so the safe playbook was sealed and the
    // Sentry with it was not.
    assert_eq!(played.submitted, Submitted::Safe);
    assert_eq!(played.sentry, SentryRound::NotSealed);
}

/// A round whose only addition is the Sentry fills the Safe Playbook
/// template's route as its own: its walk to safety, the core's dig depth,
/// the Sentry.
#[test]
fn a_round_with_only_the_sentry_fills_the_safe_template_as_its_own() {
    let mut world = Script::new(0);
    world.treasury = 1_000;
    world.sentry_ground = Some(GROUND);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    let ops = composing_ops(&script.transcript);
    let route = op_value(&ops, "replace", "/declarative/route").expect("the route filled");
    let Json::Array(steps) = route else {
        panic!("a route: {ops:#?}");
    };
    let labels: Vec<&str> = steps
        .iter()
        .filter_map(|step| step.get("label").and_then(text))
        .collect();
    assert_eq!(labels, ["to_safety", "deepen_core", "raise_sentry"]);
}

/// The advisor raises no Sentry: a human seat's safe playbook spends
/// nothing (spec section 14), so it never asks for one.
#[test]
fn the_advisor_never_asks_for_a_sentry() {
    let (script, _) = advise(guarded([-12, 0]));
    assert!(sentry_asks(&script.transcript).is_empty());
}

/// The patches a round sent after its composing patch, as their text.
fn later_patches(transcript: &[String]) -> Vec<&String> {
    transcript
        .iter()
        .filter(|line| line.starts_with("patch_plan ") && line.contains("// patched"))
        .collect()
}

/// A destroyed Sentry leaves its target on the core's Build list, and the sim
/// skips a new target on the anchor it claims: the raise reads the list and
/// its step takes every Sentry target on it out before it adds its own.
#[test]
fn a_destroyed_sentrys_target_is_taken_out_before_the_new_one() {
    let mut world = guarded([-12, 0]);
    world.core_targets = vec![
        read(r#"{"blueprint_id":"sentry","anchor":{"voxel":{"x":36,"y":32,"z":13}},"rotation_quarter_turns":1}"#).unwrap(),
        read(r#"{"blueprint_id":"generator","anchor":{"on":{"feature_id":"vent_56_32"}}}"#).unwrap(),
    ];
    let (script, played) = play(world);
    assert_eq!(played.sentry, SentryRound::Raised { facing: 2 });
    let steps = sentry_steps(&composing_ops(&script.transcript));
    let step = compact(steps.first().unwrap());
    let removal = step
        .find("remove_build_target")
        .expect("the old target taken out");
    let addition = step.find("add_build_target").expect("the new one added");
    assert!(removal < addition, "{step}");
    assert!(
        step.contains(r#""x": 36, "y": 32, "z": 13"#) && !step.contains("vent_56_32"),
        "only the Sentry's: {step}"
    );
}

/// A structure of the seat's own south of the core, where its drones go:
/// with a holding to the north, east (the seam's disc) and south are not
/// clear, and the next quarter clockwise, west, is.
#[test]
fn a_structure_of_the_seats_own_keeps_the_sentry_off_its_way() {
    let mut world = guarded([0, 12]);
    world.entities.push(Entity {
        id: String::from("g_1"),
        kind: "structure",
        subtype: "generator",
        owner: 0,
        at: [32, 20, GROUND + 1],
    });
    let (script, played) = play(world);
    assert_eq!(played.sentry, SentryRound::Raised { facing: 3 });
    let ask = sentry_asks(&script.transcript).into_iter().next().unwrap();
    let at = voxel_of(ask.get("at").unwrap());
    assert_eq!([at[0], at[1]], [32 - SENTRY_OFFSET_COLUMNS, 32]);
}

/// The Ledger's Fix is taken only to a facing Easy's own rule finds clear:
/// east, into the core's seam's disc, is refused, the step is taken out,
/// and the round says the warning; a Fix that does not read takes it out
/// as unchecked.
#[test]
fn a_fix_easy_finds_unclear_or_unreadable_takes_the_step_out() {
    let world = guarded([-12, 0]);
    world.arc_warns.borrow_mut().push_back(ArcWarn::Fix(1));
    let (script, played) = play(world);
    assert_eq!(
        played.sentry,
        SentryRound::Dropped {
            code: String::from("W0710")
        }
    );
    let later = later_patches(&script.transcript);
    assert_eq!(later.len(), 1, "only the removal: {later:#?}");
    let removal = later.first().unwrap();
    assert!(removal.contains("remove") && removal.contains("/declarative/route/1"));

    let world = guarded([-12, 0]);
    world.arc_warns.borrow_mut().push_back(ArcWarn::Unreadable);
    let (script, played) = play(world);
    assert!(
        matches!(played.sentry, SentryRound::Unchecked { .. }),
        "{:?}",
        played.sentry
    );
    let later = later_patches(&script.transcript);
    assert_eq!(later.len(), 1, "only the removal: {later:#?}");
}

/// Taking the step out refused: the plan that qualified is sealed as it is,
/// and the round says the warning and the refusal.
#[test]
fn a_refused_removal_keeps_the_plan_and_says_so() {
    let mut world = guarded([-12, 0]);
    world.arc_warns.borrow_mut().push_back(ArcWarn::NoFix);
    world.refuse_patch = Some("remove");
    let (_, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert!(
        matches!(
            &played.sentry,
            SentryRound::Kept { code: Some(code), .. } if code == "W0710"
        ),
        "{:?}",
        played.sentry
    );
}

/// The turn of a standing Sentry is checked by the Ledger as a raise is: its
/// Fix, to a facing Easy finds clear, is taken and verified again.
#[test]
fn a_turn_takes_the_ledgers_fix_as_a_raise_does() {
    let world = standing_at(guarded([-12, 0]), [32, 28], 0);
    world
        .arc_warns
        .borrow_mut()
        .extend([ArcWarn::Fix(2), ArcWarn::Clear]);
    let (_, played) = play(world);
    assert_eq!(played.sentry, SentryRound::Faced { from: 1, facing: 2 });
}

/// A plan that does not qualify with the Sentry's step is composed again
/// without it, and that plan is sealed: the Sentry never costs the round
/// its goals.
#[test]
fn a_plan_that_fails_with_the_sentry_is_composed_again_without_it() {
    let mut world = guarded([-12, 0]);
    world.sentry_fails = Some("E0599");
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(played.sentry, SentryRound::Withdrawn);
    let composing: Vec<&String> = script
        .transcript
        .iter()
        .filter(|line| line.starts_with("patch_plan ") && !line.contains("// patched"))
        .collect();
    assert_eq!(composing.len(), 2, "{composing:#?}");
    assert!(composing.first().unwrap().contains("raise_sentry"));
    assert!(!composing.get(1).unwrap().contains("raise_sentry"));
    assert!(played.calls <= EASY_CALL_BUDGET);
}

// ---------------------------------------------------------------------------
// Easy's network (S4's slice 3; decisions-log item 271)
// ---------------------------------------------------------------------------

/// A seat whose core is vouched and on the Build mandate, with the kin-mark
/// rotes, and own Stakes beside it, each `(id, column offset from the core,
/// grade, entered)`.
fn networked(stakes: &[(&str, [i32; 2], &'static str, Option<bool>)]) -> Script {
    let mut world = kin(Script::busy(0), ("vouched", None));
    world.sentry_ground = Some(GROUND);
    world.treasury = 1_000;
    for (id, [dx, dy], grade, entered) in stakes {
        world.beacons.push(Beacon {
            id: (*id).to_owned(),
            at: [32 + dx, 32 + dy, GROUND],
            owner: 0,
            core: false,
            powered: true,
            priority: "normal",
        });
        world
            .stake_holds
            .insert((*id).to_owned(), (*grade, *entered));
    }
    world
}

// ---------------------------------------------------------------------------
// The underwrite play (M4's `sur3`; holdfast.md, section 7)
// ---------------------------------------------------------------------------

/// Easy's doctrine with its pledge card taken out: a doctrine that plays no
/// underwrite.
fn easy_without_the_pledge() -> Steward {
    let text = include_str!("../../../library/doctrines/easy.jsonc");
    let json: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect();
    let mut doctrine: pharmakos_proto::gp::v1::Doctrine =
        pharmakos_proto::json::decode(&json.join("\n")).expect("Easy's doctrine decodes");
    let before = doctrine.cards.len();
    doctrine
        .cards
        .retain(|card| card.label != "pledge the core");
    assert_eq!(
        doctrine.cards.len() + 1,
        before,
        "Easy pledges its core once"
    );
    Steward::of(&doctrine).expect("Easy less its pledge is a doctrine")
}

/// The steps every patch of the round writes labelled `label`, in order.
fn appended_steps(transcript: &[String], label: &str) -> Vec<Json> {
    transcript
        .iter()
        .filter_map(|line| line.strip_prefix("patch_plan "))
        .filter_map(|params| read(params).ok())
        .filter_map(|params| params.get("json_patch").and_then(text).map(str::to_owned))
        .flat_map(|patch| match read(&patch).expect("a JSON Patch") {
            Json::Array(ops) => ops,
            other => panic!("an array of operations, not {other:?}"),
        })
        .filter_map(|op| op.get("value").cloned())
        .filter(|step| step.get("label").and_then(text) == Some(label))
        .collect()
}

/// The core's `b_NN` in a script.
fn core_id(world: &Script) -> String {
    world
        .beacons
        .iter()
        .find(|beacon| beacon.core && beacon.owner == world.seat)
        .map(|beacon| beacon.id.clone())
        .expect("a core")
}

/// A vouched core with entered Stakes inside its holding and one outside:
/// the doctrine's underwrite is one press at the core, appended after the
/// network's steps, naming the Stakes it covers, sealed on the first offer.
/// The network's partner, `b_07`, which the round vouches for by hand, is
/// not counted a ward.
#[test]
fn an_underwrite_pledges_at_a_vouched_core_for_the_stakes_in_its_holding() {
    let mut world = networked(&[
        ("b_07", [-12, 0], "unkeyed", Some(true)),
        ("b_10", [0, 20], "unkeyed", Some(true)),
        ("b_11", [30, 0], "unkeyed", Some(true)),
        ("b_12", [6, 6], "unkeyed", Some(false)),
    ]);
    world.offers.push_back(Offer::Accept);
    let (script, played) = play_arm(world, Steward::easy());
    assert_eq!(
        played.surety,
        SuretyRound::Written {
            wards: vec![String::from("b_10")]
        },
        "{}",
        played.why
    );
    assert_eq!(played.submitted, Submitted::Own);
    let steps = appended_steps(&script.transcript, "underwrite_core");
    assert_eq!(
        steps.iter().map(step_shape).collect::<Vec<_>>(),
        vec![(
            String::from("underwrite_core"),
            vec![String::from("UNDERWRITE")]
        )]
    );
    // The last steps' patch, in its order: the network's, then the pledge.
    let order: Vec<String> = script
        .transcript
        .iter()
        .filter_map(|line| line.strip_prefix("patch_plan "))
        .filter_map(|params| read(params).ok())
        .filter_map(|params| params.get("json_patch").and_then(text).map(str::to_owned))
        .filter(|patch| patch.contains("underwrite_core"))
        .flat_map(|patch| match read(&patch).expect("a JSON Patch") {
            Json::Array(ops) => ops,
            other => panic!("an array of operations, not {other:?}"),
        })
        .filter_map(|op| {
            op.get("value")
                .and_then(|step| step.get("label"))
                .and_then(text)
                .map(str::to_owned)
        })
        .filter(|label| label.starts_with("commission_") || label == "underwrite_core")
        .collect();
    assert_eq!(
        order,
        ["commission_core", "commission_stake", "underwrite_core"],
        "the pledge comes after the network"
    );
    assert_eq!(
        calls_of(&script.transcript, "submit_plan"),
        1,
        "sealed at once"
    );
    assert!(
        played
            .why
            .contains("It underwrites its core, so b_10 is vouched")
    );
    assert!(played.calls <= EASY_CALL_BUDGET);
}

/// No pledge where it would fail or add nothing: a core no hand has
/// vouched, a core that is a guarantor already, and a holding with no Stake
/// left to cover (vouched by hand, a ward already, or not entered); and none
/// from a doctrine with no `underwrite` card, Easy less its pledge.
#[test]
fn an_underwrite_is_written_only_where_it_would_cover_a_stake() {
    let mut unvouched = networked(&[("b_07", [-12, 0], "unkeyed", Some(true))]);
    unvouched.core_hold = Some(("unkeyed", Some(true)));
    let (script, played) = play_arm(unvouched, Steward::easy());
    assert_eq!(played.surety, SuretyRound::CoreNotVouched);
    assert!(appended_steps(&script.transcript, "underwrite_core").is_empty());

    let mut pledged = networked(&[("b_07", [-12, 0], "unkeyed", Some(true))]);
    let core = core_id(&pledged);
    pledged.underwritten.insert(core);
    let (script, played) = play_arm(pledged, Steward::easy());
    assert_eq!(played.surety, SuretyRound::Pledged);
    assert!(appended_steps(&script.transcript, "underwrite_core").is_empty());

    let mut covered = networked(&[
        ("b_07", [-12, 0], "vouched", None),
        ("b_10", [0, 20], "vouched", None),
        ("b_11", [30, 0], "unkeyed", Some(true)),
        ("b_12", [6, 6], "unkeyed", Some(false)),
    ]);
    covered.underwritten.insert(String::from("b_07"));
    covered
        .guarantors
        .insert(String::from("b_10"), vec![String::from("b_07")]);
    let (script, played) = play_arm(covered, Steward::easy());
    assert_eq!(played.surety, SuretyRound::NoWards);
    assert!(appended_steps(&script.transcript, "underwrite_core").is_empty());

    let (script, played) = play_arm(
        networked(&[("b_07", [-12, 0], "unkeyed", Some(true))]),
        easy_without_the_pledge(),
    );
    assert_eq!(played.surety, SuretyRound::NotWanted);
    assert!(appended_steps(&script.transcript, "underwrite_core").is_empty());
}

/// A plan with the last steps, the pledge among them, that does not qualify
/// is sealed without all of them, and the round says which Stakes the pledge
/// would have covered.
#[test]
fn an_underwrite_the_seal_turns_down_falls_with_the_last_steps() {
    let mut world = networked(&[
        ("b_07", [-12, 0], "unkeyed", Some(true)),
        ("b_10", [0, 20], "unkeyed", Some(true)),
    ]);
    world.offers.push_back(Offer::NotQualify);
    let (script, played) = play_arm(world, Steward::easy());
    assert_eq!(
        played.surety,
        SuretyRound::Withdrawn {
            wards: vec![String::from("b_10")]
        }
    );
    assert_eq!(played.submitted, Submitted::Own);
    assert_eq!(
        calls_of(&script.transcript, "submit_plan"),
        2,
        "the plan with the last steps, then the plan alone"
    );
    // The last steps fall together: the network's went with the pledge.
    assert_eq!(
        played.network,
        NetworkRound::Withdrawn {
            partner: String::from("b_07")
        }
    );
    assert!(!played.why.contains("underwrites"));
}

/// A ward (Vouched in force through a guarantor, no hand vouch on its
/// record) is read as one: the network that takes it for a partner vouches
/// for it by hand before the commission, as an entered Stake's, since surety
/// never admits a Stake to the roll (`holdfast.md`, section 7).
#[test]
fn a_ward_is_vouched_by_hand_before_the_network_commissions_it() {
    let mut world = networked(&[("b_07", [-12, 0], "vouched", None)]);
    let core = core_id(&world);
    world.guarantors.insert(String::from("b_07"), vec![core]);
    world.offers.push_back(Offer::Accept);
    let (script, played) = play(world);
    assert_eq!(
        played.network,
        NetworkRound::Written {
            partner: String::from("b_07")
        }
    );
    let partner = appended_steps(&script.transcript, "commission_stake");
    assert_eq!(
        partner.iter().map(step_shape).collect::<Vec<_>>(),
        vec![(
            String::from("commission_stake"),
            vec![String::from("VOUCH"), String::from("COMMISSION")]
        )]
    );
}

/// Easy's doctrine without the card labelled `label`: the play harness's
/// arms (`scenarios/doctrines/`), read here from the library's file, its
/// whole-line comments left out, since this crate reads no JSONC.
fn easy_without(label: &str) -> Steward {
    let text = include_str!("../../../library/doctrines/easy.jsonc");
    let json: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect();
    let mut doctrine: pharmakos_proto::gp::v1::Doctrine =
        pharmakos_proto::json::decode(&json.join("\n")).expect("Easy's doctrine decodes");
    let before = doctrine.cards.len();
    doctrine.cards.retain(|card| card.label != label);
    assert_eq!(
        doctrine.cards.len() + 1,
        before,
        "Easy has a card {label:?}"
    );
    Steward::of(&doctrine).expect("an arm is a doctrine")
}

/// Easy's doctrine with no vouch card: the "never vouch" arm.
fn never_vouch() -> Steward {
    easy_without("trust the core")
}

/// Easy's doctrine with no network card: the "never commission" arm.
fn never_commission() -> Steward {
    easy_without("the network")
}

/// Play one round of `steward` against a script.
fn play_arm(mut script: Script, steward: Steward) -> (Script, pharmakos_operator::Played) {
    let mut easy = Easy::new(&rules_json())
        .expect("the rules text reads")
        .playing(steward);
    let seat = script.seat;
    let mut call = |method: &str, params: Json| script.answer(method, &params);
    let played = easy.play(seat, &mut call);
    (script, played)
}

/// The network's patch: the `patch_plan` whose operations write a network
/// step, its steps by label.
fn network_steps(transcript: &[String]) -> Vec<Json> {
    transcript
        .iter()
        .filter_map(|line| line.strip_prefix("patch_plan "))
        .filter_map(|params| read(params).ok())
        .filter_map(|params| params.get("json_patch").and_then(text).map(str::to_owned))
        .filter(|patch| patch.contains("commission_core") || patch.contains("commission_stake"))
        .flat_map(|patch| match read(&patch).expect("a JSON Patch") {
            Json::Array(ops) => ops,
            other => panic!("an array of operations, not {other:?}"),
        })
        .map(|op| {
            assert_eq!(
                op.get("path").and_then(text),
                Some("/declarative/route/-"),
                "a network step is appended to the route's end"
            );
            op.get("value").cloned().expect("a step")
        })
        .collect()
}

/// A step's label and the kind of each of its rows: a press row by its kind,
/// any other by its member's name.
fn step_shape(step: &Json) -> (String, Vec<String>) {
    let label = step.get("label").and_then(text).unwrap_or("").to_owned();
    let rows = match step
        .get("interface")
        .and_then(|interface| interface.get("rows"))
    {
        Some(Json::Array(rows)) => rows
            .iter()
            .map(|row| {
                row.get("press")
                    .and_then(|press| press.get("kind"))
                    .and_then(text)
                    .map_or_else(
                        || match row {
                            Json::Object(members) => members
                                .first()
                                .map(|(name, _)| name.clone())
                                .unwrap_or_default(),
                            _ => String::new(),
                        },
                        str::to_owned,
                    )
            })
            .collect(),
        _ => Vec::new(),
    };
    (label, rows)
}

/// How many calls of `method` the transcript holds.
fn calls_of(transcript: &[String], method: &str) -> usize {
    transcript
        .iter()
        .filter(|line| line.split(' ').next() == Some(method))
        .count()
}

/// A vouched core and an entered Stake beside it: Easy commissions the core,
/// lays the cable to the Stake, and vouches for and commissions the Stake,
/// in two steps at the route's end, sealed on the first offer, and the text
/// it records is the text it sealed.
#[test]
fn easy_commissions_its_core_and_partner_and_lays_the_cable() {
    let mut world = networked(&[("b_01", [-12, 0], "unkeyed", Some(true))]);
    world.offers.push_back(Offer::Accept);
    let (script, played) = play(world);
    assert_eq!(
        played.network,
        NetworkRound::Written {
            partner: String::from("b_01")
        }
    );
    assert_eq!(played.submitted, Submitted::Own);
    let shapes: Vec<_> = network_steps(&script.transcript)
        .iter()
        .map(step_shape)
        .collect();
    assert_eq!(
        shapes,
        vec![
            (
                String::from("commission_core"),
                vec![String::from("COMMISSION"), String::from("add_build_target")]
            ),
            (
                String::from("commission_stake"),
                vec![String::from("VOUCH"), String::from("COMMISSION")]
            ),
        ]
    );
    let cable = network_steps(&script.transcript)
        .first()
        .and_then(|step| step.get("interface"))
        .and_then(|interface| interface.get("rows"))
        .and_then(|rows| match rows {
            Json::Array(rows) => rows.get(1).cloned(),
            _ => None,
        })
        .expect("the cable row");
    assert_eq!(
        cable,
        read(r#"{"add_build_target":{"target":{"blueprint_id":"cable","anchor":{"beacon_anchor":{"beacon_id":"b_00"}},"cable_to":{"beacon_id":"b_01"}}}}"#)
            .expect("a row")
    );
    assert_eq!(
        calls_of(&script.transcript, "submit_plan"),
        1,
        "sealed at once"
    );
    let sealed = script
        .transcript
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix("submit_plan "))
        .and_then(|params| read(params).ok())
        .and_then(|params| {
            params
                .get("playbook_jsonc")
                .and_then(text)
                .map(str::to_owned)
        })
        .expect("the sealed text");
    // The transcript keeps each call's parameters compacted, so the two are
    // compared with their whitespace runs made one space.
    let spaced = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(
        played.playbook_jsonc.as_deref().map(spaced),
        Some(spaced(&sealed))
    );
    assert_eq!(
        sealed.matches("// patched").count(),
        2,
        "the composition's patch and the network's"
    );
    assert!(played.why.contains("b_01"), "{}", played.why);
    assert!(played.calls <= EASY_CALL_BUDGET);
}

/// What is already done is not written again: a commissioned core whose list
/// lays the cable writes only the partner's commission, and a network whole
/// on the record and the list writes nothing.
#[test]
fn only_what_is_missing_is_written() {
    let cable_target = || {
        read(r#"{"blueprint_id":"cable","anchor":{"beacon_anchor":{"beacon_id":"b_00"}},"cable_to":{"beacon_id":"b_01"}}"#)
            .expect("a target")
    };
    let mut half = networked(&[("b_01", [-12, 0], "vouched", None)]);
    half.core_hold = Some(("commissioned", None));
    half.core_targets.push(cable_target());
    let (script, played) = play(half);
    assert_eq!(
        played.network,
        NetworkRound::Written {
            partner: String::from("b_01")
        }
    );
    let shapes: Vec<_> = network_steps(&script.transcript)
        .iter()
        .map(step_shape)
        .collect();
    assert_eq!(
        shapes,
        vec![(
            String::from("commission_stake"),
            vec![String::from("COMMISSION")]
        )]
    );

    let mut whole = networked(&[("b_01", [-12, 0], "commissioned", None)]);
    whole.core_hold = Some(("commissioned", None));
    whole.core_targets.push(cable_target());
    let (script, played) = play(whole);
    assert_eq!(
        played.network,
        NetworkRound::Joined {
            partner: String::from("b_01")
        }
    );
    assert!(network_steps(&script.transcript).is_empty());
}

/// The partner is the nearest Stake inside the core's sphere that a vouch
/// may hold at, ties to the lowest number: a Stake not entered, one on the
/// core's column and one past the sphere are passed over, and `b_99` comes
/// before `b_100` though its text sorts after.
#[test]
fn the_partner_is_the_nearest_stake_a_vouch_may_hold_at() {
    let (_, played) = play(networked(&[
        ("b_03", [1, 0], "unkeyed", Some(false)),
        ("b_04", [0, 0], "vouched", None),
        ("b_05", [0, 25], "vouched", None),
        ("b_100", [0, -10], "unkeyed", Some(true)),
        ("b_99", [10, 0], "vouched", None),
        ("b_20", [0, 20], "vouched", None),
    ]));
    assert_eq!(
        played.network,
        NetworkRound::Written {
            partner: String::from("b_99")
        }
    );
    let (_, played) = play(networked(&[
        ("b_03", [1, 0], "unkeyed", Some(false)),
        ("b_05", [0, 25], "vouched", None),
    ]));
    assert_eq!(played.network, NetworkRound::NoPartner);
}

/// No network until the core is vouched, and none from a core that carries
/// no Build mandate, since only a Build Stake lays cable.
#[test]
fn an_unvouched_or_unbuilding_core_writes_no_network() {
    let mut unvouched = networked(&[("b_01", [-12, 0], "vouched", None)]);
    unvouched.core_hold = Some(("unkeyed", Some(true)));
    let (script, played) = play(unvouched);
    assert_eq!(played.network, NetworkRound::CoreNotVouched);
    assert!(network_steps(&script.transcript).is_empty());

    let mut idle = networked(&[("b_01", [-12, 0], "vouched", None)]);
    idle.build_beacons.clear();
    let (script, played) = play(idle);
    assert_eq!(played.network, NetworkRound::CoreNotBuilding);
    assert!(network_steps(&script.transcript).is_empty());
}

/// A plan with the rows that does not qualify, or that a door after the
/// verifier refuses, is offered again without them and sealed; any other
/// refusal of the offer is told as refused. Each spends the network's calls
/// and stays inside the budget.
#[test]
fn a_network_the_seal_turns_down_is_offered_again_without_it() {
    for (offer, expected) in [
        (
            Offer::NotQualify,
            NetworkRound::Withdrawn {
                partner: String::from("b_01"),
            },
        ),
        (Offer::Refuse("INVALID_ARGUMENT"), NetworkRound::NotSealed),
        (
            Offer::Refuse("PHASE_CLOSED"),
            NetworkRound::Refused(pharmakos_operator::Refused {
                method: String::from("submit_plan"),
                code: String::from("PHASE_CLOSED"),
                message: String::from("scripted"),
            }),
        ),
    ] {
        let mut world = networked(&[("b_01", [-12, 0], "unkeyed", Some(true))]);
        world.offers.push_back(offer);
        let (script, played) = play(world);
        assert_eq!(played.network, expected, "{offer:?}");
        assert_eq!(played.submitted, Submitted::Own, "{offer:?}");
        assert_eq!(calls_of(&script.transcript, "submit_plan"), 2, "{offer:?}");
        let sealed = played.playbook_jsonc.expect("a sealed text");
        assert!(
            !sealed.contains("commission_core") && !sealed.contains("commission_stake"),
            "{offer:?}: sealed without the rows"
        );
        assert!(played.calls <= EASY_CALL_BUDGET, "{offer:?}");
    }
}

/// A refused read of the core's list writes no network, and the round is
/// still Easy's own.
#[test]
fn a_refused_list_read_writes_no_network() {
    let mut world = networked(&[("b_01", [-12, 0], "unkeyed", Some(true))]);
    world.refuse_beacon = Some("FORBIDDEN_SCOPE");
    let (script, played) = play(world);
    assert!(
        matches!(&played.network, NetworkRound::Refused(refused) if refused.method == "get_beacon"),
        "{:?}",
        played.network
    );
    assert!(network_steps(&script.transcript).is_empty());
}

/// The arms: `never_commission` asks for no network at all; `never_vouch`
/// commissions only where no hand vouch is needed, so an entered Stake is no
/// partner and a vouched one is.
#[test]
fn the_arms_commission_as_named() {
    let (script, played) = play_arm(
        networked(&[("b_01", [-12, 0], "unkeyed", Some(true))]),
        never_commission(),
    );
    assert_eq!(played.network, NetworkRound::NotWanted);
    assert!(network_steps(&script.transcript).is_empty());
    let (_, played) = play_arm(
        networked(&[("b_01", [-12, 0], "unkeyed", Some(true))]),
        never_vouch(),
    );
    assert_eq!(played.network, NetworkRound::NoPartner);
    let (script, played) = play_arm(
        networked(&[("b_01", [-12, 0], "vouched", None)]),
        never_vouch(),
    );
    assert_eq!(
        played.network,
        NetworkRound::Written {
            partner: String::from("b_01")
        }
    );
    let shapes: Vec<_> = network_steps(&script.transcript)
        .iter()
        .map(step_shape)
        .collect();
    assert!(
        shapes
            .iter()
            .all(|(_, rows)| !rows.contains(&String::from("VOUCH"))),
        "{shapes:?}"
    );
}

/// A pressed grade no higher than the grade in force is no answer the
/// gateway gives: the view is refused as malformed, not read.
#[test]
fn a_pressed_grade_no_higher_than_the_grade_in_force_is_malformed() {
    let mut world = networked(&[("b_01", [-12, 0], "vouched", None)]);
    world.pressed.insert(String::from("b_01"), "vouched");
    let (_, played) = play(world);
    assert_eq!(
        played.refused.map(|refused| (refused.method, refused.code)),
        Some((String::from("get_view"), String::from("MALFORMED")))
    );
}

// ---------------------------------------------------------------------------
// A doctrine's cards: lone cards, the probes a doctrine asks for, readings
// (decisions-log item 292 (4))
// ---------------------------------------------------------------------------

/// A doctrine of `cards`, checked.
fn doctrine_of(cards: &str) -> Steward {
    let text = format!(
        r#"{{"schema_version": {{"major": 1}}, "id": "t", "title": "T", "cards": [{cards}]}}"#
    );
    let doctrine: pharmakos_proto::gp::v1::Doctrine =
        pharmakos_proto::json::decode(&text).expect("the doctrine decodes");
    Steward::of(&doctrine).expect("the doctrine is checked")
}

/// Two seams the seat does not cover and money for two beacons, as
/// `easy_inserts_goals_greedily_while_the_share_and_the_treasury_allow` has.
fn two_rich_seams() -> Script {
    let mut rich = Script::new(0);
    for (anchor, site) in [([40, 30], [36, 30, GROUND]), ([24, 30], [28, 30, GROUND])] {
        let mut seam = Feature::new("seam", "rich", anchor);
        seam.site = Some(site);
        rich.features.push(seam);
    }
    rich.treasury = 500;
    rich
}

/// Whether the round placed a second beacon after its first.
fn a_second_placed(transcript: &[String]) -> bool {
    op_value(&composing_ops(transcript), "add", "/declarative/route/1").is_some()
}

/// The post probes a transcript made, by the mandate each asked for.
fn post_probes(transcript: &[String]) -> Vec<&'static str> {
    ["DEFEND", "ATTACK", "SURVEY"]
        .into_iter()
        .filter(|mandate| {
            transcript.iter().any(|line| {
                line.starts_with("estimate_route ")
                    && line.contains(&format!(r#""mandate": "{mandate}""#))
            })
        })
        .collect()
}

/// A card outside a pool funds one goal by its chooser, where a pool of the
/// same play funds every goal that fits; and a doctrine that takes no post
/// makes no post probe, where Easy, which takes the guard post and the raid,
/// does.
#[test]
fn a_lone_card_funds_one_goal_and_asks_only_for_what_it_plays() {
    let (script, played) = play(two_rich_seams());
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert!(a_second_placed(&script.transcript), "Easy places both");
    assert!(
        post_probes(&script.transcript).contains(&"DEFEND"),
        "Easy asks after its guard post"
    );

    let pooled = doctrine_of(
        r#"{"when": {"always": {}}, "pool": {"order": "BEST_WORTH_FOR_TIME", "cards": [
             {"when": {"always": {}}, "play": {"cover_seam": {}}}]}}"#,
    );
    let (script, played) = play_arm(two_rich_seams(), pooled);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert!(a_second_placed(&script.transcript), "a pool funds both");
    assert_eq!(post_probes(&script.transcript), Vec::<&str>::new());

    let lone = doctrine_of(
        r#"{"when": {"always": {}}, "play": {"cover_seam": {"choose": {"kind": "NEAREST"}}}}"#,
    );
    let (script, played) = play_arm(two_rich_seams(), lone);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert!(
        !a_second_placed(&script.transcript),
        "a lone card funds one: {:#?}",
        composing_ops(&script.transcript)
    );
    assert_eq!(post_probes(&script.transcript), Vec::<&str>::new());
}

/// One case of a reading: what it is, the world it is read in, the
/// reading, and how the round is submitted.
type Gate<'when> = (&'static str, fn() -> Script, &'when str, Submitted);

/// Plays each case with a lone cover-seam card gated by its reading, and
/// holds the round to how the case says it is submitted.
fn assert_gates(cases: &[Gate<'_>]) {
    for (what, world, when, submitted) in cases {
        let steward = doctrine_of(&format!(
            r#"{{"when": {when}, "play": {{"cover_seam": {{"choose": {{"kind": "NEAREST"}}}}}}}}"#
        ));
        let (_, played) = play_arm(world(), steward);
        assert_eq!(played.submitted, *submitted, "{what}: {}", played.why);
    }
}

/// Each reading a card may hold, read from what the seat is told: the card
/// plays while it holds, and the round falls to the safe playbook while it
/// does not.
#[test]
fn a_card_plays_only_while_its_reading_holds_for_the_seat() {
    let threatened = || {
        let mut world = two_rich_seams();
        threaten(&mut world);
        world
    };
    let licensed = || {
        let mut world = two_rich_seams();
        world.licences = vec![SPIRE_LICENCE];
        world
    };
    assert_gates(&[
        (
            "rich enough",
            two_rich_seams,
            r#"{"treasury": {"dollars": {"op": "GE", "value": 500}}}"#,
            Submitted::Own,
        ),
        (
            "too poor",
            two_rich_seams,
            r#"{"treasury": {"dollars": {"op": "GT", "value": 500}}}"#,
            Submitted::Safe,
        ),
        (
            "this round",
            two_rich_seams,
            r#"{"round": {"round": {"op": "EQ", "value": 1}}}"#,
            Submitted::Own,
        ),
        (
            "a later round",
            two_rich_seams,
            r#"{"round": {"round": {"op": "GE", "value": 2}}}"#,
            Submitted::Safe,
        ),
        (
            "headroom at least none less",
            two_rich_seams,
            r#"{"kw_headroom": {"kw": {"op": "GE", "value": -2147483648}}}"#,
            Submitted::Own,
        ),
        (
            "headroom below the least",
            two_rich_seams,
            r#"{"kw_headroom": {"kw": {"op": "LT", "value": -2147483648}}}"#,
            Submitted::Safe,
        ),
        (
            "no threat",
            two_rich_seams,
            r#"{"threat_at_core": {}}"#,
            Submitted::Safe,
        ),
        (
            "a threat",
            threatened,
            r#"{"threat_at_core": {}}"#,
            Submitted::Own,
        ),
        (
            "no licence",
            two_rich_seams,
            r#"{"licence_held": {"licence": "RESONANCE_SPIRE"}}"#,
            Submitted::Safe,
        ),
        (
            "the licence",
            licensed,
            r#"{"licence_held": {"licence": "RESONANCE_SPIRE"}}"#,
            Submitted::Own,
        ),
        (
            "always",
            two_rich_seams,
            r#"{"always": {}}"#,
            Submitted::Own,
        ),
    ]);
}

/// A reading at its edge: the headroom the seat is told, compared at exactly
/// that number, and the sightings read stale with none held and fresh with
/// one held inside the reach window.
#[test]
fn a_reading_holds_at_its_edge() {
    let sighted = || {
        let mut world = two_rich_seams();
        world.beacons.push(Beacon {
            id: String::from("e_01"),
            at: [60, 60, GROUND],
            owner: 1,
            core: false,
            powered: false,
            priority: "",
        });
        world.sighting_ages.insert(String::from("e_01"), 20_000);
        world
    };
    let headroom = {
        let world = two_rich_seams();
        world.supply - world.draw
    };
    let exactly = format!(r#"{{"kw_headroom": {{"kw": {{"op": "GE", "value": {headroom}}}}}}}"#);
    let past = format!(r#"{{"kw_headroom": {{"kw": {{"op": "GT", "value": {headroom}}}}}}}"#);
    assert_gates(&[
        (
            "headroom exactly the seat's",
            two_rich_seams,
            exactly.as_str(),
            Submitted::Own,
        ),
        (
            "headroom past the seat's",
            two_rich_seams,
            past.as_str(),
            Submitted::Safe,
        ),
        (
            "no sighting at all",
            two_rich_seams,
            r#"{"sightings_stale": {}}"#,
            Submitted::Own,
        ),
        (
            "a fresh sighting",
            sighted,
            r#"{"sightings_stale": {}}"#,
            Submitted::Safe,
        ),
    ]);
}

// ---------------------------------------------------------------------------
// The guns at the core (M3's `gun3`; decisions-log item 306)
// ---------------------------------------------------------------------------

/// A gun rote's install row, as `get_vocabulary` sends the library's: `id`
/// for `machine`, its cards the kin-mark rote's.
fn gun_row(id: &str, machine: &str) -> String {
    KIN_ROW
        .replace("sentry.kin", id)
        .replace(
            r#""machine":"sentry""#,
            &format!(r#""machine":"{machine}""#),
        )
        .replace("unanswered_in_arc", "unanswered_in_reach")
}

/// `kin(world, hold)` whose library also holds the core's gun's and the
/// autocannon's basic and armed rotes.
fn armed_world(world: Script, hold: (&'static str, Option<bool>)) -> Script {
    let mut world = kin(world, hold);
    if let Some(rotes) = world.rotes.as_mut() {
        rotes.push(("core.basic", gun_row("core.basic", "core")));
        rotes.push(("core.armed", gun_row("core.armed", "core")));
        rotes.push((
            "autocannon.basic",
            gun_row("autocannon.basic", "autocannon"),
        ));
        rotes.push((
            "autocannon.armed",
            gun_row("autocannon.armed", "autocannon"),
        ));
    }
    world
}

/// The steps the patches after the composing one append to the route's end,
/// labelled `label`.
fn appended(transcript: &[String], label: &str) -> Vec<Json> {
    transcript
        .iter()
        .filter_map(|line| line.strip_prefix("patch_plan "))
        .filter_map(|params| read(params).ok())
        .filter_map(|params| params.get("json_patch").and_then(text).map(str::to_owned))
        .filter_map(|patch| match read(&patch) {
            Ok(Json::Array(ops)) => Some(ops),
            _ => None,
        })
        .flatten()
        .filter(|op| {
            matches!(
                op.get("path").and_then(text),
                Some("/declarative/route/-" | "/declarative/route/0")
            )
        })
        .filter_map(|op| op.get("value").cloned())
        .filter(|step| step.get("label").and_then(text) == Some(label))
        .collect()
}

/// Where each patch after the composing one adds a step labelled `label`.
fn added_at(transcript: &[String], label: &str) -> Vec<String> {
    transcript
        .iter()
        .filter_map(|line| line.strip_prefix("patch_plan "))
        .filter_map(|params| read(params).ok())
        .filter_map(|params| params.get("json_patch").and_then(text).map(str::to_owned))
        .filter_map(|patch| match read(&patch) {
            Ok(Json::Array(ops)) => Some(ops),
            _ => None,
        })
        .flatten()
        .filter(|op| {
            op.get("value")
                .and_then(|step| step.get("label"))
                .and_then(text)
                == Some(label)
        })
        .filter_map(|op| op.get("path").and_then(text).map(str::to_owned))
        .collect()
}

/// A round's guns written with nothing stood down and the Ledger clear.
fn written(rotes: &[&str], vouched: bool) -> GunsRound {
    GunsRound::Written {
        rotes: rotes.iter().map(|rote| (*rote).to_owned()).collect(),
        vouched,
        stood_down: Vec::new(),
        last_word: LastWord::Clear,
    }
}

/// At a vouched core Easy arms the core's gun with its armed rote: one
/// install row in a step of its own at the core, appended after the Sentry
/// and sealed with the plan; at a core the Ledger has entered, the step
/// vouches first; at a core not yet entered, the core's gun runs
/// `core.basic`, stood down, and nothing is written. The library and the
/// core's list are each read once, shared with the Sentry.
#[test]
fn easy_arms_the_cores_gun_with_its_armed_rote_by_the_cores_holdfast() {
    for (hold, rows, vouched) in [
        (("vouched", None), vec!["install_rote"], false),
        (("unkeyed", Some(true)), vec!["press", "install_rote"], true),
    ] {
        let (script, played) = play(armed_world(guarded([-12, 0]), hold));
        assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
        assert_eq!(played.guns, written(&["core.armed"], vouched), "{hold:?}");
        let steps = appended(&script.transcript, "arm_guns");
        assert_eq!(steps.len(), 1, "{hold:?}");
        let step = steps.first().unwrap();
        assert_eq!(row_kinds(step), rows, "{hold:?}");
        let compacted = compact(step);
        assert!(
            compacted.contains(r#""beacon": { "beacon_id": "b_00" }"#),
            "{compacted}"
        );
        assert!(compacted.contains(r#""id": "core.armed""#), "{compacted}");
        assert!(
            played
                .why
                .contains("It installs core.armed for the guns at its core."),
            "{}",
            played.why
        );
        assert_eq!(calls_of(&script.transcript, "get_vocabulary"), 1);
        assert_eq!(calls_of(&script.transcript, "get_beacon"), 1);
        // Sealed on the one offer, the plan with the guns' step.
        assert_eq!(calls_of(&script.transcript, "submit_plan"), 1);
    }

    // A core that is a ward, Vouched through another Stake's pledge, is
    // vouched by hand first, so the network and a pledge may follow.
    let (script, played) = play(warded_core(armed_world(
        guarded([-12, 0]),
        ("vouched", None),
    )));
    assert_eq!(
        played.guns,
        written(&["core.armed"], true),
        "{}",
        played.why
    );
    let steps = appended(&script.transcript, "arm_guns");
    assert_eq!(
        steps.iter().map(row_kinds).collect::<Vec<_>>(),
        [vec!["press", "install_rote"]]
    );

    let (script, played) = play(armed_world(guarded([-12, 0]), ("unkeyed", Some(false))));
    assert_eq!(played.guns, GunsRound::Basic);
    assert!(appended(&script.transcript, "arm_guns").is_empty());
    assert!(!played.why.contains("arms the guns"), "{}", played.why);
}

/// An autocannon the view shows the seat, raised by the core's own Build
/// list, is armed in the core's step beside the core's gun, in the card's
/// order; one the core's list does not raise is not, and the core's list is
/// still read once a round.
#[test]
fn an_autocannon_the_core_raises_is_armed_beside_the_cores_gun() {
    let autocannon = |world: &mut Script| {
        world.entities.push(Entity {
            id: String::from("a_7"),
            kind: "structure",
            subtype: "autocannon",
            owner: 0,
            at: [36, 28, GROUND + 1],
        });
    };
    let mut raised = armed_world(guarded([-12, 0]), ("vouched", None));
    autocannon(&mut raised);
    raised.core_targets = vec![
        read(&format!(
            r#"{{"blueprint_id":"autocannon","anchor":{{"voxel":{{"x":36,"y":28,"z":{}}}}}}}"#,
            GROUND + 1
        ))
        .unwrap(),
    ];
    let (script, played) = play(raised);
    assert_eq!(
        played.guns,
        written(&["core.armed", "autocannon.armed"], false),
        "{}",
        played.why
    );
    let steps = appended(&script.transcript, "arm_guns");
    assert_eq!(
        row_kinds(steps.first().expect("the guns' step")),
        ["install_rote", "install_rote"]
    );
    assert_eq!(calls_of(&script.transcript, "get_beacon"), 1);
    assert!(
        played
            .why
            .contains("It installs core.armed and autocannon.armed for the guns at its core."),
        "{}",
        played.why
    );

    let mut elsewhere = armed_world(guarded([-12, 0]), ("vouched", None));
    autocannon(&mut elsewhere);
    let (script, played) = play(elsewhere);
    assert_eq!(played.guns, written(&["core.armed"], false));
    assert_eq!(calls_of(&script.transcript, "get_beacon"), 1);
}

/// A rote the card names that the library does not list writes no step and
/// is said; a library that does not answer writes none either, and the
/// round goes on to seal its own plan.
#[test]
fn a_gun_rote_the_library_lacks_writes_no_step_and_is_said() {
    let (script, played) = play(kin(guarded([-12, 0]), ("vouched", None)));
    assert_eq!(played.guns, GunsRound::NoneArmed);
    assert_eq!(
        played.unarmed,
        [Unarmed::Missing(String::from("core.armed"))]
    );
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert!(appended(&script.transcript, "arm_guns").is_empty());

    let mut world = armed_world(guarded([-12, 0]), ("vouched", None));
    world.rotes = None;
    let (script, played) = play(world);
    assert!(
        matches!(&played.guns, GunsRound::Refused(refused) if refused.code == "FORBIDDEN_SCOPE"),
        "{:?}",
        played.guns
    );
    assert!(played.unarmed.is_empty(), "{:?}", played.unarmed);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert!(appended(&script.transcript, "arm_guns").is_empty());
}

/// Each gun is armed or left out on its own: an autocannon whose rote the
/// library lacks, or whose core's list does not read, is left out and said,
/// and the core's own gun is armed beside it all the same.
#[test]
fn a_gun_left_out_leaves_the_cores_gun_armed() {
    let raised = |rotes: bool, list: bool| {
        let mut world = kin(guarded([-12, 0]), ("vouched", None));
        if let Some(listed) = world.rotes.as_mut() {
            listed.push(("core.armed", gun_row("core.armed", "core")));
            if rotes {
                listed.push((
                    "autocannon.armed",
                    gun_row("autocannon.armed", "autocannon"),
                ));
            }
        }
        world.entities.push(Entity {
            id: String::from("a_7"),
            kind: "structure",
            subtype: "autocannon",
            owner: 0,
            at: [36, 28, GROUND + 1],
        });
        world.core_targets = vec![
            read(&format!(
                r#"{{"blueprint_id":"autocannon","anchor":{{"voxel":{{"x":36,"y":28,"z":{}}}}}}}"#,
                GROUND + 1
            ))
            .unwrap(),
        ];
        if !list {
            world.refuse_beacon = Some("FORBIDDEN_SCOPE");
        }
        world
    };
    let core_only = written(&["core.armed"], false);

    let (script, played) = play(raised(false, true));
    assert_eq!(played.guns, core_only, "{}", played.why);
    assert_eq!(
        played.unarmed,
        [Unarmed::Missing(String::from("autocannon.armed"))]
    );
    assert_eq!(
        row_kinds(
            appended(&script.transcript, "arm_guns")
                .first()
                .expect("a step")
        ),
        ["install_rote"]
    );

    let (script, played) = play(raised(true, false));
    assert_eq!(played.guns, core_only, "{}", played.why);
    assert!(
        matches!(
            played.unarmed.as_slice(),
            [Unarmed::ListUnread(refused)] if refused.code == "FORBIDDEN_SCOPE"
        ),
        "{:?}",
        played.unarmed
    );
    assert_eq!(
        row_kinds(
            appended(&script.transcript, "arm_guns")
                .first()
                .expect("a step")
        ),
        ["install_rote"]
    );
    // The refusal is kept for the round: the core's list is asked once.
    assert_eq!(calls_of(&script.transcript, "get_beacon"), 1);
}

/// Guns turned down alone leave the network's own reason standing: the
/// network had no step on the offer, so it is not said withdrawn.
#[test]
fn guns_turned_down_alone_leave_the_networks_reason() {
    let (_, alone) = play(armed_world(guarded([-12, 0]), ("vouched", None)));
    assert!(
        !matches!(
            alone.network,
            NetworkRound::Written { .. } | NetworkRound::Withdrawn { .. } | NetworkRound::NotSealed
        ),
        "{:?}",
        alone.network
    );
    let mut world = armed_world(guarded([-12, 0]), ("vouched", None));
    world.offers.push_back(Offer::NotQualify);
    let (_, played) = play(world);
    assert_eq!(played.guns, GunsRound::Withdrawn, "{}", played.why);
    assert_eq!(played.network, alone.network);
}

/// The guns ride with the network: a plan with their steps that the seal
/// finds not qualifying, or refuses at a door, is sealed without them, and
/// the round says so of each.
#[test]
fn guns_the_seal_turns_down_are_sealed_without_with_the_network() {
    for (offer, guns, network) in [
        (
            Offer::NotQualify,
            GunsRound::Withdrawn,
            NetworkRound::Withdrawn {
                partner: String::from("b_01"),
            },
        ),
        (
            Offer::Refuse("INVALID_ARGUMENT"),
            GunsRound::NotSealed,
            NetworkRound::NotSealed,
        ),
    ] {
        let mut world = networked(&[("b_01", [-12, 0], "unkeyed", Some(true))]);
        if let Some(rotes) = world.rotes.as_mut() {
            rotes.push(("core.armed", gun_row("core.armed", "core")));
        }
        world.offers.push_back(offer);
        let (script, played) = play(world);
        assert_eq!(played.guns, guns, "{offer:?}");
        assert_eq!(played.network, network, "{offer:?}");
        assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
        // One patch carried both: the guns' step first, then the network's.
        let carried: Vec<String> = script
            .transcript
            .iter()
            .filter(|line| line.starts_with("patch_plan ") && line.contains("arm_guns"))
            .cloned()
            .collect();
        assert_eq!(carried.len(), 1, "{offer:?}");
        let line = carried.first().unwrap();
        let guns_at = line.find("arm_guns").unwrap();
        let network_at = line
            .find("commission_core")
            .expect("the network rides along");
        assert!(guns_at < network_at, "{line}");
        // Offered with them, then sealed without them.
        assert_eq!(calls_of(&script.transcript, "submit_plan"), 2);
        // The Sentry, the guns and the network share one read of the
        // core's list.
        assert_eq!(calls_of(&script.transcript, "get_beacon"), 1, "{offer:?}");
    }
}

// ---------------------------------------------------------------------------
// Easy's traffic rule (M3's `site`; decisions-log item 308)
// ---------------------------------------------------------------------------

/// `armed_world` at a vouched core whose library also holds the stand-down
/// rotes, with `firing` the rotes that may fire on the seat's own units.
fn sited(firing: Vec<&'static str>) -> Script {
    let mut world = armed_world(guarded([-12, 0]), ("vouched", None));
    if let Some(rotes) = world.rotes.as_mut() {
        rotes.push(("core.stand_down", gun_row("core.stand_down", "core")));
        rotes.push((
            "autocannon.stand_down",
            gun_row("autocannon.stand_down", "autocannon"),
        ));
    }
    world.firing_rotes = firing;
    world
}

/// The core's gun on a rote that may fire on the seat's own units is always
/// over their traffic, since every way starts at the core: Easy stands it
/// down by its stand-down rote, in a step it puts first in the route, and
/// says so; with no reach told on the core, it is stood down as untold.
#[test]
fn the_cores_gun_that_may_fire_on_its_own_is_stood_down_first_in_the_route() {
    for (reach, why) in [(Some(24), OverTraffic::Walked), (None, OverTraffic::Untold)] {
        let mut world = sited(vec!["core.armed"]);
        if let Some(reach) = reach {
            world.reaches.insert(String::from("b_00"), reach);
        }
        let (script, played) = play(world);
        assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
        assert_eq!(
            played.guns,
            GunsRound::Written {
                rotes: vec![String::from("core.stand_down")],
                vouched: false,
                stood_down: vec![StoodDown {
                    gun: Gun::Core,
                    why,
                }],
                last_word: LastWord::Clear,
            },
            "{why:?}"
        );
        assert_eq!(
            added_at(&script.transcript, "arm_guns"),
            ["/declarative/route/0"],
            "{why:?}"
        );
        assert!(
            played.why.contains("It stands down its core gun there"),
            "{}",
            played.why
        );
    }
}

/// An autocannon whose rote may fire, clear of every way but its own, is
/// left on it; the Ledger's arc warning on it in the seal's report, by its
/// map reference or counted unlisted in `left_out`, stands it down at a
/// second seal, the step then first in the route. Without a stand-down rote
/// in the library it is left as sealed, and said.
#[test]
fn the_ledgers_warning_on_a_gun_left_firing_stands_it_down_at_a_second_seal() {
    let gun = [44, 20, GROUND + 1];
    let world = |stand_down: bool, offer: Offer| {
        let mut world = sited(vec!["autocannon.armed"]);
        if !stand_down && let Some(rotes) = world.rotes.as_mut() {
            rotes.retain(|(name, _)| *name != "autocannon.stand_down");
        }
        world.entities.push(Entity {
            id: String::from("a_7"),
            kind: "structure",
            subtype: "autocannon",
            owner: 0,
            at: gun,
        });
        world.reaches.insert(String::from("b_00"), 24);
        world.reaches.insert(String::from("a_7"), 1);
        world.core_targets = vec![
            read(&format!(
                r#"{{"blueprint_id":"autocannon","anchor":{{"voxel":{{"x":44,"y":20,"z":{}}}}}}}"#,
                GROUND + 1
            ))
            .unwrap(),
        ];
        world.offers.push_back(offer);
        world
    };
    for (offer, named) in [
        (Offer::AcceptWarned("W0713", gun), true),
        (Offer::AcceptLeftOut("W0713"), false),
    ] {
        let (script, played) = play(world(true, offer));
        assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
        assert_eq!(
            played.guns,
            GunsRound::Written {
                rotes: vec![
                    String::from("core.armed"),
                    String::from("autocannon.stand_down")
                ],
                vouched: false,
                stood_down: vec![StoodDown {
                    gun: Gun::Autocannon,
                    why: OverTraffic::Warned(Warning {
                        code: "W0713",
                        named,
                    }),
                }],
                last_word: LastWord::Resealed {
                    no_stand_down: Vec::new()
                },
            },
            "{offer:?}"
        );
        assert_eq!(
            added_at(&script.transcript, "arm_guns"),
            ["/declarative/route/-", "/declarative/route/0"],
            "{offer:?}"
        );
        let submits = script
            .transcript
            .iter()
            .filter(|line| line.starts_with("submit_plan "))
            .count();
        assert_eq!(submits, 2, "{offer:?}");
    }
    let (_, played) = play(world(false, Offer::AcceptWarned("W0713", gun)));
    assert_eq!(
        played.guns,
        GunsRound::Written {
            rotes: vec![String::from("core.armed"), String::from("autocannon.armed")],
            vouched: false,
            stood_down: Vec::new(),
            last_word: LastWord::NoStandDown(vec![Gun::Autocannon]),
        }
    );
    // A warning on a voxel no gun left firing stands on is not its.
    let (_, played) = play(world(true, Offer::AcceptWarned("W0713", [1, 1, GROUND])));
    assert_eq!(
        played.guns,
        written(&["core.armed", "autocannon.armed"], false)
    );
}

/// `sited` with an autocannon of the seat's at the core, raised by a target
/// of the core's list on its column, its reach `reach` (1 keeps it clear of
/// every way but its own).
fn with_autocannon(mut world: Script, reach: u32) -> Script {
    let gun = [44, 20, GROUND + 1];
    world.entities.push(Entity {
        id: String::from("a_7"),
        kind: "structure",
        subtype: "autocannon",
        owner: 0,
        at: gun,
    });
    world.reaches.insert(String::from("b_00"), 24);
    world.reaches.insert(String::from("a_7"), reach);
    world.core_targets = vec![
        read(&format!(
            r#"{{"blueprint_id":"autocannon","anchor":{{"voxel":{{"x":44,"y":20,"z":{}}}}}}}"#,
            GROUND + 1
        ))
        .unwrap(),
    ];
    world
}

/// The Ledger's last word turned: a second seal the seal finds not
/// qualifying, or refuses at a door, or a first seal whose report does not
/// read, leaves the first seal standing, says why, and makes no third
/// offer.
#[test]
fn a_turned_second_seal_leaves_the_first_one_standing() {
    let gun = [44, 20, GROUND + 1];
    for (second, last_word, submits) in [
        (Some(Offer::NotQualify), LastWord::Withdrawn, 2),
        (
            Some(Offer::Refuse("INVALID_ARGUMENT")),
            LastWord::NotSealed,
            2,
        ),
    ] {
        let mut world = with_autocannon(sited(vec!["autocannon.armed"]), 1);
        world.offers.push_back(Offer::AcceptWarned("W0713", gun));
        world.offers.extend(second);
        let (script, played) = play(world);
        assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
        assert_eq!(
            played.guns,
            GunsRound::Written {
                rotes: vec![String::from("core.armed"), String::from("autocannon.armed")],
                vouched: false,
                stood_down: Vec::new(),
                last_word: last_word.clone(),
            },
            "{last_word:?}"
        );
        assert_eq!(calls_of(&script.transcript, "submit_plan"), submits);
    }
    let mut world = with_autocannon(sited(vec!["autocannon.armed"]), 1);
    world.offers.push_back(Offer::AcceptUnreported);
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert!(
        matches!(
            &played.guns,
            GunsRound::Written { last_word: LastWord::Unread(refused), .. }
                if refused.code == "MALFORMED"
        ),
        "{:?}",
        played.guns
    );
    assert_eq!(calls_of(&script.transcript, "submit_plan"), 1);
}

/// A kind whose card lists a rote that may fire on the seat's own, which
/// an earlier round may have stood down, has its basic rote written when
/// the card names it and its guns read clear: the stand-down a gun runs
/// until another rote is installed is undone. A kind whose rotes all spare
/// the seat's own keeps its basic rote with no row.
#[test]
fn a_kind_once_stood_down_returns_to_its_basic_rote_when_clear() {
    let unkeyed = |firing: Vec<&'static str>| {
        let mut world = with_autocannon(sited(firing), 1);
        world.core_hold = Some(("unkeyed", Some(false)));
        world
    };
    let (script, played) = play(unkeyed(vec!["autocannon.basic"]));
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(played.guns, written(&["autocannon.basic"], false));
    assert_eq!(
        added_at(&script.transcript, "arm_guns"),
        ["/declarative/route/-"]
    );
    let (_, played) = play(unkeyed(Vec::new()));
    assert_eq!(played.guns, GunsRound::Basic);
}

/// A target of the core's list with no gun of its kind on its column, one
/// that may rise this round, leaves its kind's danger area untold: a rote
/// that may fire stands it down. A gun of the kind the view shows off every
/// target's column is homed elsewhere and is not read.
#[test]
fn a_gun_the_list_raises_and_the_view_does_not_show_is_untold() {
    let mut world = with_autocannon(sited(vec!["autocannon.armed"]), 1);
    world.entities.retain(|entity| entity.id != "a_7");
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(
        played.guns,
        GunsRound::Written {
            rotes: vec![
                String::from("core.armed"),
                String::from("autocannon.stand_down")
            ],
            vouched: false,
            stood_down: vec![StoodDown {
                gun: Gun::Autocannon,
                why: OverTraffic::Untold,
            }],
            last_word: LastWord::Clear,
        }
    );
    assert_eq!(
        added_at(&script.transcript, "arm_guns"),
        ["/declarative/route/0"]
    );
    // Homed elsewhere: a second autocannon on a way, on no target's column,
    // with a reach over the core's own columns.
    let mut world = with_autocannon(sited(vec!["autocannon.armed"]), 1);
    world.entities.push(Entity {
        id: String::from("a_9"),
        kind: "structure",
        subtype: "autocannon",
        owner: 0,
        at: [-12, 2, GROUND + 1],
    });
    world.reaches.insert(String::from("a_9"), 40);
    let (_, played) = play(world);
    assert_eq!(
        played.guns,
        written(&["core.armed", "autocannon.armed"], false)
    );
}

/// A kind over its traffic with no stand-down rote in the library keeps the
/// rote it ran, said as such; nothing is stood down and the step is not put
/// first.
#[test]
fn a_kind_with_no_stand_down_rote_is_said_and_left() {
    let mut world = sited(vec!["core.armed"]);
    if let Some(rotes) = world.rotes.as_mut() {
        rotes.retain(|(name, _)| *name != "core.stand_down");
    }
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(played.unarmed, [Unarmed::NoStandDown(Gun::Core)]);
    assert_eq!(played.guns, GunsRound::NoneArmed);
    assert!(appended(&script.transcript, "arm_guns").is_empty());
}

/// Until the seat holds the alg its armed rote names, Easy's guns at a
/// vouched core stand down (M5's `study3`): the doctrine lists the
/// stand-down and the armed rote at Vouched, the library lists the armed
/// rote locked, and the round installs the stand-down in their place, so
/// the core's gun holds its fire rather than run its basic rote.
#[test]
fn a_locked_armed_rote_leaves_easys_guns_stood_down_at_a_vouched_core() {
    let mut world = armed_world(guarded([-12, 0]), ("vouched", None));
    if let Some(rotes) = world.rotes.as_mut() {
        rotes.retain(|(name, _)| *name != "core.armed");
        rotes.push(("core.stand_down", gun_row("core.stand_down", "core")));
    }
    world.locked_rotes = vec!["core.armed"];
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(
        played.guns,
        written(&["core.stand_down"], false),
        "{}",
        played.why
    );
    assert!(played.unarmed.is_empty(), "{:?}", played.unarmed);
    let steps = appended(&script.transcript, "arm_guns");
    let [step] = steps.as_slice() else {
        panic!("one step: {steps:?}");
    };
    assert!(
        compact(step).contains(r#""id": "core.stand_down""#),
        "{step:?}"
    );
}

/// A kind whose every rote at the grade waits on an alg is said, never
/// dropped without a word: the core's gun keeps the rote it runs.
#[test]
fn a_gun_whose_every_rote_is_locked_is_said() {
    let mut world = armed_world(guarded([-12, 0]), ("vouched", None));
    if let Some(rotes) = world.rotes.as_mut() {
        rotes.retain(|(name, _)| *name != "core.armed");
    }
    world.locked_rotes = vec!["core.basic", "core.stand_down", "core.armed"];
    let (_, played) = play(world);
    assert_eq!(
        played.unarmed,
        [Unarmed::Locked(Gun::Core)],
        "{}",
        played.why
    );
}

// ---------------------------------------------------------------------------
// Doubt and the strip (M6's `tamp3`)
// ---------------------------------------------------------------------------

/// The Sapper the library ships.
fn sapper() -> Steward {
    let text = include_str!("../../../library/doctrines/sapper.jsonc");
    let json: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect();
    let doctrine: pharmakos_proto::gp::v1::Doctrine =
        pharmakos_proto::json::decode(&json.join("\n")).expect("the Sapper decodes");
    Steward::of(&doctrine).expect("the Sapper is a doctrine")
}

/// A busy round `round` whose enemy has a Stake and a Sentry beside it the
/// seat remembers.
fn strippable(round: u32) -> Script {
    let mut world = Script::busy(0);
    world.round = round;
    world.beacons.push(Beacon {
        id: String::from("e_01"),
        at: [60, 58, GROUND],
        owner: 1,
        core: false,
        powered: true,
        priority: "normal",
    });
    world.known_guns = vec![
        (1, "core", [60, 58, GROUND]),
        (1, "sentry", [60, 62, GROUND]),
    ];
    world
}

/// The Sapper strips in its one round, at the Sentry it remembers, and in no
/// other; and Easy, told the same, never does.
#[test]
fn a_sapper_strips_the_sentry_it_remembers_once_a_match() {
    let (script, played) = play_arm(strippable(5), sapper());
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(
        played.strip,
        StripRound::Written {
            stake: String::from("e_01")
        },
        "{}",
        played.why
    );
    let steps = appended_steps(&script.transcript, "strip_sentry");
    let [step] = steps.as_slice() else {
        panic!("one strip: {steps:?}");
    };
    assert!(compact(step).contains("STRIP_MACHINE"), "{step:?}");
    assert!(played.why.contains("strip the Sentry"), "{}", played.why);

    for round in [4, 6] {
        let (script, played) = play_arm(strippable(round), sapper());
        assert_eq!(played.strip, StripRound::NotWanted, "round {round}");
        assert!(appended_steps(&script.transcript, "strip_sentry").is_empty());
    }
    let (_, easy) = play(strippable(5));
    assert_eq!(easy.strip, StripRound::NotWanted, "Easy never tampers");
}

/// Easy's card reads doubt: with a Stake in doubt it looks for it along its
/// route, and with none the card is false and asks for nothing. The script's
/// plan is a template's own text with no patch applied, whose one place is a
/// description, so its route is seen to pass nothing; the scans a real route
/// writes are `crates/gamectl/tests/arena.rs`'s and the play's own tests'.
#[test]
fn easy_looks_for_doubt_on_its_way_only_while_a_stake_is_in_doubt() {
    let mut world = guarded([-12, 0]);
    world.in_doubt.insert(String::from("b_01"));
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(
        played.doubt,
        DoubtRound::NotPassed {
            stakes: vec![String::from("b_01")]
        },
        "{}",
        played.why
    );
    assert!(appended_steps(&script.transcript, "clear_b_01").is_empty());
    let (_, calm) = play(guarded([-12, 0]));
    assert_eq!(calm.doubt, DoubtRound::NotWanted);
}

/// A known gun that does not read is a briefing that does not.
#[test]
fn a_known_gun_that_is_no_machine_is_refused() {
    let mut world = strippable(5);
    world.known_guns.push((1, "catapult", [1, 1, 1]));
    let (_, played) = play_arm(world, sapper());
    let refused = played.refused.expect("the round says why");
    assert_eq!(refused.method, "get_briefing");
    assert_eq!(refused.code, "MALFORMED");
}

// ---------------------------------------------------------------------------
// A look's two ages and its word, and who is still out (M7's `sense3-picture`)
// ---------------------------------------------------------------------------

/// **Neither when the seat was told nor an unconfirmed word changes a play**
/// (`docs/design/sensing.md`, sections 3.3 and 7): a round whose every look
/// came home late, was unconfirmed, or both makes the same calls and seals the
/// same playbook, with the same memo, as the round told the same looks as they
/// were seen and trusted: a raid by name, a raid on a place last seen, the
/// scouts a stale look sends out and a strip.
#[test]
fn a_look_told_late_or_unconfirmed_bars_no_play() {
    let stale = |post: bool| {
        let mut world = raid_world();
        world.sighting_ages.insert(String::from("e_01"), 180_001);
        world.survey_post = post.then_some([34, 34, GROUND]);
        world
    };
    let mut strip = strippable(5);
    strip.sighting_ages.insert(String::from("e_01"), 1_000);
    for (what, world, steward, played_so) in [
        ("a raid by name", raid_world(), Steward::easy(), "e_01"),
        (
            "a raid where it was",
            stale(true),
            Steward::easy(),
            "last saw",
        ),
        (
            "the scouts go out",
            stale(false),
            Steward::easy(),
            "survey_post",
        ),
        ("a strip", strip, sapper(), "strip_sentry"),
    ] {
        let (as_seen, plain) = play_arm(world.clone(), steward.clone());
        assert_eq!(plain.submitted, Submitted::Own, "{what}: {}", plain.why);
        assert!(
            as_seen
                .transcript
                .iter()
                .any(|line| line.starts_with("patch_plan") && line.contains(played_so)),
            "{what}: {:#?}",
            as_seen.transcript
        );
        for (told, unconfirmed) in [(Some(0), false), (None, true), (Some(500), true)] {
            let mut late = world.clone();
            late.guns_told = (told, unconfirmed);
            if let Some(told) = told {
                late.told_ages.insert(String::from("e_01"), told);
            }
            if unconfirmed {
                late.unconfirmed.insert(String::from("e_01"));
            }
            let (script, played) = play_arm(late, steward.clone());
            assert_eq!(
                script.transcript, as_seen.transcript,
                "{what}, told {told:?}, unconfirmed {unconfirmed}"
            );
            assert_eq!(
                played, plain,
                "{what}, told {told:?}, unconfirmed {unconfirmed}"
            );
        }
    }
}

/// **The reach window is held to when a Stake was seen, not to when the seat
/// was told**: a look a millisecond past it that a scout brought home on this
/// very tick is stale, so the scouts go out again and nothing is raided by
/// name; one at its edge is fresh whenever it was told.
#[test]
fn the_window_reads_when_a_stake_was_seen_not_when_it_was_told() {
    for (seen, fresh) in [(180_000, true), (180_001, false)] {
        for told in [None, Some(0), Some(179_999)] {
            let mut world = raid_world();
            world.sighting_ages.insert(String::from("e_01"), seen);
            if let Some(told) = told {
                world.told_ages.insert(String::from("e_01"), told);
            }
            let (script, _) = play(world);
            let raided = raid_ops(&script.transcript).0;
            assert_eq!(
                raided.as_deref(),
                fresh.then_some(r#"{ "beacon": { "beacon_id": "e_01" } }"#),
                "seen {seen}, told {told:?}"
            );
            assert_eq!(
                survey_step(&script.transcript).is_some(),
                !fresh,
                "seen {seen}, told {told:?}"
            );
        }
    }
}

/// **Easy's memo names its scouts out, and nothing more of them** (M7's
/// `sense3-picture`; `docs/design/sensing.md`, section 3.2): how many and how
/// long ago the first left, whole seconds rounded down as the briefing's own
/// sentence rounds them, over every Stake they are homed to; no word while
/// only other units are out or none is. The sentence is all that differs: the
/// round makes the same calls and seals the same playbook.
#[test]
fn the_memo_names_the_scouts_still_out_and_changes_no_play() {
    let mut safe = Script::new(0);
    safe.treasury = 0;
    for (what, world, submitted) in [
        ("its own plan", Script::busy(0), Submitted::Own),
        ("the safe playbook", safe, Submitted::Safe),
    ] {
        let (home, plain) = play(world.clone());
        assert_eq!(plain.submitted, submitted, "{what}: {}", plain.why);
        assert!(!plain.why.contains("scout is out"), "{what}: {}", plain.why);
        for (units_out, said) in [
            (vec![("b_01", "raider", 4, 90_000)], ""),
            (
                vec![("b_01", "scout", 1, 61_999)],
                " 1 scout is out and has not reported, gone 61 s.",
            ),
            (
                vec![
                    ("b_01", "raider", 4, 90_000),
                    ("b_01", "scout", 2, 61_000),
                    ("b_02", "scout", 1, 312_000),
                ],
                " 3 scouts are out and have not reported, the first gone 312 s.",
            ),
        ] {
            let mut out = world.clone();
            out.units_out = units_out;
            let (script, played) = play(out);
            assert_eq!(played.why, format!("{}{said}", plain.why), "{what}");
            assert_eq!(script.transcript, home.transcript, "{what}: {said}");
            assert_eq!(played.playbook_jsonc, plain.playbook_jsonc, "{what}");
        }
    }
}

/// A look or a unit out that does not read is an answer the operator does not
/// plan by, for a built-in seat and an advisor alike: the round is not read,
/// and says which answer it was.
#[test]
fn a_look_or_a_unit_out_that_does_not_read_is_a_round_not_read() {
    let mut told_first = raid_world();
    told_first.told_ages.insert(String::from("e_01"), 20_000);
    let mut gun = strippable(5);
    gun.guns_told = (Some(-1), false);
    let mut none_out = Script::busy(0);
    none_out.units_out = vec![("b_01", "scout", 0, 61_000)];
    for (what, world, method) in [
        ("a Stake told as it was seen", told_first, "list_beacons"),
        ("a gun told before now", gun, "get_briefing"),
        ("no scouts out", none_out, "get_briefing"),
    ] {
        let (_, played) = play(world.clone());
        let refused = played.refused.expect("the round says why");
        assert_eq!(
            (refused.method.as_str(), refused.code.as_str()),
            (method, "MALFORMED"),
            "{what}"
        );
        assert_eq!(played.submitted, Submitted::Nothing, "{what}");
        assert!(played.ready, "{what}: ready is said whatever happened");
        let (_, advice) = advise(world);
        assert_eq!(
            advice.refused.map(|refused| (refused.method, refused.code)),
            Some((method.to_owned(), String::from("MALFORMED"))),
            "{what}"
        );
    }
}

// ---------------------------------------------------------------------------
// The Proving House (M5's `study3`)
// ---------------------------------------------------------------------------

/// `world` whose last Push's own fire hit the seat's own once, with the
/// judgement line open and no bench: Easy's `prove after own fire` card
/// holds, and its House goes to the quietest Stake that may raise one, the
/// vouched core here, on the Build mandate.
fn proving(mut world: Script) -> Script {
    world.own_fire = Some((1, 0));
    world.study = vec![("judgement", 0, 4, Vec::new())];
    world
}

/// The House on the judgement line at the core.
fn house_at_core(written: bool) -> HouseRound {
    let (stake, line) = (String::from("b_00"), Line::Judgement);
    if written {
        HouseRound::Written { stake, line }
    } else {
        HouseRound::Withdrawn { stake, line }
    }
}

/// The index of the first `patch_plan` whose patch adds a step labelled
/// `label`.
fn patch_adding(transcript: &[String], label: &str) -> Option<usize> {
    transcript.iter().position(|line| {
        line.strip_prefix("patch_plan ")
            .and_then(|params| read(params).ok())
            .and_then(|params| params.get("json_patch").and_then(text).map(str::to_owned))
            .and_then(|patch| match read(&patch) {
                Ok(Json::Array(ops)) => Some(ops),
                _ => None,
            })
            .is_some_and(|ops| {
                ops.iter().any(|op| {
                    op.get("value")
                        .and_then(|step| step.get("label"))
                        .and_then(text)
                        == Some(label)
                })
            })
    })
}

/// The House is offered at a second seal, once the guns' step has sealed:
/// its own `patch_plan` after theirs, at the route's start for a House at
/// the core, and its own `submit_plan`, which the commit's unspent submits
/// pay for. It costs the round one composing call, `HOUSE_CALLS`.
#[test]
fn a_house_goes_at_a_second_seal_once_the_rest_has_sealed() {
    let (script, played) = play(proving(armed_world(guarded([-12, 0]), ("vouched", None))));
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(played.house, house_at_core(true), "{}", played.why);
    assert!(
        matches!(played.guns, GunsRound::Written { .. }),
        "{:?}",
        played.guns
    );
    let guns = patch_adding(&script.transcript, "arm_guns").expect("the guns' patch");
    let house = patch_adding(&script.transcript, "raise_house").expect("the House's patch");
    assert!(guns < house, "the House is patched after the rest");
    assert_eq!(
        added_at(&script.transcript, "raise_house"),
        ["/declarative/route/0"]
    );
    let composed = script
        .transcript
        .iter()
        .filter(|line| line.starts_with("compose_build_target ") && line.contains("proving_house"))
        .count();
    assert_eq!(u32::try_from(composed).unwrap(), HOUSE_CALLS);
    assert_eq!(calls_of(&script.transcript, "submit_plan"), 2);
    assert!(
        played
            .why
            .contains("It raises a Proving House on the judgement line at b_00."),
        "{}",
        played.why
    );
}

/// A House the seal does not take costs the round nothing but itself: the
/// seal of the rest stands, its guns' step written, and the House is said
/// withdrawn. When the rest is not sealed, the House is not offered at all.
#[test]
fn a_house_the_seal_turns_down_leaves_the_rest_sealed() {
    let mut world = proving(armed_world(guarded([-12, 0]), ("vouched", None)));
    world.offers = [Offer::Accept, Offer::NotQualify].into_iter().collect();
    let (script, played) = play(world);
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(played.house, house_at_core(false));
    assert!(
        matches!(played.guns, GunsRound::Written { .. }),
        "{:?}",
        played.guns
    );
    assert_eq!(calls_of(&script.transcript, "submit_plan"), 2);
    assert!(!played.why.contains("Proving House"), "{}", played.why);

    let mut world = proving(armed_world(guarded([-12, 0]), ("vouched", None)));
    world.offers = [Offer::NotQualify].into_iter().collect();
    let (script, played) = play(world);
    assert_eq!(played.guns, GunsRound::Withdrawn);
    assert_eq!(
        played.house,
        HouseRound::NotOffered {
            stake: String::from("b_00"),
            line: Line::Judgement,
        }
    );
    assert_eq!(patch_adding(&script.transcript, "raise_house"), None);
}

/// The Ledger's last word on a gun comes first: its second seal stands the
/// gun down, and the House waits a round.
#[test]
fn the_ledgers_last_word_takes_the_second_seal_before_a_house() {
    let gun = [44, 20, GROUND + 1];
    let mut world = proving(sited(vec!["autocannon.armed"]));
    world.entities.push(Entity {
        id: String::from("a_7"),
        kind: "structure",
        subtype: "autocannon",
        owner: 0,
        at: gun,
    });
    world.reaches.insert(String::from("b_00"), 24);
    world.reaches.insert(String::from("a_7"), 1);
    world.core_targets = vec![
        read(&format!(
            r#"{{"blueprint_id":"autocannon","anchor":{{"voxel":{{"x":44,"y":20,"z":{}}}}}}}"#,
            GROUND + 1
        ))
        .unwrap(),
    ];
    world.offers.push_back(Offer::AcceptWarned("W0713", gun));
    let (script, played) = play(world);
    assert!(
        matches!(
            played.guns,
            GunsRound::Written {
                last_word: LastWord::Resealed { .. },
                ..
            }
        ),
        "{:?}",
        played.guns
    );
    assert_eq!(
        played.house,
        HouseRound::LastWordFirst {
            stake: String::from("b_00"),
            line: Line::Judgement,
        }
    );
    assert_eq!(patch_adding(&script.transcript, "raise_house"), None);
    assert_eq!(calls_of(&script.transcript, "submit_plan"), 2);
}

/// With no other last step (no gun's rote in the library, no partner, no
/// bench), the House is offered alone, at the first seal.
#[test]
fn a_house_with_no_other_last_step_is_offered_alone() {
    let (script, played) = play(proving(kin(guarded([-12, 0]), ("vouched", None))));
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert!(
        !matches!(played.guns, GunsRound::Written { .. }),
        "{:?}",
        played.guns
    );
    assert_eq!(played.house, house_at_core(true), "{}", played.why);
    assert_eq!(calls_of(&script.transcript, "submit_plan"), 1);
}

/// Each reason a House is not written is said, and none of them asks the
/// gateway to compose one.
#[test]
fn each_reason_a_house_is_not_written_is_said() {
    type Case = (&'static str, fn(&mut Script), HouseRound);
    let line = Line::Judgement;
    let stake = String::from("b_00");
    let cases: Vec<Case> = vec![
        (
            "own fire did not hit",
            |world| world.own_fire = Some((0, 0)),
            HouseRound::NotWanted,
        ),
        (
            "a House stands",
            |world| {
                world.entities.push(Entity {
                    id: String::from("h_1"),
                    kind: "structure",
                    subtype: "proving_house",
                    owner: 0,
                    at: [20, 20, GROUND + 1],
                });
                world.lines.insert(String::from("h_1"), "judgement");
            },
            HouseRound::Stands { line },
        ),
        (
            "a House target waits",
            |world| {
                world
                    .house_lines
                    .insert(String::from("b_00"), vec!["judgement"]);
            },
            HouseRound::Waiting {
                stake: stake.clone(),
                line,
            },
        ),
        (
            "the line is held",
            |world| world.study = vec![("judgement", 4, 4, Vec::new())],
            HouseRound::LineHeld { line },
        ),
        (
            "no Stake on the Build mandate",
            |world| world.build_beacons.clear(),
            HouseRound::NoStake { line },
        ),
        (
            "the core not vouched",
            |world| world.core_hold = Some(("unkeyed", Some(true))),
            HouseRound::NoStake { line },
        ),
        (
            "the treasury short",
            |world| world.treasury = 100,
            HouseRound::Poor { line },
        ),
        (
            "every diagonal taken",
            |world| {
                for (n, [dx, dy]) in [[3, 3], [3, -3], [-3, -3], [-3, 3]].into_iter().enumerate() {
                    world.entities.push(Entity {
                        id: format!("w_{n}"),
                        kind: "structure",
                        subtype: "wall",
                        owner: 0,
                        at: [32 + dx, 32 + dy, GROUND + 1],
                    });
                }
            },
            HouseRound::NoColumn {
                stake: stake.clone(),
            },
        ),
    ];
    for (case, edit, want) in cases {
        let mut world = proving(armed_world(guarded([-12, 0]), ("vouched", None)));
        edit(&mut world);
        let (script, played) = play(world);
        assert_eq!(played.house, want, "{case}: {}", played.why);
        assert_eq!(
            patch_adding(&script.transcript, "raise_house"),
            None,
            "{case}"
        );
        let composed = script.transcript.iter().any(|line| {
            line.starts_with("compose_build_target ") && line.contains("proving_house")
        });
        assert!(!composed, "{case}");
    }
}

/// A doctrine that vouches still vouches when the rote its list holds at
/// the vouched grade waits on an alg the seat does not hold: the Sentry's
/// step carries the vouch alone, the rote it runs kept, and the round says
/// so, never a Stake left unvouched without a word.
#[test]
fn a_vouch_is_made_alone_when_the_vouched_rote_waits_on_an_alg() {
    let mut world = kin(guarded([-12, 0]), ("unkeyed", Some(true)));
    if let Some(rotes) = world.rotes.as_mut() {
        rotes.retain(|(name, _)| *name != "sentry.kin");
    }
    world.locked_rotes = vec!["sentry.kin"];
    let (script, played) = play(world);
    assert_eq!(
        played.sentry,
        SentryRound::Raised { facing: 2 },
        "{}",
        played.why
    );
    assert_eq!(played.rote_missing, None);
    let steps = steps_labelled(&script.transcript, "raise_sentry");
    let step = steps.first().expect("the raise");
    let compacted = compact(step);
    assert!(compacted.contains(r#""kind": "VOUCH""#), "{compacted}");
    assert!(!compacted.contains("install_rote"), "{compacted}");
    assert!(
        played.why.contains(
            "its Sentry keeps the rote it runs until the seat holds the alg sentry.kin names"
        ),
        "{}",
        played.why
    );
}

// ---------------------------------------------------------------------------
// The Steward's draft (M4's `draft1`)
// ---------------------------------------------------------------------------

/// The calls a drafting advisor may make: every read a round makes, and
/// `verify_plan` and `patch_plan`, which write nothing. Never a seal, a
/// ready, a read of the seat's drafts or of its last Push's feed.
/// Every name is on the gateway's `ADVISOR_METHODS`, which
/// `crates/gamectl/tests/operator.rs` holds a hosted drafting advisor to
/// (this crate takes no dependency on the gateway).
const DRAFT_READS: [&str; 15] = [
    "get_status",
    "get_briefing",
    "list_beacons",
    "get_economy_forecast",
    "get_map_summary",
    "get_view",
    "list_templates",
    "estimate_route",
    "resolve_refs",
    "instantiate_template",
    "verify_plan",
    "patch_plan",
    "compose_build_target",
    "get_beacon",
    "get_vocabulary",
];

/// A drafting advisor stays inside its derived budget on the worst round the
/// script can build, and only reads: it submits nothing, says no ready and
/// reads neither the seat's drafts nor its feed. An advisor without a
/// Steward of its own drafts nothing and spends nothing on it.
#[test]
fn a_drafting_advisor_stays_in_its_budget_and_only_reads() {
    let (script, advice) = advise_drafting(worst_round());
    assert_eq!(
        advice.calls,
        u32::try_from(script.transcript.len()).unwrap()
    );
    assert!(
        advice.calls <= EASY_STEWARD_ADVISOR_CALL_BUDGET,
        "{} calls against a budget of {EASY_STEWARD_ADVISOR_CALL_BUDGET}",
        advice.calls
    );
    assert!(
        advice.calls > EASY_ADVISOR_CALL_BUDGET,
        "the draft was planned"
    );
    assert_eq!(
        EASY_STEWARD_ADVISOR_CALL_BUDGET,
        EASY_ADVISOR_CALL_BUDGET + DRAFT_CALLS
    );
    let unread: Vec<&str> = methods(&script.transcript)
        .into_iter()
        .filter(|name| !DRAFT_READS.contains(name))
        .collect();
    assert!(
        unread.is_empty(),
        "a drafting advisor only reads: {unread:?}"
    );

    let (plain, advice) = advise(worst_round());
    assert_eq!(advice.drafting, Drafting::Nothing);
    assert!(
        advice.calls <= EASY_ADVISOR_CALL_BUDGET,
        "{:#?}",
        plain.transcript
    );
}

/// A round whose plan qualifies is drafted: every part names the card that
/// wrote it and says why on one line, the line stands as a comment above
/// its step, and the draft is the plan the round offered, verified FULL and
/// never submitted.
#[test]
fn a_qualifying_round_is_drafted_with_each_part_named() {
    let (script, advice) = advise_drafting(guarded([-12, 0]));
    let draft = match advice.drafting {
        Drafting::Drafted(draft) => draft,
        other => panic!("a draft: {other:?}"),
    };
    assert!(!draft.parts.is_empty());
    let lines: Vec<&str> = draft.playbook_jsonc.lines().collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| draft
                .parts
                .iter()
                .any(|part| { line.trim_start() == format!("// {}: {}", part.card, part.line) }))
            .count(),
        draft.parts.len(),
        "one comment a part: {}",
        draft.playbook_jsonc
    );
    for part in &draft.parts {
        assert!(
            part.pointer.starts_with("/declarative/route/"),
            "{}",
            part.pointer
        );
        // The comment stands on the line right above its step.
        let comment = format!("// {}: {}", part.card, part.line);
        let at = lines
            .iter()
            .position(|line| line.trim_start() == comment)
            .unwrap_or_else(|| panic!("{comment} in {}", draft.playbook_jsonc));
        assert!(
            lines
                .get(at + 1)
                .is_some_and(|next| next.trim_start().starts_with('{')),
            "a step follows {comment}"
        );
        assert!(!part.card.is_empty() && !part.line.is_empty());
        assert!(!part.line.contains('\n'));
        assert!(
            draft
                .playbook_jsonc
                .contains(&format!("// {}: {}", part.card, part.line)),
            "the part's line stands above it: {}",
            draft.playbook_jsonc
        );
    }
    assert!(
        script
            .transcript
            .iter()
            .any(|line| line.starts_with("verify_plan") && line.contains(r#""full""#)),
        "the draft was verified FULL"
    );
    assert!(
        !script
            .transcript
            .iter()
            .any(|line| line.starts_with("submit_plan") || line.starts_with("set_ready")),
        "{:#?}",
        script.transcript
    );
}

/// The draft's worst qualifying round stays inside its derived budget: the
/// Sentry's arc warned and turned by the Ledger's Fix, the guns' last steps
/// offered, the Ledger's warning on an autocannon left firing, and the guns
/// stood down at a second offer. Both offers are FULL verifies; nothing is
/// submitted and no ready is said.
#[test]
fn the_worst_drafted_round_stays_in_its_budget_and_only_reads() {
    let world = with_autocannon(sited(vec!["autocannon.armed"]), 1);
    world
        .arc_warns
        .borrow_mut()
        .extend([ArcWarn::Fix(2), ArcWarn::Fix(3)]);
    world.draft_offers.borrow_mut().extend([
        Offer::AcceptWarned("W0713", [44, 20, GROUND + 1]),
        Offer::Accept,
    ]);
    let (script, advice) = advise_drafting(world);
    assert!(
        matches!(advice.drafting, Drafting::Drafted(_)),
        "a draft: {:?}",
        advice.drafting
    );
    assert!(
        script.draft_offers.borrow().is_empty(),
        "both offers were made: {:#?}",
        script.transcript
    );
    assert_eq!(
        advice.calls,
        u32::try_from(script.transcript.len()).unwrap()
    );
    assert!(
        advice.calls <= EASY_STEWARD_ADVISOR_CALL_BUDGET,
        "{} calls against {EASY_STEWARD_ADVISOR_CALL_BUDGET}",
        advice.calls
    );
    let unread: Vec<&str> = methods(&script.transcript)
        .into_iter()
        .filter(|name| !DRAFT_READS.contains(name))
        .collect();
    assert!(
        unread.is_empty(),
        "a drafting advisor only reads: {unread:?}"
    );
}

/// A call the draft needed refused for a reason no round plans for is said
/// as `Undrafted::Refused`, naming the call, never read as a round with no
/// draft; a refusal the advice met before the draft is the advice's.
#[test]
fn a_draft_whose_call_is_refused_says_so() {
    let mut world = guarded([-12, 0]);
    world.full = Full::Refused("RATE_LIMITED");
    let (_, advice) = advise_drafting(world);
    match advice.drafting {
        Drafting::Undrafted(Undrafted::Refused(refused)) => {
            assert_eq!(refused.method, "verify_plan");
            assert_eq!(refused.code, "RATE_LIMITED");
        }
        other => panic!("said as refused: {other:?}"),
    }
    // A refusal the advice met, before the draft began, is the advice's
    // (its first `estimate_route`, the guard post's, read as a post not
    // known): the draft, whose own calls all answer, is filed, never said as
    // refused for a call it did not make.
    let mut world = guarded([-12, 0]);
    world.refuse_first = Some(("estimate_route", "RATE_LIMITED"));
    let (script, advice) = advise_drafting(world);
    assert!(script.refuse_first.is_none(), "the advice met the refusal");
    assert!(
        matches!(advice.drafting, Drafting::Drafted(_)),
        "{:?}",
        advice.drafting
    );
}

/// An offer at the draft's door whose answer does not read is the round's
/// fault, said as `Undrafted::Refused` with `MALFORMED`, never a round that
/// drafted nothing.
#[test]
fn a_draft_whose_offer_does_not_read_says_so() {
    let mut world = guarded([-12, 0]);
    world.full = Full::Unreported;
    let (_, advice) = advise_drafting(world);
    match advice.drafting {
        Drafting::Undrafted(Undrafted::Refused(refused)) => {
            assert_eq!(refused.method, "verify_plan");
            assert_eq!(refused.code, "MALFORMED");
        }
        other => panic!("said as misread: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// The Stakes beside the core (M7's `sense1b`)
// ---------------------------------------------------------------------------

/// [`guarded`]'s seat with its Mine beacon `holding` columns from the core
/// and no cable to it yet.
fn uncabled(holding: [i32; 2]) -> Script {
    let mut world = guarded(holding);
    world.core_targets.clear();
    world
}

/// The Build targets the round's `cable_core` steps add, in any of its
/// patches, as `(anchor, far end)` handles.
fn cables_laid(transcript: &[String]) -> Vec<(String, String)> {
    transcript
        .iter()
        .filter_map(|line| line.strip_prefix("patch_plan "))
        .filter_map(|params| read(params).ok())
        .filter_map(|params| read(params.get("json_patch").and_then(text)?).ok())
        .flat_map(|patch| match patch {
            Json::Array(ops) => ops,
            _ => Vec::new(),
        })
        .filter_map(|op| op.get("value").cloned())
        .flat_map(|value| match value {
            Json::Array(steps) => steps,
            other => vec![other],
        })
        .filter(|step| step.get("label").and_then(text) == Some("cable_core"))
        .filter_map(|step| match step.get("interface")?.get("rows")? {
            Json::Array(rows) => Some(rows.clone()),
            _ => None,
        })
        .flatten()
        .filter_map(|row| {
            let target = row.get("add_build_target")?.get("target")?;
            let anchor = target
                .get("anchor")?
                .get("beacon_anchor")?
                .get("beacon_id")
                .and_then(text)?;
            let far = target.get("cable_to")?.get("beacon_id").and_then(text)?;
            Some((anchor.to_owned(), far.to_owned()))
        })
        .collect()
}

/// Decided (`sensing.md` section 3.1): a Stake inside the core's sphere that
/// no cable joins hears nothing of what the core's group knows, so Easy
/// cables its core to it, one `cable` row at the core, and says so.
#[test]
fn easy_cables_its_core_to_a_stake_inside_its_sphere() {
    let (script, played) = play(uncabled([-12, 0]));
    assert_eq!(played.submitted, Submitted::Own, "{}", played.why);
    assert_eq!(
        played.joins,
        JoinRound::Written {
            stakes: vec![String::from("b_01")]
        }
    );
    assert_eq!(
        cables_laid(&script.transcript),
        vec![(String::from("b_00"), String::from("b_01"))]
    );
    assert!(
        played.why.contains("lays cable from its core to b_01"),
        "{}",
        played.why
    );
}

/// The round's network partner is cabled by the network's own step, never
/// by the core's cables as well: one cable row to it in the sealed plan, so
/// no patch carries two rows for one pair (M7's `sense1b` review).
#[test]
fn easy_leaves_the_networks_partner_to_the_networks_own_cable() {
    let mut world = networked(&[("b_01", [-12, 0], "unkeyed", Some(true))]);
    world.offers.push_back(Offer::Accept);
    let (script, played) = play(world);
    assert_eq!(
        played.network,
        NetworkRound::Written {
            partner: String::from("b_01")
        },
        "the recipe: the network cables b_01"
    );
    assert_eq!(played.joins, JoinRound::Joined, "{}", played.why);
    assert!(cables_laid(&script.transcript).is_empty());
}

/// A Stake past the core's sphere is no Stake beside it, and one the core's
/// Build list already cables is joined: neither is cabled again.
#[test]
fn easy_lays_no_cable_past_its_sphere_or_twice() {
    for (world, why) in [
        (uncabled([-30, 0]), "past the sphere"),
        (guarded([-12, 0]), "already cabled"),
    ] {
        let (script, played) = play(world);
        assert_eq!(played.joins, JoinRound::Joined, "{why}");
        assert!(cables_laid(&script.transcript).is_empty(), "{why}");
    }
}
