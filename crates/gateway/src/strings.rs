// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The gateway's section of the one English string table.
//!
//! Spec section 12 asks every result for "structured JSON plus deterministic
//! template prose", and spec section 15 says there is one string table and one
//! language in v1. So every sentence a seat reads from this crate is written
//! here, as a template, and assembled by a function beside it.
//!
//! **Template prose, not generated prose.** A template is the only kind of
//! prose that is deterministic, and a prose golden that differed between
//! Windows, Linux and macOS would be a determinism hole rather than a wording
//! change (the same argument `plan-core`'s `strings` module makes). Every
//! function here is a pure function of integers and names: no clock, no float,
//! no locale, no iteration over an unordered collection.
//!
//! Engine chatter is a line of this kind and is **one-way**: nothing here ever
//! renders one seat's playbook, draft, notebook or knowledge into a line
//! another seat could be shown. What decides who is shown a line is
//! [`crate::fog`]; what this module decides is what the line says.

use pharmakos_proto::gp::api::v1::remembered_contact::AgeStep;
use pharmakos_proto::gp::v1::Voxel;
use pharmakos_sim::air::{Patch, Square, Strength};
use pharmakos_sim::events::{Event, EventKind, SightingLine};
use pharmakos_sim::math::quantity::Ms;
use pharmakos_sim::runner::{MatchEndReason, MatchPhase};
use pharmakos_sim::tables::{SeatId, UnitKind};

/// One feed line, from a sim event.
///
/// One arm per [`EventKind`], so a kind added to the sim's bus fails to
/// compile here rather than reaching a player as a blank line. The numbers
/// each kind carries are documented on the kind itself; this is where they are
/// spelled.
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "one arm per sim event kind, which is the point: a kind added to the bus fails to compile here (S2's plan, E17)"
)]
pub fn event_text(event: &Event) -> String {
    let seat = event.seat.map_or_else(
        || String::from("an unclaimed asset"),
        |id| format!("seat {}", id.raw()),
    );
    match event.kind {
        EventKind::MatchStarted => String::from("The match opened."),
        EventKind::LullOpened => String::from("The Lull opened: seals may be written."),
        // A length past `i32` is written as the number it is rather than
        // clamped to the longest clock this one can render.
        EventKind::PushStarted => match i32::try_from(event.value) {
            Ok(ms) => format!("The Push began. This segment runs {}.", clock(Ms::new(ms))),
            Err(_) => format!("The Push began. This segment runs {} ms.", event.value),
        },
        EventKind::SegmentEnded => format!("The Push ended after {} ticks.", event.value),
        EventKind::RecapOpened => String::from("The recap opened: the Ledger settles."),
        // `seat` is the winner when one seat won: the last standing, or the
        // final audit's; a shared win names nobody here, and the recap names
        // every seat it ties.
        EventKind::MatchEnded => event.seat.map_or_else(
            || String::from("The match ended."),
            |winner| format!("The match ended: seat {} won.", winner.raw()),
        ),
        EventKind::BeaconDestroyed => format!("A beacon of {seat} was destroyed."),
        EventKind::StructureRuined => {
            format!("A structure of {seat} became a neutral ruin.")
        }
        EventKind::RuinBuried => {
            String::from("The ash buried the oldest ruin to make room for a new one.")
        }
        EventKind::SeatEliminated => format!("{seat} was eliminated.", seat = capitalise(&seat)),
        // The defeat rule: nobody comes back, and the seat's elimination is
        // the next line of the same tick.
        EventKind::CommanderDied => format!("The commander of {seat} died."),
        EventKind::UnitSealedIn => {
            format!("A unit of {seat} is sealed in and has parked where it stopped.")
        }
        // The interpreter's kinds (T11). Every one of them but `beacon_placed`
        // is the seat's own commander's orders, so `Surface::audience_of`
        // keeps the line private to that seat: a step or a rule is named by
        // its index here and is still never shown to anybody else.
        // The count agrees with itself ("1 route step"), the demo's F5.
        EventKind::PlanSealed => match u32::try_from(event.value) {
            Ok(steps) => format!(
                "The playbook of {seat} was sealed: {}.",
                count(steps, "route step", "route steps")
            ),
            Err(_) => format!(
                "The playbook of {seat} was sealed: {} route steps.",
                event.value
            ),
        },
        // Numbered from 1, as the route and the rules are in the playbook's
        // own prose (`render_plan`) and in the editor: the sim's value is the
        // index, from 0 (item 139 (2) F).
        EventKind::StepStarted => format!("Step {} started.", ordinal(event.value)),
        EventKind::StepCompleted => format!("Step {} completed.", ordinal(event.value)),
        EventKind::StepSkipped => format!(
            "Step {} was skipped: its skip_if guard was true.",
            ordinal(event.value)
        ),
        EventKind::StepFailed => step_failed(event.value),
        EventKind::RuleFired => format!("Rule {} fired.", ordinal(event.value)),
        EventKind::RuleEnded => rule_ended(event.value),
        EventKind::ReflexFired => format!(
            "The commander's reflex fired at {} % hit points and it is withdrawing.",
            event.value
        ),
        EventKind::ReflexCleared => format!(
            "The commander's reflex cleared at {} % hit points and the route continues.",
            event.value
        ),
        EventKind::VisitStarted => format!(
            "The commander began a visit of {} interface rows.",
            event.value
        ),
        // Numbered from 1, as a visit's rows are in the playbook's prose.
        EventKind::RowCommitted => format!("Interface row {} committed.", ordinal(event.value)),
        EventKind::VisitEnded => format!("The visit ended with {} rows committed.", event.value),
        EventKind::BeaconPlaced => format!("A beacon of {seat} was deployed."),
        // T14's economy lines. Every figure a line carries is named in words
        // as well as in the number, because a feed is read rather than parsed.
        EventKind::BeaconBrownedOut => {
            format!("A beacon of {seat} went dark: the brownout order shed it.")
        }
        EventKind::BeaconRevived => format!("A beacon of {seat} came back on."),
        // M5's `study1k`: a unit made with the kin tag says so.
        EventKind::UnitFabricated => {
            match pharmakos_sim::events::Fabricated::of_value(event.value) {
                Some(made) if made.tagged => {
                    format!("A fabricator of {seat} produced a unit carrying the kin tag.")
                }
                _ => format!("A fabricator of {seat} produced a unit."),
            }
        }
        EventKind::StructureQueued => format!("{seat} paid for a structure; it is going up now."),
        EventKind::StructureCompleted => format!("A structure of {seat} is finished."),
        EventKind::OreDelivered => {
            format!(
                "A mining drone of {seat} delivered ore worth $ {}.",
                event.value
            )
        }
        EventKind::SalvageDelivered => {
            format!(
                "A reclaim drone of {seat} delivered salvage worth $ {}.",
                event.value
            )
        }
        EventKind::BeaconRecycled => {
            format!(
                "A beacon of {seat} was recycled on site for $ {}.",
                event.value
            )
        }
        EventKind::Settled => format!("The Ledger settled and credited {seat} $ {}.", event.value),
        EventKind::KillCredited => {
            format!("{seat} was credited $ {} of a destruction.", event.value)
        }
        EventKind::FallbackEngaged => fallback_engaged(&seat, event.value),
        EventKind::FinalAudit => format!("The final audit scored {seat} at $ {}.", event.value),
        // S2's `fire`: the combat lines (S2's plan, E17).
        EventKind::UnitDestroyed => format!("A unit of {seat} was destroyed."),
        EventKind::StructureDestroyed => match event.seat {
            Some(owner) => format!("A structure of seat {} was destroyed.", owner.raw()),
            None => String::from("A ruin was destroyed."),
        },
        EventKind::ShellLanded => format!("A shell from {seat} landed."),
        EventKind::WreckLeft => format!("A wreck worth $ {} was left.", event.value),
        EventKind::ReturnedFire => format!("An asset of {seat} returned fire."),
        EventKind::RetreatAnnounced => format!("A unit of {seat} is retreating."),
        EventKind::WreckBuried => {
            String::from("The ash buried the oldest wreck to make room for a new one.")
        }
        // S2's `fall`: the support rule's lines (S2's plan, E17). A region is
        // terrain and nobody's; an asset that fell names its owner.
        EventKind::RegionCollapsed => format!("A region of {} voxels collapsed.", event.value),
        EventKind::AssetFell => match event.seat {
            Some(owner) => format!(
                "An asset of seat {} fell, and {} fall damage was filed against it.",
                owner.raw(),
                event.value
            ),
            None => format!(
                "An unclaimed asset fell, and {} fall damage was filed against it.",
                event.value
            ),
        },
        // S2's `site`.
        EventKind::AssetRepaired => {
            format!("A repair drone brought an asset of {seat} back to full.")
        }
        // A structure is recycled when its Build target is dropped or
        // removed, by a `recycle_structure` row, or with its beacon
        // (decisions-log item 249), so the words name no one cause.
        EventKind::StructureRecycled => {
            format!("A structure of {seat} was recycled for $ {}.", event.value)
        }
        EventKind::GroundRefilled => {
            format!("A Build beacon of {seat} refilled a crater to the ground it was made at.")
        }
        // S2's `surv`: the Survey's reports.
        EventKind::AreaSurveyed => {
            format!("A Survey beacon of {seat} has scanned all of its probe areas.")
        }
        // Who found it: a Survey scout, or, with none named, any of a cut-off
        // group's sensors, whose picture the commander told (item 363 (8)).
        EventKind::EnemyBeaconFound => match event.knower {
            Some(_) => format!("A Survey scout of {seat} found an enemy beacon."),
            None => format!("Word of an enemy beacon reached {seat}."),
        },
        // The value holds the replaced memory's age and, from M7's `sense1b2`,
        // how long the look was carried home, which [`with_times`] says.
        EventKind::SightingRefreshed => {
            let age = match SightingLine::of_value(event.value) {
                Some(line) => format!(" {} ms old", line.replaced_ms),
                None => String::new(),
            };
            match event.knower {
                Some(_) => format!("A Survey scout of {seat} refreshed a sighting{age}."),
                None => format!("Fresher word of a sighting{age} reached {seat}."),
            }
        }
        EventKind::AttackLaunched => format!(
            "An Attack beacon of {seat} launched its force of {}.",
            event.value
        ),
        EventKind::AttackEnded => format!(
            "An Attack beacon of {seat} ended its attack: {}.",
            attack_ended_reason(event.value)
        ),
        EventKind::ChargePlanted => format!("A raider of {seat} planted a demolition charge."),
        EventKind::ChargeDetonated => format!("A demolition charge of {seat} cut a breach."),
        EventKind::ChargeLost => {
            format!(
                "A demolition charge of {seat} was lost before it was planted; it will never fire."
            )
        }
        // S3's `lic`: the Ledger's licences. `value` is the licence's
        // `gp.v1.Licence` wire value.
        EventKind::LicenceAwarded => format!(
            "The Ledger awarded {seat} a licence: {}.",
            licence_name(event.value)
        ),
        EventKind::LicenceVoided => format!(
            "The Ledger voided {seat}'s licence on its elimination: {}.",
            licence_name(event.value)
        ),
        // S4's slice 1: rotes and the Sentry. `value`'s layouts are the
        // sim's (`pharmakos_sim::events::EventKind`).
        EventKind::RoteInstalled => {
            let cards = event.value & 0xFF;
            let noun = if cards == 1 { "card" } else { "cards" };
            format!("The commander of {seat} installed a rote of {cards} {noun} at a beacon.")
        }
        EventKind::SentryTurned => format!(
            "A Sentry of {seat} was turned to face {}.",
            facing_name(event.value)
        ),
        EventKind::FiredOnCard => {
            let fire = CardFire::of(event.value);
            let card = fire.card;
            let target = match fire.target {
                Some(kind) => contact_noun(kind),
                None => "a contact this build does not name",
            };
            let own = event
                .seat
                .is_some_and(|seat| i64::from(seat.raw()) == fire.target_seat);
            let whose = if own {
                "its own seat's"
            } else {
                "another seat's"
            };
            let reading = reading_words(fire.reading);
            format!(
                "{} fired on card {card} ({reading}) at {whose} {target}.",
                gun_of(fire.machine, &seat)
            )
        }
        EventKind::BlastHitOwn => blast_hit_own_line(event, &seat),
        EventKind::KillingShot => killing_shot_line(event, ShotSight::Unseen),
        // S4's slice 2: holdfast's lines (`docs/design/holdfast.md`, section
        // 13), each its seat's own.
        EventKind::StakeEntered => {
            format!("The Ledger entered a Stake of {seat}: it may be vouched by hand from now on.")
        }
        EventKind::StakeVouched => format!("A Stake of {seat} was vouched by hand."),
        EventKind::CardSkipped => card_skipped_line(event),
        EventKind::ChallengeRead => challenge_read_line(event),
        EventKind::MarkPosted => mark_posted_line(event),
        EventKind::StakeCommissioned => {
            format!("A Stake of {seat} was put on the roll by hand.")
        }
        EventKind::StakeStruck => format!("A Stake of {seat} was struck from the roll by hand."),
        // Unseen, the safe reading: the feed says the line as its seat saw it
        // ([`cable_cut_line`]).
        EventKind::CableCut => cable_cut_line(event, CutSight::Unseen),
        EventKind::CableWhole => {
            format!("A cable of {seat} is whole: it joins its two Stakes.")
        }
        // Item 274: a voxel of a seat's own cable, and its Stakes' joins.
        EventKind::CableLaid => format!("A build drone of {seat} laid a voxel of cable."),
        EventKind::StakeSetApart => format!(
            "A Stake of {seat} on the roll was set apart: no whole cable joins it to another, so it works as Vouched."
        ),
        EventKind::StakeJoined => format!(
            "A Stake of {seat} on the roll joined the network: Commissioned is in force there."
        ),
        // M4, surety (`holdfast.md`, section 7): the pledge, and each ward's
        // cover as the tick's end found it.
        EventKind::StakeUnderwritten => format!(
            "A Stake of {seat} was underwritten by hand: it vouches for every entered Stake of its seat in its holding."
        ),
        EventKind::WardCovered => format!(
            "A Stake of {seat} is a ward: a guarantor's holding covers it, so Vouched is in force there."
        ),
        EventKind::WardDropped => format!(
            "A ward of {seat} lost its cover: no guarantor's holding covers it now, so it is Unkeyed and its Challenge cards are skipped."
        ),
        // M5: research. `value`'s layouts are the sim's
        // (`pharmakos_sim::events::EventKind`).
        EventKind::BookClean => format!(
            "The Ledger found a clean book at a Stake of {seat}: its benches gained {} proof, kept.",
            event.value
        ),
        EventKind::ChallengePassed => {
            let kept = if (event.value >> 32) & 1 == 1 {
                "kept"
            } else {
                "loose"
            };
            format!(
                "A machine of {seat} passed a challenge on a stranger: its Stake's benches gained proof, {kept}."
            )
        }
        EventKind::StakeCountersigned => format!(
            "The commander of {seat} countersigned a Stake by a scan: {} proof became kept there.",
            event.value
        ),
        EventKind::ProofEntered => {
            let steps = (event.value >> 8) & 0xFF;
            let noun = if steps == 1 { "step" } else { "steps" };
            format!(
                "The Ledger entered {} proof of {seat} on {}, granting {steps} {noun}.",
                event.value >> 16,
                line_name(event.value & 0xFF)
            )
        }
        EventKind::OwnFire => own_fire_line(event, &seat),
        EventKind::TamperDone => tamper_done_line(event, &seat),
        EventKind::TamperBroken => tamper_broken_line(event, &seat),
        EventKind::MarkedAgainst => marked_against_line(event, &seat),
        EventKind::StakeScanned => stake_scanned_line(event, &seat),
        EventKind::HandReported => hand_reported_line(event, &seat),
        // What cut it is not said: nobody saw it happen.
        EventKind::CutFound => format!("The place where a cable of {seat} is cut was found."),
        EventKind::LossReported => loss_reported_line(event, &seat),
        // Not whose guns: nobody knows.
        EventKind::GunfireHeard => gunfire_line(event.value),
        EventKind::StakeOnTheAir => {
            format!(
                "A Stake of {seat} is on the air, with {} beats.",
                event.value
            )
        }
        // Not whether a stranger heard it: nobody knows.
        EventKind::OwnCallKnown => format!(
            "{} was told of a call that {} made.",
            capitalise(&seat),
            one_of_ours(event, &seat)
        ),
        EventKind::ReportTaken => report_taken_line(event, &seat),
        // Not whose: nobody knows.
        EventKind::VoicePlaced => voice_line(event.value),
        // M7's `sense1d-pulse`: the same words to its owner and to an enemy that
        // sees it.
        EventKind::SensorSpirePulsed => format!("A Sensor Spire of {seat} pulsed."),
        EventKind::BenchLost => format!(
            "A bench of {seat} on {} went with its last House: {} loose proof was lost, and its kept proof is banked.",
            line_name(event.value & 0xFF),
            event.value >> 8
        ),
        EventKind::BuildTargetBlocked => {
            let reason = u8::try_from(event.value & 0xFF)
                .ok()
                .and_then(pharmakos_sim::mandate::TargetBlocked::from_id);
            match reason {
                Some(pharmakos_sim::mandate::TargetBlocked::ColumnClaimed) => format!(
                    "A Build target of {seat} was not written: {}.",
                    target_wait(pharmakos_sim::mandate::TargetBlocked::ColumnClaimed)
                ),
                Some(reason) => format!("A Build target of {seat} waits: {}.", target_wait(reason)),
                None => format!(
                    "A Build target of {seat} waits, for a reason this build does not name."
                ),
            }
        }
    }
}

/// A `tamper_done` line (M6's `tamp0`): what was stripped and what it means.
/// It is the same line whether or not a rote was installed there, which is
/// another seat's to know (`study.md`, section 3.5).
fn tamper_done_line(event: &Event, seat: &str) -> String {
    use pharmakos_plan_core::vocabulary::blueprint_title;
    use pharmakos_sim::tamper::Stripped;
    match Stripped::of_value(event.value) {
        Some(Stripped::Machine(kind)) => format!(
            "The commander of {seat} stripped an enemy {}: it runs its basic rote until its own \
             commander installs one there by hand or scans the Stake.",
            blueprint_title(kind)
        ),
        Some(Stripped::Stake) => format!(
            "The commander of {seat} stripped an enemy Stake: every machine there runs its basic \
             rote until its own commander installs one by hand or scans the Stake."
        ),
        None => format!(
            "The commander of {seat} stripped something this build does not name (code {}).",
            event.value
        ),
    }
}

/// A `tamper_broken` line (M6's `tamp0`), with what broke the work from
/// `tamp4a`.
fn tamper_broken_line(event: &Event, seat: &str) -> String {
    let lost = "Nothing was stripped, and the time is lost.";
    let opening = format!("The commander of {seat} was working at an enemy's machines");
    match pharmakos_sim::tamper::Broken::of_value(event.value) {
        Some(pharmakos_sim::tamper::Broken { by: Some(by), .. }) => {
            format!("{opening} when the work broke: {}. {lost}", broken_by(by))
        }
        Some(pharmakos_sim::tamper::Broken { by: None, .. }) => {
            format!("{opening} when the work broke. {lost}")
        }
        None => format!(
            "{opening} when the work broke, for a cause this build does not name (code {}). {lost}",
            event.value
        ),
    }
}

/// What broke a commander's work, as a clause about the commander ("it was
/// hit").
const fn broken_by(by: pharmakos_sim::tamper::BrokenBy) -> &'static str {
    use pharmakos_sim::tamper::BrokenBy;
    match by {
        BrokenBy::Hit => "it was hit",
        BrokenBy::OutOfReach => "it left reach",
        BrokenBy::TargetGone => "what it was working at was gone",
        BrokenBy::Stopped => "its orders there ended",
    }
}

/// What a commander at an enemy's gun or key-core is doing, for the view
/// (`HandWork.title`): "Stripping a Sentry" once it works, "About to strip a
/// Sentry" while its handshake runs.
#[must_use]
pub fn hand_work_title(strips: pharmakos_sim::tamper::Stripped, working: bool) -> String {
    use pharmakos_sim::tamper::Stripped;
    let what = match strips {
        Stripped::Machine(kind) => {
            a_machine(pharmakos_plan_core::vocabulary::blueprint_title(kind))
        }
        Stripped::Stake => String::from("a Stake"),
    };
    if working {
        format!("Stripping {what}")
    } else {
        format!("About to strip {what}")
    }
}

/// A machine's title with its article: "a Sentry", "an Autocannon".
fn a_machine(title: &str) -> String {
    let article = if title.starts_with(['A', 'E', 'I', 'O', 'U']) {
        "an"
    } else {
        "a"
    };
    format!("{article} {title}")
}

/// A `marked_against` line (M6's `tamp1`): what the mark is, and that the Stake
/// is in doubt until it is scanned (`study.md`, sections 3.4 and 3.8).
fn marked_against_line(event: &Event, seat: &str) -> String {
    use pharmakos_plan_core::vocabulary::blueprint_title;
    use pharmakos_sim::tamper::Mark;
    let doubt = "The Stake is in doubt: it studies nothing until its own commander scans it.";
    match Mark::of_value(event.value) {
        Some(Mark::HandSeen { by, machine }) => {
            format!("{} {doubt}", hand_seen(by, machine, seat))
        }
        Some(Mark::LogAnomaly { machine }) => {
            let what = match machine {
                Some(kind) => a_machine(blueprint_title(kind)),
                None => String::from("the core's own gun"),
            };
            format!(
                "A Proving House of {seat} logged {what} at its Stake that runs other than the \
                 rote installed for it. {doubt}"
            )
        }
        None => format!(
            "A Stake of {seat} was marked for a cause this build does not name (code {}). {doubt}",
            event.value
        ),
    }
}

/// Whose hand was seen at work, and where at a Stake of `seat`.
fn hand_seen(
    by: SeatId,
    machine: Option<pharmakos_sim::tables::StructureKind>,
    seat: &str,
) -> String {
    let place = match machine {
        Some(kind) => {
            let title = pharmakos_plan_core::vocabulary::blueprint_title(kind);
            format!("{} at a Stake", a_machine(title))
        }
        None => String::from("the key-core of a Stake"),
    };
    format!(
        "The commander of seat {} was seen at work at {place} of {seat}.",
        by.raw()
    )
}

/// A `hand_reported` line (M7's `sense1b3`): a hand at a Stake, which its seat
/// is told of and which is no mark against the Stake.
fn hand_reported_line(event: &Event, seat: &str) -> String {
    use pharmakos_sim::events::{HandReport, NewsLine};
    match NewsLine::of_value(event.value).and_then(|line| HandReport::of_detail(line.detail)) {
        Some(HandReport { by, machine }) => hand_seen(by, machine, seat),
        None => format!(
            "A hand was seen at a Stake of {seat} that this build does not name (code {}).",
            event.value
        ),
    }
}

/// The line of an attack that ended for a reason that tells of the enemy, told to
/// a seat whose force has not brought it ([`crate::held::Part::Both`]).
#[must_use]
pub(crate) fn attack_over(event: &Event) -> String {
    match event.seat {
        Some(seat) => format!("An Attack beacon of seat {} ended its attack.", seat.raw()),
        None => String::from("An Attack beacon ended its attack."),
    }
}

/// The line of a loss nobody saw, `event` being the world's own of it: its seat
/// is told that the thing is gone, and not where or when.
#[must_use]
pub(crate) fn lost_untold(event: &Event) -> String {
    use pharmakos_sim::events::ContactKind;
    let kind = event.subject.and_then(|subject| {
        let kind = match event.kind {
            EventKind::BeaconDestroyed => 0,
            _ => u8::try_from(event.value).ok()?,
        };
        ContactKind::of_tag(subject.tag(), kind)
    });
    let what = match kind {
        Some(kind) => capitalise(&a_machine(contact_noun(kind))),
        None => String::from("Something this build does not name"),
    };
    match event.seat {
        Some(seat) => format!("{what} of seat {} was lost out of touch.", seat.raw()),
        None => format!("{what} was lost out of touch."),
    }
}

/// A `loss_reported` line (M7's `sense1b3`): what of `seat`'s fell, told by who
/// saw it.
fn loss_reported_line(event: &Event, seat: &str) -> String {
    use pharmakos_sim::events::{ContactKind, NewsLine};
    let kind = NewsLine::of_value(event.value).and_then(|line| {
        u8::try_from(line.detail)
            .ok()
            .and_then(|kind| ContactKind::of_tag(event.subject?.tag(), kind))
    });
    match kind {
        Some(kind) => format!(
            "{} of {seat} was seen destroyed.",
            capitalise(&a_machine(contact_noun(kind)))
        ),
        None => format!(
            "Something of {seat} that this build does not name was seen destroyed (code {}).",
            event.value
        ),
    }
}

