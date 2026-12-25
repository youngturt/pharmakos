<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The look and sound of fog: a brief for `sense4`

*A brief for the owner (decisions-log item 359 (3); question 9 answered in item 360, and questions 1 to 8 in item 383 (12), as built, without the wind bed): drafted from the design notes and the decisions log, and checked by a critic. Each question's first option is the main session's recommendation; what is marked decided is engineering the main session settles (the owner can veto). It becomes `sense4`'s design once the owner answers. The AI review of this brief is not independent review.*

## What this decides

These questions settle how fog looks and sounds on screen. The rules are already set:
- The seat knows what its cabled Stakes know and what its units bring home (items 337 and 351).
- Terrain is known, ground never seen is dimmed, and craters and walls show as last seen (item 337 (5)).
- During a Push the screen shows what has been told, and a test switch shows the other way (item 359 (1)).

Item 359 (3) asked for this brief. What is left is how it feels:
- how unseen ground sits under the Pall;
- how a last sighting looks as it ages;
- how an unconfirmed contact differs from a confirmed one;
- how your own units look once out of touch;
- what the camera, the narrator and the ear do when news comes in by cable or on foot.

Radio's own look and sound belong to the radio batch (item 359 (2); `s4-plan.md` section 8.10). This brief only keeps a place for them.

The client draws what the gateway sent and decides nothing (AGENTS.md section 3 rule 4). So every option below is drawing, and anything it needs to know comes from the gateway. Every look is a placeholder primitive until the art pass, which AGENTS.md section 11 leaves out of v1. The vista's sky, palette and markers already carry `PLACEHOLDER` markers naming the owner, at S6. The sounds are synthesised from code and stay placeholders until a proper audio system is built, which no stage has placed yet (items 282 and 290 (5)). The AI review of this note is not independent review.

**Decided; the owner can veto** (engineering, not asked):
- **Dimming is drawn with Godot's stock nodes, not a shader.** AGENTS.md section 3 allows two languages, Rust and GDScript, and the project has no shader today. So the veil is one decal laid over the map. Its texture is the seat's seen cells: one texel per 16-column cell, 24 by 24 on today's map, filtered so the edges are soft. Entity markers sit on a layer the decal skips.
  - The gateway sends the texture beside the chunks in `sense2`.
  - The client's decoder refuses, with a typed error, any texture whose size is not the map's cell count. It never clamps.
  - The mesher is not touched, so no geometry golden moves. The vista's screenshot golden does move, and that pull request says why.
- **The client never names fog.** `crates/client-gdext/tests/unlock.rs` refuses the words fog, reveal, unlock and spectate in client code and strings. That stays. Client names say "unseen" and "veil". When the fog lifts (the seat is eliminated or the match ends, as now), the gateway sends a fully seen texture as ordinary pages, and the client fades it like any other change. The client cannot tell a fog lift from news, by design.
- **The gateway sends ages and age steps, and with them two times.**
  - Each listing sends each last sighting's age fresh, with its age step: fresh, a minute, three minutes, older. The step boundaries are `PLACEHOLDER` rows, and the gateway applies them. So the client compares no times and only draws the step it is sent.
  - Each feed row carries its two times (seen, told) and a "late" flag.
  - What each step looks like is a drawing table in the client. It is named in rule 4's list (`docs/agents/client-pieces.md`, a contract file), as the narrator's timings are.
- **The test switch is held by the gateway.**
  - Unreported things, marked as such, are sent only in a Push, only to the human seat's own client, and only when the host was launched with the switch for a test match on this machine. They are never sent to a built-in seat, the advisor or the external seat.
  - The client's key is a request to the gateway, offered only when the host says the switch is set. The client hides and reveals nothing itself. `unlock.rs`'s header comment is amended in that pull request to name the request, and its scan is not weakened.
  - The switch is off by default, never in the lobby, and never for a real seat (item 359 (1)). It changes nothing the sim does, so no chain moves.
- **New screenshots.** Each new look gets a fixture shot in the `screenshot` step, with the motes seeded and the frame fixed so the PNG golden is stable. `SHOTS` lives in `xtask/src/main.rs`, a contract path, so that pull request names it.

---

## 1. Ground never seen, under the Pall

