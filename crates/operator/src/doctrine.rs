// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later AND (MIT OR Apache-2.0)

//! The Steward's doctrine (`gp.v1.Doctrine`; decisions-log item 290 (1); S4's
//! plan, section 8.4): checked once, when a seat is given it, into a
//! [`Steward`] the operator reads every Lull.
//!
//! A doctrine is the list of cards a Steward plays a round by: each card a
//! reading of what the seat is told and a play, an engine word written once
//! in Rust ([`crate::compose`], [`crate::sentry`], [`crate::network`]). The
//! doctrine holds no weight and no breadth: those are the mind's
//! ([`crate::tuning`], [`crate::easy`]). The check is the schema's
//! ([`pharmakos_proto::doctrine::check`], which the library's reader and
//! the gateway call too, so a doctrine one takes the others take); a [`Steward`] is made only from a checked doctrine or as Easy's
//! own, so a doctrine no check took is never played. This module reads the
//! checked cards into each round's claims, and [`crate::easy`] plays them.
//!
//! # The engine's rules a doctrine cannot change (decided; the owner can
//! veto)
//!
//! A doctrine reorders and gates the plays; the composition's own rules stay
//! the engine's, as they are Easy's today ([`crate::compose`], "One
//! ranking"): one post a round, one template a round (the first goal's), one
//! stepping stone a round, every walk sharing them, and no candidate offered
//! to two walks. And one machine of each kind at the core, which the check
//! holds.
//!
//! This file restates `library/doctrines/easy.jsonc` in [`Steward::easy`],
//! which a test holds equal to the file, so it carries the library's licence
//! beside the game's (`docs/LICENSING.md`, "A file that quotes `library/`").

use pharmakos_proto::doctrine::{
    Card, Checked, Choose, Compare, Entry, Goal, Grade, Gun, HouseSite, Line, Lone, Member, Op,
    Play, PoolOrder, Reading, ScanSite, SpireKind,
};
pub use pharmakos_proto::doctrine::{DoctrineError, Place};
use pharmakos_proto::gp::v1::Doctrine;

/// A doctrine, checked: what the operator plays a round by. Made only from a
/// [`Checked`] doctrine, which only the schema's check makes, or as Easy's
/// own ([`Steward::easy`]), which a test holds to the library's file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Steward {
    id: String,
    title: String,
    note: String,
    cards: Vec<Entry>,
}

impl Steward {
    /// Check `doctrine` into a Steward ([`pharmakos_proto::doctrine::check`]).
    ///
    /// # Errors
    ///
    /// The first [`DoctrineError`] the doctrine holds.
    pub fn of(doctrine: &Doctrine) -> Result<Steward, DoctrineError> {
        pharmakos_proto::doctrine::check(doctrine).map(Steward::checked)
    }

    /// The Steward of a doctrine already checked: the library's reader
    /// answers one ([`pharmakos_proto::doctrine::Checked`]).
    #[must_use]
    pub fn checked(checked: Checked) -> Steward {
        let (id, title, note, cards) = checked.into_parts();
        Steward {
            id,
            title,
            note,
            cards,
        }
    }