/// A `stake_scanned` line (M6's `tamp1`): what the scan found, which it
/// mended, and whether it ended a doubt (`study.md`, section 3.8).
fn stake_scanned_line(event: &Event, seat: &str) -> String {
    use pharmakos_sim::tamper::ScanFound;
    let Some(found) = ScanFound::of_value(event.value) else {
        return format!(
            "The commander of {seat} scanned a Stake and found something this build does not \
             name (code {}).",
            event.value
        );
    };
    let guns = stripped_guns(found);
    let opening = format!("The commander of {seat} scanned a Stake");
    match (guns.is_empty(), found.doubt) {
        (true, false) => format!("{opening} and found nothing."),
        (true, true) => format!(
            "{opening} and found no machine stripped. It is no longer in doubt, and its run \
             starts again."
        ),
        (false, doubt) => format!(
            "{opening} and found stripped: {}. Each runs what its Stake installed for it again{}, \
             and the Stake's run starts again.",
            guns.join(", "),
            if doubt {
                ", the Stake is no longer in doubt"
            } else {
                ""
            }
        ),
    }
}

/// The guns a scan found stripped, each kind with its count: "2 Sentries",
/// "1 Mortar", "the core's own gun".
fn stripped_guns(found: pharmakos_sim::tamper::ScanFound) -> Vec<String> {
    let mut guns: Vec<String> = [
        ("Sentry", "Sentries", found.sentries),
        ("Autocannon", "Autocannons", found.autocannons),
        ("Mortar", "Mortars", found.mortars),
    ]
    .into_iter()
    .filter(|(_, _, count)| *count > 0)
    .map(|(one, many, count)| format!("{count} {}", if count == 1 { one } else { many }))
    .collect();
    if found.core {
        guns.push(String::from("the core's own gun"));
    }
    guns
}

/// Why a Build target waits, or was not written, in the player's words
/// (decisions-log item 246): a clause, lower case and unstopped, that the
/// feed's line and `get_beacon`'s Build lines both close. Another seat's
/// building is "something": whose or what is never said (item 243 (5)).
#[must_use]
pub const fn target_wait(reason: pharmakos_sim::mandate::TargetBlocked) -> &'static str {
    use pharmakos_sim::mandate::TargetBlocked;
    match reason {
        TargetBlocked::OwnBuildingOnColumn => {
            "one of its seat's own buildings stands on its column, and one building stands on \
             a column"
        }
        TargetBlocked::OtherBuildingOnColumn => {
            "something stands on its column, and one building stands on a column"
        }
        TargetBlocked::OutsideSphere => {
            "it lies outside its beacon's sphere as the sphere stands now"
        }
        TargetBlocked::Protected => "it lies in one of its beacon's protected areas",
        TargetBlocked::FeatureLost => "the vent or seam it was written on is lost",
        TargetBlocked::NoStructureRoom => "its seat holds as many structures as a seat may",
        TargetBlocked::ColumnClaimed => {
            "another Build target of the same seat already holds that column (a wall, that \
             anchor)"
        }
        TargetBlocked::Walled => "a wall tops its column, and a structure stands only on ground",
        TargetBlocked::NoGround => "its column holds no ground a structure can stand on",
        TargetBlocked::CutUnseen => {
            "its cable is cut and nobody has seen where, so its crew walks the run and looks"
        }
    }
}

/// A Build target's line in `get_beacon`'s `build_target_lines`, closed by
/// why it waits: "It waits: " and [`target_wait`].
#[must_use]
pub fn target_waits_line(line: &str, reason: pharmakos_sim::mandate::TargetBlocked) -> String {
    format!("{line} It waits: {}.", target_wait(reason))
}

/// The reading `motion_in_arc`, in the player's words: the feed's line and
/// the recap's say it alike.
pub const READING_MOTION_IN_ARC: &str = "motion in arc";

/// The reading `answered`, in the player's words (S4's slice 2).
pub const READING_ANSWERED: &str = "a contact answered";

/// The reading `unanswered_in_arc`, in the player's words (S4's slice 2).
pub const READING_UNANSWERED_IN_ARC: &str = "unanswered motion in arc";
/// A card's reading `marked_in_range` (S4's slice 3), as the recap names it.
pub const READING_MARKED_IN_RANGE: &str = "a marked contact in range";

/// The reading `motion_in_reach`, in the player's words (M3): a gun with no
/// arc reads all the way round.
pub const READING_MOTION_IN_REACH: &str = "motion in reach";

/// The reading `unanswered_in_reach`, in the player's words (M3).
pub const READING_UNANSWERED_IN_REACH: &str = "unanswered motion in reach";

/// The reading `stranger_in_holding`, in the player's words (M5, the arming
/// alg).
pub const READING_STRANGER_IN_HOLDING: &str = "a stranger in the holding";

/// The reading `unconfirmed_in_range`, in the player's words (M6): no gun
/// fires on one, so no fire line says it.
pub const READING_UNCONFIRMED_IN_RANGE: &str = "an unconfirmed contact in range";

/// The reading `structure_in_sight`, in the player's words (M7): no gun fires
/// on one by a card that sees it, so no fire line says it.
pub const READING_STRUCTURE_IN_SIGHT: &str = "an enemy building or Stake in sight";

/// A card's reading, from the id a `fired_on_card` value carries in bits
/// 24-31 (`pharmakos_sim::rote::Reading::id`), which the sim writes on every
/// line; an id this build does not name, 0 among them, is said as the code
/// it is.
#[must_use]
pub fn reading_words(reading: i64) -> String {
    use pharmakos_sim::rote::Reading;
    let named = match u8::try_from(reading) {
        Ok(id) => Reading::from_id(id),
        Err(_) => None,
    };
    match named {
        Some(Reading::MotionInArc) => String::from(READING_MOTION_IN_ARC),
        Some(Reading::Answered) => String::from(READING_ANSWERED),
        Some(Reading::UnansweredInArc) => String::from(READING_UNANSWERED_IN_ARC),
        Some(Reading::MarkedInRange) => String::from(READING_MARKED_IN_RANGE),
        Some(Reading::MotionInReach) => String::from(READING_MOTION_IN_REACH),
        Some(Reading::UnansweredInReach) => String::from(READING_UNANSWERED_IN_REACH),
        Some(Reading::StrangerInHolding) => String::from(READING_STRANGER_IN_HOLDING),
        Some(Reading::UnconfirmedInRange) => String::from(READING_UNCONFIRMED_IN_RANGE),
        Some(Reading::StructureInSight) => String::from(READING_STRUCTURE_IN_SIGHT),
        None => format!("a reading this build does not name (code {reading})"),
    }
}

/// A grade of holdfast, by its name (`holdfast.md`, section 6).
#[must_use]
pub const fn grade_name(grade: pharmakos_sim::holdfast::Grade) -> &'static str {
    match grade {
        pharmakos_sim::holdfast::Grade::Unkeyed => "Unkeyed",
        pharmakos_sim::holdfast::Grade::Vouched => "Vouched",
        pharmakos_sim::holdfast::Grade::Commissioned => "Commissioned",
    }
}

/// A `card_skipped` line (S4's slice 2; `holdfast.md`, section 13: "Sentry 4
/// at B3 saw a Raider at 4:20 and stayed quiet: card 2 needs Vouched; B3 is
/// Unkeyed"). The contact was seen by the machine's seat, as every contact
/// its sensor reads is, so its kind is told; the machine is named (M3).
fn card_skipped_line(event: &Event) -> String {
    let seat = match event.seat {
        Some(id) => format!("seat {}", id.raw()),
        // A machine is always a seat's; a line naming none says so.
        None => String::from("no seat"),
    };
    let Some(skipped) = pharmakos_sim::events::CardSkipped::of_value(event.value) else {
        return format!(
            "A gun of {seat} skipped a card, told in a form this build does not read (code {}).",
            event.value
        );
    };
    let contact = match pharmakos_sim::tables::UnitKind::from_id(skipped.contact_kind) {
        Some(kind) => unit_noun(kind).to_owned(),
        None => String::from("a unit this build does not name"),
    };
    let whose = if event.seat == Some(skipped.contact_seat) {
        "its own seat's"
    } else {
        "another seat's"
    };
    format!(
        "{} saw {whose} {contact} and stayed quiet: card {} needs {}, and its Stake is {}.",
        gun_of(Some(skipped.machine), &seat),
        skipped.place,
        grade_name(skipped.needs),
        grade_name(skipped.in_force)
    )
}

/// A `challenge_read` line (decisions-log item 264; `holdfast.md`, section
/// 4): a gun's challenge ran its time, and the contact answered or did
/// not. The contact was seen by the gun's seat, as every contact it
/// challenges is, so its kind is told; the machine is named (M3).
fn challenge_read_line(event: &Event) -> String {
    let seat = match event.seat {
        Some(id) => format!("seat {}", id.raw()),
        // A machine is always a seat's; a line naming none says so.
        None => String::from("no seat"),
    };
    let Some(read) = pharmakos_sim::events::ChallengeRead::of_value(event.value) else {
        return format!(
            "A gun of {seat} read a challenge, told in a form this build does not read (code {}).",
            event.value
        );
    };
    let contact = contact_noun(read.contact);
    let whose = if event.seat == Some(read.contact_seat) {
        "its own seat's"
    } else {
        "another seat's"
    };
    let answer = if read.answered {
        "and it answered"
    } else {
        "and no answer came"
    };
    format!(
        "{} challenged {whose} {contact}, {answer}.",
        gun_of(Some(read.machine), &seat)
    )
}

/// A `mark_posted` line (S4's slice 3): "A Sentry of seat 0 marked another
/// seat's raider for its network." The contact was seen by the gun's seat,
/// as every contact it marks is, so its kind is told, a structure's and a
/// Stake's as a unit's is (M7); the machine is named (M3).
fn mark_posted_line(event: &Event) -> String {
    let seat = match event.seat {
        Some(id) => format!("seat {}", id.raw()),
        // A machine is always a seat's; a line naming none says so.
        None => String::from("no seat"),
    };
    let Some(read) = pharmakos_sim::events::ChallengeRead::of_value(event.value) else {
        return format!(
            "A gun of {seat} posted a mark, told in a form this build does not read (code {}).",
            event.value
        );
    };
    let contact = contact_noun(read.contact);
    let whose = if event.seat == Some(read.contact_seat) {
        "its own seat's"
    } else {
        "another seat's"
    };
    format!(
        "{} marked {whose} {contact} for its network.",
        gun_of(Some(read.machine), &seat)
    )
}

/// A contact's name inside a sentence (M7): a unit's noun ([`unit_noun`]), a
/// structure's title, or "Stake".
fn contact_noun(kind: pharmakos_sim::events::ContactKind) -> &'static str {
    use pharmakos_sim::events::ContactKind;
    match kind {
        ContactKind::Unit(kind) => unit_noun(kind),
        ContactKind::Structure(kind) => pharmakos_plan_core::vocabulary::blueprint_title(kind),
        ContactKind::Stake => "Stake",
    }
}

/// A machine's name as a line says it (M3; decisions-log item 299): a
/// structure's title with its capital (decisions-log item 301 (3)), and the
/// core's gun in lower case, which is no structure.
#[must_use]
pub const fn machine_title(machine: pharmakos_sim::rote::Machine) -> &'static str {
    use pharmakos_sim::rote::Machine;
    use pharmakos_sim::tables::StructureKind;
    match machine {
        Machine::Core => "core gun",
        Machine::Structure(StructureKind::Sentry) => "Sentry",
        Machine::Structure(StructureKind::Autocannon) => "Autocannon",
        Machine::Structure(StructureKind::Mortar) => "Mortar",
        // `Machine::of_kind` makes no other; a line naming one says so.
        Machine::Structure(_) => "machine",
    }
}

/// The lead of a gun's line: "A Sentry of seat 0", "An Autocannon of seat
/// 1", "A core gun of seat 2", and, for a machine this build does not name,
/// "A gun of seat 0 (a machine this build does not name)".
fn gun_of(machine: Option<pharmakos_sim::rote::Machine>, seat: &str) -> String {
    match machine {
        Some(machine) => {
            let title = machine_title(machine);
            let article = if title.starts_with('A') { "An" } else { "A" };
            format!("{article} {title} of {seat}")
        }
        None => format!("A gun of {seat} (a machine this build does not name)"),
    }
}

/// What fired a shell, from its `Armament` byte, as a line names it: a
/// structure's title, a unit kind's title, or the core's gun.
fn armament_title(id: i64) -> String {
    use pharmakos_sim::tables::Armament;
    let named = match u8::try_from(id) {
        Ok(byte) => Armament::from_id(byte),
        Err(_) => None,
    };
    match named {
        Some(Armament::Core) => String::from(machine_title(pharmakos_sim::rote::Machine::Core)),
        Some(Armament::Structure(kind)) => match pharmakos_sim::rote::Machine::of_kind(kind) {
            Some(machine) => String::from(machine_title(machine)),
            None => String::from("structure"),
        },
        Some(Armament::Unit(kind)) => String::from(unit_title(kind)),
        None => format!("weapon this build does not name (code {id})"),
    }
}

/// A `blast_hit_own` line (M3; decisions-log item 301 (4)): "A Mortar shell
/// of seat 0 hit two of its own seat's assets in its blast." The count is in
/// the value's low 16 bits and the armament in bits 16-23.
fn blast_hit_own_line(event: &Event, seat: &str) -> String {
    let own = event.value & 0xFFFF;
    let what = armament_title((event.value >> 16) & 0xFF);
    let assets = match u32::try_from(own) {
        Ok(1) => String::from("one of its own seat's assets"),
        Ok(many) => format!("{} of its own seat's assets", number_word(many)),
        Err(_) => format!("{own} of its own seat's assets"),
    };
    let article = if what.starts_with(['A', 'a']) {
        "An"
    } else {
        "A"
    };
    format!("{article} {what} shell of {seat} hit {assets} in its blast.")
}

/// An `own_fire` line (M5; `study.md` section 3.4): the House at the
/// machine's Stake logged a hit on the seat's own, which is no mark against
/// the Stake. A shot names its card and what it hit; a blast, whose shell
/// does not carry its card, how many of the seat's own it held.
fn own_fire_line(event: &Event, seat: &str) -> String {
    let Some(own) = pharmakos_sim::events::OwnFire::of(event.value) else {
        return format!(
            "The Proving House at a Stake of {seat} logged own fire this build cannot read (code {}). Own fire is no mark against the Stake.",
            event.value
        );
    };
    let gun = gun_of(Some(own.machine), seat);
    let hit = if let Some(reading) = own.reading {
        let target = match pharmakos_sim::tables::UnitKind::from_id(own.target_kind) {
            Some(kind) => unit_noun(kind).to_owned(),
            None => String::from("a unit this build does not name"),
        };
        format!(
            "{gun} fired on card {} ({}) at its own seat's {target}",
            own.card,
            reading_words(i64::from(reading.id()))
        )
    } else {
        let assets = match own.own {
            1 => String::from("one of its own seat's assets"),
            many => format!("{} of its own seat's assets", number_word(u32::from(many))),
        };
        format!("{gun} hit {assets} in a shell's blast")
    };
    format!(
        "The Proving House at a Stake of {seat} logged own fire. {hit}. Own fire is no mark against the Stake."
    )
}

/// What a `fired_on_card` event's value holds, by the sim's layout
/// (`pharmakos_sim::events::EventKind::FiredOnCard`): the card in the low
/// byte, the target's kind in the next and the target's seat in the third,
/// and the card's reading in the fourth (S4's slice 2), and from M3 the
/// machine that fired ([`pharmakos_sim::events::machine_at`]), and from M7
/// which of a unit, a structure and a Stake the target is
/// ([`pharmakos_sim::events::ContactKind::at`]). The numbers each as the
/// number it is; a reader that wants a `u8` asks for one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CardFire {
    /// The card that fired: its place in the rote, from 1.
    pub card: i64,
    /// What was fired on: a unit on a line written before M7, and `None` for
    /// a kind this build does not name.
    pub target: Option<pharmakos_sim::events::ContactKind>,
    /// The seat of what was fired on.
    pub target_seat: i64,
    /// The card's reading, `pharmakos_sim::rote::Reading::id`
    /// ([`reading_words`]).
    pub reading: i64,
    /// The machine that fired: a Sentry on a line written before M3, and
    /// `None` for one this build does not name.
    pub machine: Option<pharmakos_sim::rote::Machine>,
}

impl CardFire {
    /// The fields of `value`.
    #[must_use]
    pub fn of(value: i64) -> CardFire {
        CardFire {
            card: value & 0xFF,
            target: pharmakos_sim::events::ContactKind::at(
                value,
                pharmakos_sim::events::FIRED_ON_CARD_KIND_SHIFT,
                pharmakos_sim::events::FIRED_ON_CARD_CLASS_SHIFT,
            ),
            target_seat: (value >> 16) & 0xFF,
            reading: (value >> 24) & 0xFF,
            machine: pharmakos_sim::events::machine_at(
                value,
                pharmakos_sim::events::FIRED_ON_CARD_MACHINE_SHIFT,
            ),
        }
    }
}

/// The way a Sentry faces, from its quarter turns clockwise from north; a
/// value past three is said as the number it is.
fn facing_name(value: i64) -> String {
    match value {
        0 => String::from("north"),
        1 => String::from("east"),
        2 => String::from("south"),
        3 => String::from("west"),
        other => format!("a way this build does not name (code {other})"),
    }
}

/// A study line's name (M5), by the sim's id: an id it does not name is said
/// as the code it is, in the words every other unknown value of the feed
/// takes ("this build does not name (code N)").
pub(crate) fn line_name(id: i64) -> String {
    match u8::try_from(id)
        .ok()
        .and_then(pharmakos_sim::study::Line::from_id)
    {
        Some(pharmakos_sim::study::Line::Judgement) => {
            format!("the {} line", pharmakos_plan_core::strings::LINE_JUDGEMENT)
        }
        Some(pharmakos_sim::study::Line::Kin) => {
            format!("the {} line", pharmakos_plan_core::strings::LINE_KIN)
        }
        None => format!("a line this build does not name (code {id})"),
    }
}

/// A licence's name, from its `gp.v1.Licence` wire value, read through the
/// typed enum: a value it does not name (the unspecified zero, or a licence
/// of a later build) is said as the code it is, in the words every other
/// unknown value of the feed takes ("this build does not name (code N)").
fn licence_name(value: i64) -> String {
    let named = i32::try_from(value)
        .ok()
        .and_then(|value| pharmakos_proto::gp::v1::Licence::try_from(value).ok());
    match named.and_then(licence_title) {
        Some(title) => String::from(title),
        None => format!("a licence this build does not name (code {value})"),
    }
}

/// A licence's name in the player's words: the title of the structure the
/// licence lets a seat queue, as plan-core's blueprint list spells it (the
/// vocabulary's and the view's one spelling, so the recap, the feed and the
/// view cannot name one structure two ways; the review of #212), or for a
/// licence research grants, plan-core's word for it (M5). `None` for the
/// enum's unspecified zero.
#[must_use]
pub fn licence_title(licence: pharmakos_proto::gp::v1::Licence) -> Option<&'static str> {
    pharmakos_plan_core::vocabulary::blueprints_by_slot()
        .into_iter()
        .find(|blueprint| blueprint.licence == Some(licence))
        .map(|blueprint| blueprint.title)
        .or_else(|| pharmakos_plan_core::vocabulary::studied_licence_title(licence))
}

// ---------------------------------------------------------------------------
// The view's names (`gp.api.v1.ViewEntity.title`; S3's `probw`). The
// gateway's final words, read by the owner at S3's demo with every other
// string. A structure's and a wall's name is plan-core's blueprint title, the
// one the vocabulary shows a player, so it is spelt there once and not here.
// ---------------------------------------------------------------------------

/// A beacon, whoever owns it: its mandate is never shown for another seat's,
/// and a seat reads its own beacons' mandates from `list_beacons`.
pub const VIEW_BEACON: &str = "Beacon";
/// A mortar shell in flight.
pub const VIEW_SHELL: &str = "Mortar shell";
/// What a dead unit or structure leaves.
pub const VIEW_WRECK: &str = "Wreck";

/// What a seat played by a built-in operator is called in a caption (the
/// watch pass's W4, decisions-log item 286). A seat with no title is "Seat N".
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SeatTitle {
    /// The built-in operator's Easy, playing its own doctrine.
    Easy,
    /// A seat playing the shipped doctrine the config line chose for it (S4's
    /// `seat1`, decisions-log item 294): called by that doctrine's title, as
    /// the lobby's chooser showed it.
    Doctrine(DoctrineTitle),
}

impl SeatTitle {
    /// The title of a seat that plays `doctrine`.
    #[must_use]
    pub fn of_doctrine(doctrine: &pharmakos_proto::doctrine::Checked) -> SeatTitle {
        SeatTitle::Doctrine(DoctrineTitle(pharmakos_proto::json::grammar::escaped(
            doctrine.title(),
        )))
    }

    /// The title's words.
    #[must_use]
    pub fn words(&self) -> &str {
        match self {
            SeatTitle::Easy => "Easy",
            SeatTitle::Doctrine(title) => title.0.as_str(),
        }
    }
}

/// A checked doctrine's title, made only from a
/// [`pharmakos_proto::doctrine::Checked`] and kept as
/// [`pharmakos_proto::json::grammar::escaped`] writes it, so a caption that
/// says it says it quoted (AGENTS.md section 7). The check already holds a
/// title to one line of at most [`pharmakos_proto::doctrine::MAX_TITLE_CHARS`]
/// characters with no character of [`pharmakos_proto::json::grammar::HIDDEN`],
/// so a shipped doctrine's title reads as written; the escaping keeps that
/// true by itself once a player's own doctrine can sit at a built-in seat
/// (decisions-log item 294). Two titles are the same seat's name when their
/// [`SeatTitle::words`] are equal, which is how the surface compares them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DoctrineTitle(pharmakos_proto::json::grammar::Quoted);

/// A firer a caption names that is a beacon.
pub const CAPTION_BEACON: &str = "beacon";

/// A firer a caption names that is a commander.
pub const CAPTION_COMMANDER: &str = "commander";

/// A caption's words for the seat `viewer` that reads it (the watch pass's W4,
/// decisions-log item 286): "Your raider is down." to the raider's owner,
/// "Easy's raider is down." to a seat that watched it fall, a unit's kind an
/// ordinary word ([`unit_noun`]; decisions-log item 300 (3)), "Raider's
/// raider is down." where a seat plays the doctrine Raider. `title` names
/// another seat (its [`SeatTitle`]'s words, "Easy" or a chosen doctrine's
/// title such as "Bastion", or "Seat 2" for one with no title).
#[must_use]
pub fn caption(
    caption: crate::caption::Caption,
    viewer: SeatId,
    title: &dyn Fn(SeatId) -> String,
) -> String {
    use crate::caption::{Caption, Thing};
    let whose = |owner: SeatId| {
        if owner == viewer {
            String::from("Your")
        } else {
            format!("{}'s", title(owner))
        }
    };
    let whose_lower = |owner: SeatId| {
        if owner == viewer {
            String::from("your own")
        } else {
            format!("{}'s", title(owner))
        }
    };
    match caption {
        Caption::Lost { owner, what, .. } => match what {
            Thing::Unit(name) => format!("{} {name} is down.", whose(owner)),
            Thing::Structure(name) => format!("{} {name} is destroyed.", whose(owner)),
            Thing::Beacon => format!("{} beacon is destroyed.", whose(owner)),
            Thing::Commander => format!("{} commander has fallen.", whose(owner)),
        },
        Caption::Finished { owner, what } => format!("{} {what} is up.", whose(owner)),
        Caption::Out { seat } if seat == viewer => String::from("You are out of the match."),
        Caption::Out { seat } => format!("{} is out of the match.", title(seat)),
        Caption::Ended {
            winner: Some(winner),
        } if winner == viewer => String::from("The match is over. You won."),
        Caption::Ended {
            winner: Some(winner),
        } => format!("The match is over. {} won.", title(winner)),
        Caption::Ended { winner: None } => String::from("The match is over."),
        Caption::Downed {
            firer,
            victim_seat,
            victim,
        } => {
            let by = match firer {
                Some(name) => format!("Your {name}"),
                None => String::from("Your fire"),
            };
            let whose = whose_lower(victim_seat);
            match victim {
                Thing::Unit(name) => format!("{by} downed {whose} {name}."),
                Thing::Structure(name) => format!("{by} destroyed {whose} {name}."),
                Thing::Beacon => format!("{by} destroyed {whose} beacon."),
                Thing::Commander => format!("{by} killed {whose} commander."),
            }
        }
        Caption::Launched { owner, many: true } => {
            format!("{} raiders are on their way.", whose(owner))
        }
        Caption::Launched { owner, many: false } => {
            format!("{} raider is on its way.", whose(owner))
        }
        Caption::Breach { owner } => format!("{} charge cut a breach.", whose(owner)),
        Caption::Homecoming { stake } => format!(
            "News came home to {}.",
            pharmakos_sim::tables::own_beacon_name(stake)
        ),
    }
}

/// A seat's name in a caption when it has no title: "Seat 2".
#[must_use]
pub fn untitled_seat(seat: SeatId) -> String {
    format!("Seat {}", seat.raw())
}

/// A titled seat's name in a caption: its title ("Easy"), with its number
/// when `shared`, another seat holding the same title ("Easy (Seat 2)").
#[must_use]
pub fn titled_seat(title: &SeatTitle, seat: SeatId, shared: bool) -> String {
    if shared {
        format!("{} ({})", title.words(), untitled_seat(seat))
    } else {
        String::from(title.words())
    }
}

/// Whether the firer's seat saw the place a killing shot's victim fell
/// (decisions-log item 258): what its line may name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShotSight {
    /// It saw the place, or the victim was its own.
    Seen,
    /// It did not: the line names no victim of another seat's.
    Unseen,
}

