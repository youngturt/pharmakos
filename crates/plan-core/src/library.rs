// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The local template and sample library: a folder of JSONC files the gateway
//! **reads** and stores nothing from.
//!
//! Spec section 13, "Local-first library":
//!
//! > templates and a sample library are JSONC files in a local folder … The
//! > gateway reads that folder to list and instantiate templates, but stores
//! > none of it: your files stay local, and anything you write reaches the
//! > gateway only once it becomes a draft or is submitted. … Nothing in the
//! > library executes: these are data files, not scripts.
//!
//! So this module reads and parses; it never writes, never caches, and never
//! runs anything. Every call re-reads the folder, which is what "stores none
//! of it" means in code.
//!
//! # The path rule
//!
//! A `template_id` arrives from a client (`gp.api.v1.InstantiateTemplateRequest`)
//! and is a **plain file stem**, never a path. [`read`] refuses anything with a
//! separator, a drive letter, a `..` or a Win32 device name in it, so a client
//! cannot walk out of the folder it was pointed at or reach a device instead of
//! a file. The refusal is decided on characters rather than on
//! `std::path::Component`, because the host's path rules differ: a backslash is
//! a separator on Windows and an ordinary filename byte on Linux and macOS, and
//! the same client bytes must get the same answer on all three.
//! AGENTS.md section 7 puts this the other way
//! round — "no filesystem or network access through playbooks" — and this is
//! the one place in the crate that touches a filesystem at all, so it is the
//! one place that has to say no.
//!
//! # Listing order
//!
//! Collected and sorted by id before use. Directory order differs between
//! ext4, NTFS and APFS, and a template list that came back in a different
//! order on three operating systems would make the editor's wizard
//! platform-dependent (`clippy.toml`'s own reason string names this case).

use std::path::{Component, Path, PathBuf};

use pharmakos_proto::gp::v1::{Playbook, playbook};
use pharmakos_proto::json::Json;

use crate::canonical::canonicalise_text;
use crate::error::Error;
use crate::jsonc::Document;
use crate::patch::{Op, Operation, Patch, apply};

/// The extension every library file carries.
pub const EXTENSION: &str = "jsonc";

/// One entry of the library, as `gp.api.v1.TemplateSummary` spells it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Summary {
    /// The file's stem, which is how a client asks for it.
    pub template_id: String,
    /// `meta.title`.
    pub title: String,
    /// The author's labels, taken from the tags the template's own
    /// `place_beacon` steps carry. There is no separate tag field in `gp.v1`
    /// and inventing one would be a proto change (AGENTS.md section 5).
    pub tags: Vec<String>,
    /// One sentence, from `meta.note`'s first line.
    pub blurb: String,
    /// What the file says it is. A `PLAYBOOK` in the library is a worked file
    /// rather than a template, and the wizard does not offer it.
    pub kind: playbook::Kind,
}

/// Why a library file is not in a [`Listing`] (S3's `outcap`): each is
/// counted, never dropped unsaid.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// It could not be opened or read.
    Unreadable,
    /// It is past [`MAX_FILE_BYTES`] or `MAX_PLAYBOOK_CHARS` characters
    /// ([`crate::error::Bound::LibraryFile`]).
    TooLarge,
    /// It is not UTF-8 text, or not a playbook this build reads.
    NotAPlaybook,
    /// In [`ROTES_FOLDER`]: it was read and is not one `gp.v1.Rote`, or is
    /// one that names no machine to run it (decisions-log items 255 and
    /// 306).
    NotARote,
    /// In [`ROTES_FOLDER`]: a rote whose `id` is not its file's name.
    RoteNamedOtherwise,
    /// In the player's [`ROTES_FOLDER`]: a rote whose `id` a file of the
    /// shipped library's holds (decisions-log item 263).
    RoteIdTaken,
    /// In either [`ROTES_FOLDER`]: a rote past the [`MAX_LISTED_ROTES`]
    /// listed, in file-name order, the shipped library's first
    /// (decisions-log item 263); in [`DOCTRINES_FOLDER`], a doctrine past
    /// the [`MAX_LISTED_DOCTRINES`] listed, in file-name order.
    OverTheCount,
    /// In [`DOCTRINES_FOLDER`], or a doctrine file a scenario names: it was
    /// read and is not one `gp.v1.Doctrine` that
    /// [`pharmakos_proto::doctrine::check`] takes (S4's plan, section 8.4).
    NotADoctrine,
    /// A doctrine whose `id` is not its file's name.
    DoctrineNamedOtherwise,
    /// In the player's [`DOCTRINES_FOLDER`]: a doctrine whose `id` a file of
    /// the shipped library's holds (M4's `stew0`, as [`Refusal::RoteIdTaken`]
    /// for a rote).
    DoctrineIdTaken,
}

impl Refusal {
    /// Every reason, in declared order.
    pub const ALL: [Refusal; 10] = [
        Refusal::Unreadable,
        Refusal::TooLarge,
        Refusal::NotAPlaybook,
        Refusal::NotARote,
        Refusal::RoteNamedOtherwise,
        Refusal::RoteIdTaken,
        Refusal::OverTheCount,
        Refusal::NotADoctrine,
        Refusal::DoctrineNamedOtherwise,
        Refusal::DoctrineIdTaken,
    ];

    /// The wire's reason for it (`gp.api.v1.RefusedTemplates.Reason`): one
    /// value per reason, by an exhaustive match, so a reason added here fails
    /// to compile until it has one, rather than being sent as another. The
    /// gateway's listings and `gamectl docs` both name a refusal by it.
    #[must_use]
    pub const fn wire(self) -> pharmakos_proto::gp::api::v1::refused_templates::Reason {
        use pharmakos_proto::gp::api::v1::refused_templates::Reason;
        match self {
            Refusal::Unreadable => Reason::Unreadable,
            Refusal::TooLarge => Reason::TooLarge,
            Refusal::NotAPlaybook => Reason::NotAPlaybook,
            Refusal::NotARote => Reason::NotARote,
            Refusal::RoteNamedOtherwise => Reason::RoteNamedOtherwise,
            Refusal::RoteIdTaken => Reason::RoteIdTaken,
            Refusal::OverTheCount => Reason::OverTheCount,
            Refusal::NotADoctrine => Reason::NotADoctrine,
            Refusal::DoctrineNamedOtherwise => Reason::DoctrineNamedOtherwise,
            Refusal::DoctrineIdTaken => Reason::DoctrineIdTaken,
        }
    }
}

/// How many files a listing refused for each reason, in [`Refusal::ALL`]'s
/// order, each reason that refused none left out: what the gateway's
/// listings and `gamectl doctrines` send as `RefusedTemplates` (one builder,
/// so the two agree).
///
/// # Errors
///
/// A count past a `u32`.
pub fn refused_counts(
    reasons: impl Iterator<Item = Refusal>,
) -> Result<Vec<(Refusal, u32)>, std::num::TryFromIntError> {
    let reasons: Vec<Refusal> = reasons.collect();
    let mut counts = Vec::new();
    for reason in Refusal::ALL {
        let count = reasons.iter().filter(|held| **held == reason).count();
        if count == 0 {
            continue;
        }
        counts.push((reason, u32::try_from(count)?));
    }
    Ok(counts)
}

/// The library as listed: the summaries, in `template_id` order, and each
/// file it could not list, by id and reason.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Listing {
    /// What the wizard may offer.
    pub summaries: Vec<Summary>,
    /// The files refused, in `template_id` order.
    pub refused: Vec<(String, Refusal)>,
}

impl Listing {
    /// How many files were refused for `reason`.
    #[must_use]
    pub fn refused_count(&self, reason: Refusal) -> usize {
        self.refused
            .iter()
            .filter(|(_, held)| *held == reason)
            .count()
    }
}

