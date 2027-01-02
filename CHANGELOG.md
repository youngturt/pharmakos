<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Changelog

Each release's notes name its tag and commit, and are the section below headed with the version
string the zips carry at that commit (`xtask/src/package.rs`'s `VERSION`;
`.github/workflows/release.yml`). Versions are stage-based before 1.0, the minor number the stage
(decisions-log item 228): `0.N.0` closes stage N, `0.N.P` is a fix to it, `0.N.0-mK` is a
milestone build inside stage N, `1.0.0` is v1, and between tags `main` carries the stage being
built with `-dev` (item 228 (9) (c)). The development tags `v0.1.0-dev.<n>` share the
`0.1.0-dev+skeleton` section.

## 0.4.0-dev

S4, Signals, in progress: builds from `main` between the `v0.4.0-m7` tag and S4's next tag. This
section collects what lands, and the next tag's own pull request renames it to that tag's version.

### Saves and replays

A match saved by `0.4.0-m7` or earlier does not load in this build, and its private replay does not
play back: the rules table is at revision 28 and the save's world has changed.

### Orders in the field

- **Every machine out of touch goes by the orders it left with** (decisions-log item 398). A visit no
  longer changes a far-off guard, scout, drone or raider at once: it hears when it is back in touch.
  A raid hears changed orders once all of it is, and a drone out of touch simply goes home.
- **A raid outlives its Stake's writ, and its Stake.** Give the Stake another writ and its raiders
  fight on by the orders they left with, and take up the new one as each hears. If the Stake falls,
  they fight on, walk home, see the place empty and turn to another of your Stakes.
- **A Stake waits for a raider it has not heard is lost**, sometimes to the end of the Push, before it
  builds another.
- **A hurt unit goes to where it last heard of a repair drone**, which may have gone since.
- **The Ledger warns when your only word of an Attack target is unconfirmed** (`W0724`). It refuses nothing.

### Gunfire is heard

- **Your machines hear guns they cannot see**, and place them roughly. Two that hear the same gunfire place it
  better than one. Your feed names the square once it is narrowed to a few ("Gunfire heard about square C6."),
  and never whose guns they were: it may be your own raid, out of touch. The recap says where you first heard
  it, or where you still hear guns that began the round before, or that it was too rough to name a square, and
  the briefing lists the places you still hold. In a
  Push you are told at once what your commander hears in the field too. A place gets narrower only as more
  machines hear the guns. Nothing ever fires on it.
- **The map shades where guns were heard**, whole squares in blue, fainter the longer ago it was. Point at the
  shade and it says how well they were heard, always as unconfirmed, and how long ago. In a Push you hear a dull
  thud from that way as it begins.
- **A Survey Stake's scout goes to look**, once, where gunfire was narrowed to a few squares, unless it knows of a
  gun on the way, could not be home before the Lull, or your own raid is fighting there. With nothing heard, scouts do
  what they did.
- **A rule can wait on gunfire**: "gunfire heard within 48 voxels of your commander, heard in the last 30 s", or of a
  Stake of yours or a place. It is true only when the whole of a hearing lies inside, so a rough one sets nothing off.
  It is of guns you cannot see: once your commander sees who is firing, "enemy units near" is the condition to use. A
  window under a second counts as one, and the Ledger tells you when a window is longer than gunfire is remembered.
- **A Defend Stake can send a guard to look at gunfire** ("Look at gunfire", off unless you write it). One unhurt guard
  goes, once for each noise placed to a few squares, and comes home, while another stays and there is no threat to
  chase and no commander to escort. No other goes until it is back in touch. How far is the Stake's `pursue`: the
  engagement radius, the sphere, or 24 voxels past it.

### Sound

- **Shots, hits and building work are heard again** as a Push plays. A fault had kept every sound that comes
  from the map itself silent since they were added; only the sounds of the feed's own lines played.

### Radio Mast

- The Radio Mast, 12 high. **You earn its licence by holding three Stakes, your core among them, as a round
  is settled.**

### The first words by radio

- **A new press, KEY, puts a Stake on the air.** The Stake must be commissioned, and a lit Radio Mast of yours
  must hear it from there; a hill or a wall can be in the way. The press issues a page of 16, 32 or 64 beats
  of 15 seconds, and a longer page is a longer press.
- **A new row, "what may be said", tells a Stake what its own set and its machines' sets may say**: an enemy
  near, under attack, a cable cut, an Attack's target gone, your commander hunted. Each is a murmur, heard
  clearly within 24 voxels and faintly to 48, half that behind a hill, and said at once or only told at home.
  Silence is the default.
- **A scout in the field can tell its Stake what it sees without walking in.** What comes by radio is
  unconfirmed until one of your own machines sees it or brings the same look home, and nothing ever fires on it.
- **Each beat of a page is used once.** One that has been heard used is silent, so a Stake or a unit that has
  used or heard them all says nothing until the Stake is keyed again. A seat makes one call a tick.
- **Other seats hear you too.** A voice that is not read is a rough place, as gunfire is, and no seat is told
  whose it was. Showing it on the map, and the page that counts your calls, come later in this stage.
- **The Ledger warns where nothing would be sent** (`W0726`): a Stake off the air that no row keys, or a press
  that fails for want of a Mast.

## 0.4.0-m7

S4's seventh milestone build, sensing (decisions-log items 355 to 393). **Each machine acts on what
it sees itself or was told, and you see what you have been told.** News reaches you by buried cable,
on foot, or as your commander sees it: a scout's find when the scout comes home, a cut-off Stake's
when somebody visits. The map shows what you remember with its age, unseen ground lies under ash,
and your machines walk by the ground your side knows. The first part of this work, line of sight and
every gun and raider on its own eyes, was in `0.4.0-m6`. **A new building, the Sensor Spire**, looks
over hills and walls once a minute; you earn its licence by losing a Stake to the shots of a raider
nobody warned you of. Unsigned zips for Windows x86_64 and Linux x86_64, published as a prerelease.
It holds everything `0.4.0-m6` holds; S4 closes at `0.4.0`.

### Saves and replays

A match saved by `0.4.0-m6` or earlier does not load in this build, and its private replay does not
play back: the rules table is at revision 23 and the save's world has changed. Finish or abandon an
older match before upgrading. Within this build, saves are at format version 17.

### Sight

- **A raid may go on an old look of a Stake** (decisions-log items 355 and 356). A Stake stands
  still, so an Attack beacon may name one you saw long ago: the Ledger warns how old your look is
  (`W0720`) instead of refusing it, and a raid on the nearest known enemy beacon launches, and
  retargets on arrival, on a look of any age. A raid that finds its target gone forgets it, so no
  later wave goes back. A commander moves, so hunting one still needs a look from the last three
  minutes.
- **News travels by cable and on foot** (decisions-log item 357). Your side no longer learns at
  once what any of its machines sees. Stakes joined by cable to your core share what they see with
  you; a Stake not joined keeps its news to itself, and the machines working from it act on it. A
  scout brings what it saw home: it walks back at once with the first enemy Stake its post has
  seen, and otherwise just before the Lull. As the Push closes, your commander tells you what it
  saw and what any Stake it stands by knows. Easy cables its posts to its core.
- **With fog on, you are shown what you have been told** (decisions-log item 361): what the Stakes
  that speak for you see, with everything cabled to them, and what your commander sees wherever it
  stands. What a scout or a cut-off Stake sees reaches the map, the feed, the briefing and the
  Ledger when it is reported, and is shown from then as remembered, with its age.
- **An order brings what it names** (decisions-log item 362). When your commander orders a raid on a
  Stake or a commander it knows of, the raid's own Stake learns where that was seen, and when. The
  game also now keeps whether a report came from a Stake you have not vouched for, or one in doubt,
  and when each of your machines last reported.
- **You are told when a thing was seen and when you heard of it** (decisions-log item 363). News a
  scout carried home, or your commander brought from a cut-off Stake, says both times in the feed,
  the recap and what you ask of an enemy Stake. A look only a Stake you have not vouched for, or one
  in doubt, had is told as unconfirmed. In a Lull the briefing says how many of your units are still
  out and since when.
- **In a Push, your machines out of touch are shown where they last reported** (decisions-log item
  366), with how long ago, and so is a Stake cut off from your core. You learn that one was lost
  when the news reaches you, at the latest in the next Lull, and so for all that fell with a Stake.
  Your commander is always shown live, and so are your `$` and `kW`. They are drawn under ash that
  thickens as the report ages (item 374), a Stake cut off says how long there has been no word, and
  in a Lull a unit still out says so.
- **What your side remembers is drawn on the map** (decisions-log item 376). A machine or a Stake you
  saw and lost stays where you last saw it, greyer the older the look, with how long ago it was seen
  and, where the news travelled, how long ago you were told. A contact nobody you trust has confirmed
  is an empty outline with the word over it. A marked building or Stake shows the line to the Stake
  that marked it, as a marked unit does.