/// A `killing_shot` line (decisions-log item 258): "Fire from seat 0's
/// Sentry destroyed its own seat's mining drone." A commander is killed, and
/// anything else destroyed. A victim of another seat's in a place the firer's
/// seat did not see is not named, as its world line is fogged; a firer whose
/// row had gone is not named either. [`event_text`] says the line unseen,
/// the safe reading; the feed says it as its seat saw it.
#[must_use]
pub fn killing_shot_line(event: &Event, sight: ShotSight) -> String {
    // The sim tells a killing shot to its firer's seat, so a line with no
    // seat is one this build cannot read.
    let Some(seat) = event.seat.map(|id| format!("seat {}", id.raw())) else {
        return String::from("Fire from no seat destroyed something this build cannot read.");
    };
    let unreadable = || format!("Fire from {seat} destroyed something this build cannot read.");
    let Some(shot) = pharmakos_sim::events::KillingShot::of_value(event.value) else {
        return unreadable();
    };
    let firer = match asset_title(event.subject, shot.firer_kind) {
        Title::Named(title) => format!("{seat}'s {title}"),
        Title::NoKind => seat.clone(),
        Title::Unreadable => return unreadable(),
    };
    let Title::Named(victim) = asset_title(Some(shot.victim), shot.victim_kind) else {
        return unreadable();
    };
    let own = event.seat == Some(shot.victim_seat);
    if !own && sight == ShotSight::Unseen {
        return format!(
            "Fire from {firer} destroyed something of another seat's, out of its sight."
        );
    }
    let whose = if own {
        "its own seat's"
    } else {
        "another seat's"
    };
    let commander = shot.victim.tag() == pharmakos_sim::knowledge::AssetId::TAG_UNIT
        && shot.victim_kind.map(core::num::NonZeroU8::get)
            == Some(pharmakos_sim::tables::UnitKind::Commander.id());
    let verb = if commander { "killed" } else { "destroyed" };
    format!("Fire from {firer} {verb} {whose} {victim}.")
}

/// What an asset is called in a killing shot's line, and so whether its
/// caption can name it ([`crate::caption`]).
pub(crate) enum Title {
    /// Its name in the player's words.
    Named(&'static str),
    /// A unit or a structure the line gives no kind: a firer whose row had
    /// gone.
    NoKind,
    /// A kind this build does not name, or a table no shot names.
    Unreadable,
}

/// An asset's name in the player's words, by its id's table and its kind: a
/// unit's ([`unit_noun`], a word inside a sentence), a structure's (its
/// blueprint's), a beacon's.
pub(crate) fn asset_title(
    asset: Option<pharmakos_sim::knowledge::AssetId>,
    kind: Option<core::num::NonZeroU8>,
) -> Title {
    use pharmakos_sim::knowledge::AssetId;
    use pharmakos_sim::tables::{StructureKind, UnitKind};
    let Some(asset) = asset else {
        return Title::Unreadable;
    };
    let Some(kind) = kind else {
        return match asset.tag() {
            AssetId::TAG_BEACON => Title::Named("beacon"),
            AssetId::TAG_UNIT | AssetId::TAG_STRUCTURE => Title::NoKind,
            _ => Title::Unreadable,
        };
    };
    let named = match asset.tag() {
        AssetId::TAG_UNIT => UnitKind::from_id(kind.get()).map(unit_noun),
        AssetId::TAG_STRUCTURE => {
            StructureKind::from_id(kind.get()).map(pharmakos_plan_core::vocabulary::blueprint_title)
        }
        _ => None,
    };
    match named {
        Some(title) => Title::Named(title),
        None => Title::Unreadable,
    }
}

/// A unit kind's name in the player's words, for the view. Exhaustive over
/// the sim's kinds, so a new kind is a compile error here.
#[must_use]
pub const fn unit_title(kind: pharmakos_sim::tables::UnitKind) -> &'static str {
    use pharmakos_sim::tables::UnitKind;
    match kind {
        UnitKind::Commander => "Commander",
        UnitKind::BuildDrone => "Build drone",
        UnitKind::MiningDrone => "Mining drone",
        UnitKind::RepairDrone => "Repair drone",
        UnitKind::Raider => "Raider",
        UnitKind::Scout => "Scout",
    }
}

/// A unit kind's name inside a sentence, an ordinary word: "Raider's raider
/// is down." (the owner's answer, decisions-log item 300 (3)). A seat's name
/// keeps its capital; a unit's kind does not, in a caption or in a feed line.
/// [`unit_title`] stays the label the view draws beside a unit.
/// `a_units_word_in_a_sentence_is_its_title_in_lower_case` holds the two
/// together. Exhaustive over the sim's kinds, so a new kind is a compile
/// error here.
#[must_use]
pub const fn unit_noun(kind: pharmakos_sim::tables::UnitKind) -> &'static str {
    use pharmakos_sim::tables::UnitKind;
    match kind {
        UnitKind::Commander => "commander",
        UnitKind::BuildDrone => "build drone",
        UnitKind::MiningDrone => "mining drone",
        UnitKind::RepairDrone => "repair drone",
        UnitKind::Raider => "raider",
        UnitKind::Scout => "scout",
    }
}

/// A structure going up, in the view: "Mortar, going up". Told only where
/// `ViewEntity.building` is (the owner's "Own seat only", decisions-log item
/// 168 (11)).
#[must_use]
pub fn going_up(title: &str) -> String {
    format!("{title}, going up")
}

/// A ruin, in the view: "Mortar, ruined". A ruin is nobody's, so its name
/// says what it was and nothing of whose.
#[must_use]
pub fn ruined(title: &str) -> String {
    format!("{title}, ruined")
}

/// The recap's licence line for the calling seat's own awards at this
/// settlement (spec section 8: "announced in the recap"): "Licence awarded:
/// Resonance Spire." `None` when `titles` is empty: the recap says nothing
/// when no licence was awarded.
#[must_use]
pub fn licences_awarded(titles: &[&str]) -> Option<String> {
    match titles.split_last() {
        None => None,
        Some((last, [])) => Some(format!("Licence awarded: {last}.")),
        Some((last, rest)) => Some(format!("Licences awarded: {} and {last}.", rest.join(", "))),
    }
}

/// The final recap's sentence naming every licence award that stands at the
/// match's end, each with its seat and the round it was awarded in, as the
/// recap's other sentences name a seat ("seat 0"): "The licences that stand at
/// the match's end: seat 0's Resonance Spire, from round 2; seat 1's Resonance
/// Spire, from round 3." (S3's `probw`, item 6; the gateway's final words,
/// read by the owner at S3's demo with every other string). `awards` is
/// `(seat, title, round)` in the order the recap lists them. `None` when no
/// award stands: the recap says nothing then.
#[must_use]
pub fn licences_standing(awards: &[(u8, &str, u32)]) -> Option<String> {
    let named: Vec<String> = awards
        .iter()
        .map(|(seat, title, round)| format!("seat {seat}'s {title}, from round {round}"))
        .collect();
    match named.as_slice() {
        [] => None,
        [one] => Some(format!(
            "The licence that stands at the match's end: {one}."
        )),
        many => Some(format!(
            "The licences that stand at the match's end: {}.",
            many.join("; ")
        )),
    }
}

/// `attack_ended`'s reason, in words: the sim's `attack::Ended` id. An id
/// this build does not name is written as the number it is.
fn attack_ended_reason(value: i64) -> String {
    match value {
        1 => String::from("its target is gone"),
        2 => String::from("it retreated"),
        3 => String::from("its force was lost"),
        4 => String::from("its way is sealed"),
        5 => String::from("it reached its target"),
        6 => String::from("its rules of engagement stood it down"),
        7 => String::from("it found its way closed and is going home"),
        other => format!("reason {other}"),
    }
}

/// `step_failed`'s line: **why** the step stopped, in words, with the failure's
/// name as the feed and a scenario file spell it.
///
/// Targeting's "the recap names why a step found nothing"
/// (`docs/design/targeting.md`, "Surfaces"; S1's plan, task `tgtw`): a
/// `no_target` and an `illegal_site` used to read as "failure code 2" and
/// "failure code 6". The step's index is not on the event (its `value` is the
/// failure), so the line names the reason and not the step. The value is read
/// through the sim's one decode of its layout
/// ([`pharmakos_sim::interpreter::StepFailed::decode`]), which since S1's
/// `fog` also carries how many candidates a description matched; this line
/// does not say the count (decisions-log item 133 (3) (h)): the recap's
/// [`recap_step_failed`] does, and the Lull's counted sentence
/// ([`this_round`]) says it before the Push. A value that does not decode --
/// a failure id this build does not define, or bits its layout keeps zero --
/// is said as its code rather than guessed at.
fn step_failed(value: i64) -> String {
    use pharmakos_sim::interpreter::StepFailed;
    match StepFailed::decode(value) {
        Ok(failed) => format!(
            "A step failed ({}): {}. Its on_fail decided what came next.",
            failed.reason.name(),
            failure_reason(failed.reason)
        ),
        Err(refused) => format!(
            "A step failed with a failure this build does not name (code {}). Its \
             on_fail decided what came next.",
            refused.value()
        ),
    }
}

/// The recap's line for one of the seat's own step failures in the segment
/// that ended (`docs/design/targeting.md`, "Surfaces": "The recap names why a
/// step found nothing"), `times` being how often the segment failed a step
/// with this very value.
///
/// A `no_target` whose description matched something says how much it
/// matched and that the seat knew of no way to any of it (targeting.md, "No
/// known way"; a vent or a way the seat was not told of is no part of what it
/// is told) -- from the count `fog` put on the event and
/// the sim's one decode of it
/// ([`pharmakos_sim::interpreter::StepFailed::decode`]). Every other failure,
/// and a `no_target` that matched nothing or read no feature, keeps the feed's
/// words ([`step_failed`], whose sentence this does not change). A value that
/// does not decode is said as its code, as the feed says it.
#[must_use]
pub fn recap_step_failed(value: i64, times: core::num::NonZeroUsize) -> String {
    use pharmakos_sim::interpreter::{StepFailed, StepFailure};
    let lead = match times.get() {
        1 => String::from("A step"),
        2 => String::from("Twice, a step"),
        many => format!("{many} times, a step"),
    };
    match StepFailed::decode(value) {
        Ok(StepFailed {
            reason: StepFailure::NoTarget,
            matched: Some(matched),
        }) if matched > 0 => {
            format!("{lead} found nothing: {matched} matched, and your seat knew of no way to any.")
        }
        Ok(failed) => format!(
            "{lead} failed ({}): {}.",
            failed.reason.name(),
            failure_reason(failed.reason)
        ),
        Err(refused) => format!(
            "{lead} failed with a failure this build does not name (code {}).",
            refused.value()
        ),
    }
}

/// A step failure, in words.
const fn failure_reason(failure: pharmakos_sim::interpreter::StepFailure) -> &'static str {
    use pharmakos_sim::interpreter::StepFailure;
    match failure {
        StepFailure::Timeout => "it ran past its timeout",
        StepFailure::NoTarget => {
            "it found nothing: nothing matched what it named, or your seat knew of no way to what \
             did"
        }
        StepFailure::NotEntered => {
            "the Ledger has not entered that Stake yet, and a Stake may be vouched only once it \
             is entered, at the next settlement"
        }
        StepFailure::NotVouchedByHand => {
            "that Stake holds no hand vouch, and only a Stake vouched by hand may be put on the \
             roll"
        }
        StepFailure::NoPath => "your seat knew of no way to the commander's target",
        StepFailure::OutOfRange => "the commander left reach of its target mid-visit",
        StepFailure::BeaconGone => "the beacon it was visiting is gone",
        StepFailure::IllegalSite => {
            "it found no legal site: what it matched had no site the seat may place on within \
             reach"
        }
        StepFailure::NoBeaconRoom => "the seat has no room for another beacon",
        StepFailure::NoMast => "no lit Radio Mast of yours hears the Stake",
        StepFailure::NotCommissioned => "only a Stake on the roll joins the air",
        StepFailure::CommanderDead => "the commander died",
        StepFailure::FeatureLost => "the vent or seam it was bound to is gone",
        StepFailure::Unaffordable => "the treasury could not cover it",
        StepFailure::TargetsUnwritten => {
            "the seat's lists had no room for the whole list, so nothing was written"
        }
        StepFailure::WallOffTheGround => {
            "a wall's box does not reach the ground, so nothing was written"
        }
        StepFailure::WallTooLow => {
            "a wall's box stands too low over the ground somewhere, so nothing was written"
        }
        StepFailure::WallOutsideSphere => {
            "a wall's box leaves the beacon's sphere, so nothing was written"
        }
        StepFailure::SpirePresent => {
            "a Resonance Spire already stands or is going up at that beacon: one Resonance Spire \
             per beacon"
        }
        StepFailure::NotLicensed => "the seat does not hold the licence that structure needs",
        StepFailure::NoStructureRoom => "the seat has no room for another structure",
        StepFailure::NoSuchMachine => {
            "no machine of that beacon's that the row could work on stands where it said, so \
             nothing was done"
        }
        StepFailure::RoteUnwritten => "the rote could not be stored, so nothing was installed",
        StepFailure::NoStructureThere => {
            "no structure of that beacon's stands on the column the row named, so nothing was \
             recycled"
        }
        StepFailure::TamperBroken => {
            "the work at an enemy's machines was broken, so nothing was done and the time is lost"
        }
    }
}

/// What one route step's `covering` reads this round, for [`this_round`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RoundRead<'a> {
    /// It places a new beacon on the column `(x, y)`, for `$ dollars`.
    Places {
        /// The route step, from 0.
        step: usize,
        /// The site's column.
        x: i32,
        /// The site's column.
        y: i32,
        /// The beacon's deploy cost, whole `$`.
        dollars: u32,
    },
    /// Nothing of `kind` matches its description, or its name names nothing.
    NothingMatches {
        /// The route step, from 0.
        step: usize,
        /// `vent` or `seam`.
        kind: &'a str,
    },
    /// `matched` features matched and the seat knows of a way to none.
    NoneReachable {
        /// The route step, from 0.
        step: usize,
        /// How many matched.
        matched: u32,
    },
    /// Features of `kind` matched and none has a legal site within reach.
    NoneCoverable {
        /// The route step, from 0.
        step: usize,
        /// `vent` or `seam`.
        kind: &'a str,
    },
    /// A `toward` finds no `kind` to step toward (S3's `pred`).
    NothingToward {
        /// The route step, from 0.
        step: usize,
        /// `vent` or `seam`.
        kind: &'a str,
    },
    /// A `toward`'s `matched` features matched and the seat knows of a way to
    /// none.
    NoneReachableToward {
        /// The route step, from 0.
        step: usize,
        /// How many matched.
        matched: u32,
    },
    /// A `toward` found its `kind` and no legal site that reaches it, having
    /// weighed `weighed` sites (S1's plan, decision 3).
    NoStone {
        /// The route step, from 0.
        step: usize,
        /// `vent` or `seam`.
        kind: &'a str,
        /// How many legal sites the search weighed.
        weighed: u32,
    },
    /// It fails for another reason, named as the feed names it.
    Fails {
        /// The route step, from 0.
        step: usize,
        /// The step failure's name.
        failure: &'a str,
    },
}

/// The Lull's "this round" sentence: what the seat's playbook will do this
/// round wherever it reads the map (`docs/design/targeting.md`, "Surfaces":
/// "On re-seal the Lull says what this round will do"). `None` when the
/// playbook reads the map nowhere on its route, which is nothing to say.
///
/// Steps are numbered from 1, as `render_plan` numbers them. Every number is
/// the caller's and every word is here: "This round: step 2 places a new
/// beacon near (150, 20), $ 60." or "This round: step 2 finds no vent you can
/// cover."
#[must_use]
pub fn this_round(reads: &[RoundRead<'_>]) -> Option<String> {
    let parts: Vec<String> = reads
        .iter()
        .map(|read| match *read {
            RoundRead::Places {
                step,
                x,
                y,
                dollars,
            } => format!(
                "step {} places a new beacon near ({x}, {y}), $ {dollars}",
                step.saturating_add(1)
            ),
            RoundRead::NothingMatches { step, kind } => {
                format!("step {} finds no {kind} to cover", step.saturating_add(1))
            }
            RoundRead::NoneReachable { step, matched } => format!(
                "step {} finds nothing to cover: {matched} matched, and your seat knows of no way \
                 to any",
                step.saturating_add(1)
            ),
            RoundRead::NoneCoverable { step, kind } => {
                format!(
                    "step {} finds no {kind} you can cover",
                    step.saturating_add(1)
                )
            }
            RoundRead::NothingToward { step, kind } => {
                format!(
                    "step {} finds no {kind} to step toward",
                    step.saturating_add(1)
                )
            }
            RoundRead::NoneReachableToward { step, matched } => format!(
                "step {} finds nothing to step toward: {matched} matched, and your seat knows of no \
                 way to any",
                step.saturating_add(1)
            ),
            RoundRead::NoStone {
                step,
                kind,
                weighed,
            } => format!(
                "step {} finds no stepping stone toward the {kind}: {weighed} sites weighed, and \
                 your seat knows of no way to it from any",
                step.saturating_add(1)
            ),
            RoundRead::Fails { step, failure } => {
                format!(
                    "step {} fails `{failure}` before it reads the map",
                    step.saturating_add(1)
                )
            }
        })
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some(format!("This round: {}.", parts.join("; ")))
}

/// The one line a seat's Survey refreshes of one tick are said in, when there
/// is more than one: how many, and the oldest memory one replaced (item 155
/// (3) 6: one line a sighting flooded the feed); `by_scouts` where a Survey scout
/// brought each of them ([`pharmakos_sim::events::Event::knower`]).
#[must_use]
pub fn sightings_refreshed(seat: SeatId, count: usize, oldest_ms: i64, by_scouts: bool) -> String {
    let seat = seat.raw();
    if by_scouts {
        format!(
            "Survey scouts of seat {seat} refreshed {count} sightings, the oldest {oldest_ms} ms \
             old."
        )
    } else {
        format!(
            "Fresher word of {count} sightings reached seat {seat}, the oldest {oldest_ms} ms old."
        )
    }
}

/// When a seat was told a report and when what it tells was seen, both on the
/// segment's clock, where the two differ (`docs/design/sensing.md`, section
/// 7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReportTimes {
    /// When the seat was told.
    pub told: Ms,
    /// When it was seen: before `told`, and below zero for a look taken before
    /// the Push began, by a scout out across rounds or a cut-off group.
    pub seen: Ms,
    /// Whether the report is of several looks, `seen` then being the first's.
    pub several: bool,
}

/// When a report was seen, in words, where they read apart from when it was
/// told: "seen at 3:40". Both are said in whole seconds, so two times of one
/// second read the same, and `None` says there is no second time to give; the
/// wire keeps both to the tick (`Event.seen_ms`). A look from before the Push
/// is always apart from a telling in it.
fn seen_apart(times: ReportTimes) -> Option<String> {
    apart(
        times,
        if times.several {
            "the first seen"
        } else {
            "seen"
        },
    )
}

/// [`seen_apart`], with `word` for what was done then.
fn apart(times: ReportTimes, word: &str) -> Option<String> {
    let ReportTimes { told, seen, .. } = times;
    if seen < Ms::ZERO {
        let before = seen.raw().unsigned_abs();
        return Some(if before < 1000 {
            format!("{word} just before the Push began")
        } else {
            format!("{word} {} before the Push began", whole_seconds_ago(before))
        });
    }
    let at = clock(seen);
    (at != clock(told)).then(|| format!("{word} at {at}"))
}

/// Both times of a report, the one entry the feed and the recap say them by:
/// "Reported at 5:10, seen at 3:40", or the telling alone where the two read
/// the same, "Reported at 5:10" ([`seen_apart`]).
#[must_use]
pub fn reported_times(times: ReportTimes) -> String {
    let told = clock(times.told);
    match seen_apart(times) {
        Some(seen) => format!("Reported at {told}, {seen}"),
        None => format!("Reported at {told}"),
    }
}

/// A feed line whose seat was told it later than it was seen: `line`, a whole
/// sentence, and then both times ([`reported_times`]). Where the two read the
/// same the line is left as it is, since the feed dates every line.
#[must_use]
pub fn with_times(line: &str, times: ReportTimes) -> String {
    if seen_apart(times).is_none() {
        return line.to_owned();
    }
    format!("{line} {}.", reported_times(times))
}

/// [`with_times`] for gunfire, which was heard and not seen.
#[must_use]
pub fn with_times_heard(line: &str, times: ReportTimes) -> String {
    match apart(times, "heard") {
        Some(heard) => format!("{line} Reported at {}, {heard}.", clock(times.told)),
        None => line.to_owned(),
    }
}

/// One of the map's squares by name, two digits from 0 to F: its column from west
/// to east, then its row from north to south, so `C6` (`gateway.proto`'s
/// `HeardPatch.patch`). The one place a square is named.
#[must_use]
pub fn square_name(square: Square) -> String {
    let (along, up) = column_and_row(square);
    format!("{}{}", column_name(along), row_name(up))
}

/// A square's column from the west and its row from the south, each below 16.
const fn column_and_row(square: Square) -> (u8, u8) {
    (square.raw() & 15, square.raw() >> 4)
}

fn column_name(along: u8) -> String {
    format!("{along:X}")
}

/// Rows are named from the north, and y runs north.
fn row_name(up: u8) -> String {
    format!("{:X}", 15_u8.saturating_sub(up))
}

/// The square `name` names, as [`square_name`] writes it.
fn square_named(name: &str) -> Option<Square> {
    Square::all().find(|square| square_name(*square) == name)
}

/// A voice on the air, about the square `value` names.
fn voice_line(value: i64) -> String {
    match u8::try_from(value) {
        Ok(square) => format!(
            "A voice was heard on the air about square {}.",
            square_name(Square::from_raw(square))
        ),
        Err(_) => String::from("A voice was heard on the air."),
    }
}

/// The Stake or unit of `seat` an event is about.
fn one_of_ours(event: &Event, seat: &str) -> String {
    use pharmakos_sim::knowledge::AssetId;
    let what = match event.subject.map(AssetId::tag) {
        Some(AssetId::TAG_BEACON) => "a Stake",
        Some(AssetId::TAG_UNIT) => "a unit",
        _ => "something",
    };
    format!("{what} of {seat}")
}

/// One thing home was told by radio, by its [`pharmakos_sim::say::What`].
fn report_taken_line(event: &Event, seat: &str) -> String {
    use pharmakos_sim::events::NewsLine;
    use pharmakos_sim::say::What;
    let what = NewsLine::of_value(event.value)
        .and_then(|line| u8::try_from(line.detail).ok())
        .and_then(What::from_id);
    let told = match what {
        Some(What::EnemyNear) => String::from("an enemy is near"),
        Some(What::UnderAttack) => format!("{} was hit", one_of_ours(event, seat)),
        Some(What::CableCut) => format!("a cable of {seat} is cut"),
        Some(What::TargetGone) => String::from("an enemy Stake it was sent to is gone"),
        Some(What::CommanderHunted) => format!("the commander of {seat} is hunted"),
        None => String::from("something this build does not name"),
    };
    format!("A set of {seat} reported by radio, unconfirmed: {told}.")
}

const GUNFIRE_ABOUT: &str = "Gunfire heard about square ";

/// `gunfire_heard`'s line, whose value is the square it names. One that is none
/// names none; the gateway refuses such an event before it is told.
fn gunfire_line(value: i64) -> String {
    match u8::try_from(value) {
        Ok(square) => format!("{GUNFIRE_ABOUT}{}.", square_name(Square::from_raw(square))),
        Err(_) => String::from("Gunfire heard."),
    }
}

/// The square a line [`gunfire_line`] wrote names, or `None` for a line that names
/// none, as one an earlier build wrote.
#[must_use]
pub fn gunfire_square(line: &str) -> Option<Square> {
    let (name, _) = line.strip_prefix(GUNFIRE_ABOUT)?.split_once('.')?;
    square_named(name)
}

/// The recap's line for the first gunfire its seat was told of, with when it was
/// heard where it was told late. It never says how much there was.
#[must_use]
pub fn recap_heard(square: Option<Square>, told: Ms, heard: Option<Ms>) -> String {
    let place = match square {
        Some(square) => format!(" about square {}", square_name(square)),
        None => String::new(),
    };
    let late = heard.and_then(|seen| {
        let times = ReportTimes {
            told,
            seen,
            several: false,
        };
        apart(times, "heard")
    });
    let told = clock(told);
    match late {
        Some(heard) => {
            let comma = if place.is_empty() { "" } else { "," };
            format!(
                "Your machines heard gunfire, first{place}{comma} reported at {told} and {heard}."
            )
        }
        None => format!("Your machines heard gunfire, first{place} at {told}."),
    }
}

/// The recap's line where the feed named no square in the round and its seat holds
/// gunfire of it about `square`, as one that began in the round before gives. It claims
/// no time.
#[must_use]
pub fn recap_held(square: Square) -> String {
    format!(
        "Your machines heard gunfire about square {}.",
        square_name(square)
    )
}

/// The recap's line where all the gunfire its seat holds of the round is from patches
/// too broad for the feed to name a square.
pub const RECAP_HEARD_BROADLY: &str =
    "Your machines heard gunfire, but too roughly to name a square.";

