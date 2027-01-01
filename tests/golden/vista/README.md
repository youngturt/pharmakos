<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: GPL-3.0-or-later AND (MIT OR Apache-2.0)
-->

# `vista/` — the rendered screenshots, and the client's two text goldens

**Filled by T16** (`godot/` and `crates/client-gdext`); the diagnostic rows and
the wizard's first page (T19's shots) were committed and compared by T20, when
the `screenshot` step became required.

Eighteen files, and none of them is compared by the `golden` step
(`xtask/src/golden.rs` lists `vista/` in `SELF_COMPARED_AREAS`):

| File | Compared by | Re-baselined with |
| --- | --- | --- |
| `expected.vista.png` | `cargo xtask screenshot`, with a tolerance, on the Linux leg | a deliberate re-render (below) |
| `expected.rows.png` | the same | the same |
| `expected.wizard.png` | the same | the same |
| `expected.ring.png`, `expected.lobby.png`, `expected.templates.png`, `expected.playtest.png`, `expected.rule_list.png`, `expected.picker.png` | the same | the same |
| `expected.out_of_touch.png`, `expected.test_view.png`, `expected.last_sightings.png`, `expected.unconfirmed.png`, `expected.veil.png`, `expected.pulse.png`, `expected.heard.png` | the same | the same |
| `expected.geometry.txt` | `crates/client-gdext/tests/vista_fixture.rs`, byte for byte, on every leg | `PHARMAKOS_BLESS_VISTA=1 cargo test -p pharmakos-client-gdext` |
| `expected.events.txt` | `crates/client-gdext/tests/event_list.rs`, byte for byte, on every leg | the same |

The two text goldens write their fresh output to
`<target>/golden/vista/actual.*.txt` whether they pass or not, so a red run
leaves the new file on disk to be diffed. `actual.geometry.txt` is also uploaded
by every `cargo xtask ci` leg and byte-compared across Windows, Linux and macOS
by the `cross-OS determinism guard` job.

## `expected.geometry.txt` — the client's geometry for the keyframe fixture

One line per chunk of the map: the chunk's index and corner in the **mesher's**
axes (y up), then the vertex and index digests in the mesher golden's own format
(xxh3-64 over 28 bytes a vertex and 2 bytes an index, `mesher/README.md`), then
the counts. The input is `godot/fixtures/view_keyframe.jsonl` — a byte-identical
copy of `gateway/view_keyframe/expected.keyframe.jsonl`, the gateway's own
golden — pushed through exactly what the live client does with a `get_view`
answer: the `_status` footer split off, the lower-case enum spelling translated
back, every chunk's run list decoded by `pharmakos_proto::chunk_rle`, each wire
material looked up in the palette table (`view::palette_of`; an unknown value
draws nothing), the chunk transposed into mesher order, the whole map lit by the
mesher's flood fill, and each chunk meshed with its six real neighbours.

The wire carries no chunk digest (T16a cut it), so this is the client's half of
the view pinned end to end. A diff means one of:

* **the gateway's keyframe golden moved** — the vista fixture test fails first,
  because the copy under `godot/` no longer matches. Copy it again; the reason
  belongs to the gateway's pull request (map generator, run-length codec or the
  view's shape; `gateway/README.md`).
* **the mesher moved** — `mesher/` will have moved too, and it explains why.
* **the client moved** — the palette lookup, the transposition, the light
  wiring or the border gathering. That is this crate's behaviour change, and the
  vista golden will usually move with it.

## `expected.events.txt` — the live event list

The rows the watch rig renders from `crates/client-gdext/tests/fixtures/
get_segment_feed.json` (a `get_segment_feed` result generated through the
codec): one row per event, in the feed's order, as `m:ss  kind  text`. The event
list is a view of the segment feed and of nothing else, so a row added, dropped,
merged, reordered or reworded by the client is the diff this file exists to
show. A new *event kind* is not a diff here: the fixture holds the kinds it holds
until somebody adds one to it.