/// Lists the library, in `template_id` order.
///
/// A file that cannot be read, is past the text cap, or does not parse is
/// **not fatal**: one broken file a player dropped in their own folder must
/// not stop the wizard from opening. It is not dropped unsaid either: it is in
/// the listing's `refused`, by reason (S3's `outcap`). The editor surfaces it
/// when the player tries to open it, with the verifier's code and pointer.
///
/// # Errors
///
/// When the folder cannot be read at all.
pub fn listing(folder: &Path) -> Result<Listing, Error> {
    let ids = file_stems(folder)?;
    let mut listed = Listing::default();
    for template_id in ids {
        let text = match read_classified(folder, &template_id) {
            Ok(text) => text,
            Err((_, reason)) => {
                listed.refused.push((template_id, reason));
                continue;
            }
        };
        match canonicalise_text(&text) {
            Ok(canonical) => listed
                .summaries
                .push(summarise(&template_id, &canonical.playbook)),
            Err(_) => listed.refused.push((template_id, Refusal::NotAPlaybook)),
        }
    }
    Ok(listed)
}

/// The stem of every library file directly in `folder`, sorted and without
/// repeats: the one read of a folder's entries, which the template listing
/// and the rote listing share.
///
/// # Errors
///
/// When the folder, or any entry of it, cannot be read: an entry skipped
/// would list a library short of a file without saying so (E22).
#[allow(
    clippy::disallowed_methods,
    reason = "clippy.toml's own reason string sanctions read_dir for a template list when the listing is collected and sorted before use, which is exactly what happens here"
)]
fn file_stems(folder: &Path) -> Result<Vec<String>, Error> {
    let entries = std::fs::read_dir(folder)
        .map_err(|error| reading(&folder.display().to_string(), &error))?;
    let paths = entries
        .map(|entry| {
            entry
                .map(|entry| entry.path())
                .map_err(|error| reading(&folder.display().to_string(), &error))
        })
        .collect::<Result<Vec<PathBuf>, Error>>()?;
    let mut ids: Vec<String> = paths
        .into_iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == EXTENSION)
        })
        .filter_map(|path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/// The library's folder of rotes, beside its templates (decisions-log item
/// 242): one `gp.v1.Rote` a file, its `id` its file's name.
pub const ROTES_FOLDER: &str = "rotes";

/// One rote of the library, as `get_vocabulary`'s `rotes` offers it
/// (decisions-log item 255).
#[derive(Clone, PartialEq, Debug)]
pub struct LibraryRote {
    /// Its id, its file's name.
    pub id: String,
    /// The rote in the prose's words ([`crate::render::rote_words`]).
    pub title: String,
    /// The kind of machine it is for, by its blueprint id: `sentry`.
    pub machine: String,
    /// The `install_rote` row that installs it, as compact JSON text:
    /// `{"install_rote":{"rote":{...}}}`, which a client appends to a visit
    /// as it is.
    pub row_json: String,
    /// The grades of holdfast in force, rising, at which its cards spare the
    /// seat's own units, by the verifier's one definition
    /// ([`pharmakos_verifier::rote_spares`]; `VocabularyEntry.spares`).
    pub spares: Vec<pharmakos_sim::holdfast::Grade>,
    /// The algs its cards name, all together ([`pharmakos_sim::rote::Card::algs`];
    /// M5's `study2`), so a seat that lacks one sees the rote locked behind
    /// the first. Read word by word ([`pharmakos_sim::rote::named_algs`]),
    /// so a card the sim's reading refuses for another word still locks the
    /// rote behind the alg it names.
    pub algs: pharmakos_sim::rote::Algs,
}

/// The library's rotes and the files it refused, by name and reason
/// ([`rotes`]).
pub type RoteListing = (Vec<LibraryRote>, Vec<(String, Refusal)>);

/// The most bytes a rote file may hold, in the shipped library or the
/// player's (decisions-log item 263): a rote has at most
/// `pharmakos_sim::rote::MAX_ROTE_CARDS` cards, and a card's label is the
/// only text in it, so this is room for every card with a long label. It
/// bounds, with [`MAX_LISTED_ROTES`], what `get_vocabulary` sends: see
/// `crates/gateway/tests/player_library.rs`, which holds the worst listing
/// under the answer's cap.
pub const MAX_ROTE_FILE_BYTES: usize = 8 * 1024;

/// The most rotes `get_vocabulary` lists, the shipped library's and the
/// player's together (decisions-log item 263). A folder is a place anyone can
/// drop files in, and the vocabulary is sent whole; past this the files are
/// refused as [`Refusal::OverTheCount`], counted and said, never dropped
/// unsaid.
pub const MAX_LISTED_ROTES: usize = 64;

/// The longest name a rote may be saved under (decisions-log item 263): a
/// library name's ([`pharmakos_proto::library`]).
pub const MAX_ROTE_ID_BYTES: usize = pharmakos_proto::library::MAX_ID_BYTES;

/// The library's rotes, in file-name order, and each file it could not
/// read, by name and reason: [`rotes_in`] with no player's library.
///
/// # Errors
///
/// As [`rotes_in`].
pub fn rotes(folder: &Path) -> Result<RoteListing, Error> {
    rotes_in(Some(folder), None)
}

/// The rotes of the shipped library's [`ROTES_FOLDER`], then the player's,
/// each in file-name order, and each file refused, by name and reason
/// (decisions-log item 263). A library with no [`ROTES_FOLDER`] holds no rote;
/// that is not a refusal. A rote file past [`MAX_ROTE_FILE_BYTES`] is
/// [`Refusal::TooLarge`]; a player's rote named as a shipped file is
/// [`Refusal::RoteIdTaken`], so a name never means two rotes; and the files
/// past [`MAX_LISTED_ROTES`] are [`Refusal::OverTheCount`]. A player's folder
/// that cannot be read at all is one [`Refusal::Unreadable`], and the shipped
/// rotes stand.
///
/// # Errors
///
/// When the shipped folder exists and cannot be read at all, as [`listing`].
pub fn rotes_in(shipped: Option<&Path>, player: Option<&Path>) -> Result<RoteListing, Error> {
    let mut found = Vec::new();
    let mut refused = Vec::new();
    let mut shipped_ids: Vec<String> = Vec::new();
    if let Some(library) = shipped {
        let folder = library.join(ROTES_FOLDER);
        if folder.is_dir() {
            shipped_ids = file_stems(&folder)?;
            for id in &shipped_ids {
                list_rote(&folder, id, &mut found, &mut refused);
            }
        }
    }
    if let Some(library) = player {
        let folder = library.join(ROTES_FOLDER);
        if folder.is_dir() {
            match file_stems(&folder) {
                Ok(ids) => {
                    for id in ids {
                        if shipped_ids.binary_search(&id).is_ok() {
                            refused.push((id, Refusal::RoteIdTaken));
                        } else {
                            list_rote(&folder, &id, &mut found, &mut refused);
                        }
                    }
                }
                Err(_) => refused.push((String::new(), Refusal::Unreadable)),
            }
        }
    }
    Ok((found, refused))
}

/// One rote file of a listing: listed while fewer than [`MAX_LISTED_ROTES`]
/// are, refused by its reason otherwise.
fn list_rote(
    folder: &Path,
    id: &str,
    found: &mut Vec<LibraryRote>,
    refused: &mut Vec<(String, Refusal)>,
) {
    let rote = read_rote_file(folder, id).and_then(|text| library_rote(id, &text));
    match rote {
        Ok(_) if found.len() >= MAX_LISTED_ROTES => {
            refused.push((id.to_owned(), Refusal::OverTheCount));
        }
        Ok(rote) => found.push(rote),
        Err(reason) => refused.push((id.to_owned(), reason)),
    }
}

/// One rote file's text, within [`MAX_ROTE_FILE_BYTES`]: refused before it is
/// read whole when it says it is longer, and when it grew past the cap while
/// it was read.
fn read_rote_file(folder: &Path, id: &str) -> Result<String, Refusal> {
    use std::io::Read as _;
    let path = resolve(folder, id).map_err(|_| Refusal::Unreadable)?;
    let file = std::fs::File::open(&path).map_err(|_| Refusal::Unreadable)?;
    let declared = file.metadata().map_err(|_| Refusal::Unreadable)?.len();
    let cap = u64::try_from(MAX_ROTE_FILE_BYTES).map_err(|_| Refusal::TooLarge)?;
    if declared > cap {
        return Err(Refusal::TooLarge);
    }
    let mut bytes: Vec<u8> = Vec::new();
    file.take(cap.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| Refusal::Unreadable)?;
    if bytes.len() > MAX_ROTE_FILE_BYTES {
        return Err(Refusal::TooLarge);
    }
    String::from_utf8(bytes).map_err(|_| Refusal::NotARote)
}

/// Why `id` is not a name a rote may be saved under, or `None` when it is one
/// (decisions-log item 263): a library name, the one grammar a rote's and a
/// doctrine's id share ([`pharmakos_proto::library::id_fault`]): 1 to
/// [`MAX_ROTE_ID_BYTES`] of `a`-`z`, `0`-`9`, `.`, `_` and `-`, starting with
/// a letter or a digit, not ending in `.`, and not a Win32 device name. A file
/// stem on all three systems, the same answer on each, as [`read`]'s path
/// rule gives.
#[must_use]
pub fn rote_id_refusal(id: &str) -> Option<pharmakos_proto::json::grammar::Said> {
    id_refusal(id, "a rote's name")
}

/// Why `id` is not a name a doctrine may be saved under, or `None` when it is
/// one (M4's `stew0`): the library name a rote's is ([`rote_id_refusal`]).
#[must_use]
pub fn doctrine_id_refusal(id: &str) -> Option<pharmakos_proto::json::grammar::Said> {
    id_refusal(id, "a doctrine's name")
}

/// Why `id` is not `what`, a library name, or `None` when it is one.
fn id_refusal(id: &str, what: &'static str) -> Option<pharmakos_proto::json::grammar::Said> {
    use pharmakos_proto::library::IdFault;
    let quoted = pharmakos_proto::json::grammar::quoted(id);
    Some(match pharmakos_proto::library::id_fault(id)? {
        IdFault::Length => pharmakos_proto::said!(
            "`{}` is not {}: a name is 1 to {} characters",
            quoted,
            what,
            MAX_ROTE_ID_BYTES
        ),
        IdFault::Letters => pharmakos_proto::said!(
            "`{}` is not {}: a name is made of the letters a to z, the digits, `.`, `_` and \
             `-`",
            quoted,
            what
        ),
        IdFault::Ends => pharmakos_proto::said!(
            "`{}` is not {}: a name starts with a letter or a digit and does not end in `.`",
            quoted,
            what
        ),
        IdFault::Device => {
            pharmakos_proto::said!("`{}` is not {}: it names a device on Windows", quoted, what)
        }
    })
}

/// A saved rote file (decisions-log item 263): the rote at `pointer` in the
/// player's `text`, renamed `id`, as the file the player's library keeps and
/// the rote that file lists as. The file is a header comment and the rote's
/// canonical JSON, read back through the library's own reader before it is
/// handed over, so what is written is what a later listing reads.
///
/// # Errors
///
/// When `id` is not a rote's name ([`rote_id_refusal`]); the text is not
/// JSONC; the pointer is malformed or reaches nothing; what it reaches is not
/// one `gp.v1.Rote`; the rote has no card or more than
/// `pharmakos_sim::rote::MAX_ROTE_CARDS`; or its file would be past
/// [`MAX_ROTE_FILE_BYTES`].
pub fn rote_file(text: &str, pointer: &str, id: &str) -> Result<(String, LibraryRote), Error> {
    if let Some(refused) = rote_id_refusal(id) {
        return Err(Error::at("", refused));
    }
    let json = Document::parse(text)?.to_json();
    let at = value_at(&json, pointer)?.ok_or_else(|| {
        Error::at(
            pointer,
            pharmakos_proto::said!(
                "nothing in the text is at {}",
                pharmakos_proto::json::grammar::quoted_pointer(pointer)
            ),
        )
    })?;
    let mut rote: pharmakos_proto::gp::v1::Rote =
        pharmakos_proto::json::decode_json(at).map_err(|_| {
            Error::at(
                pointer,
                pharmakos_proto::said!(
                    "what is at {} is not one rote: a rote is an id, a machine and its cards",
                    pharmakos_proto::json::grammar::quoted_pointer(pointer)
                ),
            )
        })?;
    let most = pharmakos_sim::rote::MAX_ROTE_CARDS;
    if rote.cards.is_empty() || rote.cards.len() > most {
        return Err(Error::at(
            pointer,
            pharmakos_proto::said!(
                "a rote holds 1 to {} cards and this one holds {}",
                most,
                rote.cards.len()
            ),
        ));
    }
    id.clone_into(&mut rote.id);
    let encoded = pharmakos_proto::json::encode_json(&rote)
        .map_err(|_| Error::at(pointer, "this rote could not be written as JSON"))?;
    let file = format!(
        "// {id}.{EXTENSION}: a rote saved from the editor (decisions-log item 263).\n\
         //\n\
         // One rote, saved under the name it was given: its `id` and this file's\n\
         // name are the same.\n{}",
        pharmakos_proto::json::write(&encoded)
    );
    if file.len() > MAX_ROTE_FILE_BYTES {
        return Err(Error::at(
            pointer,
            pharmakos_proto::said!(
                "this rote's file would be {} bytes, past the {} a saved rote may hold: shorten \
                 its cards' labels",
                file.len(),
                MAX_ROTE_FILE_BYTES
            ),
        ));
    }
    let listed = library_rote(id, &file)
        .map_err(|_| Error::at(pointer, "this rote does not read back as the rote it was"))?;
    Ok((file, listed))
}

/// The rote file `id` holds, when it is one `gp.v1.Rote` whose `id` is the
/// file's name: [`Refusal::NotARote`] for text that is not JSONC, JSON that
/// is not a `gp.v1.Rote` or a rote that names no machine, whose install row
/// would name none either, and [`Refusal::RoteNamedOtherwise`] for a rote
/// named other than its file.
fn library_rote(id: &str, text: &str) -> Result<LibraryRote, Refusal> {
    let json = Document::parse(text)
        .map_err(|_| Refusal::NotARote)?
        .to_json();
    let rote: pharmakos_proto::gp::v1::Rote =
        pharmakos_proto::json::decode_json(&json).map_err(|_| Refusal::NotARote)?;
    if rote.machine.is_empty() {
        return Err(Refusal::NotARote);
    }
    if rote.id != id {
        return Err(Refusal::RoteNamedOtherwise);
    }
    let encoded = pharmakos_proto::json::encode_json(&rote).map_err(|_| Refusal::NotARote)?;
    let row = Json::Object(vec![(
        String::from("install_rote"),
        Json::Object(vec![(String::from("rote"), encoded)]),
    )]);
    Ok(LibraryRote {
        id: id.to_owned(),
        title: crate::render::rote_words(&rote),
        machine: rote.machine.clone(),
        row_json: compact(&row),
        spares: pharmakos_verifier::rote_spares(&rote),
        algs: rote
            .cards
            .iter()
            .map(pharmakos_sim::rote::named_algs)
            .fold(pharmakos_sim::rote::Algs::NONE, |all, card| {
                card.iter().fold(all, pharmakos_sim::rote::Algs::with)
            }),
    })
}

/// The library's folder of doctrines, beside its templates and its rotes
/// (S4's plan, section 8.4): the Stewards a built-in seat may play.
pub const DOCTRINES_FOLDER: &str = "doctrines";

/// The most bytes a doctrine file may hold: 48 KiB, which holds the largest
/// doctrine [`pharmakos_proto::doctrine::check`] takes, in its plain UTF-8
/// spelling (about 29 KiB at its widest, at
/// [`pharmakos_proto::doctrine::MAX_STEWARD_CARDS`] 32 cards), with at least
/// 8 KiB to spare for its comments (`tests/doctrine_library.rs` holds the one
/// to the other). It was 32 KiB while a doctrine held 16 cards (decisions-log
/// item 330 (11)). The same doctrine spelled with `\u` escapes for its
/// characters may not fit. A file past it is refused at its length, before it
/// is read whole.
pub const MAX_DOCTRINE_FILE_BYTES: usize = 48 * 1024;

/// A doctrine file read and checked: the doctrine, and its canonical JSON,
/// which names exactly what was read wherever a result must say which
/// doctrine it measured.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DoctrineFile {
    /// The doctrine, checked.
    pub checked: pharmakos_proto::doctrine::Checked,
    /// Its canonical proto JSON, comments and spacing gone.
    pub canonical: Json,
}