    /// Easy's own doctrine, as `library/doctrines/easy.jsonc` writes it (this
    /// module's `easy_is_the_librarys_doctrine` holds the file to this): the
    /// Spire; the Survey post, a card of its own ahead of the pool, so a seat
    /// that has been told of no enemy sends scouts out first (M7's
    /// `sense3-scouts`; `docs/design/sensing.md`, section 7); one pool of the
    /// guard post, the raid, the seams, the vents, the taps and the stepping
    /// stone, by worth over time;
    /// the Sentry at the core on `sentry.basic`, and on `sentry.kin` once it
    /// is vouched; the core's vouch; the core's pledge (M4's `ladder2`;
    /// decisions-log item 322); the network; and the guns at the core, each
    /// kind on its basic rote and on its kin-mark rote once the core is
    /// vouched (M3's `gun3`; decisions-log item 306). Played by Easy's mind,
    /// it was Easy as it was built before doctrines (S4's plan, section 8.4:
    /// no chain moved); the guns' card is the first it gained since, and the
    /// pledge the second. M5's `study3` gave it the third and fourth: a
    /// Proving House on the judgement line at its quietest vouched Stake once
    /// its own fire has hit its own, and the countersign at every bench; and
    /// its guns stand down once the core is vouched, until the seat holds
    /// arming, when they take the armed rote (`docs/design/study.md`, section
    /// 6.4).
    #[must_use]
    pub fn easy() -> Steward {
        let card = |card: usize, label: &str, play: Play| Card {
            place: Place { card, member: None },
            label: label.to_owned(),
            when: Reading::Always,
            play,
        };
        let pooled = |member: usize, label: &str, goal: Goal| Member {
            place: Place {
                card: 3,
                member: Some(member),
            },
            label: label.to_owned(),
            when: Reading::Always,
            goal,
        };
        Steward {
            id: String::from("easy"),
            title: String::from("Easy"),
            note: String::from(
                "Builds, guards and raids by what is worth the time; raises a Sentry, \
                 vouches for its core and pledges it for the Stakes around it; raises a \
                 Proving House once its own fire hits its own.",
            ),
            cards: vec![
                Entry::Play(card(1, "the Spire", Play::Spire(SpireKind::Resonance))),
                Entry::Play(card(2, "send scouts", Play::Lone(Lone::Survey))),
                Entry::Pool {
                    place: Place {
                        card: 3,
                        member: None,
                    },
                    label: String::from("what is worth the time"),
                    when: Reading::Always,
                    order: PoolOrder::BestWorthForTime,
                    cards: vec![
                        pooled(1, "guard the core", Goal::Guard),
                        pooled(2, "raid", Goal::Raid),
                        pooled(3, "cover seams", Goal::CoverSeam),
                        pooled(4, "cover vents", Goal::CoverVent),
                        pooled(5, "tap vents", Goal::Tap),
                        pooled(6, "step out", Goal::Stone),
                    ],
                },
                Entry::Play(card(
                    4,
                    "a home Sentry",
                    Play::Sentry(vec![
                        (Grade::Unkeyed, String::from("sentry.basic")),
                        (Grade::Vouched, String::from("sentry.kin")),
                    ]),
                )),
                Entry::Play(card(5, "trust the core", Play::Vouch)),
                Entry::Play(card(6, "pledge the core", Play::Underwrite)),
                Entry::Play(card(7, "the network", Play::Network)),
                Entry::Play(card(8, "arm the guns", Play::Guns(easys_guns()))),
                Entry::Play(Card {
                    place: Place {
                        card: 9,
                        member: None,
                    },
                    label: String::from("prove after own fire"),
                    when: Reading::OwnFire(Compare {
                        op: Op::Ge,
                        value: 1,
                    }),
                    play: Play::House {
                        site: HouseSite::QuietestVouched,
                        line: Line::Judgement,
                    },
                }),
                Entry::Play(card(10, "countersign", Play::Scan(ScanSite::Benches))),
                Entry::Play(Card {
                    place: Place {
                        card: 11,
                        member: None,
                    },
                    label: String::from("clear doubt"),
                    when: Reading::StakeInDoubt,
                    play: Play::Scan(ScanSite::Doubted),
                }),
            ],
        }
    }

    /// Whether a card of the doctrine reads the last Push's own fire: a round
    /// whose briefing does not tell it then says so ([`crate::Played`]).
    #[must_use]
    pub fn reads_own_fire(&self) -> bool {
        let own_fire = |reading: &Reading| matches!(reading, Reading::OwnFire(_));
        self.cards.iter().any(|entry| match entry {
            Entry::Play(card) => own_fire(&card.when),
            Entry::Pool { when, cards, .. } => {
                own_fire(when) || cards.iter().any(|member| own_fire(&member.when))
            }
        })
    }