**Why it matters.** The dimmed ground is most of the map in early rounds, so it sets the mood of every match. The spec's Pall is a sky of ash and dust that has not lifted in a generation, with lit domes and brownouts standing out against it. Fog should read as "nothing of ours has told us of this place", not as a hole in the map. Terrain stays visible: item 337 (5) ruled that, and it is not reopened. The ash sky itself is not reworked here. Its values stay the owner's placeholders until the art pass, and the options carry the Pall down onto the ground.

1. **Ash veil (Recommended).**
   - **What it shows:** ground never seen is drained towards ash-grey and darkened by about a third, with soft edges. A slow drift of ash motes hangs thicker over it. The motes are procedural points, so no art is needed. Ground you have seen keeps its colour and baked light.
   - **How it feels:** the unseen world is under the Pall and yours has been cleared of it. Your beacons' glow, already emissive, stands out against the veil as the lore wants.
   - **When cells change:** each newly seen cell clears over about a second rather than snapping. When the fog lifts, the whole veil thins the same way.
   - **Cost:** one decal, one particle node, and the cell texture that `sense2` sends.
   - **Changes:** nothing ruled. The Pall's environment values stay the owner's placeholders.
2. **Plain darkening.**
   - **What it shows:** the same cells, darker, with no colour drain and no motes.
   - **Cost:** cheapest (the decal alone).
   - **How it feels:** reads as a lighting fault more than as weather, and says nothing of the Pall.
3. **Three states.**
   - **What it shows:** three levels, as in most strategy games:
     - ground never seen is veiled;
     - ground seen before but not watched now gets a light veil;
     - ground watched now, by something that reports to the core as it happens, is clear.
   - **How it feels:** richer, and shows where your live eyes are right now.
   - **Cost:** the gateway must also send "watched now" for each cell, which is a line to the cell's middle from every sensor that reports live, asked each listing (`sensing.md` section 2), and a second texture.
   - **Changes:** it adds a state item 337 (5) did not name, which is why it is asked and not done.

## 2. A last sighting: how it looks and how it ages

**Why it matters.** Last sightings of enemy Stakes, structures and units are now the main way a player knows the enemy, since a raid may go on any remembered look of a Stake (item 355). A sighting is struck off in only two ways:
- a machine sees its place empty (item 351 (6));
- its holder's room makes way, oldest first.

So it must never vanish from age alone, but it should look less sure as it gets older. Today the editor draws one faint box in one colour for every remembered gun or Stake, whatever its age, and only in a Lull (`editor.gd`, `_draw_memories`).

1. **Ash settles on it (Recommended).**
   - **What it shows:** the thing's own shape (a Stake's post, a gun's tower, a unit's body) as an outline in its owner's colour. Ash-grey fills it, one step at a time, as the gateway sends the age step. The last step has a floor, so it stays readable. Its words say when it was seen.
   - **How it feels:** old news is literally under the ash, which ties fog and age together in one look. The same look serves your own things out of touch (question 5), so ash always means "old news".
   - **Cost:** stock materials (an outline shell and a fill whose colour is set by step) and the step table.
   - **Changes:** it replaces the editor's single faint box and colour. The Lull and the Push draw alike.
2. **Fading opacity.**
   - **What it shows:** the same body, more see-through as it ages, down to a floor.
   - **How it feels:** familiar, but at a distance a faint body is easily lost among the ash motes.
   - **Cost:** the same as option 1.
3. **One look, words only.**
   - **What it shows:** today's look everywhere. Only the words change with age.
   - **Cost:** cheapest.
   - **How it feels:** a ten-minute-old sighting looks as sure as a fresh one, which invites raids on Stakes long gone.
4. **Unit trails.**
   - **What it shows:** option 1, plus a last-sighted unit drawn as a short smear along the way it was facing, since a unit moves.
   - **How it feels:** says "it has moved on". It adds clutter when many units are remembered.
   - **Cost:** the sim's report table holds no heading (`sensing.md` section 3.3). So this adds a hashed column in `sense1b`, which moves chains there, and a wire field. A facing is also not where the unit went.

## 3. What the player calls it, and how its time is written

**Why it matters.** The word appears on the map, in the recap and in captions.
- "Ghost" is taken twice already: the editor's placement ghost, and the spec's ghost commander on the schedule preview.
- "Mark" already has five senses (`terms.md`).
- Shown ages run on during a Push, while the recap uses the segment clock ("reported at 5:10: a raid at B3 at 3:40", `sensing.md` section 7).