/// Why a doctrine file is not one a seat may play: the library's reason,
/// which a listing counts, and for a doctrine the check refused, the card
/// it refused.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DoctrineRefusal {
    /// The file, as the library refuses one.
    File(Refusal),
    /// A doctrine [`pharmakos_proto::doctrine::check`] refuses, counted as
    /// [`Refusal::NotADoctrine`].
    Shape(pharmakos_proto::doctrine::DoctrineError),
}

impl DoctrineRefusal {
    /// The reason a listing counts it under.
    #[must_use]
    pub const fn reason(&self) -> Refusal {
        match self {
            DoctrineRefusal::File(refusal) => *refusal,
            DoctrineRefusal::Shape(_) => Refusal::NotADoctrine,
        }
    }
}

/// The most doctrines `get_vocabulary` lists (S4's plan, section 8.4): a
/// folder is a place anyone can drop files in and the vocabulary is sent
/// whole, so past this the files are refused as [`Refusal::OverTheCount`],
/// counted and said, never dropped unsaid. It bounds, with
/// [`MAX_DOCTRINE_FILE_BYTES`], what the vocabulary sends: see
/// `crates/gateway/tests/doctrine_list.rs`, which holds the fullest listing,
/// with the rotes' fullest beside it, under the answer's cap.
pub const MAX_LISTED_DOCTRINES: usize = 32;