/// The recap's line where the match was resumed as the next Push began, from a save
/// that holds no feed of the round.
pub const RECAP_HEARD_UNKEPT: &str =
    "This match was resumed since, and what your machines heard in this round was not kept.";

/// Where a patch is, for the briefing. One of at most `tight` squares is told by its
/// middle, as the feed tells it; a broader one by the columns and rows it spans.
#[must_use]
pub fn heard_place(patch: Patch, tight: u32) -> String {
    match patch.middle() {
        Some(middle) if patch.count() <= tight => format!("about square {}", square_name(middle)),
        _ => {
            let places = || patch.squares().map(column_and_row);
            let across = span("column", places().map(|(along, _)| along), column_name);
            // North to south: the greatest y first.
            let down = span(
                "row",
                places().map(|(_, up)| 15_u8.saturating_sub(up)),
                column_name,
            );
            format!("somewhere in {across}, {down}")
        }
    }
}

/// [`heard_place`]'s `place`, how well it was heard and how long ago.
#[must_use]
pub fn heard_patch(place: &str, strength: Strength, step: AgeStep) -> String {
    let how = match strength {
        Strength::Faint => "faintly",
        Strength::Clear => "clearly",
        Strength::Plain => "plainly",
    };
    let when = match step {
        AgeStep::Unspecified | AgeStep::Fresh => "less than a minute ago",
        AgeStep::AMinute => "a minute ago or more",
        AgeStep::ThreeMinutes => "three minutes ago or more",
        AgeStep::Older => "longer ago",
    };
    format!("{place}, heard {how}, {when}")
}

/// "column C", or "columns 0 to 5".
fn span(noun: &str, places: impl Iterator<Item = u8>, name: fn(u8) -> String) -> String {
    let ends = places.fold(None, |ends: Option<(u8, u8)>, at| {
        Some(match ends {
            Some((first, last)) => (first.min(at), last.max(at)),
            None => (at, at),
        })
    });
    match ends {
        Some((first, last)) if first != last => {
            format!("{noun}s {} to {}", name(first), name(last))
        }
        Some((only, _)) => format!("{noun} {}", name(only)),
        None => format!("no {noun}"),
    }
}

/// The briefing's sentence for the patches a seat heard gunfire from and still
/// holds, each [`heard_patch`]'s words, and `more` not listed; `None` for none.
#[must_use]
pub fn briefing_heard(patches: &[String], more: usize) -> Option<String> {
    if patches.is_empty() {
        return None;
    }
    let rest = match more {
        0 => String::new(),
        1 => String::from("; and 1 more place"),
        many => format!("; and {many} more places"),
    };
    Some(format!(
        "Your machines heard gunfire, and nobody knows whose: {}{rest}.",
        patches.join("; ")
    ))
}

/// The recap's line for an enemy beacon its seat was told of later than it was
/// seen, and where, where the seat was told the place.
#[must_use]
pub fn recap_found_late(times: ReportTimes, at: Option<[i32; 3]>) -> String {
    let place = match at {
        Some([x, y, z]) => format!(" at ({x}, {y}, {z})"),
        None => String::new(),
    };
    format!("{}: an enemy beacon{place}.", reported_times(times))
}

/// The recap's line for the sightings one tick's reports refreshed, `looks` of
/// them, told later than they were seen.
#[must_use]
pub fn recap_refreshed_late(times: ReportTimes, looks: u32) -> String {
    format!(
        "{}: {} refreshed.",
        reported_times(times),
        count(looks, "sighting", "sightings")
    )
}

/// The recap's sentence after its late reports when there are more than it
/// lists, as [`recap_sentry_fire_unlisted`] is for the guns.
#[must_use]
pub fn recap_reports_unlisted(listed: usize, more: core::num::NonZeroUsize) -> String {
    format!("Those are the first {listed} late reports; {more} more are not listed here.")
}

/// The briefing's sentence for the seat's own units that are out, each row its
/// home Stake's name, its kind, how many and how long ago the first of them
/// left, and `more` rows not listed (`docs/design/sensing.md`, sections 3.2 and
/// 7). It never says what they have seen; `None` while none is out.
#[must_use]
pub fn units_out(rows: &[(String, UnitKind, u32, u32)], more: usize) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let listed = rows
        .iter()
        .map(|(stake, kind, out, longest_ms)| {
            let one = unit_noun(*kind);
            let gone = whole_seconds_ago(*longest_ms);
            let units = count(*out, one, &format!("{one}s"));
            if *out == 1 {
                format!("{units} of {stake}, gone {gone}")
            } else {
                format!("{units} of {stake}, the first gone {gone}")
            }
        })
        .collect::<Vec<String>>()
        .join("; ");
    let rest = match more {
        0 => String::new(),
        1 => String::from("; and 1 more group"),
        many => format!("; and {many} more groups"),
    };
    Some(format!("Still out, their news not in yet: {listed}{rest}."))
}

/// A step's or a rule's number as the playbook's own prose gives it: the sim's
/// index, from 0, plus one. An index past `i64` less one is said as the index
/// it is, counted from 0, rather than wrapped or clamped.
fn ordinal(index: i64) -> String {
    match index.checked_add(1) {
        Some(number) => number.to_string(),
        None => format!("at index {index}, counted from 0,"),
    }
}

/// `fallback_engaged`'s line: whose route ended, and the posture in the
/// player's words -- the words the playbook's own prose uses (`render_plan`'s
/// "Hold at", "Stay with", "Patrol"), never the posture's internal name or its
/// wire code (the demo's F5; item 139 (2) E). The seat is named, so two seats'
/// lines at one time are told apart (item 155 (3) 5).
fn fallback_engaged(seat: &str, value: i64) -> String {
    match u8::try_from(value).ok().and_then(posture_words) {
        Some(posture) => {
            format!("The route of {seat} ended and its fallback took over: {posture}.")
        }
        None => format!(
            "The route of {seat} ended and its fallback took over, in a posture this build \
             does not name (code {value})."
        ),
    }
}

/// `rule_ended`'s line: what the route does now the rule's body has run, in
/// the words of the playbook's `resume` options, never the resume's wire code
/// (item 139 (2) E's sweep). The ids are the sim's
/// `pharmakos_sim::interpreter::Resume::id`: 1 continue, 2 skip the step, 3
/// jump forward, 4 end the route.
fn rule_ended(value: i64) -> String {
    let next = match value {
        1 => "the route carries on with the step it was on",
        2 => "the route skips the step it was on",
        3 => "the route jumps forward to the step the rule names",
        4 => "the route ends and the fallback takes over",
        other => {
            return format!(
                "A rule's body ended, and the route goes on in a way this build does not name \
                 (code {other})."
            );
        }
    };
    format!("A rule's body ended: {next}.")
}

/// What the commander does under a `fallback_engaged` value's posture, in the
/// words the playbook's prose uses, or `None` for an id this build does not
/// define. The ids are the sim's `pharmakos_sim::interpreter::Posture::id`: 1
/// hold, 2 shadow, 3 patrol. The words live here, in the gateway's one string
/// table, and not in the sim.
const fn posture_words(id: u8) -> Option<&'static str> {
    match id {
        1 => Some("the commander holds at the place its playbook names"),
        2 => Some("the commander stays with the beacon its playbook names"),
        3 => Some("the commander patrols the waypoints its playbook names"),
        _ => None,
    }
}

// The three lines a seat's own feed carries when the gateway filed its
// playbook for it because the Lull ended with nothing sealed (spec section 14;
// decision 8 of S1's plan, ruled by item 128, and the demo's F5: a timeout's
// filing used to read like the player's own seal). Each says what ended the
// Lull where the gateway can tell, from what the host reported and never from
// a clock of its own (AGENTS.md section 4.5; decisions-log item 143 (4), and
// S3's `gwu`). `crate::surface::Surface::announce_filings` picks one per seat:
// the seat's own Ready first, then a last countdown of 0, then the neutral
// line.

/// The neutral line: the Lull ended in any way the gateway cannot name, the
/// lobby's `end_lull` with time left, a last countdown above 0, a host that
/// reported only its elapsed time or nothing at all (a scenario host, a
/// Probation match, whose Lulls carry no countdown).
pub const SAFE_PLAYBOOK_FILED: &str =
    "The Lull ended before you sealed, so the safe playbook was filed for you.";

// PLACEHOLDER: the ran-out line's wording, the game's line before decisions-log item 143 — owner, at S6's copy pass
/// The line when the last countdown the host reported for the Lull was 0:
/// the client's countdown ran out, and its rig reports the 0 once before it
/// calls `end_lull` (S3's `ed3b`). The sentence the game used before item 143
/// (4) split the line, when it was said for every end.
pub const SAFE_PLAYBOOK_FILED_RAN_OUT: &str =
    "The Lull ran out, so the safe playbook was filed for you.";

/// The line when this seat said Ready with nothing sealed (decisions-log item
/// 143 (4): the line said "The Lull ran out" even when Ready ended it). It
/// wins over a countdown at 0: the seat's own act is the better explanation.
pub const SAFE_PLAYBOOK_FILED_ON_READY: &str =
    "You said Ready with nothing sealed, so the safe playbook was filed for you.";

// PLACEHOLDER: the memo's wording — owner, at S3's demo
// The Ledger's memos, in its deadpan voice, one or two sentences and one thing
// to try (S3's plan, decision 4's first copy; spec section 19: "Tuning S3,
// polished in S6"). Each is issued at most once a match, to the seat the
// person plays, in a Probation match only (`crate::probation::Memo`).

/// The first power shortfall's memo.
pub const MEMO_POWER_SHORTFALL: &str = "Notice of shortfall. Your draw exceeded your supply and \
     the grid shed load in the order you set. Build a Generator on a vent, or recycle what you \
     cannot feed.";

/// The first beacon lost's memo: spec section 5's local elimination.
pub const MEMO_DARK_STAKE: &str = "Notice of loss. A Stake has gone dark. Its works stand as \
     neutral ruins, which any seat's drones may salvage, and its drones re-home to your nearest \
     beacon.";

/// The commander's death's memo: the defeat rule (decisions-log item 229,
/// point 68). The memo keeps its id, `first_death`, which a save holds.
pub const MEMO_FIRST_DEATH: &str = "Notice of loss. Your Keybearer was lost, and no other \
     holds your seal. Your charter is closed: your Stakes go dark, your drones stand down and \
     your works stand as neutral ruins.";

/// The first licence's memo: what it now allows (S3's `gwr`; decision 4's
/// copy). `vents` is the rules table's `licences.resonance_vents` and
/// `title` the licence's name ([`licence_title`]), so the memo says what
/// this build's rules ask, never a number of its own.
#[must_use]
pub fn memo_first_licence(vents: core::num::NonZeroU32, title: &str) -> String {
    let vents = vents.get();
    let counted = if vents == 1 {
        format!("{} vent", number_word(vents))
    } else {
        format!("{} vents", number_word(vents))
    };
    format!(
        "Notice of licence. You ran Generators on {counted} at settlement. You may now queue a \
         {title} at any of your beacons."
    )
}

/// The first friendly fire's memo (S4's plan, step 2; every gun from M3,
/// decisions-log items 299 and 301): why a gun fired on the seat's own unit
/// or a shell's blast hit the seat's own, what to do about it, and what the
/// rules table's `structures.sentry_fires_on_own_keybearer` says of the
/// Keybearer (decisions-log item 229, point 70), so the memo says this
/// build's rule and never one of its own.
#[must_use]
pub fn memo_friendly_fire(fires_on_own_keybearer: bool) -> String {
    let keybearer = if fires_on_own_keybearer {
        "Your guns fire on your Keybearer too."
    } else {
        "No gun of yours fires on your Keybearer or puts it in a blast."
    };
    format!(
        "Notice of fire. Your gun fired on your own. A gun's sensor reads motion, not whose unit \
         moves, and a shell hits everything in its blast. Give the gun a card that waits for an \
         answer, turn a Sentry away from the ground your units cross, or keep your units clear \
         of where it fires. {keybearer}"
    )
}

/// The recap's line for one of the seat's own guns and one card of its rote
/// (S4's plan, step 2: "the recap names the Sentry, the card and the
/// reading"; every gun from M3): which gun (`machine`,
/// `pharmakos_sim::rote::Machine::id`), where it stands, in whole voxels,
/// the card, its reading and how often the gun opened fire on a unit of the
/// seat's own (`own`) and of another seat's (`other`). What is counted is
/// the gun opening fire, the sim's `fired_on_card`: its first shot at a
/// target since it rested, since it fired on another, or since the Push
/// began, and not each shot.
#[must_use]
pub fn recap_sentry_fire(
    machine: u8,
    at: [i32; 3],
    card: u8,
    reading: u8,
    own: u32,
    other: u32,
) -> String {
    let [x, y, z] = at;
    let reading = reading_words(i64::from(reading));
    let gun = match pharmakos_sim::rote::Machine::from_id(machine) {
        Some(named) => String::from(machine_title(named)),
        None => format!("gun this build does not name (code {machine})"),
    };
    let lead = format!("Your {gun} at ({x}, {y}, {z}) opened fire on card {card} ({reading})");
    let times = |many: u32| match many {
        1 => String::from("once"),
        2 => String::from("twice"),
        many => format!("{many} times"),
    };
    match (own, other) {
        (0, 0) => format!("{lead} at nothing."),
        (1, 0) => format!("{lead} once, on one of your own units."),
        (0, 1) => format!("{lead} once, on another seat's unit."),
        (own, 0) => format!("{lead} {}, each time on one of your own units.", times(own)),
        (0, other) => format!("{lead} {}, each time on another seat's unit.", times(other)),
        (own, other) => format!(
            "{lead}, {} on your own units and {} on other seats'.",
            times(own),
            times(other)
        ),
    }
}

/// The recap's sentence after its gun lines when the seat's guns have more
/// than the recap lists: `listed` were said and `more` were not. The recap's
/// prose is bounded, and what it leaves out is counted.
#[must_use]
pub fn recap_sentry_fire_unlisted(listed: usize, more: core::num::NonZeroUsize) -> String {
    format!("Those are the first {listed} of your guns' lines; {more} more are not listed here.")
}

/// The recap's line for the seat's shells of one armament whose blasts hit
/// its own (M3; decisions-log item 301 (4)): `shells` blasts held the seat's
/// own assets, `hits` of them in all, an asset counted once a blast. Both
/// counts are said in one voice: in words to ten, in numerals past it
/// ("three times, in two blasts"; "40 times, in 12 blasts").
#[must_use]
pub fn recap_blast_own(armament: u8, shells: u32, hits: u32) -> String {
    let what = armament_title(i64::from(armament));
    let blasts = match shells {
        1 => String::from("one blast"),
        many => format!("{} blasts", number_word(many)),
    };
    let times = match hits {
        1 => String::from("once"),
        2 => String::from("twice"),
        many => format!("{} times", number_word(many)),
    };
    format!("Your {what} shells hit your own assets {times}, in {blasts}.")
}

/// The recap's line for the wards that lost their cover at one moment under
/// one guarantor (M4's surety; `holdfast.md`, sections 7 and 13; decisions-log
/// item 321): `guarantor` and `wards` by the seat's own names, `at` game time
/// since the Push began, and whether the guarantor had fallen or stood with
/// its holding no longer reaching them (`Guarantor b_01 fell at 4:12: b_03
/// and b_04 dropped to Unkeyed.`).
#[must_use]
pub fn recap_ward_drop(guarantor: &str, fell: bool, at: Ms, wards: &[String]) -> String {
    let (names, pronoun) = match wards.split_last() {
        None => (String::from("no ward"), "it"),
        Some((last, [])) => (last.clone(), "it"),
        Some((last, rest)) => (format!("{} and {last}", rest.join(", ")), "they"),
    };
    let at = clock(at);
    if fell {
        format!("Guarantor {guarantor} fell at {at}: {names} dropped to Unkeyed.")
    } else {
        format!(
            "At {at} guarantor {guarantor}'s holding stopped covering {names}: {pronoun} dropped \
             to Unkeyed."
        )
    }
}

/// The recap's sentence after its ward lines when more moments dropped wards
/// than the recap lists, as [`recap_sentry_fire_unlisted`] is for the guns.
#[must_use]
pub fn recap_ward_drops_unlisted(listed: usize, more: core::num::NonZeroUsize) -> String {
    format!("Those are the first {listed} of your wards' lines; {more} more are not listed here.")
}

/// A Stake as a study line of the recap names it: its own name, or "a
/// fallen Stake" where it no longer stood when the Ledger told it.
fn stake_said(stake: Option<&str>) -> String {
    match stake {
        Some(name) => String::from(name),
        None => String::from("a fallen Stake"),
    }
}

/// `items` joined as the recap writes a list: "a", "a and b", "a, b and c".
fn and_list(items: &[String]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The recap's line for what the Ledger entered on one of the seat's lines
/// at the settlement (M5's `study4`; `study.md` section 4): the proof and the
/// steps it granted, each step also told by its licence.
#[must_use]
pub fn recap_study_entered(line: pharmakos_sim::study::Line, proof: u64, steps: u8) -> String {
    let line = line_name(i64::from(line.id()));
    match steps {
        0 => format!("The Ledger entered {proof} proof on {line}, not enough for a step yet."),
        1 => format!("The Ledger entered {proof} proof on {line} and granted one step."),
        many => format!("The Ledger entered {proof} proof on {line} and granted {many} steps."),
    }
}

/// `listed`, and then `more` of `what` not listed, joined as the recap
/// writes a list: the recap names at most a page of each kind (M5's
/// `study4`).
fn listed_and_more(mut listed: Vec<String>, more: usize, what: (&str, &str)) -> String {
    match more {
        0 => {}
        1 => listed.push(format!("1 more {}", what.0)),
        many => listed.push(format!("{many} more {}", what.1)),
    }
    and_list(&listed)
}

/// The recap's line for the seat's clean books at the settlement: each
/// Stake with the proof each of its benches on an open line gained, kept
/// (M5's `study4`), and `more` Stakes not listed.
#[must_use]
pub fn recap_clean_books(books: &[(Option<&str>, u64)], more: usize) -> String {
    let listed: Vec<String> = books
        .iter()
        .map(|(stake, proof)| format!("{} ({proof} proof on each bench, kept)", stake_said(*stake)))
        .collect();
    format!(
        "The Ledger found a clean book at {}.",
        listed_and_more(listed, more, ("Stake", "Stakes"))
    )
}

/// The recap's line for the challenges the seat's machines passed in the
/// Push: each Stake with how many, and how many of them were kept, and
/// `more` Stakes not listed.
#[must_use]
pub fn recap_challenges(rows: &[(Option<&str>, u32, u32)], more: usize) -> String {
    let listed: Vec<String> = rows
        .iter()
        .map(|(stake, passed, kept)| {
            let kept = match (*kept, *passed) {
                (0, 1) => String::from("loose"),
                (1, 1) => String::from("kept"),
                (0, _) => String::from("all loose"),
                (kept, passed) if kept == passed => String::from("all kept"),
                (kept, _) => format!("{kept} kept"),
            };
            format!("{passed} at {} ({kept})", stake_said(*stake))
        })
        .collect();
    format!(
        "Challenges passed: {}.",
        listed_and_more(listed, more, ("Stake", "Stakes"))
    )
}

/// The recap's line for the commander's countersigns in the Push: each
/// Stake with the proof kept over its benches there, its loose proof and
/// the countersign's own together, and `more` Stakes not listed.
#[must_use]
pub fn recap_countersigned(rows: &[(Option<&str>, u64)], more: usize) -> String {
    let listed: Vec<String> = rows
        .iter()
        .map(|(stake, proof)| format!("{} ({proof} proof kept)", stake_said(*stake)))
        .collect();
    format!(
        "Your commander countersigned {}.",
        listed_and_more(listed, more, ("Stake", "Stakes"))
    )
}

/// The recap's line for the benches that closed in the Push, each because
/// its last House fell or was relined: each Stake and line, how many times
/// if more than once, and the loose proof lost; and `more` benches not
/// listed.
#[must_use]
pub fn recap_benches_closed(
    rows: &[(Option<&str>, pharmakos_sim::study::Line, u32, u64)],
    more: usize,
) -> String {
    let listed: Vec<String> = rows
        .iter()
        .map(|(stake, line, times, loose)| {
            let times = match times {
                1 => String::new(),
                2 => String::from(", twice"),
                many => format!(", {many} times"),
            };
            let lost = match loose {
                0 => String::from("no loose proof lost"),
                loose => format!("{loose} loose proof lost"),
            };
            format!(
                "at {} on {}{times} ({lost})",
                stake_said(*stake),
                line_name(i64::from(line.id()))
            )
        })
        .collect();
    let opening = match (rows, more) {
        ([(_, _, 1, _)], 0) => "A bench closed",
        _ => "Benches closed",
    };
    format!(
        "{opening} {}.",
        listed_and_more(listed, more, ("bench", "benches"))
    )
}

/// An enemy Stake as the recap names it: by the reader's handle for it, or
/// "a Stake of theirs" where it holds none.
fn their_stake(stake: Option<&str>) -> String {
    match stake {
        Some(name) => format!("their Stake {name}"),
        None => String::from("a Stake of theirs"),
    }
}

/// The recap's line for the seat's commander's finished work at an enemy's
/// (M6's `tamp4a`; `study.md` section 4): what was stripped, where and when,
/// and never whether a rote was installed there, as the feed's line.
#[must_use]
pub fn recap_tamper_done(
    stripped: pharmakos_sim::tamper::Stripped,
    stake: Option<&str>,
    at: [i32; 3],
    when: Ms,
) -> String {
    use pharmakos_sim::tamper::Stripped;
    let [x, y, z] = at;
    let (when, stake) = (clock(when), their_stake(stake));
    match stripped {
        Stripped::Machine(kind) => format!(
            "At {when} your commander stripped the {} at ({x}, {y}, {z}), of {stake}.",
            pharmakos_plan_core::vocabulary::blueprint_title(kind)
        ),
        Stripped::Stake => {
            format!("At {when} your commander stripped {stake}, every machine there.")
        }
    }
}

/// The recap's line for the seat's commander's work at an enemy's that broke
/// (M6's `tamp4a`): when, how much of it was left, and why.
#[must_use]
pub fn recap_tamper_broken(
    broken: pharmakos_sim::tamper::Broken,
    stake: Option<&str>,
    when: Ms,
) -> String {
    let left = Ms::from_ticks(broken.left);
    let left = if left.raw() < 1_000 {
        String::from("less than a second")
    } else {
        clock(left)
    };
    let why = match broken.by {
        Some(by) => format!(": {}", broken_by(by)),
        None => String::new(),
    };
    format!(
        "Your commander's work at {} was broken at {}, with {left} of it left{why}.",
        their_stake(stake),
        clock(when)
    )
}

/// The recap's line for a mark against one of the seat's own Stakes (M6's
/// `tamp4a`; `study.md` section 4): when, and whose hand was seen at what, or
/// what the Stake's House logged.
#[must_use]
pub fn recap_marked(
    mark: pharmakos_sim::tamper::Mark,
    stake: Option<&str>,
    at: [i32; 3],
    when: Ms,
) -> String {
    use pharmakos_plan_core::vocabulary::blueprint_title;
    use pharmakos_sim::tamper::Mark;
    let [x, y, z] = at;
    let opening = format!("A mark against {} at {}", stake_said(stake), clock(when));
    match mark {
        Mark::HandSeen {
            by,
            machine: Some(kind),
        } => format!(
            "{opening}: the commander of seat {} was seen at work at your {} at ({x}, {y}, {z}).",
            by.raw(),
            blueprint_title(kind)
        ),
        Mark::HandSeen { by, machine: None } => format!(
            "{opening}: the commander of seat {} was seen at work at its key-core.",
            by.raw()
        ),
        Mark::LogAnomaly {
            machine: Some(kind),
        } => format!(
            "{opening}: its Proving House logged your {} at ({x}, {y}, {z}) running other than \
             the rote installed for it.",
            blueprint_title(kind)
        ),
        Mark::LogAnomaly { machine: None } => format!(
            "{opening}: its Proving House logged the core's own gun running other than the rote \
             installed for it."
        ),
    }
}

/// The recap's line for a scan of one of the seat's own Stakes (M6's
/// `tamp4a`; `study.md` section 4): when, what it found stripped, and whether
/// it ended a doubt.
#[must_use]
pub fn recap_scanned(
    found: pharmakos_sim::tamper::ScanFound,
    stake: Option<&str>,
    when: Ms,
) -> String {
    let opening = format!("Scan at {} at {}", stake_said(stake), clock(when));
    let guns = stripped_guns(found);
    match (guns.is_empty(), found.doubt) {
        (true, false) => format!("{opening}: it found nothing."),
        (true, true) => format!("{opening}: no machine was stripped, and its doubt ended."),
        (false, doubt) => format!(
            "{opening}: it found stripped, and mended, {}{}.",
            and_list(&guns),
            if doubt { "; its doubt ended" } else { "" }
        ),
    }
}

/// The recap's sentence after its tampering lines when there are more than it
/// lists, as [`recap_sentry_fire_unlisted`] is for the guns.
#[must_use]
pub fn recap_tampering_unlisted(listed: usize, more: core::num::NonZeroUsize) -> String {
    format!("Those are the first {listed} lines of tampering; {more} more are not listed here.")
}

/// The recap's line for the seat's Stakes still in doubt as the segment ended
/// (M6's `tamp4a`), and `more` not listed: what a doubt costs, and what ends
/// it.
#[must_use]
pub fn recap_in_doubt(stakes: Vec<String>, more: usize) -> String {
    format!(
        "Still in doubt: {}. Until your own commander scans it, a Stake in doubt studies \
         nothing, and a contact only Stakes in doubt have marked is unconfirmed.",
        listed_and_more(stakes, more, ("Stake", "Stakes"))
    )
}

/// `compose_tamper`'s title for stripping one gun.
#[must_use]
pub fn strip_gun_title(machine: pharmakos_sim::rote::Machine, at: [i32; 2]) -> String {
    let [x, y] = at;
    format!("Strip the {} at ({x}, {y})", machine_title(machine))
}

/// `compose_tamper`'s title for stripping a whole Stake, by the caller's
/// handle for it.
#[must_use]
pub fn strip_stake_title(stake: &str) -> String {
    format!("Strip the Stake {stake}")
}

/// A part of the round's record that a save an earlier build wrote did not
/// keep, said by [`recap_unkept`] in place of that part's lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unkept {
    /// The wards that lost their cover: a save of format version 11 or
    /// earlier (`crate::save::WARD_DROPS_ABSENT`).
    WardDrops,
    /// What the seat's Sentries fired on: a save of format version 4
    /// (`crate::save::SENTRY_FIRE_ABSENT`).
    SentryFire,
    /// The blasts that hit the seat's own: a save of format version 9 or
    /// earlier (`crate::save::GUN_FIRE_ABSENT`).
    BlastOwn,
    /// The seat's study: a save of format version 12 or earlier
    /// (`crate::save::STUDY_ABSENT`).
    Study,
    /// The seat's side of tampering: a save of format version 14 or earlier
    /// (`crate::save::TAMPERING_ABSENT`).
    Tampering,
    /// The reports the seat was told late: a save of format version 15 or
    /// earlier (`crate::save::SEEN_ABSENT`).
    Reports,
}