    /// The doctrine's id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Its title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Its note.
    #[must_use]
    pub fn note(&self) -> &str {
        &self.note
    }

    /// Every rote the doctrine names, with the machine it names it for
    /// (`gp.v1.Rote.machine`), in card order and, within a card, in the
    /// card's order: what a reader beside the library holds to the rotes it
    /// ships for each machine.
    #[must_use]
    pub fn rotes(&self) -> Vec<(&'static str, &str)> {
        let mut named = Vec::new();
        for entry in &self.cards {
            match entry {
                Entry::Play(Card {
                    play: Play::Sentry(rotes),
                    ..
                }) => named.extend(
                    rotes
                        .iter()
                        .map(|(_, rote)| (crate::sentry::SENTRY_BLUEPRINT, rote.as_str())),
                ),
                Entry::Play(Card {
                    play: Play::Guns(guns),
                    ..
                }) => {
                    for (gun, rotes) in guns {
                        named.extend(rotes.iter().map(|(_, rote)| (gun.machine(), rote.as_str())));
                    }
                }
                Entry::Play(_) | Entry::Pool { .. } => {}
            }
        }
        named
    }

    /// The card a goal of `kind` that the advisor ranked by worth over time
    /// comes from this round, by its name
    /// ([`pharmakos_proto::doctrine::card_name`]: `2.4, "cover seams"`): the
    /// first card in list order, a pool's cards in their pool's place, whose
    /// reading holds (and its pool's), that offers `kind` and that ranks its
    /// candidates by worth over time as the advisor does (a pool, or a lone
    /// card whose chooser is worth over time or that takes none). A lone card
    /// that chooses the nearest or the richest would fund another goal than
    /// the advisor's, so it is not named. `None` when no such card holds, so
    /// a suggestion no card gave names none.
    pub(crate) fn card_for(&self, kind: Kind, reads: impl Fn(Reading) -> bool) -> Option<String> {
        let by_worth = |lone: &Lone| match lone {
            Lone::Guard | Lone::Survey | Lone::Raid => true,
            Lone::CoverSeam(choose)
            | Lone::CoverVent(choose)
            | Lone::Tap(choose)
            | Lone::Stone(choose) => *choose == Choose::BestWorthForTime,
        };
        self.cards
            .iter()
            .find_map(|entry| match entry {
                Entry::Play(Card {
                    place,
                    label,
                    when,
                    play: Play::Lone(lone),
                }) if Kind::of(lone.goal()) == kind && by_worth(lone) && reads(*when) => {
                    Some((*place, label))
                }
                Entry::Play(_) => None,
                Entry::Pool { when, cards, .. } => cards
                    .iter()
                    .filter(|_| reads(*when))
                    .find(|member| Kind::of(member.goal) == kind && reads(member.when))
                    .map(|member| (member.place, &member.label)),
            })
            .map(|(place, label)| pharmakos_proto::doctrine::card_name(place, label).into_string())
    }

    /// What the Steward plays this round, every card's reading read by
    /// `reads` (true when the reading holds for the seat now).
    pub(crate) fn round(&self, reads: impl Fn(Reading) -> bool) -> Round {
        let mut round = Round::default();
        for entry in &self.cards {
            match entry {
                Entry::Play(card) => {
                    if reads(card.when) {
                        round.take(card);
                    }
                }
                Entry::Pool {
                    when, order, cards, ..
                } => {
                    if !reads(*when) {
                        continue;
                    }
                    let kinds = cards
                        .iter()
                        .filter(|member| reads(member.when))
                        .fold(Kinds::default(), |kinds, member| {
                            kinds.with(Kind::of(member.goal))
                        });
                    if !kinds.is_empty() {
                        round.kinds = round.kinds.union(kinds);
                        round.claims.push(Claim::Walk(Walk {
                            kinds,
                            order: match order {
                                PoolOrder::BestWorthForTime => Order::BestWorthForTime,
                            },
                            one: false,
                        }));
                        // Each kind's card: the first of the pool's true
                        // cards that offers it, as the walk takes it.
                        let mut by_kind: Vec<(Kind, String)> = Vec::new();
                        for member in cards.iter().filter(|member| reads(member.when)) {
                            let kind = Kind::of(member.goal);
                            if by_kind.iter().all(|(held, _)| *held != kind) {
                                by_kind.push((kind, named(member.place, &member.label)));
                            }
                        }
                        round.by.push(ClaimCard::ByKind(by_kind));
                    }
                }
            }
        }
        round
    }
}