1. **"Last seen" (Recommended).**
   - **In prose:** "a last sighting". It matches the sighting table and the words the editor already shows ("Stake {name}, last seen {age} ago", `strings.gd`).
   - **In a Push:** the words give the segment clock, "Raider, seen 3:40", in the recap's form.
   - **In a Lull:** the words give an age, "Stake B4, last seen 2 min ago", as today, because a clock time from an earlier round reads wrongly.
   - **How it feels:** plain, and already what players read today.
   - **Cost:** string-table lines, and a row in `terms.md`.
2. **"Echo".**
   - **How it feels:** evocative, but once radio arrives in M8 an echo would sound like something heard on the air rather than seen by your own machines.
   - **Cost:** string-table lines.
3. **"Trace".**
   - **How it feels:** neutral and short. But it suggests evidence left behind, which is closer to a mark against a Stake than to a sighting.
   - **Cost:** string-table lines.

## 4. Unconfirmed contacts

**Why it matters.** A contact seen only by a Stake below Vouched, or by a Stake in doubt, is unconfirmed. It is shown as such, and no gun fires on it alone (`sensing.md` section 3.3; `study.md` section 3.7). In M8 every contact that arrives by radio is unconfirmed by the same rule (`study.md` section 6.3). So whatever look is chosen now will be the look of radio news later, and it may become common.

Today an unconfirmed contact differs in two ways:
- it carries the amber "?" tag that a Stake in doubt also wears;
- its mark line is fainter and still, where a confirmed mark line's magenta dashes run.

1. **Hollow and steady (Recommended).**
   - **What it shows:** the same body as a confirmed contact, in its owner's colour, drawn hollow: an outline with no fill. Over it sits a tag in the gateway's words, in place of the shared "?". It is still, with no flicker. Its mark line stays as today.
   - **How it feels:** "we were told, we have not checked". It stays calm when radio later fills the map with such contacts. Hollow means only "unconfirmed" anywhere on the map.
   - **Cost:** one outline mesh and one tag.
   - **Changes:** nothing ruled. Because the gateway writes the tag, it can later say where the contact came from ("by radio", "from B3, in doubt").
2. **A hearsay hue.**
   - **What it shows:** every unconfirmed contact drawn in the mark lines' magenta, whoever owns it.
   - **How it feels:** easy to spot, but owner colour is lost, so whose contact it is must be read from the words.
   - **Cost:** about the same as option 1.
3. **Shimmer.**
   - **What it shows:** the body flickers faintly.
   - **How it feels:** striking at first. With many radio contacts it becomes tiring, and it reads like a display fault.
   - **Cost:** about the same as option 1.

## 5. Your own, out of touch, during a Push

**Why it matters.** Item 359 (1) ruled that the seat's own units out of touch, and its cut-off Stakes, are drawn at their last report with its age. This applies in a Push only: in a Lull the seat always knows its own (item 351 (4)). It is where the player feels the distance most: a scout walks off the edge of the known and becomes a memory of your own.

1. **Ash settles on your own too (Recommended).**
   - **A unit out of touch:** its figure in your colour at its last reported place, with ash settling on it by age step as on a last sighting (question 2), and the words "last report 4:10".
   - **A cut-off Stake:** stays where it is, since Stakes do not move. Its glow keeps its last-told state. Its ring and its post turn ash-grey by age step, and its words say "B3: no word since 4:12". The cable's break cross is drawn as now.
   - **How it feels:** your own things fall under the same ash as the enemy's. The glow is left alone on purpose. In the spec a dimming seal already means a brownout, so dimming it for a lost link would say the wrong thing.
   - **Cost:** reuses question 2's look, plus a few string-table lines.
2. **Option 1, plus where it was sent.**
   - **What it shows:** a faint line from the figure to where its orders sent it.
   - **How it feels:** "it was heading there", but it clutters the map with many scouts out.
   - **Cost:** the client must not guess progress along the line, so the gateway would have to send the ordered destination as a wire field.
3. **Words only.**
   - **What it shows:** the figure keeps its full look, and only the words say it is out of touch.
   - **Cost:** cheapest.
   - **How it feels:** easy to mistake a stale figure for a live one.

**Decided; the owner can veto.** In a Lull, a unit still out is drawn where it stands, since the seat knows its own (item 351 (4)), with a "not yet reported" tag. The briefing's count of units still out ("3 scouts still out, since 4:50") is shown with the Lull's briefing, in the gateway's words (`sensing.md` section 7).