- **Every built-in opponent sends scouts in its first round** (decisions-log item 364), before it
  builds outward, so it looks for you from the start. Your own Steward's draft does the same. The
  price is that Easy's first Generator usually comes a round later.
- **A mark names a place, and a machine can mark a building** (decisions-log item 368). A mortar
  shells the place a marked contact was last seen at, whether or not it is still there. A new
  reading, `structure_in_sight`, lets a gun mark an enemy building or Stake for a mortar; its card
  can do nothing else (`E0532`).
- **A gun told to spare your own spares the friends it knows of** (decisions-log item 368): a card
  that asks for a clear line or a clear blast counts your units the gun itself can see, and your
  commander always. A gun on its basic rote still fires on your own units. A second step of the kin
  line, kin on the network, adds the tagged units that Stakes cabled to the gun's can see.
- **What is seen to be gone leaves the map** (decisions-log item 371). Any of your machines that
  sees an old contact's place empty takes the contact off, not only a scout: a Stake or a building
  at once, and a unit once your last look of it is a minute old. A machine out of touch takes it
  off your map when its news reaches you.
- **Marked buildings and Stakes are told as marked units are** (decisions-log item 372).
- **News comes home with whoever saw it** (decisions-log item 375): a hand at work at your Stake,
  the place your cable was cut, a machine of yours lost out of sight. You learn at once that a
  cable is down, and where once somebody has seen it; the crew that mends it walks the run and
  looks. What a gun out of touch killed is told, and counted in the recap, when the gun is back in
  touch or your commander stands beside its Stake as the Push closes, and never if the last that
  knew of it falls first. A raider you remember is told as a raider.
- **A Survey scout brings its scan home** (decisions-log item 377). You learn that a place was
  scanned when the scout is back in touch, not as it scans, and a scout that falls on the way takes
  what it scanned with it.
- **A raid goes by what it knows, and its Stake by what it was told** (decisions-log item 386). A
  raid carries a charge only where its Stake knows a wall closes the way, and waits for it before
  it leaves. One that meets a wall nobody knew of comes home and says so, and the next raid brings
  the charge, if its orders allow a breach. New orders reach a raid once all of it is back in
  touch. For a raid that may breach, its Stake's mortars in range shell the wall in its way while
  that Stake knows it to stand, seen or not.
- **Your machines go to the place they walk to soonest** (decisions-log item 388). "Nearest" was
  often a straight line, and is now the shortest walk your side knows of, for your commander, a raid,
  a scout, a hurt unit and one whose Stake is gone. A vent buried or a site built on out of your
  sight still looks open to you until somebody brings word. In a Push your own score and rank, and
  the band your next income is forecast at, are as you were last told them; the Lull settles them.
- **Your machines walk by the ground your side knows** (decisions-log item 384). They no longer
  sense a wall or a pit nobody has seen. One that walks into it learns it, looks round for a way
  on, turns back if a wall comes down, and, if it is shut in, stands and waits, but for a raid or a
  scout, which comes home to say so. Your side hears of it when the machine reports.
- **Ground you have never seen lies under ash** (decisions-log item 382). It is greyer and darker
  than ground your side has looked at, with ash drifting over it, and it clears as your machines'
  news of it reaches you. What stands on it, and every word over it, is drawn as before.
- **Travel times are quoted over the ground your seat knows** (decisions-log item 381). A wall you
  never saw does not lengthen a quoted time, and a way over ground you have never seen reads "at
  most".
- **Ground you have seen stays as you saw it** (decisions-log item 380). A crater a scout saw stays
  on your map after the scout walks on, and changes again only when somebody tells you.
- **Late news arrives as news** (decisions-log item 379). News brought to one of your Stakes sends
  out a ring there with a low knock, and the camera goes there, and then to the place, for a loss or
  an enemy Stake found, never away from something happening now. It is no longer shown or heard as if
  it were happening at that moment. What you learn fades in on the map, and changed ground
  cross-fades.
- **The Ledger warns you of what your machines may not know** (decisions-log item 369): a raid
  that picks its own target from a Stake with no cable home (`W0721`), a mortar on marks that may
  shell your own raid (`W0722`), and a wall as high as a gun's eye, which may hide what is behind it
  (`W0723`). Its words on an old look say when the thing was seen and when you were told. Every
  warning about a gun now reads a gun raised in place of one your playbook recycles, and `W0723` one
  raised on a vent or a seam too (item 378).

### The Sensor Spire

- **The Sensor Spire** (decisions-log items 389 and 390): a new building that sees over hills and
  walls. Lose a Stake, or a building that needs a licence, to an enemy unit's shot, with no word of
  that unit from anyone else in the last three minutes, and the next settlement awards you the
  Sensor Spire's licence (a loss to a gun, a mortar or a charge does not count); if you have not
  yet heard of the loss, you are told of both in the Lull. Raised at a Stake with power, it pulses
  every minute and tells that Stake, and every Stake it speaks with, all that stands within 48
  voxels. An enemy that has your Spire in sight sees that it pulsed, and nothing of what it found.
  The computer opponents do not build one yet.
- **You see and hear a Sensor Spire pulse** (decisions-log item 391). A Sensor Spire has a lamp on
  its tower. When it pulses, a column of light stands over it and a ring goes out as far as the
  pulse reaches, for your own and for any enemy's you can see. In the editor, a leg of the
  commander's route over ground you have never seen is drawn in dashes.
- **Your own doctrine can raise a Sensor Spire** (decisions-log item 392): a new play,
  `raise_sensor_spire`, has your Steward's draft queue one at your core once you hold its licence.

### For programs and testing

- **A test switch for the Push view** (decisions-log item 366): a match started with `gamectl host
  --unreported-view` lets the game client switch between what your side has been told and
  everything its sensors see. It starts off.
- Reports are verifier `0.1.0-s4.22`.

## 0.4.0-m6

S4's sixth milestone build, tampering (decisions-log items 335 to 346), which also carries the
first part of the seventh, M7, on sight (items 348 to 354). **Your commander can strip an enemy's guns by hand**, a gun or a
whole Stake at a time, and a stripped gun runs its basic rote until its owner mends it. **A Stake
an enemy touched is in doubt**: it stops studying, no gun fires on its word alone, and your
commander's scan clears it. The Ledger warns about tampering before you seal, the map and the
editor show it and send your commander from a click, and the recap tells both sides. A new
opponent, Sapper, strips a Sentry of yours in round 5. From M7, **every gun but the mortar, and
every raider, fires only on what it sees itself**, along lines of sight that the ground and walls
block; a mortar may also shell a contact your machines have marked. Your side as a whole still
learns at once what any of its machines sees; that changes in later builds of M7.
Unsigned zips for Windows x86_64 and Linux x86_64, published as a prerelease. It holds everything
`0.4.0-m5` holds; S4 closes at `0.4.0`.

### Saves and replays

A match saved by `0.4.0-m5` or earlier does not load in this build, and its private replay does
not play back: the rules table changed (revision 19 adds the strip times, revision 20 the time a
scan adds for each stripped gun, and revision 21 the heights a line of sight runs between and rows
for later sensing), and the save is refused by its stamp. Finish or abandon an older match before upgrading. Within this build, saves
are at format version 15.

### Tampering

- **Your commander can strip an enemy's guns by hand** (decisions-log item 339). Send it to an enemy
  beacon and it can strip one gun (8 s), or the whole Stake at its key-core (20 to 40 s, longer
  the higher the Stake's grade). A stripped gun forgets the rote it was given and runs its basic
  one until its own commander installs a rote there again or scans the beacon; a stripped core's own gun falls silent.
  If your commander is hit, or the target falls, the work breaks and the time is lost. The visit
  holds nothing else (`tamper`; `E0528` to `E0530` say what it cannot do).
- **A Stake an enemy touched is in doubt, and your commander's scan clears it** (decisions-log item
  341). When your side sees an enemy commander at work at one of your Stakes, or a Proving House
  there finds a gun running other than what you installed, that Stake stops studying and loses the
  proof it had not yet secured. Scanning it by hand mends every stripped gun, ends the doubt and
  tells you what was found. It takes 2 s longer for each gun it has to mend.
- **No gun fires on a doubtful Stake's word alone** (decisions-log item 342). While a Stake is in
  doubt, the contacts it marks for your network are unconfirmed: no gun fires on its word alone,
  its own guns included, until a Stake not in doubt marks the same contact or your commander scans
  the doubtful one. Every gun still fires on what its own sensor finds. A rote can read an
  unconfirmed contact, and may only hold its fire on one (`unconfirmed_in_range`; `E0531`).
- **A machine marks only what its own sensor finds** (decisions-log item 342). A card that marks a
  contact because another Stake marked it is refused (`E0531`); no shipped rote had one.
- **The Ledger warns about tampering before you seal** (decisions-log item 343). It warns when you
  leave a Stake in doubt unscanned, with a Fix where your route already visits it; when every gun at
  a Stake is left holding its fire and nothing else covers its key-core; and when your commander would
  stand stripping something where an enemy gun you have seen may fire. It knows only the guns your
  side has seen, never the rotes they run. It also says what a whole Stake's strip is priced at. Reports are verifier `0.1.0-s4.16`.