/// The library's doctrines, in file-name order, and each file refused, by
/// name and reason ([`doctrines`]).
pub type DoctrineListing = (Vec<DoctrineFile>, Vec<(String, Refusal)>);

/// The doctrines of the library at `folder`, from its [`DOCTRINES_FOLDER`],
/// in file-name order, each read and checked, and each file refused by name
/// and reason: a library with no [`DOCTRINES_FOLDER`] holds no doctrine, which
/// is not a refusal, and the files past [`MAX_LISTED_DOCTRINES`] are
/// [`Refusal::OverTheCount`].
///
/// # Errors
///
/// When the folder exists and cannot be read at all, as [`listing`].
pub fn doctrines(folder: &Path) -> Result<DoctrineListing, Error> {
    let listed = doctrines_in(Some(folder), None)?;
    Ok((listed.shipped, listed.refused))
}

/// The doctrines of the shipped library and of the player's own (M4's
/// `stew0`), as `get_vocabulary` lists them to the seat played at this
/// machine: [`doctrines`]' listing of `shipped`, then the player's own from
/// `player`'s [`DOCTRINES_FOLDER`] in file-name order, the two counted
/// together against [`MAX_LISTED_DOCTRINES`], the shipped first. A file of
/// the player's whose name a shipped file holds is
/// [`Refusal::DoctrineIdTaken`], so a name never means two doctrines; a
/// player's folder that cannot be read is one [`Refusal::Unreadable`], and the
/// shipped listing stands.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DoctrinesIn {
    /// The shipped library's, in file-name order.
    pub shipped: Vec<DoctrineFile>,
    /// The player's own, in file-name order.
    pub own: Vec<DoctrineFile>,
    /// Each file refused, by name and reason.
    pub refused: Vec<(String, Refusal)>,
    /// Every name a shipped doctrine file holds, listed or refused, in
    /// order: a name no player's doctrine takes.
    pub taken: Vec<String>,
}

/// See [`DoctrinesIn`].
///
/// # Errors
///
/// When the shipped library's folder exists and cannot be read at all, as
/// [`listing`].
pub fn doctrines_in(shipped: Option<&Path>, player: Option<&Path>) -> Result<DoctrinesIn, Error> {
    let mut listed = DoctrinesIn::default();
    let mut shipped_ids: Vec<String> = Vec::new();
    if let Some(library) = shipped {
        let folder = library.join(DOCTRINES_FOLDER);
        if folder.is_dir() {
            shipped_ids = file_stems(&folder)?;
            for id in &shipped_ids {
                let read = doctrine(library, id);
                list_doctrine(id, read, &mut listed, false);
            }
        }
    }
    listed.taken.clone_from(&shipped_ids);
    if let Some(library) = player {
        let folder = library.join(DOCTRINES_FOLDER);
        if folder.is_dir() {
            match file_stems(&folder) {
                Ok(ids) => {
                    for id in ids {
                        if shipped_ids.binary_search(&id).is_ok() {
                            listed.refused.push((id, Refusal::DoctrineIdTaken));
                        } else {
                            let read = doctrine(library, &id);
                            list_doctrine(&id, read, &mut listed, true);
                        }
                    }
                }
                Err(_) => listed.refused.push((String::new(), Refusal::Unreadable)),
            }
        }
    }
    Ok(listed)
}

/// One doctrine file of a listing: listed while fewer than
/// [`MAX_LISTED_DOCTRINES`] are, the shipped and the player's together, and
/// refused by its reason otherwise.
fn list_doctrine(
    id: &str,
    read: Result<DoctrineFile, DoctrineRefusal>,
    listed: &mut DoctrinesIn,
    own: bool,
) {
    let count = listed.shipped.len().saturating_add(listed.own.len());
    match read {
        Ok(_) if count >= MAX_LISTED_DOCTRINES => {
            listed.refused.push((id.to_owned(), Refusal::OverTheCount));
        }
        Ok(read) if own => listed.own.push(read),
        Ok(read) => listed.shipped.push(read),
        Err(refusal) => listed.refused.push((id.to_owned(), refusal.reason())),
    }
}

/// A saved doctrine file (M4's `stew0`): `doctrine`, a seat's own Steward as
/// it plays now, renamed `id` and retitled `title`, as the file the player's
/// library keeps and the doctrine that file lists as. The file is a header
/// comment and the doctrine's canonical JSON, read back through the
/// library's own reader before it is handed over, so what is written is what
/// a later listing reads.
///
/// # Errors
///
/// When `id` is not a doctrine's name ([`doctrine_id_refusal`]); the title is
/// not one the doctrine's check takes; the doctrine, so named, is one the
/// check refuses; or its file would be past [`MAX_DOCTRINE_FILE_BYTES`].
pub fn doctrine_save_file(
    doctrine: &pharmakos_proto::gp::v1::Doctrine,
    id: &str,
    title: &str,
) -> Result<(String, DoctrineFile), Error> {
    if let Some(refused) = doctrine_id_refusal(id) {
        return Err(Error::at("", refused));
    }
    let mut saved = doctrine.clone();
    id.clone_into(&mut saved.id);
    title.clone_into(&mut saved.title);
    pharmakos_proto::doctrine::check(&saved).map_err(|error| {
        Error::at(
            "",
            pharmakos_proto::json::grammar::Said::engine_error(&error),
        )
    })?;
    let encoded = pharmakos_proto::json::encode_json(&saved)
        .map_err(|_| Error::at("", "this doctrine could not be written as JSON"))?;
    let file = format!(
        "// {id}.{EXTENSION}: a Steward saved from the rule list (M4's `stew0`).\n\
         //\n\
         // One doctrine, saved under the name it was given: its `id` and this\n\
         // file's name are the same.\n{}",
        pharmakos_proto::json::write(&encoded)
    );
    if file.len() > MAX_DOCTRINE_FILE_BYTES {
        return Err(Error::at(
            "",
            pharmakos_proto::said!(
                "this doctrine's file would be {} bytes, past the {} a saved doctrine may hold: \
                 shorten its labels or its note",
                file.len(),
                MAX_DOCTRINE_FILE_BYTES
            ),
        ));
    }
    let read = doctrine_text(id, &file).map_err(|_| {
        Error::at(
            "",
            "this doctrine does not read back as the doctrine it was",
        )
    })?;
    Ok((file, read))
}