## 6. When news arrives

**Why it matters.** Under the told picture a scout's return changes the map in a lump:
- new sightings appear at once, and old ones are struck off;
- the ground follows over the next ticks, because what a seat is told of the ground waits its turn, two clusters a tick across all seats (`sensing.md` section 5).

The client only knows that what it was sent has changed. The way the arrival is drawn tells the player that this is news, not something happening now.

1. **Ink-in from the Stake (Recommended).**
   - **What it shows:** what a report brings fades in over about a second. Changed ground cross-fades from its old mesh to its new one as each chunk arrives. One ring ripples out from the Stake where the news was told.
   - **How it feels:** "a runner came in at B2", with the place and the moment of the news.
   - **Cost:**
     - a fade, a chunk cross-fade and a ring (a true morph between ground shapes is not offered, since the mesher keeps no match between two shapes);
     - the gateway must say which Stake took the report, which `sense1b` records with the report.
2. **Lines from the Stake.**
   - **What it shows:** option 1, plus a dotted line for a few seconds from that Stake to each thing the news tells of.
   - **How it feels:** clearer about who told what, but busy after a large homecoming.
   - **Cost:** option 1's, plus the lines.
3. **Instant.**
   - **What it shows:** things appear as sent.
   - **Cost:** nothing.
   - **How it feels:** a large homecoming makes the map jump without saying why.

**The test switch** (decided; the owner can veto). While it is on, in a Push:
- A banner across the top says "Test view: what your machines see, not yet told".
- Unreported things are drawn with a white dashed outline and an "unreported" tag.
- The rest of the view is as in the option chosen above.
- The next Lull holds only what was reported.

## 7. The camera and the narrator

**Why it matters.** The director and the narrator read only what the seat is shown (watch-plan W2 and W4). Under the told picture, a fight beyond cable makes no scene until it is reported, and reports bring two times. The voice is ruled: the narrator now, and crew talk in S5, kept sparse, with no repetitive messaging (item 287 (1)). So every caption below is the narrator's.

1. **Report, then place (Recommended).**
   - **What it shows:** when a late report ranks high (a raid seen, a Stake lost), the camera goes first to the Stake where it was told, then moves to the last sighting it is about. It glides or cuts by the director's own rule for distance. The caption is in the recap's form: "Reported at 5:10: two raiders east of B3, seen 3:40".
   - **How it feels:** the story of the news in the order you learnt it.
   - **Cost:**
     - a new kind of sight in `director.rs`;
     - the gateway's caption lines, written as one caption per homecoming rather than one per sighting, so a large report does not flood the screen (item 287 (1)).
2. **The reported place only.**
   - **What it shows:** the camera cuts to the old place.
   - **How it feels:** quicker, but it shows a scene as though it were happening now.
   - **Cost:** about the same as option 1, less the first move.
3. **Stay put.**
   - **What it shows:** late reports get a caption only, and the camera follows only live events.
   - **How it feels:** the calmest, but it misses homecomings, the game's new drama.
   - **Cost:** the captions only.

## 8. What is heard

**Why it matters.** Today the ear plays a feed row at its place as it is told, in a Push that is not being skipped (item 282 (2)). Under the told picture, a blast told two minutes late would sound as if it were happening now, somewhere it is not. Gunfire heard beyond sight is ruled (item 351 (5), lane `sense5`): a machine hears that a gun fired some way off and roughly where, never what or whose. It is told like any report, and it is unconfirmed.

1. **Two voices and a thud (Recommended).**
   - **Live news** keeps its event sounds. Cable news to the core counts as live, because it is told as it happens.
   - **Late news** plays no event sound. A scout's return plays one homecoming cue at the Stake: a low two-note knock. Like every sound, it is named for how it sounds, not with a game word (item 282 (1)).
   - **Heard gunfire, when told live,** is a muffled, distant thud at the rough place the gateway sends, never an exact one. The client never jitters it itself. Heard gunfire told late is words only, like any late news.
   - **Radio's own sound** is left to the radio batch and `radio4`. In the lore, "static" means a channel drowned out (`terms.md`), so a hiss on every radio report would blur the two.
   - **How it feels:** the ear never misleads about when.
   - **Cost:** two new synthesised recipes, each pinned by its digest.