- **The Ledger reads a stripped gun as it really fires** (decisions-log item 343). A gun of yours
  that an enemy stripped runs its basic rote, so the arc warnings now read it that way until a
  row of your route mends it, and on what it may run from then on.
- **Easy scans a Stake an enemy touched, when its route passes it** (decisions-log item 344). It
  makes no detour, and its notes name the Stakes it leaves in doubt. Easy itself never strips.
- **A new opponent: Sapper** (decisions-log item 344). It builds and scouts for four rounds, then in
  round 5 sends its commander to strip a Sentry of yours it has seen. It guards nothing, so while its
  commander is away its home is unwatched.
- **Your own doctrine can tamper and scan for doubt** (decisions-log item 344). A Steward's card can
  now read "a Stake of yours is in doubt", scan the ones its route passes, and strip an enemy Sentry
  you have seen.
- **Tampering on the map and in the editor** (decisions-log item 346). Click an enemy's gun or Stake
  to send your commander to strip it. The guns your side remembers but cannot see now are drawn
  faint in the Lull, and take the same click. A Stake's Visit & change menu offers a scan by hand.
  The map marks your Stakes in doubt, your stripped guns and the contacts only a Stake in doubt has
  marked, which no card fires on from the mark alone. It shows your commander's work with the time
  left, and the film stays on it unless something weightier happens.
- **The recap tells both sides of tampering** (decisions-log item 345). Yours: what your commander
  stripped and when, and why its work broke if it did. Theirs against you: the hand seen at work, or
  the gun a Proving House logged running other than your rote, that put each Stake in doubt, what
  each scan found, and which Stakes are still in doubt.

### Line of sight