/// The doctrine `id` of the library at `folder`, from its
/// [`DOCTRINES_FOLDER`]: `<folder>/doctrines/<id>.jsonc`.
///
/// # Errors
///
/// As [`doctrine_file`]; and [`Refusal::Unreadable`] when `id` is not a plain
/// file name.
pub fn doctrine(folder: &Path, id: &str) -> Result<DoctrineFile, DoctrineRefusal> {
    let path = resolve(&folder.join(DOCTRINES_FOLDER), id)
        .map_err(|_| DoctrineRefusal::File(Refusal::Unreadable))?;
    doctrine_file(&path)
}

/// The doctrine in the JSONC file at `path`, whose `id` must be the file's
/// name less `.jsonc`, as a rote's is: decoded, named and checked
/// ([`pharmakos_proto::doctrine::check`]).
///
/// # Errors
///
/// [`Refusal::Unreadable`] when the file cannot be read or its name is not
/// text ending in `.jsonc`; [`Refusal::TooLarge`] past
/// [`MAX_DOCTRINE_FILE_BYTES`]; and otherwise as [`doctrine_text`].
pub fn doctrine_file(path: &Path) -> Result<DoctrineFile, DoctrineRefusal> {
    use std::io::Read as _;
    let file_refusal = DoctrineRefusal::File;
    let stem = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(".jsonc"))
        .ok_or(file_refusal(Refusal::Unreadable))?;
    let file = std::fs::File::open(path).map_err(|_| file_refusal(Refusal::Unreadable))?;
    let declared = file
        .metadata()
        .map_err(|_| file_refusal(Refusal::Unreadable))?
        .len();
    let cap =
        u64::try_from(MAX_DOCTRINE_FILE_BYTES).map_err(|_| file_refusal(Refusal::TooLarge))?;
    if declared > cap {
        return Err(file_refusal(Refusal::TooLarge));
    }
    let mut bytes: Vec<u8> = Vec::new();
    file.take(cap.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| file_refusal(Refusal::Unreadable))?;
    if bytes.len() > MAX_DOCTRINE_FILE_BYTES {
        return Err(file_refusal(Refusal::TooLarge));
    }
    let text = String::from_utf8(bytes).map_err(|_| file_refusal(Refusal::NotADoctrine))?;
    doctrine_text(stem, &text)
}

/// The doctrine `text` holds, which must be named `id`: [`doctrine_file`]
/// past the file's reading, for a caller that holds the text.
///
/// # Errors
///
/// [`Refusal::NotADoctrine`] for text that is not JSONC or not one
/// `gp.v1.Doctrine` (a field this build does not name included);
/// [`Refusal::DoctrineNamedOtherwise`] for a doctrine whose `id` is not
/// `id`; and [`DoctrineRefusal::Shape`] for one the check refuses.
pub fn doctrine_text(id: &str, text: &str) -> Result<DoctrineFile, DoctrineRefusal> {
    let not_one = || DoctrineRefusal::File(Refusal::NotADoctrine);
    let json = Document::parse(text).map_err(|_| not_one())?.to_json();
    let doctrine: pharmakos_proto::gp::v1::Doctrine =
        pharmakos_proto::json::decode_json(&json).map_err(|_| not_one())?;
    if doctrine.id != id {
        return Err(DoctrineRefusal::File(Refusal::DoctrineNamedOtherwise));
    }
    let checked = pharmakos_proto::doctrine::check(&doctrine).map_err(DoctrineRefusal::Shape)?;
    let canonical = pharmakos_proto::json::encode_json(&doctrine).map_err(|_| not_one())?;
    Ok(DoctrineFile { checked, canonical })
}

/// The most bytes a library file may hold: a text at the playbook's cap,
/// `pharmakos_verifier::MAX_PLAYBOOK_CHARS` characters, at UTF-8's four
/// bytes a character (S3's `outcap`). A file past it is refused at its
/// length, before anything is read, and nothing past it is ever read.
pub const MAX_FILE_BYTES: usize = pharmakos_verifier::MAX_PLAYBOOK_CHARS.saturating_mul(4);

/// Reads one library file, within the playbook's text cap (S3's `outcap`):
/// the library is a local folder anyone can drop a file in, and a file read
/// whole whatever its size would be memory the gateway spends for it.
///
/// # Errors
///
/// When `template_id` is not a plain name, or the file cannot be read; and
/// [`crate::error::Bound::LibraryFile`] for a file past [`MAX_FILE_BYTES`]
/// or past `MAX_PLAYBOOK_CHARS` characters.
pub fn read(folder: &Path, template_id: &str) -> Result<String, Error> {
    read_classified(folder, template_id).map_err(|(error, _)| error)
}

/// [`read`], with the reason a [`Listing`] counts a refusal under.
fn read_classified(folder: &Path, template_id: &str) -> Result<String, (Error, Refusal)> {
    let unreadable = |error: Error| (error, Refusal::Unreadable);
    let path = resolve(folder, template_id).map_err(unreadable)?;
    let shown = path.display().to_string();
    let file = std::fs::File::open(&path).map_err(|error| unreadable(reading(&shown, &error)))?;
    let declared = file
        .metadata()
        .map_err(|error| unreadable(reading(&shown, &error)))?
        .len();
    read_within_classified(file, declared, template_id, &shown)
}

/// [`read`]'s bound over any reader: a source that declares `declared`
/// bytes past [`MAX_FILE_BYTES`] is refused before a byte is asked of it;
/// otherwise at most one byte past the cap is asked, so a source longer than
/// it declared is refused too; and a text past `MAX_PLAYBOOK_CHARS`
/// characters is refused. `shown` names the source in a refusal.
///
/// # Errors
///
/// As [`read`].
pub fn read_within(
    source: impl std::io::Read,
    declared: u64,
    template_id: &str,
    shown: &str,
) -> Result<String, Error> {
    read_within_classified(source, declared, template_id, shown).map_err(|(error, _)| error)
}