/// Easy's guns at the core, each kind's rotes by the grade they ask for: its
/// basic rote until the core is vouched, then holding fire until the seat
/// holds arming, then the armed rote.
fn easys_guns() -> Vec<(Gun, Vec<(Grade, String)>)> {
    [Gun::Core, Gun::Autocannon, Gun::Mortar]
        .into_iter()
        .map(|gun| {
            let stand_down = format!("{}.stand_down", gun.machine());
            let armed = format!("{}.armed", gun.machine());
            (
                gun,
                vec![
                    (Grade::Unkeyed, String::from(gun.basic())),
                    (Grade::Vouched, stand_down),
                    (Grade::Vouched, armed),
                ],
            )
        })
        .collect()
}

/// What a Steward plays in one round ([`Steward::round`]): the claims on the
/// round's one purse, in card order, and what else its true cards ask.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Round {
    /// The claims, in the order they are funded.
    pub(crate) claims: Vec<Claim>,
    /// Every kind of goal some walk takes: what the round enumerates.
    pub(crate) kinds: Kinds,
    /// The Sentry's rotes by grade, when a true card raises one.
    pub(crate) sentry: Option<Vec<(Grade, String)>>,
    /// Whether a true card vouches for the core.
    pub(crate) vouch: bool,
    /// Whether a true card writes the network.
    pub(crate) network: bool,
    /// Whether a true card underwrites the core (M4's `sur3`).
    pub(crate) underwrite: bool,
    /// The guns' rotes by kind and grade, when a true card arms them.
    pub(crate) guns: Option<Vec<Armed>>,
    /// The card each claim comes from, in `claims`' order: what a Steward's
    /// draft names beside each part it writes (M4's `draft1`).
    pub(crate) by: Vec<ClaimCard>,
    /// The card that arms the guns, by its name, when one does.
    pub(crate) guns_card: Option<String>,
    /// The card that writes the network, by its name, when one does.
    pub(crate) network_card: Option<String>,
    /// The card that underwrites the core, by its name, when one does.
    pub(crate) underwrite_card: Option<String>,
    /// Each true `raise_house` card, in list order (M5's `study3`): the
    /// round composes the first whose House may be written
    /// ([`crate::house`]).
    pub(crate) houses: Vec<crate::house::HouseCard>,
    /// Where the scans go, when a true card scans (M5's `study3`).
    pub(crate) scan: Option<crate::house::CountersignSite>,
    /// The card that scans, by its name, when one does.
    pub(crate) scan_card: Option<String>,
    /// The card that scans the Stakes in doubt the route passes, by its
    /// name, when a true one does (M6's `tamp3`; [`crate::tamper`]).
    pub(crate) doubt_card: Option<String>,
    /// The card that strips an enemy Sentry, by its name, when a true one
    /// does (M6's `tamp3`).
    pub(crate) strip_card: Option<String>,
}

/// The card a claim on the round's purse comes from, by its name
/// ([`pharmakos_proto::doctrine::card_name`]: `2.4, "cover seams"`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum ClaimCard {
    /// One card: a Spire's, the Sentry's, or a lone card's walk.
    One(String),
    /// A pool's walk: for each kind it takes, the first of its true cards
    /// that offers that kind.
    ByKind(Vec<(Kind, String)>),
}