- **Sight runs along lines** (decisions-log items 352 and 353). A machine or unit sees what stands
  inside its radius only where no ground or wall rises above the line from its eye to the thing's
  top. A Stake and every gun look from 3 voxels up, one above the lowest wall you can build, so
  they see over your lowest wall, though such a wall still hides a unit standing just beyond it
  (up to twice the wall's distance from the gun); a unit, the commander and every other building
  look from 1 voxel up. What looks from a height is seen at that height too. Threat rankings in a
  playbook (`most_threatened`, `SAFEST`) now count what your side sees along these lines, and a
  scout or a Survey post sees a far Stake only where a line reaches it, so it may find it later
  and refresh it less often.
- **A strip can go unseen** (decisions-log items 341 and 354). An enemy commander at work behind
  ground or a wall your machines cannot see past is not seen, so its strip puts no Stake in doubt
  unless a Proving House there finds the gun running other than your rote.
- **Every gun and raider fires only on what it sees itself** (decisions-log item 354). A gun whose
  line a wall blocks holds its fire, even while another machine of yours sees the target; the
  same goes for raiders and for Defend guards. A card that marks marks only what its own machine
  sees, and a gun takes a mark only where it sees the contact itself. The mortar is the exception:
  it sees 12 voxels but reaches 40, so beyond its own sight it shells only a contact one of your
  machines has marked, while your side sees it. A mortar on a challenge rote now seldom fires on a
  walker passing by.
- **A raid follows by its own eyes** (decisions-log item 354). An Attack force finds its target's
  weak point, decides it has arrived, and decides a hunt is lost or its quarry dead, by what the
  force itself sees: a quarry your side sees step away is lost only once the raiders come to
  look. Defend guards past
  their Stake's sphere chase only what a guard or a picket sees.
- **The map draws what your side can see** (decisions-log item 353). Ground is shown where a line
  reaches it: a crater is seen into from its rim and drawn from its floor, a wall shows its foot,
  and a tunnel under ground nobody has opened is never drawn, however near.

### Remembered enemy Stakes

- **The enemy Stakes you remember are on the map** (decisions-log items 349 and 350). In a Lull the
  enemy Stakes your side has seen but cannot see now, but a core (drawn as its gun), are drawn
  faint, each with its name and how long ago it was seen, and a click on one sends your commander
  to strip it. A gun or a Stake last seen as the Push ended is now drawn too. A Stake your side can
  see is gone is no longer listed or drawn, and Easy no longer raids it or goes to strip it. A
  Stake that fell out of your sight is still drawn, as is a gone one once its place is out of
  sight again, until a later build of M7 records what your side saw gone.

### Power

- **A beacon no longer flickers on a short grid as its own guns arm** (decisions-log item 340). A
  dark beacon relights, on spare power or by a raised priority, only where the grid also carries its
  guns once they arm. So raising a beacon can darken a lower one to make room for its guns even
  while they are quiet, and a core that a brownout darkened, whose own supply cannot carry it with
  its guns armed, stays dark until the seat has more power or less load there.
- **A dark beacon that costs the grid nothing relights at once** (decisions-log items 335 (1) and 338).
  Before, a beacon the brownout had shed stayed dark until the grid had 2 kW spare, even when its
  load had gone or lighting it would have added power. A beacon that would take more power than it
  brings, with its guns armed, still waits for that margin.

### For programs and testing

- **What the gateway tells a program of tampering** (decisions-log item 344): the beacon list says
  which of the seat's own Stakes are in doubt (`in_doubt`), and the briefing, in a Lull, the enemy
  guns the seat knows of, each with its owner, kind, place and the sighting's age (`known_guns`).
- **The briefing tells the enemy Stakes a seat knows of** (decisions-log item 350): in a Lull, every
  one but a core, each with its owner, the seat's name for it, its place and the sighting's age
  (`known_stakes`); a core is told by its gun in `known_guns`. Each known gun and Stake says whether
  the seat sees it now (`in_sight`), since an age of 0 does not. The beacon list, `get_beacon` and
  the briefing leave out a remembered Stake whose place the seat sees is empty (item 349).
- **Tampering and sight on the wire** (decisions-log items 345, 349, 352 and 353): `compose_tamper`
  answers a click on an enemy's gun or Stake, in a Lull, with the visit and its `tamper` row; the
  view marks Stakes in doubt (`in_doubt`), stripped guns (`stripped`), a commander's work by hand
  (`hand_work`) and unconfirmed contacts (`unconfirmed`); `tamper_broken` says why the work broke;
  a `list_beacons` cursor resumes after the last name shown; the rules table gives every kind an
  eye and a top height and a `sensing` block; and the view sends only what a line reaches.
- **Tampering counted** (experimental; decisions-log item 344): `gamectl match tally`
  (`pharmakos.match-tally.v6`) and each match of `gamectl arena --format json`
  (`pharmakos.arena-result.v4`) count each seat's strips, the marks against it, its scans and the
  doubts they cleared (`tampering`).

## 0.4.0-m5

S4's fifth milestone build, research (decisions-log items 324 to 334). **Your Stakes can study**:
raise a Proving House at a Stake on the judgement or kin line, and while that Stake is online it
earns proof, which the Ledger enters at each settlement. The judgement line grants four **algs**
your cards can then use (arming, clear line, clear blast and target choice); the kin line grants
the kin tag. The beacon panel, the map and the recap show your study, and the editor shows each
locked card word and what unlocks it. Bastion and Network now raise Proving Houses; Easy does
not, and stands its home guns down once its core is vouched. Unsigned zips for Windows x86_64
and Linux x86_64, published as a prerelease. It holds everything `0.4.0-m4` holds; S4 closes at
`0.4.0`.

### Saves and replays

A match saved by `0.4.0-m4` or earlier does not load in this build, and its private replay does
not play back: the rules table changed (revisions 16 to 18 add the Proving House, its proof
figures, the scan's time, the clear line's width and the kin tag's price and time), and the save
is refused by its stamp. Finish or abandon an older match before upgrading. Within this build,
saves are at format version 14.

### Research

- **Proving Houses and proof** (decisions-log item 324): a Proving House ($300, 2 kW) studies one
  line at its Stake, and you add it from the editor as a build target with its line. While that
  Stake is online (standing, lit, and Vouched or better) it earns proof for its time online, more
  while another online Stake on its network witnesses it; for each challenge its guns pass
  (firing on a stranger that did not answer); for a clean book at each settlement; and for a
  scan's countersign. Proof sits on the Stake's bench, loose until it is kept; at each
  settlement the kept proof is entered and the Ledger grants each step it meets. A scan is not
  offered in the editor yet: a playbook written by hand, or a Steward's doctrine, can scan.
- **What you see of it** (decisions-log items 328 and 329): the beacon panel shows a Stake's study
  under its holdfast, its line, whether it is online and witnessed, and the kept and loose proof
  on its bench; in a Push the map shows the Ledger's book as a badge over the Stake and names each
  Proving House with its line, and the feed tells you of a clean book and a countersign. The
  recap tells you your own study, a sentence a kind: the
  proof entered and the steps granted, the clean books, the challenges passed, the countersigns
  and the benches that closed. No other seat is told any of it.
- **The algs on cards** (decisions-log item 325): once the Ledger has granted your seat an alg, a
  card may read a stranger in its Stake's holding (arming), hold its shot to a clear line (for a
  direct-fire gun) or a clear blast (for the mortar), and choose its target: furthest from your
  own, nearest its Stake, or a marked contact first. A card on an alg needs Vouched in force at
  its Stake (a marked contact first needs Commissioned); below that it is skipped, and you are
  told. The library ships an armed rote for every gun and starters for the other algs
  (`sentry.clear`, `mortar.clear`, `sentry.choice`), listed locked in the rote list until your
  seat holds the alg. The feed tells you when a gun at a Stake with a Proving House fires on your
  own, or its blast catches them.
- **Locks and warnings** (decisions-log items 327 and 329): a card word your seat does not hold
  yet is offered locked, with what is missing named, and hovering any locked word or value says
  which lock holds it (a later stage, not in this place, a licence or an alg); a value you cannot
  pick yet is drawn greyed, never hidden. The Ledger refuses a card naming an alg your seat does
  not hold (`E0526`), a check its gun cannot use (`E0525`) and a Proving House with no line
  (`E0524`), and warns of a Proving House planned at a Stake with no hand vouch and no surety
  that your playbook does not vouch for or cover by an underwrite (`W0510`, with a Fix that
  vouches first), or at a new Stake (`W0511`). Reports are verifier `0.1.0-s4.13`.
- **The kin tag** (decisions-log item 326): once the Ledger grants your seat the kin tag, a
  beacon's kin-tag setting can be turned on at a visit, and each unit it then makes pays for a tag
  ($5). A machine at a Vouched Stake knows a tagged unit of your own seat at once, with no
  challenge to answer. The setting is not offered in the editor yet: a playbook written by hand,
  or a Steward's doctrine, can set it (`E0527` refuses it without the kin tag).
- **The built-in seats** (decisions-log items 330 and 332): Bastion now vouches its core and raises
  a Proving House there on the kin line, and its Sentry takes the kin-mark rote once vouched;
  Network raises one at its core on the judgement line and scans. Neither yet uses what it earns:
  no doctrine turns the kin tag on, and Network's guns keep their kin-mark rotes. Easy's doctrine
  raises a House only after its own fire has hit its own, and in 1,600 test matches that never
  happened, so Easy does not study; once its core is vouched, it stands down its core gun,
  autocannons and mortars (they hold their fire) until it holds Arming, which it never earns, and
  its Sentry keeps the kin-mark rote.
- **A Steward holds up to 32 cards**, up from 16 (decisions-log item 331), so your own Steward's
  doctrine has room for more cards; a doctrine file may be up to 48 KiB.

### Fixed

- **A match no longer stops at a round's end over a dark beacon that carries no load**
  (decisions-log item 333). A beacon that went dark in a brownout can lose its load while dark
  (its units killed) and stay dark until the grid has a little power spare; the match stopped as
  that round ended. The recap now tells a power shortfall only when draw would outrun supply with
  every beacon lit, and otherwise says which beacons are dark and how much spare power relights
  them.
- **The beacon panel in a Push no longer keeps another beacon's sentence from the last Lull**
  (decisions-log item 329): it shows the beacon's own heading and sentence, redrawn live.

### For programs and testing

- **What the gateway tells a program of study** (decisions-log items 327, 328 and 330): the
  briefing gives each line of study its proof and its benches and, in a Lull, what a whole Push
  online would enter, alone and witnessed throughout, with the steps each would earn, and how
  often the seat's own fire hit its own last Push; the beacon list gives each beacon's writ and
  the lines of the Proving Houses on its Build list; and the view gives each studying Stake's run,
  witness, countersign, book and challenges. A doctrine can read whether the seat holds an alg,
  whether a Proving House of its own stands on a line and how often its own fire hit its own, and
  can raise a House or scan.
- **Study counted** (experimental; decisions-log item 332): `gamectl match tally`
  (`pharmakos.match-tally.v5`), which now replays under the match's own first-round setting, and
  each match of `gamectl arena --format json` (`pharmakos.arena-result.v3`) count each seat's
  Proving Houses, the algs the Ledger granted and the round of the first, proof and steps by
  line, clean books, countersigns, benches lost, challenges passed and own fire; each arena match
  also carries the tally's `shots` and `holdfast`. A scenario may name the first round's setting
  (`first_round`), and the test opponents `never_prove`, `prove_early`, `prove_clear` and
  `prove_choice`, their match-ups and a hundred-seed file live under `scenarios/`.
- **The performance alarms read every gun on algs** (decisions-log item 334): the tick-time alarm
  plays the raids against Sentries with every seat holding every alg and every gun on alg cards,
  and fails unless those guns fire on the raiders; the verifier's time alarm adds a case of alg
  cards at the size budget.

## 0.4.0-m4

S4's fourth milestone build (decisions-log items 312 to 322). **Your own Steward drafts your
round**: each Lull the editor opens on the playbook your Steward wrote for you by its doctrine,
each part named by the card that wrote it and why, and you can edit that doctrine card by card in
the editor and save it to your own library. **Surety** lets one walk vouch a cluster: a Keybearer
underwrites a Stake it has vouched by hand, and the entered Stakes in its holding have Vouched in
force while it stands. Easy, First Watch and Network now pledge their core this way. Unsigned zips
for Windows x86_64 and Linux x86_64, published as a prerelease. It holds everything `0.4.0-m3`
holds; S4 closes at `0.4.0`.

### Saves and replays

A match saved by `0.4.0-m3` or earlier does not load in this build, and its private replay does
not play back: the rules table changed (revision 15 adds the underwrite press's time), and the
save is refused by its stamp. Finish or abandon an older match before upgrading. Within this
build, saves are at format version 12.

### Your own Steward

- Your own Steward drafts your round each Lull: the round a built-in seat would play by your
  doctrine, checked by the Ledger and never sealed, each part it wrote named by its card with its
  reason, also written as a comment above it in the playbook. The lobby gives your seat First
  Watch. A round in which your Steward drafts nothing of its own, such as one that could only fall
  back to the safe playbook, has no draft.
- The editor opens each Lull on your Steward's draft, checked against the new map, and the
  panel's new section, Your Steward's draft, gives each part's card and line. When your Steward
  drafted nothing, the section says why and the round opens on last round's orders, as before.
  Redraft opens this Lull's draft again and Last round's orders opens your sealed orders, each in
  place of the text on screen. Opening a round is one step of Undo, so whatever was on screen
  before, sealed or not, comes back with Undo.
- The lobby's switch, "Open each round on my Steward's draft", is on by default; turned off, each
  round opens blank, with the draft and last round's orders each one click away.
- The editor's panel shows your own Steward under its draft, one row a card: click its switch to
  turn the card off or on, click its chooser to change what a lone card chooses, and use Up, Down,
  Copy and Remove under each card. Each click is one change, checked by the gateway, with Undo
  Steward change to take it back. Your Steward advises by the doctrine as you left it from the
  next Lull, and the save keeps your edit; a new match starts your Steward again from First Watch.
  Save Steward keeps it in your library under a name and title of your own.
- The lobby does not yet let you choose your Steward's doctrine, so a doctrine you save waits in
  your library for a later build. A match started by hand with `gamectl host` may name one for
  your own seat (for example `0:bastion`, or one of your saved doctrines), never for a built-in
  seat. Your Steward then drafts and advises by it, though the safe playbook stays Easy's own.
  `match.json` and the save record it as they record a built-in seat's.
- For programs that talk to the gateway: `get_steward_draft` answers a seat, in a Lull, the round
  its own Steward drafted for it, a whole playbook with, for each part, its JSON Pointer, the card
  that wrote it and one sentence of why. Only the seat itself is told it; no other seat and no
  program at the external seat can read it (it answers `NOT_FOUND` there). `get_steward` answers
  the seat's doctrine one sentence a card; `patch_doctrine` changes it one edit at a time (move,
  copy or remove a card, switch it off or on, or change what a lone card chooses), refuses a
  change the doctrine's check refuses, and answers each change with its undo; `save_doctrine`
  saves it to the player's library under a new name. A doctrine's card can be switched off
  (`"off": true`): it keeps its place and its words, and never plays. The vocabulary lists the
  doctrines the player saved, after the shipped ones, to the player's own seat alone.

### Surety

- A Keybearer may now underwrite a Stake it has vouched by hand: a press row of kind
  `UNDERWRITE`, 3 s on site. The Stake becomes a guarantor, and every entered Stake of the seat
  inside its holding that no hand has vouched has Vouched in force while any guarantor covering
  it stands. A ward never joins the cable network and cannot be commissioned or underwritten. The
  feed tells you when a pledge is pressed, when a Stake becomes a ward and when it loses its
  cover; the view tells you which of your Stakes are guarantors and each ward's guarantors. Rules
  revision 15 adds `interface_times.press_underwrite_ms`.
- The Ledger checks surety. An underwrite at a Stake with no hand vouch before it is refused
  (`E0523`), or warned where the vouch is written but may come after it (`W0507`), as a
  commission is, each with a Fix that vouches first where a vouch can hold. A rote's cards at a
  ward are not warned as skipped, since Vouched is in force there; where the ward's Vouched rests
  on one guarantor, the warning names it, and its Resonance Spire where the ward stands in its
  holding only by the ground the Spire grows (`W0508`). Where an underwrite in the same playbook
  is what will make a Stake a ward, the cards there are warned as resting on that pledge: they are
  skipped until the tick after it, and again if the guarantor falls (`W0509`). Reports are
  verifier `0.1.0-s4.12`.
- A doctrine may underwrite: a new play, `underwrite` at the core, which a Steward writes once the
  core's record holds a hand vouch and the pledge would cover an entered Stake in its holding.
  Your Steward and the built-in opponents treat a ward as having no hand vouch, so a Steward
  vouches for a ward by hand before it commissions it.
- The map shows surety: a guarantor carries a solid surety badge and a ward an outlined one, on
  the other side of the grade from the pressed-grade mark, with a dashed line from each guarantor
  to its ward. A Stake's menu names a ward's guarantors and offers Underwrite where your hand has
  vouched the Stake, or your orders vouch there, and no pledge is there yet. Commission is not
  offered on a ward, which has no hand vouch.
- The recap names each of your guarantors that fell and the wards it dropped to Unkeyed, at the
  time on the Push's clock, and says where a guarantor still stands but its holding stopped
  covering a ward.
- The shipped doctrines take up the guns and surety. Easy, First Watch and Network vouch for their
  core by hand and pledge it the round after, so the entered Stakes in its holding have Vouched in
  force with no walk of their own; First Watch and Network arm the guns at the core as Easy does.
  Bastion and Raider are unchanged. Your own Steward starts from First Watch, so its draft now
  pledges the core and arms its guns.

## 0.4.0-m3

S4's third milestone build (decisions-log items 298 to 310). **Every gun now fires by its cards**,
as the Sentry does: the autocannon, the mortar and each beacon's core gun run the rote a visit
installs for them. A gun with none runs its basic rote: the autocannon's and the mortar's fire on
anything that moves, your own units included, and the core gun's holds its fire. Each gun's
danger area is drawn, the Ledger warns about every gun, and the Easy opponent arms its core gun
once its core is vouched. Unsigned zips for Windows x86_64 and Linux x86_64, published as a
prerelease. It holds everything `0.4.0-m2` holds; S4 closes at `0.4.0`.

### Saves and replays

A match saved by `0.4.0-m2` or earlier does not load in this build, and its private replay does
not play back: the world a save holds changed, and the save is refused by its stamp. Finish or
abandon an older match before upgrading. Within this build, saves are at format version 10.

### Every gun on cards

- **See every gun's danger area.** The autocannon's, the mortar's and the core gun's reach is drawn
  about them as a see-through sphere, with the mortar's blast as a fainter shell past it, and a
  planned gun's reach is outlined where the text places it. Install a rote's list says, under each
  rote, the grades at which it spares your own units.
- **Every gun runs a rote.** The autocannon, the mortar and each beacon's core gun now fire by the
  cards of the rote installed for them, as the Sentry does. An autocannon or mortar with no rote
  installed runs its basic rote: it fires on anything that moves within its reach, your own
  units included, so a raw gun is a danger to your own side until you give it cards that spare
  them. The core gun,
  the autocannon and the mortar read all the way round; the Sentry keeps its quarter.
- **The core gun starts stood down.** It fires on nothing until a visit to the core installs a
  rote for it.
- **No gun fires on your Keybearer, and no shell lands with the gun itself in its blast, or
  where your Keybearer could walk into its blast before it lands.** A contact either rule would
  put in the blast is passed over for the next one. These rules govern only where a gun fires: a
  card that marks a contact marks it wherever it stands. A mortar no longer holds its fire
  because one of your other assets would be in the blast: a shell aimed at an enemy can now hit
  your own units and structures beside it, and the Ledger notes where.
- **A breach is its own beacon's order.** A breach asks only the guns of the Attack beacon that
  found it to shell the wall, whatever their cards say, and a gun shelling a breach draws its
  full power even if its rote stands it down.
- **A gun with no card that fires stands down** and draws less power: 1 kW for a Sentry or a
  mortar. The autocannon and the core gun run off the core and draw nothing either way.
- **The feed and the recap name the gun**, "An Autocannon of seat 0", "A core gun of seat 1",
  and the recap tells when your own shells' blasts hit your own assets. In a Probation match
  either one now prompts the friendly-fire memo.
- **Every gun ships its rotes.** The library now holds four rotes for each gun: its basic rote,
  its kin-mark rote (`.kin`, which spares your own units once the gun's Stake is vouched), its
  marking rote (`.mark`, which shares strangers with your network once commissioned) and its
  stand-down rote (`.stand_down`, which holds its fire). `core.basic` is the core gun's start,
  stood down. The core gun has a fifth, `core.raw`, which arms it without a vouch: it fires on
  anything that moves in its reach at any grade, your own units included but never your own
  Keybearer.
- **Easy arms its core gun.** Once its core is vouched, the Easy opponent installs the kin-mark
  rote on its core gun, and on any autocannon or mortar its core raises, so its core gun fires on
  strangers and spares its own. A doctrine says so with its new "arm the guns" card; the other
  shipped opponents leave their core guns stood down.
- **Easy keeps its guns with no arc off its own paths.** When a gun at Easy's core (its core gun,
  or an autocannon or mortar its core's Build list raises) is on a rote that may fire on Easy's
  own units, and a path Easy walks runs inside its danger area, Easy stands that kind of gun down
  for the round, and puts it back on its card's rote once the path is clear. When the Ledger still
  warns that a gun it left firing fires on its own, Easy seals again with that gun stood down.
  The "arm the guns" card says so. Every rote Easy installs on its core gun spares its own units,
  and Easy raises no autocannon or mortar of its own, so this changes no match against the
  shipped Easy today; it applies to the guns a scenario or a doctrine gives it.
- **The Ledger warns about every gun.** The warnings for a Sentry whose arc covers your
  beacons, hauls, Build sites, cables or Keybearer now cover the autocannon's and the mortar's
  reach as well. They also cover the core gun, once a visit gives it a rote that fires. Each
  warning names the gun. Its Fix installs that gun's kin-mark rote, which challenges before it
  fires, or puts the kin-mark rote in place of the rote the warned row installs. A mortar whose
  rote spares your units, and may fire, still gets a note when your beacons, structures or other assets lie
  within its shell's blast, because a shell aimed at an enemy beside them can hit them too.
  Reports are verifier `0.1.0-s4.10`.

### Fixes

- **Opponents now raid the enemy beacons they have seen.** Before an opponent raids, it checks
  its route to the target. For an enemy beacon it could see, it named that beacon in a way the game answers only
  for a seat's own beacons, so the check was refused and the raid set aside. It now checks the
  route to the beacon's place. In 160 test matches on the map `gamectl arena` plays, Raider now
  raids in 33 of its 40 and Network in 31 of its 40, where before no opponent raided at all.
  This fixes the cause `0.4.0-m2`'s known issue named; wins against Easy are still about even
  (First Watch 19, Bastion 20, Raider 15 and Network 20 of 40 each; decisions-log items 297 (2)
  and 298).
- **Captions name an opponent by the doctrine it plays.** A built-in seat seated with Bastion,
  First Watch, Network or Raider was called "Easy" in every caption. It is now called by the title
  the lobby's chooser showed: "Bastion's raider is down." Two seats with the same title are told
  apart by their seat numbers, and a resumed match keeps the title the match was played under. A
  unit's kind now reads as an ordinary word in captions and in the feed's lines ("Raider's raider
  is down.", "A Sentry of seat 0 fired on card 1 (motion in arc) at another seat's scout."), while
  the map's labels keep their capitals.

## 0.4.0-m2

S4's second milestone build (decisions-log items 278 to 297). The built-in opponent, the
**Steward**, now plays a **doctrine**: a short list of cards, each reading what its seat is told
in a Lull and naming one play, such as raising the Spire, covering a seam or vouching for the
core. The lobby offers five opponents, each a doctrine you can read in words before you play it.
A Push is now worth watching: a Director camera, sounds and a narrator's captions, all drawn from
what your seat was told and saw. Unsigned zips for Windows x86_64 and Linux x86_64, published as
a prerelease. It holds everything `0.4.0-m1` holds; S4 closes at `0.4.0`.

### Saves and replays

A match saved by `0.4.0-m1` or earlier does not load in this build, and its private replay does
not play back: the Ledger changed, and the save is refused by its stamp. Finish
or abandon an older match before upgrading. Within this build, saves are at format version 9.

### Opponents

- **Five opponents.** The lobby's Opponent chooser offers Easy, First Watch, Bastion, Raider and
  Network, each played at the built-in seats. Open shows the chosen opponent's cards, one sentence
  each, with the weakness its note names. `gamectl doctrines` prints the same list.
  - **First Watch** builds, guards and vouches, and raids nobody.
  - **Bastion** raises its Sentry first, on the basic rote alone, and never vouches.
  - **Raider** weighs a raid before it builds, and guards nothing.
  - **Network** vouches for its core and joins it to the nearest Stake by buried cable, its
    Sentry on the marking rote.
- **Easy plays as before.** Easy is now the doctrine `library/doctrines/easy.jsonc` and makes the
  same choices it made in `0.4.0-m1`.
- **The match remembers its opponent.** A saved match records the doctrine each built-in seat
  played, and a resumed match plays that record, not the library's file.
- **Why a suggestion.** The wizard names the advisor's card behind each suggestion, beneath its
  reason.
- **Easy comes to meet you.** When it saw one of your beacons once but not lately, and its Survey
  post's scouts have not found you again, Easy raids the place it last saw the one nearest its
  core, and its raiders fire on what they find there and on the way.
- For scenario authors: a scenario's built-in seat may name a doctrine file, in place of the
  `arm` key, which is gone (the arms `never_vouch` and `never_commission` are now doctrines under
  `scenarios/doctrines/`), and `gamectl arena --format json` writes
  `pharmakos.arena-result.v2`, naming each such seat's doctrine.

### Known issues

- **The new opponents do not yet win or lose differently from Easy.** In 160 test matches, 40
  for each of First Watch, Bastion, Raider and Network against Easy on the map `gamectl arena`
  plays, each won about half, and neither side launched a raid, Raider included. The cause: when
  an opponent checked its route to an enemy beacon it could see, it named that beacon in a way
  the game answers only for a seat's own beacons, so the check was refused and the raid set
  aside, on any map. A raid on a place, such as Easy's raid on where it last saw you (above), or
  on an enemy commander in sight, is not affected. A fix follows in a later build (decisions-log
  item 297 (2)).
- **Captions call every built-in opponent "Easy"**, whichever doctrine it plays.

### Watching a Push

- **The Director camera.** A Director button beside Follow and Whole map, on at the start of each
  Push. The camera goes where the action is, among the events you were told of and what came into
  your sight; it stays with a fight while it lasts, glides to near shots, cuts to far ones and
  drifts over your base when nothing happens. It shows nothing your fog hides. Click, press a key
  or move the camera and it is yours again; its button switches it off for the rest of the match.
- **Sound.** Every shot of a gun you can see, hits, blasts, kills, structures going up and
  finished, placed beacons and cables each have a sound, played where it happened. You hear a gun
  exactly when your seat saw it fire, and only what is happening now: skipping is silent. Volume
  and Mute sit on the watch strip. The game makes every sound itself, and none is a recording;
  the sounds may change.
- **Captions.** A narrator's line low across the screen in a Push, one at a time, saying what
  just happened in your own words ("Your Sentry downed Easy's Mining drone."), only ever about what
  your seat was shown, and never the same line twice running.
- **Where it happened.** The event feed says where each event happened, wherever your sensors saw
  it, and never a place your fog hides.
- **Cables drawn on the ground.** A cable is a ribbon lying over the ground it crosses, dashed
  while it is broken; the line from a marking Stake to the unit it marked runs towards the unit.
- **The recap's memos.** The memos this settlement issued stay under the memos' heading; those
  from earlier rounds are listed under "Earlier notes".

### The network and the Ledger

- **A cable is priced once.** The Ledger prices a cable at its own run between its two Stakes. A
  cable written at both of its Stakes no longer counts twice, one you were told is whole costs
  nothing, and two drones laying one cable from both ends no longer pay twice. The treasury
  warning fires less often, and says "up to", because the figure is the most the orders may spend.
- **A cut told only when seen.** A cut cable tells its seat what cut it, and where, only when the
  seat saw the cut. A cut out of sight is told as the link going down: the feed says a cable no
  longer joins two of your Stakes, and the map shows the cable broken, with no mark of where.
- **Arc warnings read your rotes.** A visit that installs a rote sparing your own units, such as
  `sentry.kin`, or vouches where the Stake's rote spares them, no longer leaves a Sentry warned
  about. Where a Sentry may run a rote that fires on your units before a visit installs one that
  spares them, the warning says so, naming the rote and the step.

## 0.4.0-m1

S4's first milestone build, the three towers (decisions-log items 227 to 229): one tower, the
**Sentry**, at three grades of trust, **Unkeyed**, **Vouched** and **Commissioned**. A Sentry does
only what its **rote** says: a short list of rule cards that you read, edit, install at a
**Stake** (a beacon) and keep in your own library. Trust in a Stake, its **holdfast**, is earned by
the hand of your commander, the **Keybearer**: a vouch makes a Stake Vouched, and a commission plus
buried cable to another commissioned Stake makes it Commissioned. A Vouched Stake's Sentries can
challenge what they see and spare what answers; a Commissioned Stake's Sentries can mark a
stranger for the rest of the network. A seat whose Keybearer dies is defeated, and nobody comes
back. Radio is S4's second half and is not in this build. Unsigned zips for Windows x86_64 and
Linux x86_64, published as a prerelease. It holds everything `0.3.0` holds (the walking skeleton,
S1, S2 and S3); S4 closes at `0.4.0`.

### Saves and replays

A match saved by `0.3.0` or earlier does not load in this build, and its private replay does not
play back: the rules, the Ledger and the saved world all changed, and the save is refused by its
stamp. Finish or abandon a `0.3.0` match before upgrading.

### The match

- **A seat whose Keybearer dies is defeated.** Nobody comes back: there is no respawn, no delay and
  no death count. The seat's Stakes go dark with it, its drones stand down and its works stand as
  neutral ruins; a Probation match says so in a memo. The match ends at once when one seat is
  left, so a two-seat match ends at the first Keybearer's death and a three-seat match goes on
  between the other two. A playbook carries no `on_death` block and no `cmdr_deaths` condition;
  one that still writes either is refused (`E0003`) with a one-click Fix that deletes it
  (decisions-log items 229, point 68, and 235).
- **The first round is a match setting.** **Cold start**: every Stake starts Unkeyed, and the
  Ledger enters a Stake at a settlement. **Home vouched**: each seat's founding Stake starts
  vouched by hand, and the others as under Cold start. **Warm start**: the founding Stake starts
  vouched, and every Stake is entered the moment it is driven. New match in the lobby has a
  chooser for it, its first entry "as the preset sets it"; the lobby's Probation match plays
  Home vouched, and a custom match plays the rules table's default, Cold start (decisions-log
  items 259 and 262).
- **Return fire is announced at each Push.** An asset that answers fire under Return Fire says so
  again in each Push it does it, even at the attacker it was answering when the last Push closed,
  and the line names the target it fired on (decisions-log item 253).
- **Your feed says what your fire destroyed.** When fire from one of your machines destroys
  something, your own units included, your feed says which machine and what it destroyed: "Fire
  from seat 0's Sentry destroyed its own seat's Mining drone." Another seat's loss is named only
  where you see the place it fell (decisions-log item 258).

### The Sentry and its rotes

- **The Sentry.** A Build row can raise a Sentry: $ 50, 400 HP and 2 kW, with sight and a gun's
  reach of 16 voxels. It faces north, east, south or west, and covers the quarter it faces. It
  fires only when a card of its rote says so, at units only, and never at its own seat's
  Keybearer. Its basic rote fires on whatever moves in its arc, its own seat's drones included; a
  unit that stands still in the arc is not seen. Its Stake's hold-fire setting does not reach it:
  it does only what a card says (decisions-log items 237 and 239).
- **Install a rote and turn a Sentry on site.** An `install_rote` row, written into a visit,
  writes the Stake's rote in 4 s on site and can turn the Stake's Sentry. Every Sentry of a Stake
  runs the rote last installed there, up to eight cards, and a Sentry rebuilt after it falls keeps
  the way it was turned. A turn finds the visited Stake's Sentry by its column, whether or not a
  Build target still holds it, and a Build settings row that lists the Sentry with another facing
  turns it too. The Ledger reads a turn, a recycle or a Build settings row as reaching a standing
  Sentry only at a visit to the Stake it answers to, as the Push does. A rule can turn a Sentry,
  for example toward an enemy the core sights (the scenario `turn-the-sentry-to-a-sighting`). The
  Ledger refuses a rote of more cards than this build runs (`E0115`) and a rote for a machine that
  runs none (`E0516`) (decisions-log items 239 and 250).
- **The rote library.** `library/rotes/` holds three rotes you can open. `sentry.basic` is one
  card, fire on motion in the arc, and is what a Sentry runs where nothing was installed.
  `sentry.kin` fires on what moves in the arc and has not answered its challenge, and otherwise
  holds fire while one of your own units answers; it needs a Vouched Stake. `sentry.mark` adds the
  network's marks to it; it needs a Commissioned Stake, and works as `sentry.kin` where the Stake
  is only Vouched (decisions-log items 242, 261, 265 and 267).
- **Rotes in the editor.** A Stake's Visit & change menu offers "Install a rote", listing the
  library's rotes and your own. In the rule list each card of an installed rote can be relabelled,
  given another reading or action, moved up or down, copied or removed, and after a rote's last
  card "Save this rote to your library" names it and keeps it: from then on "Install a rote"
  offers it in every match you start from the lobby. Your library is a folder beside your saved
  matches, not the game's own. A Sentry's facing, on its Build target or on a turn, is a choice of
  north, east, south or west (decisions-log items 255 and 263).
- **A Sentry's arc on the map.** A Sentry's arc, the ground it fires over, is drawn on the map
  during the Push and in the editor, where each planned Sentry's arc is drawn too. A click on one
  of your Sentries offers to turn it north, east, south or west (decisions-log item 256).
- **The Ledger's arc warnings.** The Ledger warns when a Sentry's arc may cover ground your own
  units walk: one of your Stakes (`W0710`), the haul between a Mine Stake and its seam (`W0711`), a
  Build site and the way to it (`W0713`), or a cable run your drones lay (`W0715`). It reads the
  Sentries that already stand as well as those the playbook raises or turns, only where the
  Sentry's rote, at its Stake's grade, can fire on your own units, and on a row it offers a Fix
  that turns the Sentry to a facing clear of them all. A fifth warning, for your Keybearer's route
  (`W0712`), is raised only under a rules table whose Sentries fire on their own Keybearer, which
  the shipped one does not (decisions-log items 241, 260 and 268).
- **The Sentry in the recap.** A seat's recap says, for each of its own Sentries, where it stands,
  the card that fired, the card's reading, and how often the gun opened fire on the seat's own
  units and on other seats'. Opening fire is counted once a burst: the first shot at a target
  since the Sentry rested, since it fired on another, or since the Push began. In a Probation
  match, the first time a Sentry fires on its own seat's unit brings a Ledger memo that says why
  and what to change. Another seat's Sentry shows its facing where you see it (decisions-log item
  240).

### Holdfast: trust earned by hand

- **Vouch for a Stake.** At every settlement the Ledger enters each Stake still standing, and
  your feed tells you once of each one you may now vouch for. A visit's press row vouches for an
  entered Stake by hand, in 3 s on site; a vouch at a Stake not yet entered fails its step. The
  map's mark says when a Stake may be vouched, and Visit & change then offers "Vouch for this
  Stake by hand" (decisions-log items 259 and 262).
- **Challenge.** A Sentry at a Vouched Stake whose rote reads a challenge challenges each unit
  that moves in its arc. Your own units answer, and another seat's never do. The answer is read
  once the challenge has run 1 s, so a fast mover may cross the arc before it is read. Your feed
  says when one of your Sentries' challenges is read and whether the contact answered: "A Sentry
  of seat 0 challenged another seat's Raider, and no answer came." (decisions-log items 259 and
  264).