/// [`read_within`], with the reason a [`Listing`] counts a refusal under.
fn read_within_classified(
    source: impl std::io::Read,
    declared: u64,
    template_id: &str,
    shown: &str,
) -> Result<String, (Error, Refusal)> {
    use std::io::Read as _;
    let too_large = |size: pharmakos_proto::json::grammar::Said| {
        (
            Error::bounded(
                crate::error::Bound::LibraryFile,
                "",
                pharmakos_proto::said!(
                    "the template `{}` is {}, past the {} bytes and {} characters a library file may \
                 hold",
                    pharmakos_proto::json::grammar::quoted(template_id),
                    size,
                    MAX_FILE_BYTES,
                    pharmakos_verifier::MAX_PLAYBOOK_CHARS
                ),
            ),
            Refusal::TooLarge,
        )
    };
    let cap = u64::try_from(MAX_FILE_BYTES)
        .map_err(|_| too_large(pharmakos_proto::said!("{} bytes", declared)))?;
    if declared > cap {
        return Err(too_large(pharmakos_proto::said!("{} bytes", declared)));
    }
    // The length a file had when it was opened is not a promise: read at
    // most one byte past the cap, so a file that grew is refused too.
    let mut bytes: Vec<u8> = Vec::new();
    source
        .take(cap.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| (reading(shown, &error), Refusal::Unreadable))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(too_large(pharmakos_proto::said!(
            "longer than it said when it was opened"
        )));
    }
    let text = String::from_utf8(bytes).map_err(|_| {
        (
            Error::at(
                "",
                pharmakos_proto::said!(
                    "reading {}: the file is not UTF-8 text",
                    pharmakos_proto::json::grammar::quoted(shown)
                ),
            ),
            Refusal::NotAPlaybook,
        )
    })?;
    let characters = text.chars().count();
    if characters > pharmakos_verifier::MAX_PLAYBOOK_CHARS {
        return Err(too_large(pharmakos_proto::said!(
            "{} characters",
            characters
        )));
    }
    Ok(text)
}

/// The Win32 device names. `<dir>\CON.jsonc` resolves to the console device on
/// Windows whatever the directory and whatever the extension, so a client-supplied
/// id that spells one is refused **on every platform**: the three operating
/// systems have to answer a malformed id identically or the gateway's behaviour is
/// host-dependent, which is the same argument the listing order makes above.
const DEVICE_NAMES: [&str; 24] = pharmakos_proto::library::DEVICE_NAMES;

/// Turns a `template_id` into a path inside the folder, refusing anything that
/// is not a plain name.
///
/// The decision is made on **characters, never on the host's path rules**.
/// `std::path::Component` is platform-dependent — on Unix a backslash is an
/// ordinary filename byte, so `Path::new("a\\b")` is one `Normal` component and
/// a separator on Windows is a filename on Linux and macOS. A client's bytes
/// must get the same answer on all three, so the separators are named here and
/// the `Component` walk is kept only as belt and braces.
fn resolve(folder: &Path, template_id: &str) -> Result<PathBuf, Error> {
    let refuse = || {
        Error::at(
            "",
            pharmakos_proto::said!(
                "`{}` is not a template name; a template id is a plain file stem",
                pharmakos_proto::json::grammar::quoted(template_id)
            ),
        )
    };
    if template_id.is_empty() || template_id == "." || template_id == ".." {
        return Err(refuse());
    }
    if template_id.contains(['/', '\\', ':']) {
        return Err(refuse());
    }
    if DEVICE_NAMES
        .iter()
        .any(|device| template_id.eq_ignore_ascii_case(device))
    {
        return Err(refuse());
    }
    let candidate = Path::new(template_id);
    let mut components = candidate.components();
    let Some(Component::Normal(only)) = components.next() else {
        return Err(refuse());
    };
    if components.next().is_some() || only != template_id {
        return Err(refuse());
    }
    Ok(folder.join(format!("{template_id}.{EXTENSION}")))
}

fn summarise(template_id: &str, book: &Playbook) -> Summary {
    let meta = book.meta.as_ref();
    let mut tags: Vec<String> = Vec::new();
    if let Some(body) = book.declarative.as_ref() {
        for entry in &body.route {
            if let Some(pharmakos_proto::gp::v1::step::Kind::PlaceBeacon(place)) =
                entry.kind.as_ref()
            {
                tags.extend(place.tags.iter().cloned());
            }
        }
    }
    tags.sort();
    tags.dedup();
    Summary {
        template_id: template_id.to_owned(),
        title: meta.map(|meta| meta.title.clone()).unwrap_or_default(),
        tags,
        blurb: meta
            .and_then(|meta| meta.note.lines().next())
            .unwrap_or_default()
            .trim()
            .to_owned(),
        kind: book.kind(),
    }
}

/// One parameter the wizard fills in, as `gp.api.v1.Parameter` carries it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Parameter {
    /// Where in the template it goes: the RFC 6901 pointer a
    /// `gp.v1.TemplateParameter` declares.
    pub name: String,
    /// What to put there, as JSON text.
    pub value: String,
}

/// One parameter a template declares (`gp.v1.Meta.parameters`), in the file's
/// own order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Declared {
    /// Where the value goes: an RFC 6901 pointer into the template.
    pub pointer: String,
    /// What the wizard calls it.
    pub label: String,
}

/// One declared parameter as it was filled, as `gp.api.v1.FilledParameter`
/// carries it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Filled {
    /// The declaration's pointer.
    pub pointer: String,
    /// The declaration's label.
    pub label: String,
    /// The JSON that was applied, as compact text: the explicit value, else the
    /// suggestion, else the template's own.
    pub value: String,
    /// True when `value` is the suggestion.
    pub suggested: bool,
}

/// A template made into a playbook, with the list of what was filled in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Instance {
    /// The playbook, JSONC, the template's comments and formatting kept.
    pub playbook_jsonc: String,
    /// Every parameter the template declares, in declaration order.
    pub parameters: Vec<Filled>,
}

/// The parameters a template declares, in the file's order.
///
/// Read from `meta.parameters` in the file as written (decisions-log item 111,
/// decision C1): the declaration is data in the template, which is what lets a
/// template nobody wrote code for — S6's "Save as template" — have a wizard.
/// A file that declares none has none, which is what every playbook has.
///
/// # Errors
///
/// When the text does not parse, or when a declaration is not an object with
/// a string `pointer` that resolves in the template and a string `label`. A
/// declaration that points at nothing would be a wizard page that fills
/// nothing, so it is refused rather than listed.
pub fn declared(template_jsonc: &str) -> Result<Vec<Declared>, Error> {
    let document = Document::parse(template_jsonc)?;
    declared_in(&document.to_json())
}

/// [`declared`], over a template already parsed.
fn declared_in(template: &Json) -> Result<Vec<Declared>, Error> {
    let Some(list) = template
        .get("meta")
        .and_then(|meta| meta.get(PARAMETERS_MEMBER))
    else {
        return Ok(Vec::new());
    };
    let Json::Array(items) = list else {
        return Err(Error::at(
            PARAMETERS_POINTER,
            "`meta.parameters` is a list of {pointer, label}",
        ));
    };
    let mut found: Vec<Declared> = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let at = format!("{PARAMETERS_POINTER}/{index}");
        let text = |member: &'static str| -> Result<String, Error> {
            match item.get(member) {
                Some(Json::String(text)) => Ok(text.clone()),
                _ => Err(Error::at(
                    format!("{at}/{member}"),
                    pharmakos_proto::said!("a declared parameter's `{}` is a string", member),
                )),
            }
        };
        let pointer = text("pointer")?;
        let label = text("label")?;
        if value_at(template, &pointer)?.is_none() {
            return Err(Error::at(
                format!("{at}/pointer"),
                pharmakos_proto::said!(
                    "`{}` names nothing in this template",
                    pharmakos_proto::json::grammar::quoted(&pointer)
                ),
            ));
        }
        found.push(Declared { pointer, label });
    }
    Ok(found)
}

/// The member `meta` holds the declarations under.
const PARAMETERS_MEMBER: &str = "parameters";

/// Where the declarations live, as a pointer.
const PARAMETERS_POINTER: &str = "/meta/parameters";