impl ClaimCard {
    /// The card behind a goal of `kind` this claim funded; a lone card's
    /// whatever the kind.
    pub(crate) fn of(&self, kind: Option<Kind>) -> Option<&str> {
        match (self, kind) {
            (ClaimCard::One(name), _) => Some(name),
            (ClaimCard::ByKind(cards), Some(kind)) => cards
                .iter()
                .find(|(held, _)| *held == kind)
                .map(|(_, name)| name.as_str()),
            (ClaimCard::ByKind(_), None) => None,
        }
    }
}

/// A card's name, as a draft and a suggestion name it.
fn named(place: Place, label: &str) -> String {
    pharmakos_proto::doctrine::card_name(place, label).into_string()
}

/// One kind of gun an `arm_guns` card arms, with its rote at each grade it
/// lists, lowest first.
pub(crate) type Armed = (Gun, Vec<(Grade, String)>);

impl Round {
    /// Take one true card's play in its card's place.
    fn take(&mut self, card: &Card) {
        let name = || named(card.place, &card.label);
        match &card.play {
            Play::Spire(kind) => {
                self.claims.push(Claim::Spire(*kind));
                self.by.push(ClaimCard::One(name()));
            }
            Play::Sentry(rotes) => {
                self.sentry = Some(rotes.clone());
                self.claims.push(Claim::Sentry);
                self.by.push(ClaimCard::One(name()));
            }
            Play::Vouch => self.vouch = true,
            Play::Network => {
                self.network = true;
                self.network_card = Some(name());
            }
            Play::Guns(guns) => {
                self.guns = Some(guns.clone());
                self.guns_card = Some(name());
            }
            Play::Underwrite => {
                self.underwrite = true;
                self.underwrite_card = Some(name());
            }
            Play::House { site, line } => {
                self.houses.push(crate::house::HouseCard {
                    site: *site,
                    line: *line,
                    card: name(),
                });
                self.claims.push(Claim::House(*line));
                self.by.push(ClaimCard::One(name()));
            }
            Play::Scan(site) => {
                let site = match site {
                    ScanSite::Core => crate::house::CountersignSite::Core,
                    ScanSite::Benches => crate::house::CountersignSite::Benches,
                    ScanSite::Doubted => {
                        self.doubt_card = Some(name());
                        return;
                    }
                };
                self.scan = Some(site);
                self.scan_card = Some(name());
            }
            Play::StripSentry => self.strip_card = Some(name()),
            Play::Lone(lone) => {
                let order = match lone {
                    Lone::CoverSeam(choose)
                    | Lone::CoverVent(choose)
                    | Lone::Tap(choose)
                    | Lone::Stone(choose) => Order::of(*choose),
                    // The schema gives these no chooser: each funds the best
                    // of its candidates by worth over time.
                    Lone::Guard | Lone::Survey | Lone::Raid => Order::BestWorthForTime,
                };
                let kinds = Kinds::default().with(Kind::of(lone.goal()));
                self.kinds = self.kinds.union(kinds);
                self.claims.push(Claim::Walk(Walk {
                    kinds,
                    order,
                    one: true,
                }));
                self.by.push(ClaimCard::One(name()));
            }
        }
    }
}

/// One claim on the round's purse.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Claim {
    /// This Spire at the core.
    Spire(SpireKind),
    /// A walk over the candidates of some kinds of goal.
    Walk(Walk),
    /// The Sentry at the core.
    Sentry,
    /// A Proving House on this line (M5's `study3`): funded when the round's
    /// House is on it ([`crate::house`]).
    House(Line),
}

/// A walk ([`crate::compose`]'s "One ranking") over the candidates of
/// `kinds`, ranked by `order`; a lone card's walk funds at most `one` goal.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Walk {
    /// The kinds of goal it takes.
    pub(crate) kinds: Kinds,
    /// How it ranks them.
    pub(crate) order: Order,
    /// Whether it funds one goal at most: a card outside a pool.
    pub(crate) one: bool,
}