- **A card above its Stake's grade is skipped.** The Sentry reads on down its list, and your feed
  says so once, when the skipping begins: "A Sentry of seat 0 saw another seat's Raider and stayed
  quiet: card 1 needs Vouched, and its Stake is Unkeyed." A mark card skipped below Commissioned
  tells no line, since it never decides the gun (decisions-log items 259 and 267).
- **The Ledger checks your holdfast before the Push.** It refuses a vouch at a Stake it has not
  entered (`E0517`); warns when a rote installed at a Stake that may not be Vouched holds cards
  that need it (`W0504`), with a Fix that vouches first, or holds cards that need Commissioned
  where it is not in force (`W0505`); and says in the playbook's prose which cards act at each
  grade (decisions-log items 260 and 267).
- **See each Stake's holdfast.** Each Stake on the map carries its holdfast mark: the grade in
  force, lit, on every Stake you see, another seat's too; a hollow mark beside it on your own when
  the grade you pressed is higher than the grade in force; and a pip on your own Stakes the Ledger
  has entered and no hand has vouched. A Stake's heading in the editor says the same in words
  (decisions-log item 262).

### Buried cable and the network

- **Lay buried cable.** A Build Stake can lay a cable between two of your own Stakes, at most four
  cables a Stake: name the two Stakes, and its build drones dig the run, lay the cable two voxels
  under the ground and cover it, a voxel at a time, at $ 1 and 1 s a voxel, wherever the run lies
  inside that Build Stake's holding. Two Build Stakes may each lay part of one run. Where your run
  meets another seat's buried cable, your drones lay that stretch one voxel deeper, or one
  shallower where they cannot go deeper, and both cables stay whole. Your feed tells you each
  voxel laid, and when a cable is whole. In the editor, a cable is two clicks on Stakes
  (decisions-log items 266, 269 and 273).