impl Unkept {
    /// The words for what was not kept.
    const fn words(self) -> &'static str {
        match self {
            Self::WardDrops => "no record of the wards that lost their cover",
            Self::SentryFire => "no count of Sentry fire",
            Self::BlastOwn => "no count of the blasts that hit your own",
            Self::Study => "no record of your study",
            Self::Tampering => "no record of tampering",
            Self::Reports => "no record of the reports that came late",
        }
    }
}

/// The recap's one sentence for every part of the round's record that the
/// save it was resumed from did not keep, in the order the recap tells
/// those parts; `None` when the record holds them all.
#[must_use]
pub fn recap_unkept(unkept: &[Unkept]) -> Option<String> {
    let (last, rest) = unkept.split_last()?;
    let what = if rest.is_empty() {
        String::from(last.words())
    } else {
        let listed: Vec<&str> = rest.iter().map(|part| part.words()).collect();
        format!("{} and {}", listed.join(", "), last.words())
    };
    Some(format!(
        "This match was resumed from a save an earlier build wrote, which kept {what} for this \
         round."
    ))
}

/// The recap's sentence after its failed-step lines when the seat's playbook
/// met more distinct failures than the recap lists, as
/// [`recap_sentry_fire_unlisted`] is for the Sentry lines.
#[must_use]
pub fn recap_step_failures_unlisted(listed: usize, more: core::num::NonZeroUsize) -> String {
    format!("Those are the first {listed} kinds of failed step; {more} more are not listed here.")
}

/// A count as the Ledger's prose writes it: in words to ten, in figures past.
fn number_word(many: u32) -> String {
    let word = match many {
        0 => "no",
        1 => "one",
        2 => "two",
        3 => "three",
        4 => "four",
        5 => "five",
        6 => "six",
        7 => "seven",
        8 => "eight",
        9 => "nine",
        10 => "ten",
        _ => return many.to_string(),
    };
    word.to_owned()
}

/// `get_briefing`'s prose.
///
/// The notebook is **not** in it: the notebook is its own field, at the top of
/// the result, as spec section 12 asks, and repeating it in the prose would
/// double a seat's own words back at it.
#[must_use]
pub fn briefing(
    phase: MatchPhase,
    round: u32,
    round_limit: u32,
    segment_ms: Ms,
    beacons: u32,
    units: u32,
) -> String {
    format!(
        "Round {round} of {round_limit}, {phase}. The coming segment runs {segment}. You hold \
         {beacons} and field {units}.",
        phase = phase_prose(phase),
        segment = clock(segment_ms),
        beacons = count(beacons, "beacon", "beacons"),
        units = count(units, "unit", "units"),
    )
}

/// `get_recap`'s prose, once a segment has ended: the round, how many ticks
/// its segment ran, and how the match stands.
///
/// `outcome` is the reason and **every** winner, in seat order: the last seat
/// standing, the final audit's single winner, or the seats a shared win ties
/// (spec section 3: "only an exact tie on every term is recorded as a shared
/// win"). The recap names each of them.
#[must_use]
pub fn recap(round: u32, ticks: u32, outcome: Option<(MatchEndReason, &[u8])>) -> String {
    format!("Round {round} ran {ticks} ticks. {}", ending(outcome))
}

/// `get_recap`'s prose when there is no segment end to read: before the first
/// one (`first_round`), or in a match resumed since its last one, whose recap
/// figures a resume does not carry (the surface module's PLACEHOLDER, owner
/// at S7).
#[must_use]
pub fn no_recap(first_round: bool, outcome: Option<(MatchEndReason, &[u8])>) -> String {
    let lead = if first_round {
        "No round has ended yet."
    } else {
        "This match was resumed, and its last recap is not kept across a resume."
    };
    format!("{lead} {}", ending(outcome))
}

/// How the match stands, for the recap.
fn ending(outcome: Option<(MatchEndReason, &[u8])>) -> String {
    let Some((reason, winners)) = outcome else {
        return String::from("The match continues.");
    };
    let ended = format!("The match ended: {}.", reason.name());
    match (reason, winners) {
        (MatchEndReason::LastSeatStanding, [seat, ..]) => format!("{ended} Seat {seat} stands."),
        (_, []) => format!("{ended} The final audit names no winner."),
        (_, [seat]) => format!("{ended} The final audit names seat {seat} the winner."),
        (_, several) => format!(
            "{ended} The final audit ties {} on every term: a shared win.",
            seats_prose(several)
        ),
    }
}

/// The recap's settlement line, the seat's own (spec section 7,
/// "Settlement"): what the Ledger credited it, at which band (its place on
/// held value among the living seats, from 1 for the leader) and that band's
/// adjustment in whole percent, and the award fund, which pays nobody until
/// S4 brings the awards it is split by.
#[must_use]
pub fn settlement(bmi_dollars: i32, band_rank: u32, band_percent: i32) -> String {
    format!(
        "The Ledger settled and credited you $ {bmi_dollars}, your Basic Minimum Income at band \
         {band_rank} ({band_percent:+} %). The award fund pays out from S4, when there are \
         awards to split it by."
    )
}

/// The recap's settlement line when its band cannot be told: the sim's event
/// bus dropped a `settled` at this segment end, so the ladder the Ledger read
/// cannot be rebuilt ([`feed_lost`] says how much was dropped).
#[must_use]
pub fn settlement_unbanded(bmi_dollars: i32) -> String {
    format!(
        "The Ledger settled and credited you $ {bmi_dollars}, your Basic Minimum Income at your \
         band, which this recap cannot tell because the event feed lost part of the \
         settlement. The award fund pays out from S4, when there are awards to split it by."
    )
}

/// The recap's line when the sim's event bus dropped events in the segment
/// for want of room (its per-tick cap): what follows may be short.
#[must_use]
pub fn feed_lost(dropped: u64) -> String {
    format!(
        "The event feed dropped {dropped} events this segment, so this recap may be missing \
         some of what happened."
    )
}

/// The recap's shortfall line, the seat's own: which of its beacons were
/// dark when the segment ended, by name, and the kW their going dark shed
/// (spec section 7, "flagged in plain language in the recap").
#[must_use]
pub fn shortfall(beacon_ids: &[String], shed_kw: i32) -> String {
    let (verb, _, names) = dark_names(beacon_ids);
    format!(
        "When the segment ended, {names} {verb} dark: draw outran supply, and the brownout shed \
         {shed_kw} kW."
    )
}

/// `b_05`, `b_01 and b_05`, `b_01, b_02 and b_05`, with the verb and the
/// pronoun that agree with them.
fn dark_names(beacon_ids: &[String]) -> (&'static str, &'static str, String) {
    match beacon_ids.split_last() {
        None => ("was", "it", String::from("none of your beacons")),
        Some((last, [])) => ("was", "it", last.clone()),
        Some((last, rest)) => ("were", "them", format!("{} and {last}", rest.join(", "))),
    }
}

/// The recap's line for a seat's beacons dark at the segment's end though
/// supply would cover draw with them lit, so the grid is short of nothing and
/// no shortfall is told (decisions-log item 333). It states the whole rule,
/// because the record does not say which half holds: `margin_kw` is
/// `power.revive_margin_kw`, which holds a beacon that would cost the grid
/// power with its guns armed, and one that would not is dark only because no
/// settle has run since its load left (items 335 (1) and 338 (4)). A priority
/// raise relights a beacon past this rule (item 127 (7)).
#[must_use]
pub fn held_dark(beacon_ids: &[String], margin_kw: i32) -> String {
    let (verb, pronoun, names) = dark_names(beacon_ids);
    format!(
        "When the segment ended, {names} {verb} dark, though supply would cover draw with \
         {pronoun} lit: during a Push a dark beacon relights at once if lighting it, with its guns \
         armed, costs the grid nothing, and otherwise waits until the grid, with it lit and its \
         guns armed, has at least {margin_kw} kW spare. Raising its priority can relight it sooner, \
         where beacons that then rank below it can go dark instead."
    )
}

/// The recap's line for a seat short of power whose dark beacons shed
/// nothing: with every beacon lit, draw would outrun supply by `short_by_kw`
/// (decisions-log item 333).
#[must_use]
pub fn short_unrelieved(beacon_ids: &[String], short_by_kw: i32) -> String {
    let (verb, _, names) = dark_names(beacon_ids);
    format!(
        "When the segment ended, {names} {verb} dark, and with every beacon lit, draw would \
         outrun supply by {short_by_kw} kW."
    )
}

/// `seats 0 and 1`, `seats 0, 1 and 2`.
fn seats_prose(seats: &[u8]) -> String {
    let names: Vec<String> = seats.iter().map(u8::to_string).collect();
    match names.split_last() {
        None => String::from("no seats"),
        Some((last, [])) => format!("seat {last}"),
        Some((last, rest)) => format!("seats {} and {last}", rest.join(", ")),
    }
}

/// `get_map_summary`'s prose. `seed` is `None` for a seat's token, which is
/// not told the seed (S3's plan, E18; decisions-log item 127 (13)).
#[must_use]
pub fn map_summary(size: [u32; 3], seed: Option<&str>, seats: u32) -> String {
    let [x, y, z] = size;
    let seats = count(seats, "seat", "seats");
    match seed {
        Some(seed) => {
            format!("The map is {x} by {y} by {z} voxels, generated from seed {seed} for {seats}.")
        }
        None => format!("The map is {x} by {y} by {z} voxels, for {seats}."),
    }
}

/// The recap's tally sentence: the seat's own kills, how many of them were
/// shared, the enemy value they were worth and the seat's own losses, for the
/// match so far (spec section 3's "shared kill"; S2's plan, E15) -- or, once
/// the match has ended (`ended`), for the whole match, which is no longer "so
/// far" (item 155 (3) 7).
#[must_use]
pub fn recap_tally(
    kills: u32,
    shared: u32,
    value_dollars: i32,
    losses: u32,
    ended: bool,
) -> String {
    let lead = if ended {
        "In this match"
    } else {
        "This match so far"
    };
    let lost = count(losses, "asset", "assets");
    let destroyed = count(kills, "enemy asset", "enemy assets");
    match (kills, shared) {
        (0, _) => format!("{lead} you destroyed no enemy assets and lost {lost}."),
        (_, 0) => {
            format!("{lead} you destroyed {destroyed}, worth $ {value_dollars}, and lost {lost}.")
        }
        (1, _) => format!(
            "{lead} you destroyed 1 enemy asset, a shared kill, worth $ {value_dollars}, and \
             lost {lost}."
        ),
        (_, 1) => format!(
            "{lead} you destroyed {destroyed}, 1 of them a shared kill, worth $ \
             {value_dollars}, and lost {lost}."
        ),
        _ => format!(
            "{lead} you destroyed {destroyed}, {shared} of them shared kills, worth $ \
             {value_dollars}, and lost {lost}."
        ),
    }
}

/// `get_beacon`'s prose for one of the seat's own beacons: its mandate and its
/// hit points, the seat's own business.
#[must_use]
pub fn own_beacon(id: &str, mandate: &str, hit_points: u32) -> String {
    format!("Yours. Beacon {id} carries the {mandate} mandate and has {hit_points} HP.")
}

/// `get_beacon`'s prose for one of the seat's own beacons told at its last
/// report (M7's `sense2-push`): where it stands and how long ago it last
/// reported, and nothing of how it is now.
#[must_use]
pub fn own_beacon_reported(id: &str, at: Voxel, age_ms: u32) -> String {
    format!(
        "Yours. Beacon {id} is out of touch at ({}, {}, {}). Its last report was {} ago, and how \
         it is now is not known.",
        at.x,
        at.y,
        at.z,
        whole_seconds_ago(age_ms),
    )
}

/// `get_beacon`'s prose for another seat's beacon in sight now: whose it is and
/// its hit points, as its summary carries them, and never its mandate (S2's
/// plan, E9 and decision 5).
#[must_use]
pub fn foreign_beacon_in_sight(id: &str, owner: SeatId, (hp, max_hp): (u32, u32)) -> String {
    format!(
        "Not yours. Beacon {id} is seat {}'s and in sight now, with {hp} of {max_hp} HP.",
        owner.raw()
    )
}

/// `get_beacon`'s prose for another seat's beacon the seat remembers: whose it
/// was, where and how long ago it was last seen, how long ago the seat was
/// told where that is later (`told_ms`) and the two read apart in whole
/// seconds, and nothing it could not have seen then (S2's plan, E9 and
/// decision 5).
#[must_use]
pub fn foreign_beacon_remembered(
    id: &str,
    owner: SeatId,
    at: Voxel,
    age_ms: u32,
    told_ms: Option<u32>,
) -> String {
    let seen = whole_seconds_ago(age_ms);
    let told = match told_ms.map(whole_seconds_ago) {
        Some(told) if told != seen => format!(", reported {told} ago"),
        _ => String::new(),
    };
    format!(
        "Not yours. Beacon {id} is seat {}'s, last seen at ({}, {}, {}) {seen} ago{told}.",
        owner.raw(),
        at.x,
        at.y,
        at.z,
    )
}

/// `get_beacon`'s sentence after another seat's beacon's, where the look it is
/// told by is unconfirmed (`docs/design/sensing.md`, section 3.3).
pub const UNCONFIRMED_LOOK: &str = "That look is unconfirmed: a Stake below Vouched, or one in \
     doubt, had it, or it came by radio.";

/// An age in game milliseconds as `45 s` or `3:00`, rounded down, as
/// [`clock`] renders a fact.
fn whole_seconds_ago(age_ms: u32) -> String {
    let seconds = age_ms.div_euclid(1000);
    if seconds < 60 {
        return format!("{seconds} s");
    }
    let minutes = seconds.div_euclid(60);
    let rest = seconds.rem_euclid(60);
    format!("{minutes}:{rest:02}")
}

/// `render_plan`'s fallback when a playbook has no canonical form.
///
/// `render_plan` asks `plan-core` for the rendering; a file that will not
/// parse has none, and this is what the editor shows instead of an empty box.
pub const UNRENDERABLE: &str = "This file has no canonical form yet, so there is nothing to read back. Verify it: the \
     diagnostics say where it stops being a playbook.";

/// `get_briefing`'s standing sentence: how many seats still stand, and the
/// seat's own place on the displayed standing (spec section 3: "live
/// standings show a seat its own score and displayed rank only", on the full
/// audit score). `place` is the seat's rank and how many seats the standing
/// ranks, or `None` for a seat out of the match, which holds no place; the
/// score is its own either way (the register's X-03). `as_told` says that both
/// are as the seat was last told them, as they are while a Push plays.
#[must_use]
pub fn standing(living: u32, place: Option<(u32, u32)>, score: i32, as_told: bool) -> String {
    let standing = count(living, "seat", "seats");
    let told = if as_told {
        ", as you were last told,"
    } else {
        ""
    };
    match place {
        Some((rank, of)) => format!(
            "{standing} still standing. Your score{told} is $ {score}, which ranks you {rank} of {of} on \
             the final audit's terms."
        ),
        None => format!(
            "{standing} still standing. You are out of the match, so you hold no place on the \
             standing; your score{told} is $ {score}."
        ),
    }
}

/// A phase, as a sentence says it.
#[must_use]
pub const fn phase_prose(phase: MatchPhase) -> &'static str {
    match phase {
        MatchPhase::Lull => "the Lull",
        MatchPhase::Push => "the Push",
        MatchPhase::Recap => "the recap",
        MatchPhase::Ended => "the match is over",
    }
}

/// `12 beacons`, `1 beacon`, `no beacons`.
#[must_use]
pub fn count(many: u32, one: &str, several: &str) -> String {
    match many {
        0 => format!("no {several}"),
        1 => format!("1 {one}"),
        _ => format!("{many} {several}"),
    }
}

/// Game milliseconds as `3:00` or `45 s`, rounded **down** to whole seconds.
///
/// Down, and deliberately not `plan-core`'s `whole_seconds`: that one rounds
/// **up** because it renders an *estimate* the player plans against and the
/// estimator is never optimistic (item 57). This one renders a *fact* -- how
/// long the segment is, how long is left -- and a fact is not rounded away
/// from itself.
#[must_use]
pub fn clock(ms: Ms) -> String {
    // A duration below zero is no fact to render, and the clock reads it as
    // none: the one place a negative game time could arrive is a segment's
    // remaining time after its end, which is none.
    let seconds = ms.raw().max(0).div_euclid(1000);
    if seconds < 60 {
        return format!("{seconds} s");
    }
    let minutes = seconds.div_euclid(60);
    let rest = seconds.rem_euclid(60);
    format!("{minutes}:{rest:02}")
}

/// The first character upper-cased, for a sentence that starts with a rendered
/// name. ASCII only, because the one string table is English.
fn capitalise(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => format!("{}{}", first.to_ascii_uppercase(), characters.as_str()),
        None => String::new(),
    }
}

/// `compose_wall_box`: a box any of whose voxels lies outside the beacon's
/// sphere, building's only range (S3's `fixq`).
pub const WALL_BOX_OUTSIDE_SPHERE: &str =
    "outside the sphere: a wall is built only inside the sphere of the beacon that holds it";
/// `compose_wall_box`: a corner, or the box's top, past the map's coordinates.
pub const WALL_BOX_OFF_THE_MAP: &str = "no ground here: the box reaches past the map";
/// `compose_build_target`: the column's standing voxel lies outside the
/// beacon's sphere, building's only range (S4's slice 1).
pub const TARGET_OUTSIDE_SPHERE: &str =
    "outside the sphere: a structure is built only inside the sphere of the beacon that holds it";
/// `compose_build_target`: the column's top solid voxel is a wall's -- a wall
/// stands on its ground, or hangs over it -- inside the beacon's sphere
/// (decisions-log item 247).
pub const TARGET_ON_A_WALL: &str = "a wall stands here: a wall tops this column, on its ground or over it, and a structure stands only on ground";
/// `compose_build_target`: a beacon or a structure of the seat's own stands
/// on the column (decisions-log item 246).
pub const TARGET_ON_OWN_BUILDING: &str = "a building of your own stands on this column: one building stands on a column, so a target here would wait";
/// `compose_recycle_structure`: no live structure of the calling seat's
/// stands on the column (decisions-log item 251): none at all, another
/// seat's, or a ruin. One answer for all, so it says nothing of another
/// seat's structure.
pub const NO_OWN_STRUCTURE_HERE: &str = "no structure of yours stands on this column";

/// `compose_turn_sentry`: no live Sentry of the calling seat's stands or is
/// going up on the clicked column, one answer for every cause (decisions-log
/// item 256).
pub const NO_OWN_SENTRY_HERE: &str = "no Sentry of yours stands on this column";
/// `compose_tamper`: the calling seat has seen no enemy gun or Stake on the
/// clicked column, one answer for every cause, so it never says that
/// something unseen stands there (M6's `tamp4a`).
pub const NO_ENEMY_SEEN_HERE: &str = "no enemy gun or Stake you have seen stands on this column";
/// `compose_tamper`: the gun's seat has no Stake the calling seat knows of,
/// so there is none to visit.
pub const NO_STAKE_OF_THE_GUNS: &str = "you have seen no Stake of the seat this gun belongs to, and a gun is stripped on a visit to its Stake";
/// `compose_tamper`: one machine asked for on a Stake's own column.
pub const STAKE_IS_STRIPPED_WHOLE: &str = "a Stake stands on this column, and a Stake is stripped whole, its own gun with it: ask for `strip_stake`";
/// `compose_tamper`: an act it does not know.
pub const TAMPER_ACT_UNKNOWN: &str = "`act` is `strip_machine` or `strip_stake`";
/// `compose_build_target`: a rotation past three quarter turns.
pub const TARGET_ROTATION_PAST_THREE: &str =
    "`rotation_quarter_turns` is 0 to 3: quarter turns clockwise from north";

/// One `gp.api.v1.LeftOut` entry in a refusal's words (S3's `leftout`, fix
/// pass 1), from the field alone: `count` more of `code` past the `max` of
/// one code a report lists when any of the code is listed; and, when none is
/// (an `I0003` note left out past the size budget, where no note is listed),
/// the count with none listed and no cap named, as the verifier's own
/// `I0007` switches its sentence there.
#[must_use]
pub fn left_out_entry(
    code: &str,
    count: u32,
    max: u32,
    listed_any: bool,
) -> pharmakos_proto::json::grammar::Said {
    let code = pharmakos_proto::json::grammar::quoted(code);
    if listed_any {
        pharmakos_proto::said!(
            "{} more {} past the {} of one code a report lists",
            count,
            code,
            max
        )
    } else {
        pharmakos_proto::said!("{} {} left out with none of it listed", count, code)
    }
}
/// Whether a seat saw where its cable was cut (decisions-log item 288): the
/// cut's column was in its sight as the line reached the bus, or its fog is
/// lifted, by the same test as a private line's place (item 279).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CutSight {
    /// The seat saw the cut.
    Seen,
    /// It did not: it knows only that a link of its network went down.
    Unseen,
}

impl CutSight {
    /// [`CutSight::Seen`] when `seen`, [`CutSight::Unseen`] otherwise.
    #[must_use]
    pub const fn of_seen(seen: bool) -> CutSight {
        if seen {
            CutSight::Seen
        } else {
            CutSight::Unseen
        }
    }
}

/// A `cable_cut` line as its seat may be told it (decisions-log item 288,
/// on the owner's answer that the cause is told where the seat saw the cut,
/// and that a cut out of sight is known by the link going down). Seen, the
/// line says what cut the cable, and the feed tells where; unseen, it says
/// only that the cable no longer joins its two Stakes, its link down, with no
/// cause and no place, as a network that loses a link knows nothing else.
/// Another seat's dig, shell or charge is one cause in the seat's words
/// whether it landed on the cable's line or beside it: which of the two it
/// was would tell where an unseen blast was centred. The keeper's tally keeps
/// the split.
#[must_use]
pub fn cable_cut_line(event: &Event, sight: CutSight) -> String {
    // The sim tells a cut to the cable's seat, so a line with no seat is one
    // this build cannot read.
    let Some(seat) = event.seat.map(|id| format!("seat {}", id.raw())) else {
        return String::from("A cable of no seat was cut, which this build cannot read.");
    };
    match sight {
        CutSight::Unseen => format!(
            "A cable of {seat} no longer joins its two Stakes: that link of its network is down."
        ),
        CutSight::Seen => match pharmakos_sim::events::CableCutValue::of_value(event.value) {
            Some(pharmakos_sim::events::CableCutValue {
                cause: Some(cause), ..
            }) => format!("A cable of {seat} was cut by {}.", cut_cause(cause)),
            // A line written before causes were told (item 274) says none.
            Some(pharmakos_sim::events::CableCutValue { cause: None, .. }) => {
                format!("A cable of {seat} was cut.")
            }
            None => format!("A cable of {seat} was cut by a cause this build does not name."),
        },
    }
}

/// What cut a cable, in the words of a line its seat saw.
const fn cut_cause(cause: pharmakos_sim::events::CutCause) -> &'static str {
    use pharmakos_sim::events::CutCause;
    match cause {
        CutCause::EnemyAimed | CutCause::EnemyStray => "another seat's dig, shell or charge",
        CutCause::OwnBlast => "a shell or charge of its own seat",
        CutCause::OwnDig => "its own seat's drones digging",
        CutCause::Collapse => "the ground falling away under it",
        CutCause::NoSeat => "a change to the ground that is no seat's",
    }
}