/// The value an RFC 6901 pointer names in `root`, if it names one.
///
/// # Errors
///
/// When the pointer is not an RFC 6901 pointer at all.
fn value_at<'a>(root: &'a Json, pointer: &str) -> Result<Option<&'a Json>, Error> {
    let mut here = root;
    for token in crate::error::split_pointer(pointer)? {
        let next = match here {
            Json::Object(_) => here.get(&token),
            Json::Array(items) => token
                .parse::<usize>()
                .ok()
                // RFC 6901: an array index has no leading zero and no sign.
                .filter(|_| token == "0" || !token.starts_with('0'))
                .and_then(|index| items.get(index)),
            _ => None,
        };
        let Some(next) = next else {
            return Ok(None);
        };
        here = next;
    }
    Ok(Some(here))
}

/// A value's compact JSON text, as `gp.api.v1.FilledParameter.value` carries
/// it. One spelling for all three sources, so a wizard never shows `3000` for
/// one page and `3000 ` for the next; and, from S3's `gwr`, the spelling of a
/// rendered chip's value (`crate::render`).
pub(crate) fn compact(value: &Json) -> String {
    let mut out = String::new();
    compact_into(value, &mut out);
    out
}

/// [`compact`]'s recursion. Scalars and keys are spelt by the proto crate's
/// one writer, so a string is escaped exactly as everywhere else; only the
/// layout of arrays and objects is this function's.
fn compact_into(value: &Json, out: &mut String) {
    let scalar = |value: &Json| pharmakos_proto::json::write(value).trim_end().to_owned();
    match value {
        Json::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                compact_into(item, out);
            }
            out.push(']');
        }
        Json::Object(entries) => {
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&scalar(&Json::String(key.clone())));
                out.push(':');
                compact_into(item, out);
            }
            out.push('}');
        }
        other => out.push_str(&scalar(other)),
    }
}

/// A file or folder the host could not read, as a refusal: its name quoted,
/// the system's words beside it.
fn reading(name: &str, error: &std::io::Error) -> Error {
    Error::at(
        "",
        pharmakos_proto::said!(
            "reading {}: {}",
            pharmakos_proto::json::grammar::quoted(name),
            pharmakos_proto::json::grammar::Said::engine_error(error)
        ),
    )
}

/// One parameter's text as JSON, or the refusal that names it.
fn parse_value(parameter: &Parameter) -> Result<Json, Error> {
    pharmakos_proto::json::read(&parameter.value).map_err(|error| {
        Error::at(
            &parameter.name,
            pharmakos_proto::said!(
                "`{}` is not a JSON value: {}",
                pharmakos_proto::json::grammar::quoted(&parameter.value),
                error.said()
            ),
        )
    })
}

/// Instantiates a template into a playbook.
///
/// [`instantiate`] with explicit values only, and the playbook alone.
///
/// # Errors
///
/// As [`instantiate`].
pub fn instantiate_template(
    template_jsonc: &str,
    parameters: &[Parameter],
) -> Result<String, Error> {
    instantiate(template_jsonc, parameters, &[]).map(|made| made.playbook_jsonc)
}

/// Instantiates a template into a playbook, and says what was filled in.
///
/// The template's own comments and formatting survive: a template's "why"
/// notes are the point of it (spec section 13, "a parameter wizard pre-filled
/// with the built-in operator's suggestion and a 'why' note"), and losing them
/// on instantiation would throw away the teaching half of the library.
///
/// # What is applied, in order
///
/// 1. Each **declared** parameter (`meta.parameters`, decisions-log item 111,
///    decision C1), in declaration order: the `explicit` value naming its
///    pointer if there is one, else the `suggested` one, else nothing — the
///    template's own value stays, formatting and comments included. Explicit
///    beats suggested, always: a suggestion is what the wizard pre-fills and
///    the player's word is what goes in.
/// 2. Each explicit value naming a pointer the template does **not** declare,
///    in the order given. A parameter is an RFC 6902 `replace`, the mechanism
///    every other editor edit uses, so a client that could patch the file
///    after instantiating it may equally name the pointer here; the reply's
///    list is the declared one and does not echo these. A suggestion for an
///    undeclared pointer is **not** applied: a suggestion pre-fills a page,
///    and there is no page for it.
/// 3. `meta.parameters` is **removed** and `kind` becomes `PLAYBOOK`: what
///    comes back is a playbook, so it carries no declaration and no
///    playbook's fingerprint or golden moves because a template grew one.
///
/// The text is **not** canonicalised — the caller verifies it, and the editor
/// opens it — so a template that was hand-formatted opens looking as its
/// author wrote it.
///
/// PLACEHOLDER: the typed parameter catalogue (type, unit, range, choices) — owner, at S6.
///
/// With the editor and the library (`gp.v1.TemplateParameter` holds 3 to 15
/// for it). Until then a value is raw
/// JSON and the verifier refuses what does not fit.
///
/// # Errors
///
/// When the template does not parse, when a declaration is malformed
/// ([`declared`]), when a pointer does not resolve, or when a value is not
/// JSON.
pub fn instantiate(
    template_jsonc: &str,
    explicit: &[Parameter],
    suggested: &[Parameter],
) -> Result<Instance, Error> {
    // Bounded before anything is read (S3's `vfyq2`, fix pass 2, item A2):
    // each parameter becomes at most one operation of one patch, and each
    // name is a pointer, read as one.
    for list in [explicit, suggested] {
        if list.len() > crate::patch::MAX_PATCH_OPERATIONS {
            return Err(Error::bounded(
                crate::error::Bound::Operations,
                "",
                pharmakos_proto::said!(
                    "{} parameters, and an instantiation applies at most {}",
                    list.len(),
                    crate::patch::MAX_PATCH_OPERATIONS
                ),
            ));
        }
        for parameter in list {
            crate::error::split_pointer(&parameter.name)?;
        }
    }
    let document = Document::parse(template_jsonc)?;
    let template = document.to_json();
    let declarations = declared_in(&template)?;

    let mut operations = Vec::with_capacity(explicit.len().saturating_add(2));
    let mut filled: Vec<Filled> = Vec::with_capacity(declarations.len());
    for declaration in &declarations {
        let named = |list: &[Parameter]| {
            list.iter()
                .rev()
                .find(|parameter| parameter.name == declaration.pointer)
                .cloned()
        };
        let (value, from_suggestion) = if let Some(given) = named(explicit) {
            (Some(parse_value(&given)?), false)
        } else if let Some(offered) = named(suggested) {
            (Some(parse_value(&offered)?), true)
        } else {
            (None, false)
        };
        let shown = match value.as_ref() {
            Some(applied) => {
                operations.push(Operation::with_value(
                    Op::Replace,
                    declaration.pointer.clone(),
                    crate::jsonc::Fragment::from_json(applied),
                ));
                compact(applied)
            }
            // Resolved by `declared_in` already, so it is there; if it ever
            // is not, that is said rather than filled with nothing.
            None => match value_at(&template, &declaration.pointer)? {
                Some(found) => compact(found),
                None => {
                    return Err(Error::at(
                        declaration.pointer.clone(),
                        "the template declares a parameter it does not hold",
                    ));
                }
            },
        };
        filled.push(Filled {
            pointer: declaration.pointer.clone(),
            label: declaration.label.clone(),
            value: shown,
            suggested: from_suggestion,
        });
    }
    for parameter in explicit {
        if declarations
            .iter()
            .any(|declaration| declaration.pointer == parameter.name)
        {
            continue;
        }
        operations.push(Operation::with_value(
            Op::Replace,
            parameter.name.clone(),
            crate::jsonc::Fragment::from_json(&parse_value(parameter)?),
        ));
    }
    if template
        .get("meta")
        .and_then(|meta| meta.get(PARAMETERS_MEMBER))
        .is_some()
    {
        operations.push(Operation::plain(Op::Remove, PARAMETERS_POINTER));
    }
    operations.push(Operation::with_value(
        Op::Add,
        "/kind",
        crate::jsonc::Fragment::from_json(&Json::String("PLAYBOOK".to_owned())),
    ));
    let (instantiated, _undo) = apply(&document, &Patch::new(operations))?;
    Ok(Instance {
        playbook_jsonc: instantiated.to_text(),
        parameters: filled,
    })
}