- **The roll.** Your Keybearer can commission a Stake it has vouched for by hand, putting it on
  your roll, and strike it off again, 3 s on site each; Visit & change offers each where it
  applies. A commission at a Stake no hand has vouched fails its step (decisions-log items 266
  and 269).
- **Commissioned, and set apart.** A Stake on the roll with Vouched in force is Commissioned while
  whole cable joins it, through such Stakes, to another one. A Stake on the roll joined to no
  other is set apart and works as Vouched until it is joined again, which it is by itself once a
  whole cable reaches it. When a Stake falls it leaves the network on that tick: its cables are
  forgotten and the marks it posted lapse, and a Stake it leaves joined to nothing is set apart.
  Your feed says when one of your Stakes joins the network or is set apart from it
  (decisions-log items 266, 274 and 275).
- **Sentries share what they see.** A Sentry at a Commissioned Stake can mark a stranger it
  challenged and got no answer from, and every Sentry on the same network that runs a card
  reading marks can then fire on that stranger inside its gun's reach, even outside its own arc.
  A mark lapses 5 s after its stranger goes unmarked, or when the Stake that posted it
  falls. Your feed says when one of your Sentries posts a mark (decisions-log item 267).
- **Where a cable is cut.** A cable is cut where the ground at its depth is taken away: by a blast
  or a charge, your own included, by another seat's dig, or by the ground falling. Your own digs
  pass over your cable. You are told once that a cable was cut, and where, and the Stakes beyond
  the cut work as Vouched until drones lay it again, which they do if the Build Stake rebuilds
  what is destroyed (decisions-log items 266 and 274).