/// One line of study in the briefing (M5's `study2`; `gp.api.v1.StudyLine`'s
/// `prose`): where the line stands and, in a Lull, what a whole Push online
/// would enter, as the Ledger's own arithmetic says it, never a prediction.
#[must_use]
pub fn study_line(line: &StudyLineWords<'_>) -> String {
    let name = capitalise(&line_name(i64::from(line.line.id())));
    let Some(next) = line.next else {
        return if line.steps == 2 {
            format!("{name} is complete: both of its steps are held.")
        } else {
            format!(
                "{name} is complete: all {} of its steps are held.",
                line.steps
            )
        };
    };
    let stands = format!(
        "{name}: {} of {} steps held; {} of {} proof toward {next}",
        line.steps_held, line.steps, line.carried, line.threshold
    );
    if line.stakes.is_empty() {
        return format!(
            "{stands}. No Proving House on it stands at a Stake, so the next settlement enters \
             only what is banked."
        );
    }
    let doubt = if line.in_doubt.is_empty() {
        String::new()
    } else {
        format!(
            " In doubt: {}. A Stake in doubt studies again only once your commander scans it, its \
             run from the start, and a Push it was in doubt in pays it no clean book.",
            line.in_doubt.join(", ")
        )
    };
    let Some(estimate) = line.estimate else {
        return format!(
            "{stands}. Its Proving Houses stand at {}.{doubt}",
            line.stakes.join(", ")
        );
    };
    let steps = |count: u32| match count {
        0 => String::from("not yet enough for a step"),
        1 => String::from("enough for one step"),
        more => format!("enough for {more} steps"),
    };
    format!(
        "{stands}. A whole Push online at {} would bring it to {} ({}); if the network \
         witnesses it throughout, {} ({}).{doubt}",
        line.stakes.join(", "),
        estimate.if_online,
        steps(estimate.steps_if_online),
        estimate.if_witnessed,
        steps(estimate.steps_if_witnessed)
    )
}

/// What [`study_line`] says.
#[derive(Clone, Copy, Debug)]
pub struct StudyLineWords<'a> {
    /// The line.
    pub line: pharmakos_sim::study::Line,
    /// The steps held.
    pub steps_held: u32,
    /// The line's length.
    pub steps: u32,
    /// The next step's name; `None` once the line is complete.
    pub next: Option<&'static str>,
    /// Proof the Ledger holds toward the next step now: entered, banked
    /// and on the benches.
    pub carried: u64,
    /// The next step's threshold.
    pub threshold: u64,
    /// The Stakes with a bench on the line, by name.
    pub stakes: &'a [String],
    /// Those of them in doubt (M6's `tamp1`), which study nothing until a
    /// scan.
    pub in_doubt: &'a [String],
    /// What the coming Push would bring, told in a Lull only.
    pub estimate: Option<StudyEstimate>,
}

/// What a whole Push online would bring a line (M5's `study2`): the proof
/// after it, alone and if the network witnesses it throughout, and the steps
/// each figure would grant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StudyEstimate {
    /// The proof after a whole Push online.
    pub if_online: u64,
    /// As `if_online`, witnessed every tick.
    pub if_witnessed: u64,
    /// The steps `if_online` would grant.
    pub steps_if_online: u32,
    /// The steps `if_witnessed` would grant.
    pub steps_if_witnessed: u32,
}

#[cfg(test)]
mod tests {
    use super::{
        ShotSight, briefing, capitalise, clock, count, event_text, failure_reason, feed_lost,
        held_dark, killing_shot_line, map_summary, no_recap, recap, recap_step_failed, settlement,
        settlement_unbanded, short_unrelieved, shortfall, standing, step_failed, target_wait,
        target_waits_line,
    };
    use pharmakos_sim::events::{Event, EventKind};
    use pharmakos_sim::math::quantity::{Ms, Tick};
    use pharmakos_sim::runner::{MatchEndReason, MatchPhase};
    use pharmakos_sim::tables::SeatId;

    /// `C6` is the thirteenth column from the west and the seventh row from the north,
    /// every square has a name of its own, and a feed line gives its square back.
    #[test]
    fn a_square_has_one_name_and_its_line_gives_it_back() {
        use pharmakos_sim::air::Square;
        assert_eq!(super::square_name(Square::from_raw(156)), "C6");
        assert_eq!(super::square_name(Square::from_raw(0)), "0F");
        assert_eq!(super::square_name(Square::from_raw(255)), "F0");
        for square in Square::all() {
            let line = super::gunfire_line(i64::from(square.raw()));
            assert_eq!(super::gunfire_square(&line), Some(square), "{line}");
            let late = format!("{line} Reported at 5:10, heard at 3:40.");
            assert_eq!(super::gunfire_square(&late), Some(square), "{late}");
        }
        assert_eq!(super::gunfire_line(156), "Gunfire heard about square C6.");
        for other in [
            "",
            "The machines of seat 0 heard gunfire.",
            "Gunfire heard about square C6",
            "Gunfire heard about square c6.",
            "Gunfire heard about square C66.",
            "Gunfire heard about square .",
        ] {
            assert_eq!(super::gunfire_square(other), None, "{other}");
        }
        for value in [-1, 256, i64::MAX] {
            assert_eq!(super::gunfire_line(value), "Gunfire heard.");
        }
    }

    /// What a seat is told of a call and of a report: whose it was, and what of theirs.
    #[test]
    fn a_report_by_radio_says_what_it_is_of() {
        use pharmakos_sim::knowledge::AssetId;
        use pharmakos_sim::tables::{BeaconId, UnitId};
        let stake = AssetId::of_beacon(BeaconId::new(3)).expect("an id");
        let unit = AssetId::of_unit(UnitId::new(3)).expect("an id");
        let line = |kind, value, subject| {
            super::event_text(&Event {
                subject: Some(subject),
                ..event(kind, Some(1), value)
            })
        };
        assert_eq!(
            line(EventKind::OwnCallKnown, 90, unit),
            "Seat 1 was told of a call that a unit of seat 1 made."
        );
        for (what, of, told) in [
            (1, unit, "an enemy is near"),
            (2, unit, "a unit of seat 1 was hit"),
            (2, stake, "a Stake of seat 1 was hit"),
            (3, stake, "a cable of seat 1 is cut"),
            (4, stake, "an enemy Stake it was sent to is gone"),
            (5, unit, "the commander of seat 1 is hunted"),
            (9, unit, "something this build does not name"),
        ] {
            // However long ago it was seen, the most the field holds included: when is the
            // feed's clock to say.
            for carried_ms in [0, 61_500, u32::MAX] {
                let value = pharmakos_sim::events::NewsLine {
                    detail: what,
                    carried_ms,
                };
                assert_eq!(
                    line(EventKind::ReportTaken, value.value(), of),
                    format!("A set of seat 1 reported by radio, unconfirmed: {told}.")
                );
            }
        }
    }

    /// The words of what was heard: on time and late, with a square and without one,
    /// and a patch by its square or by what it spans.
    #[test]
    fn what_was_heard_is_told_in_words() {
        use pharmakos_proto::gp::api::v1::remembered_contact::AgeStep;
        use pharmakos_sim::air::{Patch, Square, Strength};
        use pharmakos_sim::math::quantity::Ms;
        let c6 = Square::from_raw(156);
        let (at, before) = (Ms::new(310_000), Some(Ms::new(220_000)));
        assert_eq!(
            super::recap_heard(Some(c6), Ms::new(130_000), None),
            "Your machines heard gunfire, first about square C6 at 2:10."
        );
        assert_eq!(
            super::recap_heard(Some(c6), at, before),
            "Your machines heard gunfire, first about square C6, reported at 5:10 and heard at 3:40."
        );
        assert_eq!(
            super::recap_heard(None, Ms::new(130_000), None),
            "Your machines heard gunfire, first at 2:10."
        );
        assert_eq!(
            super::recap_held(c6),
            "Your machines heard gunfire about square C6."
        );
        let times = super::ReportTimes {
            told: at,
            seen: Ms::new(220_000),
            several: false,
        };
        assert_eq!(
            super::with_times_heard("Gunfire heard about square C6.", times),
            "Gunfire heard about square C6. Reported at 5:10, heard at 3:40."
        );

        let tight = super::heard_patch(
            &super::heard_place(Patch::only(c6), 6),
            Strength::Plain,
            AgeStep::Fresh,
        );
        assert_eq!(
            tight,
            "about square C6, heard plainly, less than a minute ago"
        );
        // Columns 2 to 4 and rows 0 to 5 from the south, which are F to A.
        let broad = [0x02, 0x33, 0x54]
            .into_iter()
            .fold(Patch::EMPTY, |patch, raw| {
                patch.joined(Patch::only(Square::from_raw(raw)))
            });
        let broad = super::heard_patch(
            &super::heard_place(broad, 2),
            Strength::Faint,
            AgeStep::AMinute,
        );
        assert_eq!(
            broad,
            "somewhere in columns 2 to 4, rows A to F, heard faintly, a minute ago or more"
        );
        assert_eq!(super::briefing_heard(&[], 0), None);
        assert_eq!(
            super::briefing_heard(&[tight, broad], 3).as_deref(),
            Some(
                "Your machines heard gunfire, and nobody knows whose: about square C6, heard \
                 plainly, less than a minute ago; somewhere in columns 2 to 4, rows A to F, heard \
                 faintly, a minute ago or more; and 3 more places."
            )
        );
    }

    #[test]
    fn every_reason_an_attack_ends_for_has_its_words() {
        use pharmakos_sim::attack::Ended;
        for why in [
            Ended::TargetGone,
            Ended::Retreat,
            Ended::ForceLost,
            Ended::Sealed,
            Ended::Arrived,
            Ended::StoodDown,
            Ended::ShutIn,
        ] {
            let words = super::attack_ended_reason(i64::from(why.id()));
            assert!(!words.starts_with("reason "), "{why:?}: {words}");
        }
    }

    fn event(kind: EventKind, seat: Option<u8>, value: i64) -> Event {
        Event {
            tick: Tick::new(7),
            seq: 0,
            kind,
            seat: seat.map(SeatId::new),
            subject: None,
            at: None,
            value,
            told_at: None,
            knower: None,
        }
    }

    /// A unit made with the kin tag says so; one made without, or written
    /// before the tag, reads as it always did (M5's `study1k`).
    #[test]
    fn a_tagged_unit_is_said_in_the_feed() {
        use pharmakos_sim::events::Fabricated;
        use pharmakos_sim::tables::UnitKind;
        let said = |value| event_text(&event(EventKind::UnitFabricated, Some(0), value));
        let tagged = Fabricated {
            kind: UnitKind::Scout,
            tagged: true,
        };
        assert_eq!(
            said(tagged.encode()),
            "A fabricator of seat 0 produced a unit carrying the kin tag."
        );
        assert_eq!(
            said(i64::from(UnitKind::Scout.id())),
            "A fabricator of seat 0 produced a unit."
        );
    }

    /// The defender's two lines: a mark says whose hand was seen and where, or
    /// what the log found; a scan says what it found and mended.
    #[test]
    fn a_mark_and_a_scan_say_what_was_found() {
        use pharmakos_sim::tables::{SeatId, StructureKind};
        use pharmakos_sim::tamper::{Mark, ScanFound};
        let marked =
            |mark: Mark| event_text(&event(EventKind::MarkedAgainst, Some(0), mark.encode()));
        let doubt = "The Stake is in doubt: it studies nothing until its own commander scans it.";
        let by = SeatId::new(1);
        assert_eq!(
            marked(Mark::HandSeen {
                by,
                machine: Some(StructureKind::Sentry)
            }),
            format!(
                "The commander of seat 1 was seen at work at a Sentry at a Stake of seat 0. {doubt}"
            )
        );
        assert_eq!(
            marked(Mark::HandSeen {
                by,
                machine: Some(StructureKind::Autocannon)
            }),
            format!(
                "The commander of seat 1 was seen at work at an Autocannon at a Stake of seat 0. \
                 {doubt}"
            )
        );
        assert_eq!(
            marked(Mark::HandSeen { by, machine: None }),
            format!(
                "The commander of seat 1 was seen at work at the key-core of a Stake of seat 0. \
                 {doubt}"
            )
        );
        assert_eq!(
            marked(Mark::LogAnomaly {
                machine: Some(StructureKind::Mortar)
            }),
            format!(
                "A Proving House of seat 0 logged a Mortar at its Stake that runs other than the \
                 rote installed for it. {doubt}"
            )
        );
        let scanned =
            |found: ScanFound| event_text(&event(EventKind::StakeScanned, Some(0), found.encode()));
        let quiet = ScanFound::default();
        assert_eq!(
            scanned(quiet),
            "The commander of seat 0 scanned a Stake and found nothing."
        );
        assert_eq!(
            scanned(ScanFound {
                doubt: true,
                ..quiet
            }),
            "The commander of seat 0 scanned a Stake and found no machine stripped. It is no \
             longer in doubt, and its run starts again."
        );
        assert_eq!(
            scanned(ScanFound {
                sentries: 2,
                core: true,
                doubt: true,
                ..quiet
            }),
            "The commander of seat 0 scanned a Stake and found stripped: 2 Sentries, the core's own \
             gun. Each runs what its Stake installed for it again, the Stake is no longer in \
             doubt, and the Stake's run starts again."
        );
        for kind in [EventKind::MarkedAgainst, EventKind::StakeScanned] {
            assert!(event_text(&event(kind, Some(0), -1)).contains("(code -1)"));
        }
    }

    /// M6's two lines: a strip says what it stripped and never whether a rote
    /// was installed, and broken work says nothing came of it.
    #[test]
    fn a_strip_is_said_by_what_it_stripped() {
        use pharmakos_sim::tables::StructureKind;
        use pharmakos_sim::tamper::{Broken, BrokenBy, Stripped};
        let said = |kind, value| event_text(&event(kind, Some(0), value));
        assert_eq!(
            said(
                EventKind::TamperDone,
                Stripped::Machine(StructureKind::Sentry).encode()
            ),
            "The commander of seat 0 stripped an enemy Sentry: it runs its basic rote until its \
             own commander installs one there by hand or scans the Stake."
        );
        assert_eq!(
            said(EventKind::TamperDone, Stripped::Stake.encode()),
            "The commander of seat 0 stripped an enemy Stake: every machine there runs its basic \
             rote until its own commander installs one by hand or scans the Stake."
        );
        assert!(said(EventKind::TamperDone, -1).contains("(code -1)"));
        assert_eq!(
            said(EventKind::TamperBroken, 40),
            "The commander of seat 0 was working at an enemy's machines when the work broke. \
             Nothing was stripped, and the time is lost.",
            "a line written before the cause was said"
        );
        for (by, why) in [
            (BrokenBy::Hit, "it was hit"),
            (BrokenBy::OutOfReach, "it left reach"),
            (BrokenBy::TargetGone, "what it was working at was gone"),
            (BrokenBy::Stopped, "its orders there ended"),
        ] {
            let value = Broken {
                left: 40,
                by: Some(by),
            };
            assert_eq!(
                said(EventKind::TamperBroken, value.encode()),
                format!(
                    "The commander of seat 0 was working at an enemy's machines when the work \
                     broke: {why}. Nothing was stripped, and the time is lost."
                )
            );
        }
        assert!(said(EventKind::TamperBroken, -1).contains("(code -1)"));
        // The view's words for the same work.
        let sentry = Stripped::Machine(StructureKind::Sentry);
        let cannon = Stripped::Machine(StructureKind::Autocannon);
        assert_eq!(super::hand_work_title(sentry, true), "Stripping a Sentry");
        assert_eq!(
            super::hand_work_title(cannon, false),
            "About to strip an Autocannon"
        );
        assert_eq!(
            super::hand_work_title(Stripped::Stake, true),
            "Stripping a Stake"
        );
    }

    /// M5's five research lines and a studied licence, said in the feed's
    /// words, an unknown line as the code it is.
    #[test]
    fn research_is_said_in_the_feed() {
        let said = |kind, value| event_text(&event(kind, Some(0), value));
        assert_eq!(
            said(EventKind::BookClean, 1_200),
            "The Ledger found a clean book at a Stake of seat 0: its benches gained 1200 proof, kept."
        );
        assert!(said(EventKind::ChallengePassed, (1 << 32) | 5).ends_with("gained proof, kept."));
        assert!(said(EventKind::ChallengePassed, 5).ends_with("gained proof, loose."));
        assert_eq!(
            said(EventKind::StakeCountersigned, 700),
            "The commander of seat 0 countersigned a Stake by a scan: 700 proof became kept there."
        );
        assert_eq!(
            said(EventKind::ProofEntered, (5_000 << 16) | (2 << 8) | 1),
            "The Ledger entered 5000 proof of seat 0 on the judgement line, granting 2 steps."
        );
        assert_eq!(
            said(EventKind::ProofEntered, (100 << 16) | (1 << 8) | 2),
            "The Ledger entered 100 proof of seat 0 on the kin line, granting 1 step."
        );
        assert_eq!(
            said(EventKind::BenchLost, (30 << 8) | 2),
            "A bench of seat 0 on the kin line went with its last House: 30 loose proof was lost, and its kept proof is banked."
        );
        assert!(
            said(EventKind::BenchLost, (30 << 8) | 9)
                .contains("on a line this build does not name (code 9) went")
        );
        assert_eq!(
            said(
                EventKind::LicenceAwarded,
                i64::from(i32::from(pharmakos_proto::gp::v1::Licence::Arming))
            ),
            format!(
                "The Ledger awarded seat 0 a licence: {}.",
                pharmakos_plan_core::strings::LICENCE_ARMING
            )
        );
    }

    /// A pulse says whose Spire it was and nothing it found.
    #[test]
    fn a_pulse_says_only_whose_it_was() {
        assert_eq!(
            event_text(&event(EventKind::SensorSpirePulsed, Some(1), 48)),
            "A Sensor Spire of seat 1 pulsed."
        );
    }

    /// A cut the seat saw says what cut it; one it did not says only that a
    /// link went down, with no cause, and `event_text` says the unseen line
    /// (decisions-log item 288).
    #[test]
    fn a_cut_says_its_cause_only_where_its_seat_saw_it() {
        use super::{CutSight, cable_cut_line};
        use pharmakos_sim::events::{CableCutValue, CutCause};
        let far =
            pharmakos_sim::knowledge::AssetId::of_beacon(pharmakos_sim::tables::BeaconId::new(9))
                .expect("a beacon's asset id");
        let cut = |cause| {
            event(
                EventKind::CableCut,
                Some(0),
                CableCutValue { far, cause }.value(),
            )
        };
        assert_eq!(
            cable_cut_line(&cut(Some(CutCause::EnemyStray)), CutSight::Seen),
            "A cable of seat 0 was cut by another seat's dig, shell or charge."
        );
        assert_eq!(
            cable_cut_line(&cut(Some(CutCause::EnemyAimed)), CutSight::Seen),
            cable_cut_line(&cut(Some(CutCause::EnemyStray)), CutSight::Seen),
            "aimed and stray are one cause to the seat"
        );
        assert_eq!(
            cable_cut_line(&cut(None), CutSight::Seen),
            "A cable of seat 0 was cut."
        );
        assert_eq!(
            cable_cut_line(
                &event(EventKind::CableCut, Some(0), 1 << 45),
                CutSight::Seen
            ),
            "A cable of seat 0 was cut by a cause this build does not name."
        );
        let down =
            "A cable of seat 0 no longer joins its two Stakes: that link of its network is down.";
        for cause in CutCause::ALL {
            assert_eq!(cable_cut_line(&cut(Some(cause)), CutSight::Unseen), down);
            assert!(cable_cut_line(&cut(Some(cause)), CutSight::Seen).ends_with('.'));
        }
        assert_eq!(event_text(&cut(Some(CutCause::EnemyAimed))), down);
    }

    /// M3's own-blast words (decisions-log item 301 (4)): the feed line names
    /// the armament and counts the assets in words; the recap's line counts
    /// hits and blasts in one voice; and a record that kept no count says so.
    #[test]
    fn a_blast_that_hits_its_own_is_said_in_the_feed_and_the_recap() {
        use super::recap_blast_own;
        use pharmakos_sim::tables::{Armament, StructureKind};
        let mortar = Armament::Structure(StructureKind::Mortar).id();
        let blast = |own: i64| {
            event_text(&event(
                EventKind::BlastHitOwn,
                Some(0),
                own | (i64::from(mortar) << 16),
            ))
        };
        assert_eq!(
            blast(2),
            "A Mortar shell of seat 0 hit two of its own seat's assets in its blast."
        );
        assert_eq!(
            blast(1),
            "A Mortar shell of seat 0 hit one of its own seat's assets in its blast."
        );
        assert_eq!(
            blast(14),
            "A Mortar shell of seat 0 hit 14 of its own seat's assets in its blast."
        );
        assert_eq!(
            recap_blast_own(mortar, 1, 1),
            "Your Mortar shells hit your own assets once, in one blast."
        );
        assert_eq!(
            recap_blast_own(mortar, 2, 3),
            "Your Mortar shells hit your own assets three times, in two blasts."
        );
        assert_eq!(
            recap_blast_own(mortar, 12, 40),
            "Your Mortar shells hit your own assets 40 times, in 12 blasts."
        );
    }

    /// The recap's one sentence for every part of a round's record that an
    /// earlier build's save did not keep, in the recap's order.
    #[test]
    fn what_an_earlier_save_did_not_keep_is_said_once() {
        use super::{Unkept, recap_unkept};
        let opening = "This match was resumed from a save an earlier build wrote, which kept";
        assert_eq!(recap_unkept(&[]), None);
        assert_eq!(
            recap_unkept(&[Unkept::BlastOwn]).as_deref(),
            Some(
                format!("{opening} no count of the blasts that hit your own for this round.")
                    .as_str()
            )
        );
        assert_eq!(
            recap_unkept(&[Unkept::WardDrops, Unkept::BlastOwn]).as_deref(),
            Some(
                format!(
                    "{opening} no record of the wards that lost their cover and no count of the \
                     blasts that hit your own for this round."
                )
                .as_str()
            )
        );
        assert_eq!(
            recap_unkept(&[Unkept::WardDrops, Unkept::SentryFire, Unkept::BlastOwn]).as_deref(),
            Some(
                format!(
                    "{opening} no record of the wards that lost their cover, no count of Sentry \
                     fire and no count of the blasts that hit your own for this round."
                )
                .as_str()
            )
        );
        assert_eq!(
            recap_unkept(&[Unkept::Study]).as_deref(),
            Some(format!("{opening} no record of your study for this round.").as_str())
        );
    }

    /// M4's surety in the recap (decisions-log item 321): a fallen
    /// guarantor's wards in one line, a guarantor whose holding no longer
    /// reached its ward in another, and the time on the Push's clock.
    #[test]
    fn a_dropped_ward_is_said_by_its_guarantor_and_its_time() {
        use super::{recap_ward_drop, recap_ward_drops_unlisted};
        let names = |names: &[&str]| -> Vec<String> {
            names.iter().map(|name| (*name).to_owned()).collect()
        };
        assert_eq!(
            recap_ward_drop("b_01", true, Ms::new(252_000), &names(&["b_03", "b_04"])),
            "Guarantor b_01 fell at 4:12: b_03 and b_04 dropped to Unkeyed."
        );
        assert_eq!(
            recap_ward_drop(
                "b_01",
                true,
                Ms::new(9_500),
                &names(&["b_02", "b_03", "b_05"])
            ),
            "Guarantor b_01 fell at 9 s: b_02, b_03 and b_05 dropped to Unkeyed."
        );
        assert_eq!(
            recap_ward_drop("b_00", false, Ms::new(61_000), &names(&["b_06"])),
            "At 1:01 guarantor b_00's holding stopped covering b_06: it dropped to Unkeyed."
        );
        assert_eq!(
            recap_ward_drop("b_00", false, Ms::new(61_000), &names(&["b_06", "b_07"])),
            "At 1:01 guarantor b_00's holding stopped covering b_06 and b_07: they dropped to \
             Unkeyed."
        );
        let more = core::num::NonZeroUsize::new(3).expect("three");
        assert_eq!(
            recap_ward_drops_unlisted(32, more),
            "Those are the first 32 of your wards' lines; 3 more are not listed here."
        );
    }

    #[test]
    fn every_kind_of_the_sims_bus_renders_a_sentence() {
        for kind in EventKind::ALL {
            let text = event_text(&event(kind, Some(1), 3));
            assert!(!text.is_empty(), "{kind:?} renders nothing");
            assert!(text.ends_with('.'), "{kind:?}: `{text}`");
            assert!(
                !text.contains('\t') && !text.contains('\n'),
                "{kind:?} would forge an audit record"
            );
        }
    }

    #[test]
    fn a_line_names_the_seat_it_is_about_and_never_a_playbook() {
        let text = event_text(&event(EventKind::CommanderDied, Some(2), 3));
        // The defeat rule: a commander dies once, so the line counts nothing.
        assert_eq!(text, "The commander of seat 2 died.");
        let text = event_text(&event(EventKind::StructureRuined, None, 0));
        assert!(text.contains("an unclaimed asset"), "{text}");
    }