## `expected.vista.png` — the rendered vista

`expected.vista.png` is a 1280 x 720 render, taken **windowed under xvfb and
lavapipe on Linux**. It is the one golden in the tree that is *not* compared byte
for byte: `xtask/src/png.rs` compares it with a tolerance — the mean absolute
per-channel difference, and the share of pixels differing by more than 32.

Three things this file is not, each learned the expensive way in spike G1
(§10.12):

* It is not taken with `godot --headless`. That selects the dummy rendering
  driver, `frame_post_draw` never fires, and a screenshot coroutine awaiting it
  parks for ever — silently, producing no PNG and no error.
* It is not compared for equality. G1 measured 1.14 % of pixels differing *at
  all* between a Quadro and lavapipe on identical geometry, so exact equality
  would be permanently red.
* It is not a substitute for `mesher/`'s digests. The geometry golden is the
  stronger of the two and needs no GPU; the screenshot is an alarm that says
  "look", not a certification.

The first render of every fresh checkout is preceded by
`godot --headless --path godot --import`, which writes
`res://.godot/extension_list.cfg`. Without it the extension's classes
instantiate as placeholders and the scene fails on its first call. G1 lost four
CI runs to this.

### How it is rendered, and how it is re-rendered

The scene is `res://scenes/vista_shot.tscn`, reached through the project's main
scene with `--scene=` and `--shot=` after `--` (`xtask/src/main.rs`,
`step_screenshot`). It starts **no host**: it feeds every line of
`godot/fixtures/view_keyframe.jsonl` through `view_apply`, the same decode entry
the live watch rig uses, drains the upload queue to empty under item 54's
budget, draws a few more frames with nothing left to upload, and only then reads
the frame back — so the shot is taken on a frame outside any measured series
(nothing in the scene is timed at all). The camera is the rig's whole-map
framing, looking from the north-east (the corner at the map's largest x and
north coordinates is nearest the camera).