- **What other seats see.** Nobody else ever sees your cables, their lines in your feed or your
  marks, even once their fog lifts. A seat that sees one of your Stakes sees its grade in force,
  Commissioned included, and so sees it drop to Vouched when it is set apart (decisions-log items
  266 and 269).
- **Your network on the map.** Your cables are drawn as lines between their Stakes, solid while
  whole and dashed with a cross where they are cut or not yet laid, and each mark your Sentries
  hold is a line from the marking Stake to the stranger (decisions-log item 269).
- **The Ledger checks your network.** It refuses a cable whose ends are not two different Stakes
  of your own (`E0518`, `E0519`), a cable whose run leaves the holding of every Build Stake that
  lays it (`E0520`), and a commission at a Stake where no hand vouch can come first (`E0521`; where
  one may, `W0506`), with a Fix that vouches first. It warns when a Stake on your roll may be
  joined to nothing (`W0716`), when a Stake rests on the network by one cable (`W0717`), and when
  a cable would run under one of your own buildings (`W0718`). It prices each cable at the most
  its Stake's holding can lay, so it may warn that you spend more than you are likely to have
  (`W0602`). In the Push, a cable your drones cannot finish says why, once, where its first gap is
  (decisions-log items 266, 268 and 270).

### Building

- **A Build target stands on the ground.** A structure is built on the ground of its target's
  column as the ground lies when it is bought, whatever height the target names, so none floats,
  is buried or stands out of a drone's reach; the height written is the level terraform works the
  ground to first. A seat holds one target other than a wall per column, and a removal or a
  Sentry's turn finds it by its column. A Stake is not placed on a column any building stands on,
  a target waits while a wall tops its column, and your own wall passes over the column of your
  own target inside it (decisions-log item 247).
- **One building per column, and every wait told.** A Build target on a column a Stake or a
  structure of any seat stands on waits instead of being bought, and no target waits silently: the
  event `build_target_blocked` says once why a target waits, and a Stake's Build list says it
  too. A FILL target on a Stake's column does not drain its site fund, the editor's click on the
  ground asks the gateway for the target on that column, and the Ledger warns of a target on one
  of your own Stakes' columns (`E0422`) and of two targets one step writes on one column
  (`W0714`) (decisions-log item 246).
- **Recycle a structure on site.** A visit's `recycle_structure` row recycles one of the visited
  Stake's structures, named by its column, in 2.5 s, for half its remaining value, and takes its
  Build target with it, so nothing buys it again; a Resonance Spire can be recycled and queued
  again. Recycling a Stake recycles its structures with it, refunded. The Ledger warns when a
  recycle's column holds nothing to recycle (`W0503`), lets a playbook recycle its Spire and queue
  a new one, and offers to recycle a standing Sentry whose arc covers your own ground
  (decisions-log item 249).