2. **Muffled replay.**
   - **What it shows:** late events replay their own sounds, low-passed, at their places.
   - **How it feels:** atmospheric, but a run of old blasts after a homecoming sounds like a fight happening now.
   - **Cost:** a filter on the existing sounds.
3. **Words only.**
   - **What it shows:** late news is silent, and only the caption marks it.
   - **Cost:** nothing.
   - **How it feels:** homecomings are easy to miss.

**The Pall's own sound (asked, and not taken: item 383 (12)).** The recommendation is a quiet synthesised wind-and-ash bed under every match. It grows a little louder when the camera looks over ground never seen, so fog is heard as well as seen.
- **Cost:** a looping recipe, which the sound bank does not hold yet (today's are one-shots), and one line in rule 4's list.
- **The other ways:** a bed with no link to fog, or silence between events as today.

Music was left out of the watch pass (`watch-plan.md` section 4) and stays a later lane if the owner asks for it.

## 9. Your commander during a Push

**Why it matters.** A playbook's conditions in a Push read what the commander sees (item 351 (2)), and in a Lull the seat knows what the commander saw (item 351 (3)). Under the told Push view (item 359 (1)) the commander out in the field is a unit out of touch, so the screen could show it at its last report while its own orders react to what it sees now. The reviews of item 359 raised this as the owner's to say.

**Answered** (item 360 (4)): the owner picked the first option, put to them as "Live, with its sight (Recommended)", and gave a direction for the commanders' story with it, which `link-brief.md` takes up. The option stands as written below.

1. **Live, with its sight (Recommended).**
   - **What it shows:** the commander and what it sees are drawn live. Everything else it has not reported stays as the told view draws it.
   - **How it feels:** you follow your commander's walk as it happens, and the rest of the map waits for news. The commander is the seat's own eyes in the field and the one hand that changes anything, so drawing it live keeps the screen and its orders in step.
   - **Cost:** one more reader of the commander's sight in the gateway's Push view; nothing in the sim.
2. **As any unit out of touch.**
   - **What it shows:** the commander is drawn at its last report until it reaches a Stake.
   - **How it feels:** the purest realism, but the film then shows an empty walk while the commander acts on what it sees.
   - **Cost:** nothing beyond the told view.
3. **Live body, told sight.**
   - **What it shows:** the commander's body is drawn live and its sight is not: you see where it is, not what it is looking at.
   - **How it feels:** a middle way, with a gap between the screen and its orders.
   - **Cost:** one more reader of the commander's place in the gateway's Push view.

## Needs what the project does not have

These wait for the art pass, which AGENTS.md section 11 leaves out of v1 (the vista's markers name the owner, at S6):
- real models for last sightings and figures;
- ash and grain textures (the motes are procedural until then);
- the Pall's final colours.

Recorded sound waits for a proper audio system, which no stage has placed (item 290 (5)). Spoken commentary was left out of the watch pass (`watch-plan.md` section 4). Everything above can be built now from stock nodes, primitives and synthesised sounds.

## What the main session builds once this is answered

- **`sense1b` (sim, already moving chains):** the Stake each report came in at, and only if question 2's option 4 is picked, a heading column.
- **`sense2` (gateway, adding to its lane; security class, two reviews):**
  - the seen-cell texture;
  - each sighting's age and age step on every listing;
  - a feed row's two times and its "late" flag;
  - the Stake a report came in at;
  - one caption per homecoming;
  - the unreported things, sent only under the host's test switch to the human seat's own client.
- **`sense4a` (client):** the ground veil from question 1, its ash motes and its fades, with a fixture screenshot.
- **`sense4b` (client):** last sightings, unconfirmed contacts and your own things out of touch, as questions 2 to 5 rule, each a line in rule 4's list.
- **`sense4c` (client):** news arriving, the test switch's request, banner and outline, and the director's and narrator's handling of late reports (questions 6 and 7), with `unlock.rs`'s header amended.
- **`sense4d` (client):** the homecoming cue and the Pall's sound bed (question 8), as synthesised recipes pinned by digest.
- **How the client lanes merge:** each changes rule 4's list (a contract file) and `godot/`, so each gets two reviews, and `cargo xtask package` runs on it before it merges.
- **`sense5` and `radio4` (later):** the heard-gunfire thud with `sense5`. Radio's look, tag words and sound go with M8's client lane, as the radio batch rules.