/// How a walk ranks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Order {
    /// Worth over time, as Easy ranks.
    BestWorthForTime,
    /// The soonest reached.
    Nearest,
    /// The richest, then the soonest reached.
    Richest,
}

impl Order {
    /// The walk's order for a card's chooser.
    const fn of(choose: Choose) -> Order {
        match choose {
            Choose::Nearest => Order::Nearest,
            Choose::Richest => Order::Richest,
            Choose::BestWorthForTime => Order::BestWorthForTime,
        }
    }
}

/// A kind of goal a walk takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    /// The guard post.
    Guard,
    /// The Survey post.
    Survey,
    /// A raid.
    Raid,
    /// A Mine beacon on a seam.
    Mine,
    /// A Build beacon on a vent.
    Generator,
    /// A tap.
    Tap,
    /// A stepping stone.
    Stone,
}

impl Kind {
    /// The kind of goal a play offers.
    const fn of(goal: Goal) -> Kind {
        match goal {
            Goal::Guard => Kind::Guard,
            Goal::Survey => Kind::Survey,
            Goal::Raid => Kind::Raid,
            Goal::CoverSeam => Kind::Mine,
            Goal::CoverVent => Kind::Generator,
            Goal::Tap => Kind::Tap,
            Goal::Stone => Kind::Stone,
        }
    }

    const fn bit(self) -> u8 {
        match self {
            Kind::Guard => 1,
            Kind::Survey => 1 << 1,
            Kind::Raid => 1 << 2,
            Kind::Mine => 1 << 3,
            Kind::Generator => 1 << 4,
            Kind::Tap => 1 << 5,
            Kind::Stone => 1 << 6,
        }
    }
}

/// A set of [`Kind`]s.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Kinds {
    bits: u8,
}

impl Kinds {
    /// This set and `kind`.
    #[must_use]
    pub(crate) const fn with(self, kind: Kind) -> Kinds {
        Kinds {
            bits: self.bits | kind.bit(),
        }
    }

    /// Both sets.
    #[must_use]
    pub(crate) const fn union(self, other: Kinds) -> Kinds {
        Kinds {
            bits: self.bits | other.bits,
        }
    }

    /// Whether `kind` is in the set.
    #[must_use]
    pub(crate) const fn holds(self, kind: Kind) -> bool {
        self.bits & kind.bit() != 0
    }

    /// Whether the set is empty.
    #[must_use]
    pub(crate) const fn is_empty(self) -> bool {
        self.bits == 0
    }

    /// Every kind.
    #[must_use]
    pub(crate) const fn all() -> Kinds {
        Kinds { bits: 0x7f }
    }
}

#[cfg(test)]
mod tests {
    use super::{Claim, Gun, Kind, Kinds, Order, Reading, SpireKind, Steward, Walk};
    use pharmakos_proto::gp::v1::Doctrine;

    /// The library's `easy.jsonc`, its whole-line comments left out, since
    /// this crate reads no JSONC.
    fn library_easy() -> Doctrine {
        let text = include_str!("../../../library/doctrines/easy.jsonc");
        let json: Vec<&str> = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        pharmakos_proto::json::decode(&json.join("\n")).expect("Easy's doctrine decodes")
    }

    /// A doctrine from its cards' JSON.
    fn doctrine(cards: &str) -> Steward {
        let text = format!(
            "{{\"schema_version\": {{\"major\": 1}}, \"id\": \"t\", \"title\": \"T\", \
             \"cards\": [{cards}]}}"
        );
        let decoded: Doctrine = pharmakos_proto::json::decode(&text).expect("decodes");
        Steward::of(&decoded).expect("checked")
    }

    fn walk(kinds: &[Kind], order: Order, one: bool) -> Claim {
        Claim::Walk(Walk {
            kinds: kinds
                .iter()
                .fold(Kinds::default(), |all, kind| all.with(*kind)),
            order,
            one,
        })
    }