    /// S2's plan, E1: a buried ruin names no seat, because a ruin is nobody's.
    #[test]
    fn a_buried_ruin_names_nobody() {
        let text = event_text(&event(EventKind::RuinBuried, None, 0));
        assert_eq!(
            text,
            "The ash buried the oldest ruin to make room for a new one."
        );
    }

    /// S2's `site`: a repair, a recycled structure and a refill each name
    /// the seat they are about, and a recycle says its refund.
    #[test]
    fn the_site_lines_name_their_seat() {
        let text = event_text(&event(EventKind::AssetRepaired, Some(1), 300));
        assert_eq!(
            text,
            "A repair drone brought an asset of seat 1 back to full."
        );
        let text = event_text(&event(EventKind::StructureRecycled, Some(0), 22));
        assert_eq!(text, "A structure of seat 0 was recycled for $ 22.");
        let text = event_text(&event(EventKind::GroundRefilled, Some(2), 0));
        assert_eq!(
            text,
            "A Build beacon of seat 2 refilled a crater to the ground it was made at."
        );
    }

    /// M4's surety (`sur0`; decisions-log item 314 (4)): the pledge and each
    /// ward's cover name their seat, as the other holdfast lines do; the line's
    /// place says which Stake, and the view names its guarantors. The value,
    /// a guarantor's asset id, never reaches the words.
    #[test]
    fn the_surety_lines_name_their_seat_and_never_a_raw_id() {
        assert_eq!(
            event_text(&event(EventKind::StakeUnderwritten, Some(0), 0)),
            "A Stake of seat 0 was underwritten by hand: it vouches for every entered Stake of \
             its seat in its holding."
        );
        let covered = event_text(&event(EventKind::WardCovered, Some(1), 4_000_000_017));
        assert_eq!(
            covered,
            "A Stake of seat 1 is a ward: a guarantor's holding covers it, so Vouched is in \
             force there."
        );
        let dropped = event_text(&event(EventKind::WardDropped, Some(2), 4_000_000_017));
        assert_eq!(
            dropped,
            "A ward of seat 2 lost its cover: no guarantor's holding covers it now, so it is \
             Unkeyed and its Challenge cards are skipped."
        );
        for line in [covered, dropped] {
            assert!(!line.contains("4000000017"), "{line}");
        }
    }

    /// S2's `surv`: the Survey's reports name the seat they belong to, and a
    /// refresh says the age of the memory it replaced. A scout is named only
    /// where one brought it: a cut-off group's find may be any of its sensors'.
    #[test]
    fn the_survey_lines_name_their_seat() {
        let scouts = |kind: EventKind, seat: Option<u8>, value: i64| Event {
            knower: Some(pharmakos_sim::tables::UnitId::new(7)),
            ..event(kind, seat, value)
        };
        let text = event_text(&event(EventKind::AreaSurveyed, Some(0), 0));
        assert_eq!(
            text,
            "A Survey beacon of seat 0 has scanned all of its probe areas."
        );
        let text = event_text(&scouts(EventKind::EnemyBeaconFound, Some(1), 0));
        assert_eq!(text, "A Survey scout of seat 1 found an enemy beacon.");
        let text = event_text(&event(EventKind::EnemyBeaconFound, Some(1), 0));
        assert_eq!(text, "Word of an enemy beacon reached seat 1.");
        let text = event_text(&event(EventKind::SightingRefreshed, Some(0), 61_500));
        assert_eq!(
            text,
            "Fresher word of a sighting 61500 ms old reached seat 0."
        );
        let text = event_text(&scouts(EventKind::SightingRefreshed, Some(0), 61_500));
        assert_eq!(
            text,
            "A Survey scout of seat 0 refreshed a sighting 61500 ms old."
        );
        // One a scout carried home says the same; both its times are the
        // line's own, which only the feed's clock can say ([`with_times`]).
        let carried = pharmakos_sim::events::SightingLine {
            replaced_ms: 61_500,
            carried_ms: 5_000,
        };
        assert_eq!(
            event_text(&scouts(
                EventKind::SightingRefreshed,
                Some(0),
                carried.value()
            )),
            text
        );
    }

    /// M7's `sense2`: a second time is said only where it reads apart from the
    /// first. A look carried a quarter of a second may cross a whole second or
    /// not; one from before the Push is always said, however short before.
    #[test]
    fn a_second_time_is_said_only_where_it_reads_apart() {
        let times = |told: i32, seen: i32| super::ReportTimes {
            told: Ms::new(told),
            seen: Ms::new(seen),
            several: false,
        };
        let line = "A Survey scout of seat 0 found an enemy beacon.";
        for (both, said, on_the_line) in [
            // 250 ms inside one second, and 250 ms across one.
            (times(11_800, 11_550), "Reported at 11 s", false),
            (
                times(12_100, 11_850),
                "Reported at 12 s, seen at 11 s",
                true,
            ),
            (times(50, 0), "Reported at 0 s", false),
            (
                times(310_000, 220_000),
                "Reported at 5:10, seen at 3:40",
                true,
            ),
            (
                times(100, -50),
                "Reported at 0 s, seen just before the Push began",
                true,
            ),
            (
                times(100, -1_000),
                "Reported at 0 s, seen 1 s before the Push began",
                true,
            ),
        ] {
            assert_eq!(super::reported_times(both), said, "{both:?}");
            let expected = if on_the_line {
                format!("{line} {said}.")
            } else {
                line.to_owned()
            };
            assert_eq!(super::with_times(line, both), expected, "{both:?}");
        }
        assert_eq!(
            super::recap_found_late(times(11_800, 11_550), Some([4, 5, 6])),
            "Reported at 11 s: an enemy beacon at (4, 5, 6)."
        );
        let several = super::ReportTimes {
            several: true,
            ..times(100, -50)
        };
        assert_eq!(
            super::recap_refreshed_late(several, 2),
            "Reported at 0 s, the first seen just before the Push began: 2 sightings refreshed."
        );
    }

    /// And so for a beacon the seat remembers: how long ago it was told is said
    /// only where it reads apart from how long ago it was seen.
    #[test]
    fn a_remembered_beacon_says_when_it_was_told_only_where_that_reads_apart() {
        let at = pharmakos_proto::gp::v1::Voxel { x: 4, y: 5, z: 6 };
        let said = |age_ms, told_ms| {
            super::foreign_beacon_remembered("e_01", SeatId::new(1), at, age_ms, told_ms)
        };
        let once = "Not yours. Beacon e_01 is seat 1's, last seen at (4, 5, 6) 54 s ago.";
        assert_eq!(said(54_950, None), once);
        assert_eq!(said(54_950, Some(54_700)), once);
        assert_eq!(
            said(54_950, Some(53_950)),
            "Not yours. Beacon e_01 is seat 1's, last seen at (4, 5, 6) 54 s ago, reported 53 s \
             ago."
        );
    }

    /// Item 258: a killing shot names the firer by its kind, the victim by
    /// its kind and whose it was, and kills a commander where it destroys
    /// anything else; another seat's victim out of the firer's sight is not
    /// named, a firer whose row had gone is not named, and a value this
    /// build cannot read says so.
    #[test]
    fn a_killing_shot_names_the_firer_and_whose_the_victim_was() {
        use core::num::NonZeroU8;
        use pharmakos_sim::events::KillingShot;
        use pharmakos_sim::knowledge::AssetId;
        use pharmakos_sim::tables::{StructureId, StructureKind, UnitId, UnitKind};
        let sentry = AssetId::of_structure(StructureId::new(4)).expect("an id");
        let line = |victim: AssetId, victim_seat: u8, kind: Option<NonZeroU8>| {
            let mut told = event(
                EventKind::KillingShot,
                Some(0),
                KillingShot {
                    victim,
                    victim_seat: SeatId::new(victim_seat),
                    victim_kind: kind,
                    firer_kind: NonZeroU8::new(StructureKind::Sentry.id()),
                    victim_pursuing: false,
                    victim_attacking: false,
                }
                .value(),
            );
            told.subject = Some(sentry);
            killing_shot_line(&told, ShotSight::Seen)
        };
        let drone = AssetId::of_unit(UnitId::new(9)).expect("an id");
        assert_eq!(
            line(drone, 0, NonZeroU8::new(UnitKind::MiningDrone.id())),
            "Fire from seat 0's Sentry destroyed its own seat's mining drone."
        );
        assert_eq!(
            line(drone, 1, NonZeroU8::new(UnitKind::Commander.id())),
            "Fire from seat 0's Sentry killed another seat's commander."
        );
        let beacon = AssetId::of_beacon(pharmakos_sim::tables::BeaconId::new(2)).expect("an id");
        assert_eq!(
            line(beacon, 1, None),
            "Fire from seat 0's Sentry destroyed another seat's beacon."
        );
        assert_eq!(
            event_text(&event(EventKind::KillingShot, Some(0), -1)),
            "Fire from seat 0 destroyed something this build cannot read."
        );
        // Unseen: another seat's victim is not named, its own still is; and
        // `event_text` says every line unseen.
        let unseen = |victim: AssetId, victim_seat: u8, firer_kind: Option<NonZeroU8>| {
            let mut told = event(
                EventKind::KillingShot,
                Some(0),
                KillingShot {
                    victim,
                    victim_seat: SeatId::new(victim_seat),
                    victim_kind: NonZeroU8::new(UnitKind::Raider.id()),
                    firer_kind,
                    victim_pursuing: false,
                    victim_attacking: false,
                }
                .value(),
            );
            told.subject = Some(sentry);
            assert_eq!(
                event_text(&told),
                killing_shot_line(&told, ShotSight::Unseen)
            );
            killing_shot_line(&told, ShotSight::Unseen)
        };
        let sentry_kind = NonZeroU8::new(StructureKind::Sentry.id());
        assert_eq!(
            unseen(drone, 1, sentry_kind),
            "Fire from seat 0's Sentry destroyed something of another seat's, out of its sight."
        );
        assert_eq!(
            unseen(drone, 0, sentry_kind),
            "Fire from seat 0's Sentry destroyed its own seat's raider."
        );
        assert_eq!(
            unseen(drone, 0, None),
            "Fire from seat 0 destroyed its own seat's raider.",
            "a firer whose row had gone"
        );
        assert_eq!(
            unseen(drone, 0, NonZeroU8::new(200)),
            "Fire from seat 0 destroyed something this build cannot read."
        );
    }

    /// S2's `atk`: the Attack mandate's lines name the seat, and an ended
    /// attack says why.
    #[test]
    fn the_attack_lines_name_the_seat_and_the_reason() {
        assert_eq!(
            event_text(&event(EventKind::AttackLaunched, Some(0), 6)),
            "An Attack beacon of seat 0 launched its force of 6."
        );
        assert_eq!(
            event_text(&event(EventKind::AttackEnded, Some(1), 2)),
            "An Attack beacon of seat 1 ended its attack: it retreated."
        );
        assert_eq!(
            event_text(&event(EventKind::ChargePlanted, Some(0), 120)),
            "A raider of seat 0 planted a demolition charge."
        );
        assert_eq!(
            event_text(&event(EventKind::ChargeDetonated, Some(0), 4)),
            "A demolition charge of seat 0 cut a breach."
        );
        assert_eq!(
            event_text(&event(EventKind::ChargeLost, Some(2), 0)),
            "A demolition charge of seat 2 was lost before it was planted; it will never fire."
        );
    }

    /// S3's `lic`: the Ledger's licence lines name the licence, and a value no
    /// licence holds is said as its number.
    #[test]
    fn the_rote_lines_name_the_card_the_target_and_the_facing() {
        assert_eq!(
            event_text(&event(EventKind::RoteInstalled, Some(0), 1 | (7 << 8))),
            "The commander of seat 0 installed a rote of 1 card at a beacon."
        );
        assert_eq!(
            event_text(&event(EventKind::SentryTurned, Some(1), 3)),
            "A Sentry of seat 1 was turned to face west."
        );
        // Card 1, a scout (kind 6), of the Sentry's own seat and of another.
        assert_eq!(
            event_text(&event(
                EventKind::FiredOnCard,
                Some(0),
                1 | (6 << 8) | (1 << 24)
            )),
            "A Sentry of seat 0 fired on card 1 (motion in arc) at its own seat's scout."
        );
        assert_eq!(
            event_text(&event(
                EventKind::FiredOnCard,
                Some(0),
                1 | (5 << 8) | (1 << 16) | (1 << 24)
            )),
            "A Sentry of seat 0 fired on card 1 (motion in arc) at another seat's raider."
        );
    }

    /// M7: a mark or a shot on a structure or a Stake names it, and never
    /// reads its kind's id as a unit's.
    #[test]
    fn a_mark_or_a_shot_on_a_structure_names_the_structure() {
        use pharmakos_sim::events::{ChallengeRead, ContactKind};
        use pharmakos_sim::rote::Machine;
        use pharmakos_sim::tables::{SeatId, StructureKind};
        let mortar = ContactKind::Structure(StructureKind::Mortar);
        let marked = |contact| {
            let read = ChallengeRead {
                answered: false,
                contact,
                contact_seat: SeatId::new(1),
                machine: Machine::Structure(StructureKind::Sentry),
            };
            event_text(&event(EventKind::MarkPosted, Some(0), read.value()))
        };
        assert_eq!(
            marked(mortar),
            "A Sentry of seat 0 marked another seat's Mortar for its network."
        );
        assert_eq!(
            marked(ContactKind::Stake),
            "A Sentry of seat 0 marked another seat's Stake for its network."
        );
        let fired = |contact: ContactKind| {
            let value = 1
                | (1 << 16)
                | (4 << 24)
                | pharmakos_sim::events::machine_bits(
                    Machine::Structure(StructureKind::Mortar),
                    pharmakos_sim::events::FIRED_ON_CARD_MACHINE_SHIFT,
                )
                | contact.bits(
                    pharmakos_sim::events::FIRED_ON_CARD_KIND_SHIFT,
                    pharmakos_sim::events::FIRED_ON_CARD_CLASS_SHIFT,
                );
            event_text(&event(EventKind::FiredOnCard, Some(0), value))
        };
        for (contact, name) in [(mortar, "Mortar"), (ContactKind::Stake, "Stake")] {
            let line = fired(contact);
            assert!(
                line.starts_with("A Mortar of seat 0 fired on card 1 (")
                    && line.ends_with(&format!(") at another seat's {name}.")),
                "{line}"
            );
        }
    }

    /// Item 246: a Build target's wait says why in one sentence per reason,
    /// never whose or what another seat's building is; a target written on
    /// a claimed anchor says it was not written; and a reason this build
    /// does not name is said as such. `get_beacon`'s line closes with the
    /// same words.
    #[test]
    fn a_build_targets_wait_says_why() {
        use pharmakos_sim::mandate::TargetBlocked;
        let line = |reason: TargetBlocked| {
            event_text(&event(
                EventKind::BuildTargetBlocked,
                Some(0),
                i64::from(reason.id()) | (2 << 8),
            ))
        };
        assert_eq!(
            line(TargetBlocked::OtherBuildingOnColumn),
            "A Build target of seat 0 waits: something stands on its column, and one building \
             stands on a column."
        );
        assert_eq!(
            line(TargetBlocked::ColumnClaimed),
            "A Build target of seat 0 was not written: another Build target of the same seat \
             already holds that column (a wall, that anchor)."
        );
        for reason in TargetBlocked::ALL {
            let said = line(reason);
            assert!(
                said.ends_with('.') && said.contains(target_wait(reason)),
                "{said}"
            );
            assert!(
                !said.contains("seat 1") && !said.contains("seat 2"),
                "{said}"
            );
        }
        assert_eq!(
            event_text(&event(EventKind::BuildTargetBlocked, Some(0), 200)),
            "A Build target of seat 0 waits, for a reason this build does not name."
        );
        assert_eq!(
            target_waits_line("A Mortar at (1, 2, 3).", TargetBlocked::OutsideSphere),
            "A Mortar at (1, 2, 3). It waits: it lies outside its beacon's sphere as the sphere \
             stands now."
        );
    }

    #[test]
    fn the_licence_lines_name_the_licence() {
        assert_eq!(
            event_text(&event(EventKind::LicenceAwarded, Some(0), 1)),
            "The Ledger awarded seat 0 a licence: Resonance Spire."
        );
        assert_eq!(
            event_text(&event(EventKind::LicenceVoided, Some(1), 1)),
            "The Ledger voided seat 1's licence on its elimination: Resonance Spire."
        );
        assert_eq!(
            event_text(&event(EventKind::LicenceAwarded, Some(0), 99)),
            "The Ledger awarded seat 0 a licence: a licence this build does not name (code 99)."
        );
    }

    /// S4's slice 1, every gun from M3 (decisions-log item 301 (4)): the
    /// friendly-fire memo speaks of any gun and its blast, and says what the
    /// rules row says of the Keybearer, either way, in one line of single
    /// spaces.
    #[test]
    fn the_friendly_fire_memo_says_the_rules_row_of_the_keybearer() {
        assert_eq!(
            super::memo_friendly_fire(false),
            "Notice of fire. Your gun fired on your own. A gun's sensor reads motion, not \
             whose unit moves, and a shell hits everything in its blast. Give the gun a card \
             that waits for an answer, turn a Sentry away from the ground your units cross, or \
             keep your units clear of where it fires. No gun of yours fires on your Keybearer \
             or puts it in a blast."
        );
        let fires = super::memo_friendly_fire(true);
        assert!(
            fires.ends_with("of where it fires. Your guns fire on your Keybearer too."),
            "{fires}"
        );
        assert!(!fires.contains("  "), "{fires}");
    }

    /// S4's slice 1: the recap's Sentry line names the place, the card and
    /// the reading, and counts the gun's openings by whose unit it opened on.
    #[test]
    fn the_recaps_sentry_line_names_the_place_the_card_and_the_reading() {
        let line = |own, other| super::recap_sentry_fire(7, [362, 30, 36], 2, 1, own, other);
        let lead = "Your Sentry at (362, 30, 36) opened fire on card 2 (motion in arc)";
        assert_eq!(
            line(1, 0),
            format!("{lead} once, on one of your own units.")
        );
        assert_eq!(line(0, 1), format!("{lead} once, on another seat's unit."));
        assert_eq!(
            line(3, 0),
            format!("{lead} 3 times, each time on one of your own units.")
        );
        assert_eq!(
            line(0, 2),
            format!("{lead} twice, each time on another seat's unit.")
        );
        assert_eq!(
            line(5, 1),
            format!("{lead}, 5 times on your own units and once on other seats'.")
        );
        assert_eq!(
            super::recap_sentry_fire(7, [-4, 0, 7], 1, 1, 2, 2),
            "Your Sentry at (-4, 0, 7) opened fire on card 1 (motion in arc), twice on your own \
             units and twice on other seats'."
        );
        assert_eq!(line(0, 0), format!("{lead} at nothing."));
        // Every gun from M3: the line names its machine, and a machine this
        // build has no name for is said by its code.
        assert_eq!(
            super::recap_sentry_fire(0, [1, 2, 3], 1, 5, 0, 1),
            "Your core gun at (1, 2, 3) opened fire on card 1 (motion in reach) once, on \
             another seat's unit."
        );
        assert!(
            super::recap_sentry_fire(200, [1, 2, 3], 1, 5, 0, 1)
                .starts_with("Your gun this build does not name (code 200) at (1, 2, 3)"),
        );
    }

    /// A `fired_on_card` value's four bytes, as the sim lays them out; the
    /// fourth, the reading, is zero in a value written before S4's slice 2
    /// and read as motion in the arc.
    #[test]
    fn a_card_fires_value_is_read_byte_by_byte() {
        use pharmakos_sim::events::ContactKind;
        use pharmakos_sim::tables::{StructureKind, UnitKind};
        let value = 3 | (6 << 8) | (1 << 16) | (3 << 24);
        let fire = super::CardFire::of(value);
        let scout = Some(ContactKind::Unit(UnitKind::Scout));
        assert_eq!(
            (fire.card, fire.target, fire.target_seat, fire.reading),
            (3, scout, 1, 3)
        );
        // From M7 two bits above the machine say a structure or a Stake.
        let structure = StructureKind::from_id(6).map(ContactKind::Structure);
        assert!(structure.is_some(), "the scout's id names a structure too");
        assert_eq!(super::CardFire::of(value | (1 << 41)).target, structure);
        let stake = super::CardFire::of(3 | (1 << 16) | (1 << 42));
        assert_eq!(stake.target, Some(ContactKind::Stake));
        assert_eq!(super::CardFire::of(value | (3 << 41)).target, None);
        assert_eq!(
            super::CardFire::of(0),
            super::CardFire {
                card: 0,
                target: None,
                target_seat: 0,
                reading: 0,
                machine: Some(pharmakos_sim::rote::Machine::Structure(
                    pharmakos_sim::tables::StructureKind::Sentry
                )),
            }
        );
        assert!(super::reading_words(0).contains("code 0"));
        assert_eq!(super::reading_words(1), super::READING_MOTION_IN_ARC);
        assert_eq!(super::reading_words(3), super::READING_UNANSWERED_IN_ARC);
        assert_eq!(super::reading_words(9), super::READING_STRUCTURE_IN_SIGHT);
        assert!(super::reading_words(10).contains("code 10"));
    }

    /// S3's `gwr` (decision 4's copy): the first-licence memo says the rules
    /// table's vent count and the licence's name, in one line of single
    /// spaces.
    #[test]
    fn the_first_licence_memo_says_the_rules_count_and_the_licences_name() {
        let vents = |n| core::num::NonZeroU32::new(n).expect("a count");
        assert_eq!(
            super::memo_first_licence(vents(2), "Resonance Spire"),
            "Notice of licence. You ran Generators on two vents at settlement. You may now \
             queue a Resonance Spire at any of your beacons."
        );
        assert_eq!(
            super::memo_first_licence(vents(1), "Resonance Spire"),
            "Notice of licence. You ran Generators on one vent at settlement. You may now \
             queue a Resonance Spire at any of your beacons."
        );
        assert!(super::memo_first_licence(vents(12), "X").contains("on 12 vents at"));
    }

    /// S3's `gwr`: the recap's licence line names each licence, and says
    /// nothing when none was awarded.
    #[test]
    fn the_recaps_licence_line_names_each_award() {
        assert_eq!(super::licences_awarded(&[]), None);
        assert_eq!(
            super::licences_awarded(&["Resonance Spire"]).as_deref(),
            Some("Licence awarded: Resonance Spire.")
        );
        assert_eq!(
            super::licences_awarded(&["A", "B", "C"]).as_deref(),
            Some("Licences awarded: A, B and C.")
        );
        assert_eq!(
            super::licence_title(pharmakos_proto::gp::v1::Licence::Unspecified),
            None
        );
    }

    /// The review of #212 (its mutant M11): a licence is named by the title of
    /// the structure it unlocks, from plan-core's one table, so renaming the
    /// blueprint renames the licence everywhere the recap and the feed say it.
    #[test]
    fn a_licence_is_named_by_its_structures_blueprint_title() {
        for blueprint in pharmakos_plan_core::vocabulary::blueprints_by_slot() {
            assert_eq!(blueprint.licence, blueprint.kind.licence());
            let Some(licence) = blueprint.licence else {
                continue;
            };
            assert_eq!(super::licence_title(licence), Some(blueprint.title));
            assert_eq!(
                super::licences_awarded(&[blueprint.title]).as_deref(),
                Some(format!("Licence awarded: {}.", blueprint.title).as_str())
            );
        }
    }

    /// Every licence the schema names has a name in the player's words, and no
    /// two share one, so the recap and the feed can say any award.
    #[test]
    fn every_licence_the_schema_names_has_a_title_of_its_own() {
        let mut titles = Vec::new();
        for licence in pharmakos_proto::doctrine::Licence::ALL {
            let title = super::licence_title(licence.wire())
                .unwrap_or_else(|| panic!("{licence:?} has no title"));
            assert!(!titles.contains(&title), "{title} twice");
            titles.push(title);
        }
        assert_eq!(
            super::licence_title(pharmakos_proto::gp::v1::Licence::SensorSpire),
            Some("Sensor Spire")
        );
        assert_eq!(
            super::licence_title(pharmakos_proto::gp::v1::Licence::RadioMast),
            Some("Radio Mast")
        );
        assert_eq!(
            super::licence_title(pharmakos_proto::gp::v1::Licence::Unspecified),
            None
        );
    }

    /// S3's `probw`, item 6: the final recap's sentence of the awards that
    /// stand, for none, one and two.
    #[test]
    fn the_match_ends_sentence_names_every_award_that_stands() {
        assert_eq!(super::licences_standing(&[]), None);
        assert_eq!(
            super::licences_standing(&[(0, "Resonance Spire", 2)]).as_deref(),
            Some(
                "The licence that stands at the match's end: seat 0's Resonance Spire, from round 2."
            )
        );
        assert_eq!(
            super::licences_standing(&[(0, "Resonance Spire", 2), (1, "Resonance Spire", 3)])
                .as_deref(),
            Some(
                "The licences that stand at the match's end: seat 0's Resonance Spire, from \
                 round 2; seat 1's Resonance Spire, from round 3."
            )
        );
    }