Decisions-log item 105 (5): every PNG golden here is rendered by CI's Linux
run, never on a developer's machine. `cargo xtask screenshot` stages the
extension, renders every shot (sixteen, from M8's `ears5`) and only then checks them, so a shot whose
golden is missing is still rendered, its `actual.*.png` is uploaded in the
`vista screenshot (linux)` job's `vista-screenshot` artefact, and the step fails
naming it. Each shot's size and red-channel variance goes out first, as a
`::notice title=<shot> render::` annotation.

**Re-rendering a golden** — deliberately, or because its input moved:

1. delete the golden (`git rm tests/golden/vista/expected.<shot>.png`) and push;
2. the `vista screenshot (linux)` job goes red naming the missing golden, and
   its `vista-screenshot` artefact carries the fresh render
   (`gh run download <run id> -n vista-screenshot`);
3. look at it, for the bug classes below, and commit it as
   `expected.<shot>.png`;
4. write below what it shows and which run rendered it.

**When each shot moves.** The vista moves with the gateway's keyframe fixture,
the mesher and the client's view decode (above). The **wizard** shot's input,
`godot/fixtures/instantiate_suggested.json`, moves whenever Easy's suggestion or
`library/`'s Hold & Build template moves, because it is a copy of the gateway's
`instantiate_suggested` golden (decisions-log item 113 (14)): the pull
request that moves that golden always re-copies the fixture, and re-renders this
PNG from its own CI run only when something the wizard's first page draws moved
(its label, value, mark or why; a comment in the template is none of them), as
`tests/golden/gateway/README.md` and `crates/client-gdext/tests/wizard.rs` say.
The **rows** shot moves whenever the verifier's committed
diagnostics that `godot/fixtures/rows_report.json` carries move
(`crates/client-gdext/tests/editor_fixtures.rs` keeps the fixture honest), or
the editor's row drawing (`godot/scripts/rows.gd`) does; that pull request
re-renders it the same way.

### What the golden shows

Committed from the `screenshot` job's bootstrap render on CI's Linux leg
(workflow run 35820083263, xvfb + lavapipe, Godot 4.7.2), looked at before it
was committed and again by the main session before the merge.

**Re-rendered by S3's `prob`** (pull request #216) when the vista began drawing an own
beacon's ring: taken from the `vista-screenshot` artefact (`actual.vista.png`) of workflow run
45137461179 at `9746210d`, and compared by eye by the main session with the golden it replaced:
identical but for the new ring round seat 0's core.

**Re-rendered by M3's `gun4`** (pull request #346) when the vista began drawing every gun's
danger area (decisions-log item 307): taken from the `vista-screenshot` artefact
(`actual.vista.png`) of workflow run 47987008169 at `6a8c2314` (red-channel variance **2506**),
and compared by eye by the main session with the golden it replaced: identical but for the
see-through red sphere round seat 0's core, the core gun's reach of 24 voxels that the
fixture now carries, which the higher ground hides in part.

**Re-rendered by M7's `sense4-ground`** (pull request #438) when the ground of every cell the
seat has never seen went under the veil: taken from the `vista-screenshot` artefact of workflow
run 51657421965 at `82987d64` (red-channel variance **501**, since most of the map is now one
drained tone). The fixture says seven cells of 576 are seen, those round seat 0's core: they keep
their colour, with a soft edge, and the rest of the map is a darker, greyer version of itself, its
contour lines, seams and vents still there. The mesher's goldens did not move.

It shows **the whole generated map of the golden seed** (`0x00000000ca5caded`,
384 x 384 x 64 voxels, 12 x 2 x 12 chunks) from above its north-east corner, as
a diamond on the ash-grey sky of the Pall: open dirt terrain with the generator's
contour steps visible as fine lines, the scrap seams as pale-yellow blobs, the
heat vents as small blue patches, the stone of the map's rim along the two near
edges, and seat 0's own beacon and units as small markers near the right-hand
corner of the frame (the beacon a glowing yellow pillar), with the beacon's sphere of authority
drawn round it as a thin flat orange ring at the radius the view sends (24 voxels, the rules
table's base; S3's `prob`). Nothing else stands on it, because the
fixture is seat 0's view of the opening Lull. Checked by eye for the bug classes
this golden exists for: no cracks between chunks, no missing chunk, no
back-face-culled holes, and the tops facing the camera (winding correct).

The terrain reads as one flat colour because every open voxel is lit to
`light_max` under the flood fill and the top face is unshaded; that is the
placeholder palette and shading (mesher `PALETTE`, `FACE_SHADE_256`, and
`client-gdext`'s `view::palette_of`), all art PLACEHOLDERs for S6.

### What the rows and wizard goldens show

Both committed from the `vista screenshot (linux)` job of workflow run
36298943791 (pull request #47's first run; xvfb + lavapipe, llvmpipe under
Vulkan 1.4, Godot 4.7.2), taken from its `vista-screenshot` artefact, looked at
before they were committed and again by the main session before the merge. The
same run's notices gave their red-channel variance: **742** for the rows and
**612** for the wizard, against `png::MIN_VARIANCE` = 200 (the vista measured
2491), so neither needs a floor of its own.

* `expected.rows.png` — `rows_shot.tscn` drawing `godot/fixtures/rows_report.json`
  through the bridge's row decode and `scripts/rows.gd`: a dark panel at the
  left of a grey 1280 x 720 frame holding four rows, top to bottom — **Error**
  E0003 at `/declarative/route/0/set_flag` ("This is a word the game keeps for
  later…", no Fix), **Error** E0108 at `/declarative/handlers/0/cooldown_ms`
  with a "Fix: Set the cooldown to 5000 ms" button, **Warning** E0008 at
  `/meta/fingerprint` with a "Fix: Remove the stale fingerprint" button, and
  **Error** E0403 at `/declarative/route/0/place_beacon/at/voxel` (no Fix). Each
  row has its coloured severity square, the severity in words, the plain
  sentence, and the code and pointer; a Fix button appears only for the two
  machine-applicable patches.
  **Re-rendered by S3's `vfy6` lane** (pull request #179), taken from the
  `vista-screenshot` artefact of workflow run 43677665128 at `5f3aaec6`, and
  looked at by the main session before it was committed: the fixture's four
  reports gained decision 8's `I0003` notes, so the panel now holds nine rows
  and the 720-pixel frame shows the first five — **Error** E0003 (no Fix),
  **Error** E0108 with its Fix (the pointer wraps after `cooldown_m`), **Note**
  I0003 at `/declarative/route/0/on_fail` ("A setting left out takes its named
  default.") with a "Fix: Write the default out" button, the same **Note** at
  `/declarative/handlers/0/body/0/on_fail`, and the top of the **Warning**
  E0008 row, cut by the frame's bottom edge. The rows below it are drawn and
  not in the picture. A note's square and word are blue.
* `expected.wizard.png` — `wizard_shot.tscn` drawing
  `godot/fixtures/instantiate_suggested.json` through the bridge's wizard decode
  and `scripts/wizard.gd`: the same panel holding the Hold & Build wizard's first
  page — the label "Which heat vent the Build beacon covers: the nearest one you
  do not cover yet, or one by name" (on two lines), the raw value
  `{"feature_id":"vent_150_13"}` in the field with a "Send this value" button,
  the mark "suggested by the built-in operator", the why ("A Build beacon at
  the edge of your core's sphere holds the heat vent nearest your core in its
  own."), and "Use this playbook" and "Close". No heading: a hostless scene has
  no `list_templates` title. Re-rendered by S1's `oper` lane (pull request
  #96), taken from the `vista-screenshot` artefact of its first run, workflow
  run 37884252755 (red-channel variance **632**), when the template's first
  page became the vent's description and the operator's suggestion a name
  (decisions-log item 127 (12)); the panel, the mark, the why and the buttons
  did not move, only the label, which wraps, and the value.

Both are flat UI panels on the placeholder theme, so a font, theme or layout
change in Godot moves them as surely as a change to their input does.

### What S3's six goldens show

`expected.ring.png`, `expected.lobby.png`, `expected.templates.png`,
`expected.playtest.png`, `expected.rule_list.png` and `expected.picker.png` are
the shots S3's client lanes added scenes for, compared from S3's `cert3` (pull
request #246). All six were committed from the `vista screenshot (linux)` job of
workflow run 45849637882 at `ad3dcb62` (xvfb + lavapipe, Godot 4.7.2), taken
from its `vista-screenshot` artefact. The job was run twice on that head (the
run's first attempt and a re-run of the job alone), and the six renders of the
two attempts are **byte for byte identical**, as are the vista, rows and wizard
renders beside them; the main session compared them, looked at each, and only
then committed them. The run's notices gave their red-channel variance against
`png::MIN_VARIANCE` = 200: ring **3428**, lobby **803**, templates **617**,
playtest **806**, rule list **782**, picker **1008**. The same two thresholds
in `xtask/src/png.rs` apply to them as to the other three.

* `expected.ring.png`: `ring_shot.tscn`, with no host, feeding the opening
  view and then the view once the Resonance Spire stands through the bridge and
  the vista. **Re-rendered by M3's `gun4`** (pull request #346) from the same run's
  artefact at `6a8c2314` (variance **4277**), when both fixtures began to carry every gun's
  danger area (decisions-log item 307): the core's see-through red sphere (24 voxels) in
  the first view, and in the second the core's, the autocannon's (20) and the mortar's
  going up (40), with the mortar's fainter blast shell (43) round it; the spheres tint the
  ground and the markers they cover, and the ring still shows through. Compared by eye by
  the main session with the golden it replaced: identical outside the spheres. The
  danger area's look is an art PLACEHOLDER for S6, as the ring's is.
  **Re-rendered by M7's `sense2-ground`** (pull request #436) from workflow run 51594485478's
  artefact at `88e9ae4a`, when `view_built.jsonl` began to draw ground out of sight as the
  seat was last told of it: one mined voxel at the scrap seam's edge now shows dug out.
  Compared with the golden it replaced: 38 pixels differ, all round that voxel.
  **Re-rendered by M7's `sense4-ground`** (pull request #438) from workflow run 51676982834's
  artefact at `e7989bde` (variance **3288**): the ground away from the core lies under the veil, with a few ash motes
  over the nearest of it, and the pillar, the ring, the spheres and the units are as they were.
  The camera is close over seat 0's core near the map's corner: the
  beacon's glowing yellow pillar with the seat's units beside it, a scrap seam
  and a heat vent near it, and the core's sphere drawn as a thin flat orange
  ring at the grown radius the second view sends (36 voxels; the base is 24,
  and the scene fails unless the first view drew 24 and the second 36). The
  ring floats at the beacon's own height, so the higher ground toward the
  map's interior hides two stretches of it and it runs on over the void past
  the map's edge; that is the placeholder ring of `vista.gd`, an art
  PLACEHOLDER for S6.
* `expected.lobby.png`: `lobby_shot.tscn` drawing a finished Probation match's
  feed and recap: the "New match: Probation" button, "Match: Probation",
  eleven event rows (`safe_playbook_filed` through `licence_awarded`, and the
  Ledger's notice of licence as the last), the recap of round 1 in the
  gateway's sentences, and "The Ledger's memos to you:" with the notice of
  licence under it.
* `expected.templates.png`: `templates_shot.tscn` drawing the template list in
  the editor's panel: Defend the Core, Expand & Mine, Hold & Build (in the
  accent colour, with "Start with hold_and_build: it is the advisor's pick."
  under it), Raid an Enemy Beacon and Safe playbook.
* `expected.playtest.png`: `playtest_shot.tscn` with Playtest mode switched on:
  the check button, the paragraph that says what the client keeps and that
  nothing leaves the computer, "Recorded so far: 0 Push(es), 0 of them skipped,
  0 Lull(s).", the survey's two choice questions unanswered, the free-text
  answer "The rule list: I wanted to see why my scout turned back." with "56 of
  4000 characters.", the sentence about reading the four files, and the
  "Export playtest bundle" button.
* `expected.rule_list.png`: `rule_list_shot.tscn` drawing Expand & Mine's
  rendered playbook in the panel: the title, "Written from a built-in
  template.", the summary, the Route with step 1 (`place_mine`, its values as
  links) and step 2 (`back_home`), then Rules with rule 1 ("flee"), an orange
  bracket in the margin joining the step and the rule a lint names, the lint's
  sentence in orange ("Never fires while the rule joined above it is true:
  ..."), and the rule's body down to the frame's bottom edge, which cuts the
  27 drawn lines.
* `expected.picker.png`: `picker_shot.tscn` drawing the condition picker's
  tree: Clock opened to "Time into the segment" with its two fields, the
  locked rows in grey ("The rest of the clock (locked: from S6)", "Commander's
  position (locked: from S6)", "A beacon's reports since (locked: from S6)",
  "Aggregates (locked: from S6)"), the Commander and Own beacon groups, and
  the start of Enemy knowledge at the frame's bottom edge; 83 rows were drawn
  and the tree scrolls. **Re-rendered by M8's `ears4`** (pull request #474) from workflow
  run 53080310165's artefact at `03efca03` (variance **1009**), when "Gunfire heard near" and its
  fields joined the list below the frame: 86 rows are drawn. The main session looked at
  both: the rows in view are the same, and the scroll bar is a little shorter.

All but the ring are flat UI panels on the placeholder theme, so a font, theme
or layout change in Godot moves them as surely as a change to their input does.

### What M7's five goldens show

`expected.out_of_touch.png` and `expected.test_view.png` are the shots M7's `sense4-own`
(pull request #429) added, committed from the `vista screenshot (linux)` job (xvfb + lavapipe,
Godot 4.7.2): the first from workflow run 51372219468 at `5dfe69aa`, the second from run
51396633514 at `674c6e1a`, each taken from its `vista-screenshot` artefact and looked at before it
was committed. The runs' notices gave their red-channel variance: **2004** and **2108**. Each draws a page written by hand,
`godot/fixtures/view_out_of_touch.jsonl` and `view_test_switch.jsonl`, over the opening
keyframe's ground, on a flat stretch near the map's west edge. Every colour in them is an art
PLACEHOLDER for S6.

* `expected.out_of_touch.png`: at the top a Stake in touch, a tall glowing yellow post with its
  orange ring, and by it the commander, a build drone and a Sentry in the seat's teal, each with
  its green bar. A dashed light-blue cable runs from it to the cut, a small red cross, and on to
  the cut-off Stake: "b_02: no word for 3:40", its top still glowing, its post dark ash three
  quarters of the way up, and no ring. Its Sentry says "last report 3:40 ago". Down the right
  four drones stand at the four steps, "last report 0:20 ago", "1:20", "3:40" and "6:40", each
  greyer than the one before and edged in teal. Nothing at a last report has a bar.
* `expected.test_view.png`: the lobby in a Push. A white banner across the top reads "Test view:
  what your machines see, not yet told", and under it is the watch strip with its Test view
  button down. A Stake, the cut in its cable, an own drone, an enemy drone and an enemy Sentry
  each have an "unreported" tag and a white dashed outline (dashes along the cable, whose cut and
  tag are three quarters of the way to the cut-off Stake); the other Stake, the commander, a
  drone, a Sentry and a second enemy drone have neither.

`expected.last_sightings.png` and `expected.unconfirmed.png` are the shots M7's `sense4-seen`
(pull request #432) added, both from workflow run 51497205399 at `6cebc736`, taken and looked at the
same way; red-channel variance **1739** and **1784**. They draw what the seat remembers of the others,
`godot/fixtures/view_last_sightings.jsonl` and `view_unconfirmed.jsonl`, over the same ground, with
one script, which holds the mark lines' running dashes still. In both a tall glowing yellow Stake
with its orange ring and the commander in the seat's teal are the seat's own, in sight.

* `expected.last_sightings.png`: a page of a Push. Down the right four raiders stand at the four
  steps, "Raider, seen 0:20 ago", "seen 1:20 ago", "seen 3:40 ago, told 1:00 ago" and "seen 6:40
  ago", each greyer than the one before and edged in the enemy's red. "Commander, seen 2:10
  ago" is a larger body among them; "Mortar, seen 4:00 ago, told 1:00 ago" is a round one at the bottom
  left; "Stake, seen 6:20 ago", which no Lull has named yet, is a tall post of dark ash edged in red,
  and does not glow.
* `expected.unconfirmed.png`: a page of a Lull. A tall Stake ("Stake e_03, last seen 4:00 ago, told
  1:00 ago"), a raider with both ages, a mortar and a raider in sight with its green bar are hollow,
  thin red edges with the ground showing through, each under an amber "unconfirmed" clear of the words below it. The raider that
  is not, "last seen 0:45 ago", is solid under its ash. Pink dashes run from the seat's Stake to the
  red Generator in sight and to the ashen one, "Generator, last seen 3:20 ago", and a fainter line to
  the hollow raider in sight.

`expected.veil.png` is the shot M7's `sense4-ground` (pull request #438) added, from workflow run
51676982834 at `e7989bde`, taken and looked at the same way; red-channel variance **1887**. It draws
`godot/fixtures/view_half_seen.jsonl`, a page of a Lull that says half the map is seen, over the same
ground from half as far again. The ground at the top and the right, round the seat's glowing Stake and its
commander, is in its own colour; the near half is darker and drained towards ash, the edge between them soft
and a cell wide, and small pale motes hang over it. The things over veiled ground are as bright as
those over seen ground: the raider "last seen 1:20 ago", the mortar "last seen 1:40 ago" with the pink
dashes to it, their words, and the Stake's orange ring.

The same lane re-rendered the four above from the same run, because their fixtures now say which cells
are seen, those round what each page shows: the ground in the top right corner and along the frame's
edges is veiled, with motes, and everything else is as described. Red-channel variance: out of
touch **2112**, test view **2235**, last sightings **1856**, unconfirmed **1907**.

`expected.pulse.png` is the shot M7's `sense4-spire` (pull request #449) added, from workflow run
52248121079 at `5c8d2424`, taken and looked at the same way; red-channel variance **1494**. It draws
`godot/fixtures/view_pulse.jsonl`, a page of a Push written by hand, over the same ground: a pale blue
column of light over the seat's Sensor Spire and a ring of the same blue round it, held at three tenths
of the reach the page sends. To the left is a Sensor Spire going up, its lamp see-through; to the right
a Resonance Spire, a tower with no lamp; in front an enemy's Sensor Spire, red under the same lamp.
Behind are the seat's glowing Stake with its orange ring, and its commander. The pulse's look and the lamp
are an art PLACEHOLDER for S6.

`expected.heard.png` is the shot M8's `ears5` (pull request #472) added, from workflow run
52998579525 at `bb75ecc4`, taken and looked at the same way; red-channel variance **953**. It draws
`godot/fixtures/view_heard.jsonl`, the gateway's own page of a Push, over the same ground, with the
test switch on: where the seat's machines heard gunfire, a blue wash over each patch's squares, whole
and with no mark in its middle, its edge as strong at every age and its fill fainter with it. The words
beside the brightest say how well and how long ago it was heard. In front, in white stripes, is a
patch the seat was not told of. The wash's colour is a PLACEHOLDER for S4's stage demo.

### What a diff in the PNG means

The comparator prints both statistics and the worst single-channel delta, and
publishes them as a `::notice::` annotation because GitHub hides job logs and
step summaries from logged-out viewers.

* **The mean moved and the worst delta did not.** A rasteriser tie-break — a
  driver update, a Mesa version. Look at `mesher/`: if its digests are
  unchanged, the geometry is unchanged and this is the alarm saying "look", not
  "this is broken".
* **The worst delta is large and localised.** Cracks, missing faces or inverted
  winding — the bug class this golden exists to catch. Check `mesher/` and the
  quad walk's winding before regenerating anything.
* **The image is blank or near-uniform.** The variance floor catches this. It
  usually means the run fell back to a different renderer: G1 found that
  pointing `VK_ICD_FILENAMES` at a missing lavapipe ICD makes the Vulkan loader
  find *no* driver, after which Godot silently switches to OpenGL 3. Let the
  loader enumerate the installed ICDs instead.
* **The sizes differ.** A windowed run is clamped by the xvfb screen size (G1
  asked for 1920 x 1080 on a 1920 x 1080 screen and got 1920 x 1061). That is a
  configuration error, and the comparator reports it as one rather than as a
  difference.

### Who compares the PNG

Not the `golden` step. `xtask/src/golden.rs` names `vista/` in
`SELF_COMPARED_AREAS` and leaves it alone: the fresh render exists only on the
Linux leg that produced it, the `golden` step runs before `screenshot`, and a
byte comparison would replace the tolerance below with exactly the equality test
G1 measured as permanently red. `cargo xtask screenshot` is what compares it, and
what re-renders it.

The thresholds are G1's *measured* shape — mean at most 0.004/255 (G1
measured 0.0039, rounded up to the next thousandth) and **zero** pixels over
32 — which is skeleton-plan §7 decision 22, logged as decisions-log item
116 (6)(a): a regression alarm rather than a certification. They held at zero
pixels on the first real vista (item 110 (6)), and the same two constants in
`xtask/src/png.rs` apply to the rows and wizard shots. The spike's own
`compare_vista.py` shipped with a gate roughly 1 500× looser (6.0/255, 2 % over
32); at 2 % of a 1280 x 720 frame a missing chunk covering ~18 000 pixels passes,
which is a green tick that means nothing.