    /// Easy's doctrine in code and in the library are one doctrine.
    #[test]
    fn easy_is_the_librarys_doctrine() {
        assert_eq!(Steward::of(&library_easy()), Ok(Steward::easy()));
        assert_eq!(
            Steward::easy().rotes(),
            [
                ("sentry", "sentry.basic"),
                ("sentry", "sentry.kin"),
                ("core", "core.basic"),
                ("core", "core.stand_down"),
                ("core", "core.armed"),
                ("autocannon", "autocannon.basic"),
                ("autocannon", "autocannon.stand_down"),
                ("autocannon", "autocannon.armed"),
                ("mortar", "mortar.basic"),
                ("mortar", "mortar.stand_down"),
                ("mortar", "mortar.armed"),
            ]
        );
    }

    /// Easy's round: the Spire; the Survey post on its own (M7's
    /// `sense3-scouts`); one walk over every other kind by worth over time;
    /// the Sentry; with the vouch, the pledge and the network; then, from
    /// M5's `study3`, a Proving House on the judgement line and the scans.
    #[test]
    fn easys_round_is_easy_as_built() {
        let round = Steward::easy().round(|_| true);
        assert_eq!(
            round.claims,
            vec![
                Claim::Spire(SpireKind::Resonance),
                walk(&[Kind::Survey], Order::BestWorthForTime, true),
                walk(
                    &[
                        Kind::Guard,
                        Kind::Raid,
                        Kind::Mine,
                        Kind::Generator,
                        Kind::Tap,
                        Kind::Stone,
                    ],
                    Order::BestWorthForTime,
                    false,
                ),
                Claim::Sentry,
                Claim::House(pharmakos_proto::doctrine::Line::Judgement),
            ]
        );
        assert_eq!(round.kinds, Kinds::all());
        assert_eq!(round.scan, Some(crate::house::CountersignSite::Benches));
        assert!(round.doubt_card.is_some(), "Easy clears doubt on its way");
        assert_eq!(round.strip_card, None, "Easy never tampers");
        assert!(round.vouch && round.network);
        assert!(round.underwrite, "Easy pledges its core (item 322)");
        assert_eq!(round.sentry.map(|rotes| rotes.len()), Some(2));
        assert_eq!(
            round
                .guns
                .map(|guns| guns.iter().map(|(gun, _)| *gun).collect::<Vec<_>>()),
            Some(vec![Gun::Core, Gun::Autocannon, Gun::Mortar])
        );
    }

    /// Each card is read by its own reading; a false pool reads none of its
    /// cards, and a pool whose cards are all false makes no walk.
    #[test]
    fn a_card_plays_only_while_its_reading_holds() {
        let steward = doctrine(
            r#"{"when": {"threat_at_core": {}}, "play": {"guard_core": {}}},
               {"when": {"always": {}}, "pool": {"order": "BEST_WORTH_FOR_TIME", "cards": [
                 {"when": {"sightings_stale": {}}, "play": {"survey_post": {}}},
                 {"when": {"always": {}}, "play": {"raid": {"target": "FRESH_OR_LAST_SEEN"}}}]}},
               {"when": {"sightings_stale": {}}, "pool": {"order": "BEST_WORTH_FOR_TIME", "cards": [
                 {"when": {"always": {}}, "play": {"tap_vent": {}}}]}},
               {"when": {"always": {}}, "pool": {"order": "BEST_WORTH_FOR_TIME", "cards": [
                 {"when": {"threat_at_core": {}}, "play": {"cover_vent": {}}}]}}"#,
        );
        let calm = steward.round(|reading| reading == Reading::Always);
        assert_eq!(
            calm.claims,
            vec![walk(&[Kind::Raid], Order::BestWorthForTime, false)]
        );
        assert_eq!(calm.kinds, Kinds::default().with(Kind::Raid));
        assert!(calm.sentry.is_none() && !calm.vouch && !calm.network);

        let all = steward.round(|_| true);
        assert_eq!(
            all.claims,
            vec![
                walk(&[Kind::Guard], Order::BestWorthForTime, true),
                walk(&[Kind::Survey, Kind::Raid], Order::BestWorthForTime, false),
                walk(&[Kind::Tap], Order::BestWorthForTime, false),
                walk(&[Kind::Generator], Order::BestWorthForTime, false),
            ]
        );
    }