    /// S2's `fire`: a wreck is nobody's, so its lines name no seat, and a
    /// unit's destruction names the seat it belonged to.
    #[test]
    fn a_wreck_names_nobody_and_a_destruction_names_its_seat() {
        let text = event_text(&event(EventKind::WreckLeft, None, 7));
        assert_eq!(text, "A wreck worth $ 7 was left.");
        let text = event_text(&event(EventKind::WreckBuried, None, 0));
        assert_eq!(
            text,
            "The ash buried the oldest wreck to make room for a new one."
        );
        let text = event_text(&event(EventKind::UnitDestroyed, Some(1), 5));
        assert_eq!(text, "A unit of seat 1 was destroyed.");
    }

    /// S2's `fall`: a collapsed region names nobody, and a fallen asset names
    /// its owner, or nobody for a ruin or a wreck.
    #[test]
    fn a_collapse_names_nobody_and_a_fallen_asset_names_its_owner() {
        let text = event_text(&event(EventKind::RegionCollapsed, None, 12));
        assert_eq!(text, "A region of 12 voxels collapsed.");
        let text = event_text(&event(EventKind::AssetFell, Some(2), 100));
        assert_eq!(
            text,
            "An asset of seat 2 fell, and 100 fall damage was filed against it."
        );
        let text = event_text(&event(EventKind::AssetFell, None, 0));
        assert_eq!(
            text,
            "An unclaimed asset fell, and 0 fall damage was filed against it."
        );
    }

    #[test]
    fn the_tally_sentence_counts_and_names_a_shared_kill() {
        assert_eq!(
            super::recap_tally(0, 0, 0, 0, false),
            "This match so far you destroyed no enemy assets and lost no assets."
        );
        assert_eq!(
            super::recap_tally(2, 1, 35, 1, false),
            "This match so far you destroyed 2 enemy assets, 1 of them a shared kill, worth $ 35, \
             and lost 1 asset."
        );
        assert_eq!(
            super::recap_tally(2, 0, 35, 0, false),
            "This match so far you destroyed 2 enemy assets, worth $ 35, and lost no assets."
        );
        assert_eq!(
            super::recap_tally(1, 1, 10, 0, false),
            "This match so far you destroyed 1 enemy asset, a shared kill, worth $ 10, and lost \
             no assets."
        );
        assert_eq!(
            super::recap_tally(3, 2, 60, 2, false),
            "This match so far you destroyed 3 enemy assets, 2 of them shared kills, worth $ 60, \
             and lost 2 assets."
        );
    }

    /// Item 155 (3) 7: once the match has ended its tally is the whole
    /// match's, and no longer "so far".
    #[test]
    fn the_tally_at_the_matchs_end_is_the_whole_matchs() {
        assert_eq!(
            super::recap_tally(0, 0, 0, 0, true),
            "In this match you destroyed no enemy assets and lost no assets."
        );
        assert_eq!(
            super::recap_tally(3, 2, 60, 2, true),
            "In this match you destroyed 3 enemy assets, 2 of them shared kills, worth $ 60, and \
             lost 2 assets."
        );
        assert!(!super::recap_tally(1, 0, 5, 1, true).contains("so far"));
    }

    #[test]
    fn a_clock_rounds_down_because_it_renders_a_fact() {
        assert_eq!(clock(Ms::new(0)), "0 s");
        assert_eq!(clock(Ms::new(1_999)), "1 s");
        assert_eq!(clock(Ms::new(180_000)), "3:00");
        assert_eq!(clock(Ms::new(185_400)), "3:05");
        assert_eq!(clock(Ms::new(-5)), "0 s", "never a negative clock");
    }

    #[test]
    fn a_count_agrees_with_itself() {
        assert_eq!(count(0, "beacon", "beacons"), "no beacons");
        assert_eq!(count(1, "beacon", "beacons"), "1 beacon");
        assert_eq!(count(7, "beacon", "beacons"), "7 beacons");
    }

    #[test]
    fn the_briefing_prose_carries_the_segment_from_its_argument() {
        let prose = briefing(MatchPhase::Lull, 1, 3, Ms::new(180_000), 1, 3);
        assert!(prose.contains("Round 1 of 3, the Lull"), "{prose}");
        assert!(prose.contains("runs 3:00"), "{prose}");
        assert!(prose.contains("1 beacon"), "{prose}");
        assert!(prose.contains("3 units"), "{prose}");
    }

    #[test]
    fn the_recap_says_whether_the_match_is_over() {
        assert!(recap(1, 3_600, None).ends_with("The match continues."));
        let ended = recap(3, 100, Some((MatchEndReason::RoundLimit, &[2])));
        assert!(ended.contains("round_limit"), "{ended}");
        assert!(
            ended.ends_with("The final audit names seat 2 the winner."),
            "{ended}"
        );
        let won = recap(3, 100, Some((MatchEndReason::LastSeatStanding, &[1])));
        assert!(won.contains("Seat 1 stands."), "{won}");
        let shared = recap(6, 100, Some((MatchEndReason::RoundLimit, &[0, 2])));
        assert!(
            shared.ends_with("The final audit ties seats 0 and 2 on every term: a shared win."),
            "the recap names every winner: {shared}"
        );
        let three = recap(6, 100, Some((MatchEndReason::NoSurvivor, &[0, 1, 2])));
        assert!(three.contains("seats 0, 1 and 2"), "{three}");
    }

    #[test]
    fn the_recap_reads_a_segment_end_or_says_there_is_none() {
        assert_eq!(
            recap(2, 6_000, None),
            "Round 2 ran 6000 ticks. The match continues."
        );
        assert_eq!(
            no_recap(true, None),
            "No round has ended yet. The match continues."
        );
        assert!(no_recap(false, None).starts_with("This match was resumed"));
    }

    #[test]
    fn the_settlement_and_shortfall_lines_name_the_seats_own_figures() {
        let line = settlement(113, 1, -10);
        assert!(line.contains("credited you $ 113"), "{line}");
        assert!(line.contains("at band 1 (-10 %)"), "{line}");
        assert!(settlement(137, 2, 10).contains("at band 2 (+10 %)"));
        assert!(
            line.contains("S4"),
            "the award fund is named as S4's: {line}"
        );
        assert_eq!(
            shortfall(&[String::from("b_02")], 4),
            "When the segment ended, b_02 was dark: draw outran supply, and the brownout shed \
             4 kW."
        );
        assert_eq!(
            shortfall(
                &[
                    String::from("b_01"),
                    String::from("b_02"),
                    String::from("b_04")
                ],
                12
            ),
            "When the segment ended, b_01, b_02 and b_04 were dark: draw outran supply, and the \
             brownout shed 12 kW."
        );
        assert_eq!(
            held_dark(&[String::from("b_05")], 2),
            "When the segment ended, b_05 was dark, though supply would cover draw with it lit: \
             during a Push a dark beacon relights at once if lighting it, with its guns armed, \
             costs the grid nothing, and otherwise waits until the grid, with it lit and its guns \
             armed, has at least 2 kW spare. Raising its priority can relight it sooner, \
             where beacons that then rank below it can go dark instead."
        );
        assert_eq!(
            held_dark(
                &[
                    String::from("b_01"),
                    String::from("b_02"),
                    String::from("b_05")
                ],
                2
            ),
            "When the segment ended, b_01, b_02 and b_05 were dark, though supply would cover \
             draw with them lit: during a Push a dark beacon relights at once if lighting it, \
             with its guns armed, costs the grid nothing, and otherwise waits until the grid, \
             with it lit and its guns armed, has at least 2 kW spare. Raising its priority can relight it sooner, \
             where beacons that then rank below it can go dark instead."
        );
        assert_eq!(
            short_unrelieved(&[String::from("b_01"), String::from("b_05")], 4),
            "When the segment ended, b_01 and b_05 were dark, and with every beacon lit, draw \
             would outrun supply by 4 kW."
        );
    }

    #[test]
    fn a_feed_loss_is_said_and_the_unbanded_settlement_says_why() {
        assert_eq!(
            feed_lost(7),
            "The event feed dropped 7 events this segment, so this recap may be missing some of \
             what happened."
        );
        let line = settlement_unbanded(95);
        assert!(line.contains("credited you $ 95"), "{line}");
        assert!(
            line.contains("event feed lost part of the settlement"),
            "{line}"
        );
    }

    #[test]
    fn the_recaps_step_failure_says_how_much_matched_and_keeps_the_feeds_words_otherwise() {
        use pharmakos_sim::interpreter::{StepFailed, StepFailure};
        let times = |count: usize| core::num::NonZeroUsize::new(count).expect("a count");
        let none_reachable = StepFailed::counted(StepFailure::NoTarget, 3).value();
        assert_eq!(
            recap_step_failed(none_reachable, times(1)),
            "A step found nothing: 3 matched, and your seat knew of no way to any."
        );
        assert_eq!(
            recap_step_failed(none_reachable, times(2)),
            "Twice, a step found nothing: 3 matched, and your seat knew of no way to any."
        );
        assert_eq!(
            recap_step_failed(none_reachable, times(4)),
            "4 times, a step found nothing: 3 matched, and your seat knew of no way to any."
        );
        // Nothing matched, or the step read no feature: the feed's words.
        let words = "A step failed (no_target): it found nothing: nothing matched what it named, \
                     or your seat knew of no way to what did.";
        assert_eq!(
            recap_step_failed(
                StepFailed::counted(StepFailure::NoTarget, 0).value(),
                times(1)
            ),
            words
        );
        assert_eq!(
            recap_step_failed(StepFailed::bare(StepFailure::NoTarget).value(), times(1)),
            words
        );
        // Another failure keeps its words, counted or not.
        assert_eq!(
            recap_step_failed(
                StepFailed::counted(StepFailure::IllegalSite, 1).value(),
                times(1)
            ),
            format!(
                "A step failed (illegal_site): {}.",
                failure_reason(StepFailure::IllegalSite)
            )
        );
        // The feed's own line does not say the count (`fog`'s words).
        assert!(!step_failed(none_reachable).contains("3 matched"));
        // A value that does not decode is said as its code.
        assert_eq!(
            recap_step_failed(10, times(1)),
            "A step failed with a failure this build does not name (code 10)."
        );
    }

    #[test]
    fn the_map_prose_and_the_standing_prose_say_what_they_know() {
        let prose = map_summary([384, 384, 64], Some("0x00000000ca5caded"), 2);
        assert!(prose.contains("384 by 384 by 64"), "{prose}");
        assert!(prose.contains("0x00000000ca5caded"), "{prose}");
        let withheld = map_summary([384, 384, 64], None, 2);
        assert_eq!(withheld, "The map is 384 by 384 by 64 voxels, for 2 seats.");
        assert_eq!(
            standing(2, Some((1, 2)), 412, false),
            "2 seats still standing. Your score is $ 412, which ranks you 1 of 2 on the final \
             audit's terms."
        );
        assert_eq!(
            standing(2, Some((1, 2)), 412, true),
            "2 seats still standing. Your score, as you were last told, is $ 412, which ranks you \
             1 of 2 on the final audit's terms."
        );
        assert!(standing(1, None, 0, false).contains("You are out of the match"));
    }

    #[test]
    fn a_one_step_seal_reads_one_route_step() {
        assert_eq!(
            event_text(&event(EventKind::PlanSealed, Some(0), 1)),
            "The playbook of seat 0 was sealed: 1 route step."
        );
        assert_eq!(
            event_text(&event(EventKind::PlanSealed, Some(0), 4)),
            "The playbook of seat 0 was sealed: 4 route steps."
        );
    }

    /// Item 139 (2) E and item 155 (3) 5: the seat is named, and the posture
    /// is said in the playbook prose's words, never its internal name.
    #[test]
    fn fallback_engaged_names_its_seat_and_says_its_posture_in_the_players_words() {
        for (id, posture) in [
            (1, "the commander holds at the place its playbook names"),
            (2, "the commander stays with the beacon its playbook names"),
            (3, "the commander patrols the waypoints its playbook names"),
        ] {
            let text = event_text(&event(EventKind::FallbackEngaged, Some(1), id));
            assert_eq!(
                text,
                format!("The route of seat 1 ended and its fallback took over: {posture}.")
            );
            for internal in ["code", "Hold", "Shadow", "Patrol"] {
                assert!(!text.contains(internal), "{text}");
            }
        }
    }

    /// Item 139 (2) F: steps and rules are numbered from 1, as the route and
    /// the rules are in the playbook's own prose.
    #[test]
    fn steps_and_rules_are_numbered_from_one() {
        assert_eq!(
            event_text(&event(EventKind::StepStarted, Some(0), 0)),
            "Step 1 started."
        );
        assert_eq!(
            event_text(&event(EventKind::StepCompleted, Some(0), 2)),
            "Step 3 completed."
        );
        assert_eq!(
            event_text(&event(EventKind::StepSkipped, Some(0), 0)),
            "Step 1 was skipped: its skip_if guard was true."
        );
        assert_eq!(
            event_text(&event(EventKind::RuleFired, Some(0), 0)),
            "Rule 1 fired."
        );
        assert_eq!(
            event_text(&event(EventKind::RowCommitted, Some(0), 0)),
            "Interface row 1 committed."
        );
        // The rule's resume in the playbook's words, never its code.
        for (id, words) in [
            (1, "the route carries on with the step it was on"),
            (2, "the route skips the step it was on"),
            (3, "the route jumps forward to the step the rule names"),
            (4, "the route ends and the fallback takes over"),
        ] {
            assert_eq!(
                event_text(&event(EventKind::RuleEnded, Some(0), id)),
                format!("A rule's body ended: {words}.")
            );
        }
        assert!(event_text(&event(EventKind::RuleEnded, Some(0), 9)).contains("code 9"));
        assert_eq!(
            event_text(&event(EventKind::StepStarted, Some(0), i64::MAX)),
            format!("Step at index {}, counted from 0, started.", i64::MAX),
            "an index past the last number is said as it is, never wrapped"
        );
    }

    /// A unit's kind inside a sentence is its label in lower case, so the
    /// view's label and the narrator's word never name two different things
    /// (decisions-log item 300 (3)).
    #[test]
    fn a_units_word_in_a_sentence_is_its_title_in_lower_case() {
        for kind in pharmakos_sim::tables::UnitKind::ALL {
            let (title, noun) = (super::unit_title(kind), super::unit_noun(kind));
            assert_eq!(noun, title.to_lowercase(), "{kind:?}");
            assert_ne!(noun, title, "{kind:?}'s word is lower-cased");
        }
    }

    /// A seat named by the doctrine Raider loses a raider: the seat's name
    /// keeps its capital and the unit's kind reads as an ordinary word (the
    /// owner's answer, decisions-log item 300 (3)).
    #[test]
    fn a_seat_named_as_a_unit_is_told_apart_from_its_unit() {
        use crate::caption::{Caption, Thing};
        let (you, them) = (SeatId::new(1), SeatId::new(0));
        let title = |_: SeatId| String::from("Raider");
        let lost = Caption::Lost {
            owner: them,
            what: Thing::Unit(super::unit_noun(pharmakos_sim::tables::UnitKind::Raider)),
            told_by: None,
        };
        assert_eq!(
            super::caption(lost, you, &title),
            "Raider's raider is down."
        );
    }

    /// Every caption in both readers' words: its owner's ("Your") and another
    /// seat's, titled or not (the watch pass's W4).
    #[test]
    fn a_caption_is_written_in_the_readers_own_words() {
        use crate::caption::{Caption, Thing};
        let (you, them) = (SeatId::new(1), SeatId::new(0));
        let title = |seat: SeatId| {
            if seat == them {
                String::from(super::SeatTitle::Easy.words())
            } else {
                super::untitled_seat(seat)
            }
        };
        let words = |caption: Caption, viewer: SeatId| super::caption(caption, viewer, &title);
        let lost = |what| Caption::Lost {
            owner: them,
            what,
            told_by: None,
        };
        assert_eq!(
            words(lost(Thing::Unit("raider")), you),
            "Easy's raider is down."
        );
        assert_eq!(
            words(lost(Thing::Unit("raider")), them),
            "Your raider is down."
        );
        assert_eq!(
            words(lost(Thing::Structure("Sentry")), you),
            "Easy's Sentry is destroyed."
        );
        assert_eq!(
            words(lost(Thing::Beacon), them),
            "Your beacon is destroyed."
        );
        assert_eq!(
            words(lost(Thing::Commander), you),
            "Easy's commander has fallen."
        );
        let finished = Caption::Finished {
            owner: you,
            what: "Sentry",
        };
        assert_eq!(words(finished, you), "Your Sentry is up.");
        assert_eq!(words(finished, them), "Seat 1's Sentry is up.");
        assert_eq!(
            words(Caption::Out { seat: you }, you),
            "You are out of the match."
        );
        assert_eq!(
            words(Caption::Out { seat: them }, you),
            "Easy is out of the match."
        );
        assert_eq!(
            words(Caption::Ended { winner: Some(you) }, you),
            "The match is over. You won."
        );
        assert_eq!(
            words(Caption::Ended { winner: Some(them) }, you),
            "The match is over. Easy won."
        );
        assert_eq!(
            words(Caption::Ended { winner: None }, you),
            "The match is over."
        );
        assert_eq!(
            super::titled_seat(&super::SeatTitle::Easy, SeatId::new(2), true),
            "Easy (Seat 2)",
            "two seats of one title are told apart"
        );
        assert_eq!(
            super::titled_seat(&super::SeatTitle::Easy, SeatId::new(2), false),
            "Easy"
        );
        let raider = pharmakos_plan_core::library::doctrine_text(
            "raider",
            &std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../library/doctrines/raider.jsonc"),
            )
            .expect("Raider's doctrine"),
        )
        .expect("Raider's doctrine is checked");
        let raider = super::SeatTitle::of_doctrine(&raider.checked);
        assert_eq!(raider.words(), "Raider", "the doctrine's title, as written");
        assert_eq!(super::titled_seat(&raider, SeatId::new(1), false), "Raider");
        assert_eq!(
            super::titled_seat(&raider, SeatId::new(1), true),
            "Raider (Seat 1)"
        );
    }

    /// A shot, a launch and a breach, in the reader's own words.
    #[test]
    fn a_shot_a_launch_and_a_breach_are_written_in_the_readers_words() {
        use crate::caption::{Caption, Thing};
        let (you, them) = (SeatId::new(1), SeatId::new(0));
        let title = |seat: SeatId| {
            if seat == them {
                String::from(super::SeatTitle::Easy.words())
            } else {
                super::untitled_seat(seat)
            }
        };
        let words = |caption: Caption, viewer: SeatId| super::caption(caption, viewer, &title);
        let downed = |firer, victim_seat, victim| Caption::Downed {
            firer,
            victim_seat,
            victim,
        };
        assert_eq!(
            words(downed(Some("Sentry"), them, Thing::Unit("raider")), you),
            "Your Sentry downed Easy's raider."
        );
        assert_eq!(
            words(downed(None, you, Thing::Unit("mining drone")), you),
            "Your fire downed your own mining drone."
        );
        assert_eq!(
            words(downed(Some("raider"), them, Thing::Commander), you),
            "Your raider killed Easy's commander."
        );
        assert_eq!(
            words(downed(Some("raider"), them, Thing::Beacon), you),
            "Your raider destroyed Easy's beacon."
        );
        assert_eq!(
            words(
                downed(Some("raider"), them, Thing::Structure("Generator")),
                you
            ),
            "Your raider destroyed Easy's Generator."
        );
        assert_eq!(
            words(
                Caption::Launched {
                    owner: you,
                    many: true
                },
                you
            ),
            "Your raiders are on their way."
        );
        assert_eq!(
            words(
                Caption::Launched {
                    owner: you,
                    many: false
                },
                you
            ),
            "Your raider is on its way."
        );
        assert_eq!(
            words(Caption::Breach { owner: them }, you),
            "Easy's charge cut a breach."
        );
    }

    #[test]
    fn capitalise_is_ascii_and_survives_an_empty_string() {
        assert_eq!(capitalise("seat 1"), "Seat 1");
        assert_eq!(capitalise(""), "");
    }

    #[test]
    fn every_step_failure_is_named_and_said_in_words() {
        use pharmakos_sim::interpreter::StepFailure;
        for failure in StepFailure::ALL {
            let line = event_text(&event(
                EventKind::StepFailed,
                Some(0),
                i64::from(failure.id()),
            ));
            assert!(line.contains(&format!("({})", failure.name())), "{line}");
            assert!(!line.contains("code"), "named, not numbered: {line}");
        }
        let unknown = event_text(&event(
            EventKind::StepFailed,
            Some(0),
            i64::from(StepFailure::RETIRED_NOT_OWN),
        ));
        assert!(unknown.contains("code 10"), "{unknown}");
    }

    /// The one-per-beacon rule is the Resonance Spire's alone, and the words
    /// say so: a Sensor Spire has no such limit.
    #[test]
    fn a_second_spire_is_refused_in_the_resonance_spires_name() {
        use pharmakos_sim::interpreter::StepFailure;
        assert_eq!(
            failure_reason(StepFailure::SpirePresent),
            "a Resonance Spire already stands or is going up at that beacon: one Resonance Spire \
             per beacon"
        );
    }

    #[test]
    fn a_counted_step_failure_reads_as_its_bare_reason() {
        // S1's `fog` put the candidate count on the event's value; the line's
        // words are unchanged by it (decisions-log item 134 (2) (a)).
        use pharmakos_sim::interpreter::{StepFailed, StepFailure};
        for failure in StepFailure::ALL {
            let bare = event_text(&event(
                EventKind::StepFailed,
                Some(0),
                StepFailed::bare(failure).value(),
            ));
            for matched in [0, 3, u32::MAX] {
                let counted = event_text(&event(
                    EventKind::StepFailed,
                    Some(0),
                    StepFailed::counted(failure, matched).value(),
                ));
                assert_eq!(counted, bare, "{failure:?} with {matched} matched");
            }
        }
        let bare = event_text(&event(
            EventKind::StepFailed,
            Some(0),
            i64::from(StepFailure::NoTarget.id()),
        ));
        assert_eq!(
            bare,
            "A step failed (no_target): it found nothing: nothing matched what it named, or \
             your seat knew of no way to what did. Its on_fail decided what came next.",
            "the words are the line's before the count"
        );
    }

    #[test]
    fn a_step_failed_value_that_does_not_decode_is_said_as_its_code() {
        use pharmakos_sim::interpreter::{StepFailed, StepFailure};
        let counted = StepFailed::counted(StepFailure::NoTarget, 3).value();
        for value in [-1, 1 << 9, 1 << 48, (3 << 16) | 2, counted | (1 << 12)] {
            let line = event_text(&event(EventKind::StepFailed, Some(0), value));
            assert!(
                line.contains(&format!("(code {value})")),
                "{value:#x}: {line}"
            );
        }
        assert_eq!(
            event_text(&event(EventKind::StepFailed, Some(0), 10)),
            "A step failed with a failure this build does not name (code 10). Its on_fail \
             decided what came next.",
            "the words are the line's before the count"
        );
    }

    #[test]
    fn own_fire_is_said_for_a_shot_and_for_a_blast() {
        use pharmakos_sim::events::OwnFire;
        use pharmakos_sim::rote::{Machine, Reading};
        use pharmakos_sim::tables::{StructureKind, UnitKind};
        let shot = OwnFire {
            card: 2,
            reading: Some(Reading::UnansweredInArc),
            target_kind: UnitKind::Raider.id(),
            own: 1,
            machine: Machine::Structure(StructureKind::Sentry),
        };
        assert_eq!(
            event_text(&event(EventKind::OwnFire, Some(0), shot.value())),
            "The Proving House at a Stake of seat 0 logged own fire. A Sentry of seat 0 fired on \
             card 2 (unanswered motion in arc) at its own seat's raider. Own fire is no mark \
             against the Stake."
        );
        let blast = OwnFire {
            card: 0,
            reading: None,
            target_kind: 0,
            own: 3,
            machine: Machine::Structure(StructureKind::Mortar),
        };
        assert_eq!(
            event_text(&event(EventKind::OwnFire, Some(0), blast.value())),
            "The Proving House at a Stake of seat 0 logged own fire. A Mortar of seat 0 hit three \
             of its own seat's assets in a shell's blast. Own fire is no mark against the Stake."
        );
        assert!(
            event_text(&event(EventKind::OwnFire, Some(0), -1)).contains("(code -1)"),
            "a value that does not decode is said as its code"
        );
    }

    #[test]
    fn this_round_says_each_covering_step_or_nothing() {
        use super::{RoundRead, this_round};
        assert_eq!(this_round(&[]), None);
        assert_eq!(
            this_round(&[RoundRead::Places {
                step: 0,
                x: 150,
                y: 20,
                dollars: 60
            }]),
            Some(String::from(
                "This round: step 1 places a new beacon near (150, 20), $ 60."
            ))
        );
        assert_eq!(
            this_round(&[
                RoundRead::NoneCoverable {
                    step: 1,
                    kind: "vent"
                },
                RoundRead::NoneReachable {
                    step: 2,
                    matched: 3
                },
                RoundRead::NothingMatches {
                    step: 3,
                    kind: "seam"
                },
                RoundRead::Fails {
                    step: 4,
                    failure: "commander_dead"
                },
            ]),
            Some(String::from(
                "This round: step 2 finds no vent you can cover; step 3 finds nothing to cover: \
                 3 matched, and your seat knows of no way to any; step 4 finds no seam to cover; step 5 fails \
                 `commander_dead` before it reads the map."
            ))
        );
    }
}