- **Recycle from the map.** A click on one of your own structures offers "Recycle this
  structure", which adds a visit to the Stake it answers to with the row that recycles it
  (decisions-log item 251).
- **A Build target composed on the ground.** The gateway's `compose_build_target` answers the
  Build target for one clicked column, standing on the ground and judged against the Stake's
  sphere, for any blueprint that stands on one column, so a seat that does not draw the map can
  place one (decisions-log item 243).

### The Ledger and the playbook

- **Every row of a visit costs at least one size unit.** A row costs what it carries, rote cards
  and targets included, and never less than one, so a playbook at the 128-unit budget holds at
  most 127 rows. In `0.3.0` a row that carried no target or area, such as a `set_priority`,
  `remove_build_target` or `queue_structure` row, cost nothing, so a `0.3.0` playbook with many
  such rows may now be over the budget (`E0110`) (decisions-log item 254).

### Easy, the built-in operator

- **Easy raises a Sentry and vouches for its core.** Easy raises one Sentry beside its core from
  what a round leaves over, facing where none of its own units walk, turns it when that changes,
  and recycles it when no way is left clear. Once the Ledger has entered its core, Easy vouches
  for it by hand and installs `sentry.kin` there, read from the same library file you open: a
  player who edits that file edits the opponent's rote too, on their own machine (decisions-log
  items 245 and 261).
- **Easy builds a network.** Once its core is vouched for, Easy commissions it and lays a buried
  cable to the nearest Stake inside the core's holding that it may vouch for, then vouches for
  and commissions that Stake, writing each round only what is still missing (decisions-log item
  271).
- **Easy's guard post and shortlist.** Easy weighs a guard post on its Keybearer, beside its core,
  by the threat of the armed enemies in sight inside its core's sphere, and its "why" says only
  that; a defeated seat plans no further round. After it funds anything, a post or a goal, Easy
  cuts its shortlist again against what is left of the round's share, and every cut leaves out a
  candidate it would certainly refuse (a second stepping stone, a goal of another template, a
  second post, something it can no longer pay for). Its Survey post goes up in round 2 beside its
  first stepping stone (decisions-log items 236, 238 and 252).

### Development tools

These are experimental, for measuring play during development. Their commands, formats and
output may change in any release, the lobby offers none of them, and no AI runs inside the game.

- **Experimental: the external seat.** `gamectl match new`, `call`, `submit`, `brief` and `serve`
  let a program outside the game play one seat of a headless match against Easy, with a seat's
  rights and no token (decisions-log item 231).
- **Experimental: a match counted from its folder.** `gamectl match tally` replays a match played
  through the external seat from every seat's sealed playbooks, holds the replay to the match's
  own chain, and prints every event counted by round, seat and kind. It is the folder's keeper's
  command, with no fog, and not the seat's. Its format, `pharmakos.match-tally.v4`, counts the
  seats eliminated with their ticks; the shots that destroyed a seat's own assets and the kill
  credit its Sentries earned (`shots`); challenges read, vouches and the rounds Stakes stood
  Unkeyed (`holdfast`); and each seat's network (`network`): cable voxels laid with their cost and
  drone time, cuts by what cut them (another seat's edit on the run or beside it, the seat's own
  blast or dig, or the ground falling), how long a re-lay took, Stakes commissioned, time out of
  force, and what Sentries skipped while the network was down. What cut a cable is the tally's
  alone: a seat's feed says only that a cable was cut (decisions-log items 234, 235, 258, 264 and
  274).
- **Experimental: a match replays from its sealed files.** The scenario format gains the `sealed`
  seat kind, which seals a folder of a match's per-round sealed playbooks through `submit_plan`
  again, and the optional `segment_lengths_ms` key. A match played through the external seat is
  kept as a scenario by copying its folders. `gamectl scenario run` accepts a last segment cut
  short by the match's end, and fails a scenario whose match ends with segments still listed
  (decisions-log items 232 and 235).
- **Experimental: `gamectl arena`.** `gamectl arena <file> --seeds <file>` plays a scenario's
  seats against each other as contestants (a playbook, the built-in operator or the safe
  playbook; two or three), every seed once from every seat, and writes who won how often and from
  which seat (`--format json`: `pharmakos.arena-result.v1`). A scenario's built-in seat may name
  an arm of Easy with one choice changed: `never_vouch` or `never_commission`. Match-ups written
  for it live under `scenarios/arena/` (decisions-log items 233, 264 and 271).

## 0.3.0

S3, authoring: the build S3's close carries (decisions-log items 224 to 226). Unsigned zips for
Windows x86_64 and Linux x86_64. It holds the three earlier stages as well:

- The walking skeleton: one local match end to end against the built-in operator on Easy, in the
  Godot client and headless, deterministic and replayable bit for bit on Windows, Linux and macOS.
- S1, the economy (decisions-log item 143): one power grid per seat, finite seams, the Build
  mandate's full settings, targeting by description, and the verifier's money and time checks.
- S2, destruction and combat (decisions-log item 155): walls, autocannons and mortars, raiders
  and demolition charges, the Defend and Attack mandates, craters, and repair and salvage of
  wrecks.

New in S3:

- **Probation**, the lobby's one-click match: a player against Easy on seed 20, the 3 / 5 / 8
  ladder, untimed Lulls, and a **Playtest mode** checkbox, off by default.
- The wizard's **guided first pick**: one template marked as the place to start, with the
  gateway's reason, and the other templates still listed.
- The **size meter** under the editor: the playbook's size units against the budget of 128.
- The **rule list**: each rule a sentence with chips you click and type into, the verdict on the
  row; the W0702 connector between a rule that can never fire and the rule that shadows it, and
  dragging to reorder; a condition built through the picker (family, predicate, parameters); and
  an entry the seat cannot use yet greyed with a lock and its reason.
- **Save and Load** of JSONC playbooks, comments kept; a file holding a construct outside the v1
  vocabulary (a `set_flag`, say) is refused on Load with its code and pointer.
- **The first licence**: running Generators on two vents at a settlement awards the Resonance
  Spire's licence, with a recap line and the first-licence memo. A `toward` step places a
  stepping-stone beacon toward a named vent. The Spire is queued at a beacon (one per beacon, the
  verifier refusing a second), widens the core's sphere when it is built, and the sphere returns
  to its base radius if the Spire is lost.
- The Ledger's **memos**: a power shortfall, the first licence and the commander's first death.
- The **playtest survey** and **Export playtest bundle**: the survey's three questions, the
  metrics and the client's diagnostics log in one file you send by hand, with no playbook, draft,
  notebook or cache file and no network.
- Pathing in the sim and the travel estimate the verifier and the editor show, certified within
  their gates; the verifier's FULL inspection within its time at the size budget.
- A Survey's scout count, a Mine's dig depth and its pillar spacing can be set to 0 by an edit
  row, and `clear_protected_areas`, `clear_protect`, `clear_avoid_areas` and
  `clear_probe_areas` empty a beacon's lists. **A hand-written file that wrote one of those
  three numbers as 0 in an edit row now sets it to 0** (before, the 0 did nothing), and in a new
  beacon's or a switched mandate's settings the 0 is now charged one field.

## 0.1.0-dev+skeleton

The walking skeleton: one match end to end, headless and in the client.

- A deterministic 20 Hz sim with an integer world, destructible voxel chunks and a per-tick
  state hash that replays bit for bit on Windows, Linux and macOS.
- Playbooks as typed data: the verifier's seal inspection, plan-core's canonical JSONC,
  and the Lull and Push rounds with beacons, mandates and programs.
- The Seat Gateway on localhost with per-seat tokens, the fog filter, saves and resume.
- The built-in operator on Easy as the opponent, with its templates in `library/`.
- The Godot client: the lobby, the watch rig, the playbook editor and its template wizard,
  and a Credits screen.
- `gamectl`: `verify`, `schema`, `docs`, `scenario run`, `seat doctor` and `host`.
- Unsigned zips for Windows x86_64 and Linux x86_64. No signing, no notarisation and no
  macOS build yet.

S1, the economy, added to the same development builds:

- One power grid per seat: a deficit sheds only a beacon whose shedding relieves it, and a
  priority raise on site relights a dark beacon when a lower one can be shed.
- A beacon's deploy is paid as it starts and refunded in full if it cannot finish.
- Finite seams, mined to a depth the playbook sets.
- The Build mandate's full settings, with build drones fabricated for the work in hand.
- Targeting by description: "the nearest heat vent you do not cover yet", ranked by travel when
  the step starts, with the editor's chips, the map's vent menu and the Lull's "This round"
  sentence.
- The verifier's money and time checks: the `$` and `kW` projection, the interface times, and a
  lower bound on walking against the coming segment.
- A first Lull of 10 minutes and later ones of 5, and Easy playing under the new rules.