    /// A goal's card is the first true card in list order that offers its
    /// kind, named as the wizard is sent it: a pool's card by its pool's place
    /// and its own, and none when no true card offers the kind.
    #[test]
    fn a_goals_card_is_the_first_true_card_that_offers_it() {
        let easy = Steward::easy();
        let always = |_: Reading| true;
        assert_eq!(
            easy.card_for(Kind::Generator, always).as_deref(),
            Some("3.4, \"cover vents\"")
        );
        assert_eq!(
            easy.card_for(Kind::Guard, always).as_deref(),
            Some("3.1, \"guard the core\"")
        );
        assert_eq!(easy.card_for(Kind::Mine, |_| false), None, "no card holds");
        let lone_first = doctrine(
            r#"{"when": {"threat_at_core": {}}, "play": {"cover_seam": {"choose": {"kind": "BEST_WORTH_FOR_TIME"}}}},
               {"label": "worth", "when": {"always": {}}, "pool": {"order": "BEST_WORTH_FOR_TIME",
                "cards": [{"when": {"always": {}}, "play": {"cover_seam": {}}}]}}"#,
        );
        let nearest_first = doctrine(
            r#"{"when": {"always": {}}, "play": {"cover_seam": {"choose": {"kind": "NEAREST"}}}},
               {"when": {"always": {}}, "pool": {"order": "BEST_WORTH_FOR_TIME",
                "cards": [{"when": {"always": {}}, "play": {"cover_seam": {}}}]}}"#,
        );
        assert_eq!(
            nearest_first.card_for(Kind::Mine, always).as_deref(),
            Some("2.1"),
            "a lone card that funds the nearest is not the advisor's best by worth"
        );
        assert_eq!(
            lone_first
                .card_for(Kind::Mine, |reading| reading == Reading::ThreatAtCore)
                .as_deref(),
            Some("1"),
            "an unlabelled card is its place alone"
        );
        assert_eq!(
            lone_first
                .card_for(Kind::Mine, |reading| reading == Reading::Always)
                .as_deref(),
            Some("2.1"),
            "the lone card's reading does not hold, so the pool's card gave it"
        );
        assert_eq!(
            lone_first.card_for(Kind::Tap, always),
            None,
            "no card offers it"
        );
    }

    /// A card outside a pool is a walk of one goal by its chooser, in its
    /// card's place among the engine's plays.
    #[test]
    fn a_lone_card_walks_for_one_goal_by_its_chooser() {
        let steward = doctrine(
            r#"{"when": {"always": {}}, "play": {"cover_seam": {"choose": {"kind": "NEAREST"}}}},
               {"when": {"always": {}}, "play": {"raise_spire": {}}},
               {"when": {"always": {}}, "play": {"stepping_stone": {"choose": {"kind": "RICHEST"}}}},
               {"when": {"always": {}}, "play": {"cover_vent": {"choose": {"kind": "BEST_WORTH_FOR_TIME"}}}},
               {"when": {"always": {}}, "play": {"network": {}}}"#,
        );
        let round = steward.round(|_| true);
        assert_eq!(
            round.claims,
            vec![
                walk(&[Kind::Mine], Order::Nearest, true),
                Claim::Spire(SpireKind::Resonance),
                walk(&[Kind::Stone], Order::Richest, true),
                walk(&[Kind::Generator], Order::BestWorthForTime, true),
            ]
        );
        assert_eq!(
            round.kinds,
            Kinds::default()
                .with(Kind::Mine)
                .with(Kind::Stone)
                .with(Kind::Generator)
        );
        assert!(round.network && !round.vouch);
        assert_eq!(steward.rotes(), Vec::<(&str, &str)>::new());
    }
}