#[cfg(test)]
mod tests {
    use super::{Parameter, instantiate_template, listing, read, resolve};
    use std::path::Path;

    const TEMPLATE: &str = concat!(
        "// Expand east, then mine.\n",
        "{\"schema_version\":{\"major\":1},\n",
        " \"meta\":{\"title\":\"Expand & Mine\",\"author_kind\":\"HUMAN\",",
        "\"note\":\"Walks east and puts a Mine beacon down.\"},\n",
        " \"declarative\":{\"route\":[\n",
        "   // the site the wizard fills in\n",
        "   {\"label\":\"go\",\"place_beacon\":{\"at\":{\"voxel\":{\"x\":1,\"y\":2,\"z\":3}},",
        "\"tags\":[\"east\"]}}]},\n",
        " \"fallback\":{\"hold\":{\"at\":{\"beacon_anchor\":{\"safest\":{}}}}},\n",
        " \"kind\":\"TEMPLATE\"}\n"
    );

    #[test]
    fn a_template_id_is_a_plain_name() {
        let folder = Path::new("templates");
        assert!(resolve(folder, "hold_and_build").is_ok());
        // The answer has to be the same on Windows, Linux and macOS: a
        // backslash is a separator on one and an ordinary filename byte on the
        // other two, and `con` is a device on one and a name on the other two.
        for malformed in [
            "",
            ".",
            "..",
            "../secrets",
            "a/b",
            "a\\b",
            "C:/x",
            "con",
            "CON",
            "LPT9",
        ] {
            assert!(
                resolve(folder, malformed).is_err(),
                "`{malformed}` walked out of the folder"
            );
        }
    }

    #[test]
    fn instantiating_keeps_the_comments_and_flips_the_kind() {
        let playbook = instantiate_template(
            TEMPLATE,
            &[Parameter {
                name: "/declarative/route/0/place_beacon/at/voxel/x".to_owned(),
                value: "96".to_owned(),
            }],
        )
        .expect("the template instantiates");
        assert!(
            playbook.contains("// the site the wizard fills in"),
            "{playbook}"
        );
        assert!(
            playbook.contains("// Expand east, then mine."),
            "{playbook}"
        );
        assert!(playbook.contains("\"x\":96"), "{playbook}");
        assert!(playbook.contains("\"kind\":\"PLAYBOOK\""), "{playbook}");
        assert!(!playbook.contains("TEMPLATE"), "{playbook}");
    }

    #[test]
    fn a_parameter_that_does_not_resolve_is_refused() {
        let error = instantiate_template(
            TEMPLATE,
            &[Parameter {
                name: "/declarative/route/9/label".to_owned(),
                value: "\"nope\"".to_owned(),
            }],
        )
        .expect_err("there is no ninth step");
        assert!(!error.pointer().is_empty());
    }

    #[test]
    fn a_parameter_whose_value_is_not_json_is_refused() {
        assert!(
            instantiate_template(
                TEMPLATE,
                &[Parameter {
                    name: "/meta/title".to_owned(),
                    value: "not json".to_owned(),
                }],
            )
            .is_err()
        );
    }

    /// A template that declares two parameters, the second of them twice as
    /// deep as the first, with a comment inside the declared value.
    const DECLARING: &str = concat!(
        "{\"schema_version\":{\"major\":1},\n",
        " \"meta\":{\"title\":\"Hold\",\"author_kind\":\"BUILTIN\",\n",
        "  \"parameters\":[\n",
        "   {\"pointer\":\"/declarative/route/0/hold/ms\",\"label\":\"How long\"},\n",
        "   {\"pointer\":\"/fallback/hold/at\",\"label\":\"Where\"}]},\n",
        " \"declarative\":{\"route\":[{\"label\":\"h\",\"hold\":{\"ms\": 3000}}]},\n",
        " \"fallback\":{\"hold\":{\"at\":{ /* why here */ \"safest\":{}}}},\n",
        " \"kind\":\"TEMPLATE\"}\n"
    );

    fn parameter(name: &str, value: &str) -> Parameter {
        Parameter {
            name: name.to_owned(),
            value: value.to_owned(),
        }
    }

    #[test]
    fn a_template_declares_its_parameters_in_order() {
        let found = super::declared(DECLARING).expect("two declarations");
        let pointers: Vec<&str> = found.iter().map(|each| each.pointer.as_str()).collect();
        assert_eq!(
            pointers,
            ["/declarative/route/0/hold/ms", "/fallback/hold/at"]
        );
        assert_eq!(
            found.first().map(|each| each.label.as_str()),
            Some("How long")
        );
        assert!(
            super::declared(TEMPLATE)
                .expect("a template with no declaration")
                .is_empty()
        );
    }

    #[test]
    fn a_declaration_that_points_at_nothing_is_refused() {
        let broken = DECLARING.replace("/fallback/hold/at", "/fallback/shadow");
        let error = super::declared(&broken).expect_err("points at nothing");
        assert_eq!(error.pointer(), "/meta/parameters/1/pointer");
    }

    #[test]
    fn every_declared_parameter_comes_back_in_order_with_where_its_value_came_from() {
        let made = super::instantiate(
            DECLARING,
            &[],
            &[parameter("/declarative/route/0/hold/ms", "5000")],
        )
        .expect("instantiated");
        let seen: Vec<(&str, &str, bool)> = made
            .parameters
            .iter()
            .map(|each| (each.pointer.as_str(), each.value.as_str(), each.suggested))
            .collect();
        assert_eq!(
            seen,
            [
                ("/declarative/route/0/hold/ms", "5000", true),
                ("/fallback/hold/at", "{\"safest\":{}}", false),
            ]
        );
        assert!(
            made.playbook_jsonc.contains("/* why here */"),
            "a parameter left at the template's own value keeps its comment: {}",
            made.playbook_jsonc
        );
    }

    #[test]
    fn an_explicit_value_beats_a_suggestion() {
        let made = super::instantiate(
            DECLARING,
            &[parameter("/declarative/route/0/hold/ms", "7000")],
            &[parameter("/declarative/route/0/hold/ms", "5000")],
        )
        .expect("instantiated");
        let first = made.parameters.first().expect("the first declaration");
        assert_eq!((first.value.as_str(), first.suggested), ("7000", false));
        assert!(
            made.playbook_jsonc.contains("7000"),
            "{}",
            made.playbook_jsonc
        );
        assert!(
            !made.playbook_jsonc.contains("5000"),
            "{}",
            made.playbook_jsonc
        );
    }

    #[test]
    fn a_suggestion_for_a_pointer_the_template_does_not_declare_is_not_applied() {
        let made = super::instantiate(DECLARING, &[], &[parameter("/meta/title", "\"Mine\"")])
            .expect("instantiated");
        assert!(
            made.playbook_jsonc.contains("\"Hold\""),
            "{}",
            made.playbook_jsonc
        );
    }

    #[test]
    fn instantiating_removes_the_declaration_and_nothing_else_of_the_meta() {
        let playbook = instantiate_template(DECLARING, &[]).expect("instantiated");
        assert!(!playbook.contains("parameters"), "{playbook}");
        assert!(!playbook.contains("TEMPLATE"), "{playbook}");
        let canonical = crate::canonical::canonicalise_text(&playbook).expect("canonical");
        let meta = canonical.playbook.meta.expect("a meta block");
        assert_eq!(meta.title, "Hold");
        assert!(meta.parameters.is_empty());
    }

    #[test]
    fn a_folder_that_is_not_there_is_an_error_and_not_an_empty_library() {
        assert!(listing(Path::new("no/such/folder")).is_err());
        assert!(read(Path::new("no/such/folder"), "nothing").is_err());
    }
}
