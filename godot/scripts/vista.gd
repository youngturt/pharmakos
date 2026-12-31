# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The vista: the terrain the view feed delivered, the things standing on it, under the
# Pall.
#
# Everything here is a view. The terrain is decoded, lit and meshed by the bridge
# (crates/client-gdext/src/view.rs) and uploaded to the RenderingServer under item 54's
# per-frame budget - this script only tells it where the camera is. The entities are the
# complete visible list the last completing page of the view carried: an id absent from
# it is gone, so the markers are replaced, never merged (decisions-log item 107 (5)).
#
# There is no visibility rule in this file: the full-map unlock at elimination or match end
# is the gateway's policy change and arrives as ordinary view pages under the same token, and
# so does what its test switch (the lobby's Test view button) adds. The source-text test
# `crates/client-gdext/tests/unlock.rs` holds every script in godot/ to that.
#
# Entities are placeholder primitives until the art pass (skeleton plan T16). Positions
# arrive in whole voxels, so a marker eases towards its latest position. A unit the view
# gives a heading turns to it (the bridge hands the heading over as a draw yaw); anything
# else faces the way it last moved (walled floats).
#
# PLACEHOLDER: every entity marker's shape and colour in this file — OWNER, at S6.
#
# S2 (S2's plan, task `view`): shells, wrecks and ruins are markers of their own, and
# every entity the view gives hit points to carries a bar over it, filled by its `hp`
# over its `max_hp` exactly as the gateway sent them. What a seat sees of another seat's
# asset is the gateway's fog filter's (decision 5): an entity without `hp` draws no bar,
# never an empty one. A wreck and a ruin are nobody's (the wire's owner is ""), so they
# draw in nobody's colour. An id the view keeps but whose kind, subtype or owner changed
# is drawn afresh, because the marker's shape and colour are read from those three.
#
# S3 (S2's stage demo, decisions-log item 155 (3) 4): a structure carries its name over it, drawn
# only when the camera is close enough to read it, and it decides nothing.
#
# S3 (S3's `fixq-c`, items 1 to 3, on `probw`'s wire): a structure, a wall and a ruin are drawn by
# the look the view sends (`look`: a block, a tower, a dish or a slab, at its size in whole voxels
# from the voxel it names), and named by the view's `title`, the gateway's words, "Wall" and
# "Mortar, going up" included. A structure the view says is going up (`building`, sent for this
# seat's own only) is drawn see-through; nothing here reads going up from its hit points, so
# another seat's structure at half its hit points is drawn standing, with its bar. A look the
# bridge cannot name refused the page before it came here (`view.rs`, fix pass 1); a look this
# script still cannot draw (no look, an edge it cannot read, a shape it has no primitive for) is
# not drawn at all, and said in the log: never a guessed block.
#
# S3 (S3's `prob`, the plan's E3): a beacon the view gives a sphere radius
# (`sphere_radius_voxels`, on this seat's own beacons) carries a flat ring of that radius, in
# voxels as sent, on the plane of the voxel the beacon stands on: the rules table's base, grown
# while a finished Resonance Spire stands on it, both the gateway's number. Another seat's
# beacon is sent no radius, so it carries no ring. The ring is a view of a number: it computes
# no reach and nothing reads it back. It follows the view through a Push as in a Lull, and is
# redrawn when the radius the view sends changes.
#
# M7 (sense4-own; docs/design/fog-brief.md, parts 2, 5 and 6): what the view says of the seat's news
# of a thing is drawn as sent. An own thing out of touch stands at its last report under ash, more
# of it at each step the gateway names (`REPORT_ASH`); a thing the seat was not told, which only the
# gateway's test switch sends, has a white dashed outline and a tag; and a unit still out in a Lull
# has a tag. Nothing here compares an age or knows whether the switch is on.
#
# M7 (sense4-seen; docs/design/fog-brief.md, parts 3 and 4): a contact the seat remembers and does not
# see, a row of the view's own, stands where it was last seen in its kind's own shape, outlined in its
# owner's colour, under the ash of the step the gateway names, with its ages in words as sent. One the
# view calls unconfirmed, remembered or in sight, is hollow, the edges of its shape and no fill, with
# the word over it: a hollow figure means that and nothing else. A row leaves when the view stops
# sending it.
#
# M7 (sense4-news; docs/design/fog-brief.md, part 6): how news arrives. In a Push a contact newly
# remembered, or remembered at a new place, fades in; ground that changed cross-fades, which the
# bridge draws (`view_fade`); and one ring goes out from each Stake news was told at. Drawing only:
# all of it runs on the frame's delta, and a still picture ends it at once (`settle_markers`).
#
# M7 (sense4-ground; docs/design/fog-brief.md, part 1): the ground of each cell the view says nobody of
# the seat's has seen lies under a veil (`scripts/veil.gd`), and a cell newly seen clears as changed
# ground fades, on the bridge's one clock.
#
# M7 (sense4-spire; docs/design/sensing.md, section 6): a structure the view sends a pulse's reach for
# is a Sensor Spire and has a lamp on its tower, ashed or hollow as the tower is, which the Resonance
# Spire of the same look has not. On the feed's line that one pulsed, a column of light stands where
# the line says and a ring goes out from it to the reach the view sent; both are gone after
# `PULSE_LASTS`. The line is the same to whoever sees the Spire, and nothing here says what a pulse
# found.
#
# M8 (ears5; docs/design/sensing.md, section 7): where gunfire was heard is a wash over the ground's
# squares, and words under the cursor (`scripts/heard.gd`): never a marker, since nobody knows who
# fired.

extends Node3D

const MesherRules := preload("res://scripts/mesher_rules.gd")
const Values := preload("res://scripts/values.gd")
const Strings := preload("res://scripts/strings.gd")

## How quickly a marker closes on its latest position, per second.
## PLACEHOLDER: the markers' easing rate — OWNER, at S6.
const EASE_RATE := 6.0
## The smallest move that turns a marker to face along it, in voxels.
## PLACEHOLDER: the markers' turning threshold — OWNER, at S6.
const TURN_AFTER := 0.05

## Colours: own, another seat's, and nobody's.
## PLACEHOLDER: the own, other and nobody colours — OWNER, at S6.
const OWN_COLOUR := Color(0.20, 0.85, 0.80)
const OTHER_COLOUR := Color(0.90, 0.30, 0.25)
const NOBODY_COLOUR := Color(0.60, 0.60, 0.60)
## A beacon's emissive glow under the Pall.
## PLACEHOLDER: the beacon's glow — OWNER, at S6.
const BEACON_GLOW := Color(1.0, 0.62, 0.20)
## A shell's glow in flight, and a wreck's and a ruin's darker body.
## PLACEHOLDER: the shell, wreck and ruin looks — OWNER, at S6.
const SHELL_GLOW := Color(1.0, 0.85, 0.45)
const WRECK_COLOUR := Color(0.22, 0.20, 0.19)
const RUIN_COLOUR := Color(0.35, 0.33, 0.31)
## The hit-point bar: its size in voxels, how far over the marker's top it floats, and
## its two colours.
## PLACEHOLDER: the hit-point bar's size and colours — OWNER, at S6.
const BAR_SIZE := Vector2(2.4, 0.3)
const BAR_LIFT := 0.8
const BAR_BACK := Color(0.25, 0.05, 0.05)
const BAR_FILL := Color(0.30, 0.90, 0.35)
## How far the fill floats in front of the back, in voxels, so the two never fight for
## the same depth at a distance.
const BAR_GAP := 0.03
## A structure's name: how far over its bar it floats, how large it is drawn, and how far off the
## camera still draws it, all in voxels. The size keeps `autocannon` inside the kit's 4-voxel
## anchor spacing, and past the range a name is under 10 px tall at the owner's window; both are
## measured by `client_check.gd`'s `_check_the_name`.
## PLACEHOLDER: the structure name's size and range — OWNER, at S6.
const NAME_LIFT := 1.0
const NAME_PIXEL := 0.02
const NAME_RANGE := 55.0
## A beacon's ring: how wide its band is drawn, how far over the beacon's voxel plane it floats
## (so the ground under it does not hide it), and its colour, all presentation.
## PLACEHOLDER: the sphere ring's width, lift and colour — OWNER, at S6.
const RING_WIDTH := 0.35
const RING_LIFT := 0.15
const RING_COLOUR := Color(1.0, 0.62, 0.20, 0.85)
## A Sentry's arc (decisions-log item 256): a quarter of a sphere ahead of it out to the reach the
## view sent, drawn in the marker's own frame, so it turns with the facing the marker turns to. The arc is
## the sim's quarter, its two edges the diagonals either side of the facing (`ARC_HALF_TURN`, an
## eighth of a turn each side). PLACEHOLDER: the arc's look — OWNER, at S6.
const ARC_COLOUR := Color(1.0, 0.25, 0.2, 0.22)
## A gun with no arc's danger area (decisions-log items 299 and 307): an autocannon's, a mortar's
## or a core's reach as the view sent it, a disc about the gun at its own level, in the arc's
## colour; and for a gun whose shell bursts, the blast that widens it, a band past the reach,
## fainter. The reach is a distance in three dimensions (the sim's range test), so the disc is the
## level slice of it. PLACEHOLDER: the danger area's look — OWNER, at S6.
const BLAST_COLOUR := Color(1.0, 0.25, 0.2, 0.10)
const DANGER_SEGMENTS := 96
## A beacon's holdfast marks (S4's slice 2; holdfast.md, section 13), drawn above its glow: the
## grade in force, a lit diamond; the pressed record's grade when the view says it is higher, a
## hollow diamond beside it; and the entry pip, a small lit ball under them. Each colour names a
## grade the view sends by name, and nothing here works one out.
const HOLDFAST_LIFT := 10.5
const MARK_EDGE := 1.0
const MARK_SPACING := 1.5
const PIP_RADIUS := 0.3
const HOLLOW_ALPHA := 0.3
const GRADE_COLOURS := {"unkeyed": Color(0.62, 0.64, 0.70), "vouched": Color(1.0, 0.84, 0.30), "commissioned": Color(0.35, 0.80, 1.0)}
const PIP_COLOUR := Color(0.40, 1.0, 0.55)
## A surety as the view sends it (M4; holdfast.md, section 13): a guarantor's badge lit and a
## ward's hollow, west of the grade's mark, and a dashed line from each guarantor to its ward,
## drawn over the ground as a cable is. The colour names no rule.
## PLACEHOLDER: the surety's badge and line colour — OWNER, at M4's demo.
const SURETY_COLOUR := Color(0.95, 0.55, 1.0)
const SURETY_LINE_COLOUR := Color(0.95, 0.55, 1.0, 0.75)
## The Ledger's book on a Stake whose study the view sent, in a Push (M5's study4; study.md,
## section 3.3: its own seat's, or every seat's to a spectator with no fog), a flat slab above the holdfast marks: hollow while no clean book is due, lit while one
## is due, and in the marked colour once there is a mark against it (M6's). Each colour names a book the view sends
## by name, and nothing here works one out.
## PLACEHOLDER: the book badge's look and colours — OWNER, at M5's demo.
const BOOK_COLOURS := {"not_yet": Color(0.62, 0.64, 0.70), "due": Color(0.55, 0.95, 0.75), "marked": Color(1.0, 0.30, 0.25)}
const BOOK_LIFT := 1.6
const BOOK_SIZE := Vector3(1.4, 0.3, 1.0)
## What the view says of tampering (M6's tamp4a; study.md, sections 3.4, 3.5 and 3.7), each a
## mark over the thing it is said of: a Stake in doubt, over its book; a stripped gun, or a core
## whose gun is; and a contact no Stake out of doubt has marked, which is hollow (M7's sense4-seen)
## and whose mark lines are fainter too and do not run. A commander at work by hand on another seat's
## gun or key-core has the gateway's words and the time left over it, and a line to the work, in dashes
## until the work starts.
## PLACEHOLDER: the tampering marks' looks and colours — OWNER, at M6's demo.
const TAMPER_LIFT := HOLDFAST_LIFT + BOOK_LIFT * 2.0
const TAMPER_PIXEL := 0.06
const TAMPER_SPACING := 0.9
const DOUBT_COLOUR := Color(1.0, 0.75, 0.15)
const STRIPPED_COLOUR := Color(1.0, 0.30, 0.25)
const UNCONFIRMED_LINE_COLOUR := Color(1.0, 0.30, 0.85, 0.35)
const WORK_COLOUR := Color(1.0, 0.90, 0.55)
const WORK_PIXEL := 0.03
## An own thing out of touch, at its last report (M7's sense4-own): how much ash each step the
## gateway names lays on it, as a share of its figure's colour, and of the height of a Stake's post,
## whose glow is left alone. The oldest step stays under 1, so a figure stays readable. A unit and a
## structure keep an outline in their owner's colour.
## PLACEHOLDER: the ash colours a step — OWNER, at S6.
const REPORT_ASH := {"fresh": 0.25, "a_minute": 0.5, "three_minutes": 0.75, "older": 0.92}
const ASH_COLOUR := Color(0.56, 0.55, 0.53)
const OUTLINE_WIDTH := 0.12
const ASH_SLEEVE := 0.15
const NEWS_PIXEL := 0.03
const REPORT_COLOUR := Color(0.82, 0.81, 0.78)
## A thing the seat was not told, as the test switch's view sends it: a white dashed outline, its
## dashes' length and width in voxels, and how far off the body it stands; and the tags' colour.
## PLACEHOLDER: the test view's outline and the tags' looks — OWNER, at S6.
const UNTOLD_COLOUR := Color(1.0, 1.0, 1.0)
const UNTOLD_DASH := 0.4
const UNTOLD_WIDTH := 0.18
const UNTOLD_GAP := 0.2
## An unconfirmed contact's edges: how wide they are drawn, in voxels, and how many sides a round
## shape's are drawn with, an upright on every third; and how far over the words under it the word
## "unconfirmed" stands, in the label's own pixels, so the two stay apart from every angle.
## PLACEHOLDER: the hollow contact's edges and its word's place — OWNER, at S6.
const HOLLOW_WIDTH := 0.1
const HOLLOW_SIDES := 12
const UNCONFIRMED_OFFSET := 48.0
## News arriving (M7's sense4-news): how long a new mark fades in, how long the ring from the Stake
## goes out, each on the wall clock, how far it goes, in voxels, and its colour. A changed chunk's
## fade time is `CROSS_FADE` in crates/client-gdext/src/fade.rs.
## PLACEHOLDER: a new mark's fade time and the news ring's time — owner, at S4's stage demo.
const MARK_FADE := 1.0
const NEWS_RING_LASTS := 1.5
## PLACEHOLDER: the news ring's reach, band and colour — OWNER, at S6.
const NEWS_RING_REACH := 14.0
## The band's outer edge for an inner edge of one voxel.
const NEWS_RING_BAND := 1.08
const NEWS_RING_COLOUR := Color(1.0, 0.92, 0.70)
## A Sensor Spire's pulse (M7's sense4-spire): how long it lasts, on the wall clock, the share of that
## the ring takes to go out to the reach, and its colour; the column's height and its width; how high
## the ring's band stands, half of it under the Spire's own ground, so a slope hides little of it; and
## the lamp on the Spire's tower: a ball in a hoop, in voxels.
## PLACEHOLDER: the pulse's time, colour and sizes and the Spire's lamp — OWNER, at S6.
const PULSE_LASTS := 2.0
const PULSE_OUT := 0.7
const PULSE_COLOUR := Color(0.62, 0.90, 1.0, 0.6)
const PULSE_COLUMN := Vector2(1.0, 48.0)
const PULSE_BAND := 4.0
const LAMP_BALL := 0.35
const LAMP_HOOP := Vector2(0.75, 0.9)
const LAMP_LIFT := 0.35
const ARC_LIFT := 0.12
const ARC_HALF_TURN := PI / 4.0
const ARC_SEGMENTS := 24
## How many bands the wedge's curved face is drawn in, from straight down to straight up.
const ARC_ROWS := 12
## How many straight pieces a planned Sentry's arc outline is drawn in.
const PLANNED_ARC_STEPS := 16
## A look's primitive within its voxels: a tower's width as a share of its narrower side, a dish's
## foot as a share of its rim and its height as a share of the look's, and how see-through a
## structure the gateway says is going up is drawn, all presentation of the view's own words.
## PLACEHOLDER: the looks' proportions and the going-up see-through — OWNER, at S6.
const TOWER_SHARE := 0.5
const DISH_FOOT := 0.4
const DISH_HEIGHT := 0.5
const GOING_UP_ALPHA := 0.45
## A cable's line between its two Stakes (S4's slice 3): drawn a little over the ground between
## the two beacons' feet, solid while the view says it is whole and in dashes while it is not,
## with a cross where the view says it is first missing.
const CABLE_LIFT := 0.3
const CABLE_COLOUR := Color(0.35, 0.80, 1.0, 0.9)
const CABLE_BROKEN_COLOUR := Color(0.35, 0.80, 1.0, 0.45)
const CUT_COLOUR := Color(1.0, 0.35, 0.25)
const CUT_ARM := 0.8
const DASH := 1.2
## A mark's line, from the top of the Stake whose machine made the mark to what it marked, a unit, a
## structure or a Stake, in sight or remembered: one line per Stake the view names, in dashes, redrawn
## every frame as a unit moves (S4's slice 3).
const MARK_LINE_COLOUR := Color(1.0, 0.30, 0.85, 0.85)
const MARK_FROM_LIFT := 9.0
const MARK_TO_LIFT := 2.0
## A cable as a ribbon draped over the ground of each column its line crosses (the watch pass's
## W5c, decisions-log item 284): its half-width and its lift over the ground, in voxels; and how
## fast a mark's dashes run from the Stake to what it marked, in voxels per second.
## PLACEHOLDER: the ribbon's width and lift and the mark's pulse — OWNER, at the watch pass's demo.
const RIBBON_HALF_WIDTH := 0.45
const RIBBON_LIFT := 0.15
const MARK_PULSE_RATE := 4.0
## How far over the ribbon a cut's cross stands, so it is drawn over it, in voxels.
const CUT_LIFT := 0.1

## The seat this client plays, as the gateway spells a seat: `seat.0`. Empty for a
## spectator. Own against other is `owner == my_seat` and nothing more.
var my_seat := ""

## Chunks still waiting on the drain queue after this frame's uploads; -1 before the
## first drain after a keyframe.
var pending := -1

## id -> {"node": Node3D, "target": Vector3, "kind": String, "subtype": String,
## "owner": String, "at": Vector3i, "yaw": float or null, "fill": MeshInstance3D or null,
## "ring": int (the radius drawn, voxels; 0 for none), "look": Dictionary (as the bridge sent it,
## empty for none), "title": String, "building": bool}
var _markers := {}

## The cables the view sent (S4's slice 3), drawn as lines between two beacon markers and never
## as markers of their own: id -> {"ends": Array of two beacon ids, "whole": bool, "cut_at":
## Vector3i, or null where the view sent none, "unreported": bool}.
var _cables := {}

## The contacts the view says the seat remembers and does not see now (M7's sense4-seen), each drawn
## for its handle: id -> {"node": Node3D, "row": Dictionary, as the bridge sent it}. They are no
## markers: they never move, and `beacons()` and `structures()` list what is in sight.
var _remembered := {}
## How much of each contact fading in is drawn, by handle, 0 to 1 (M7's sense4-news).
var _arriving := {}
## The rings going out from the Stakes news was told at: each `{node, share}`, `share` 0 to 1.
var _news_rings: Array[Dictionary] = []

## The Sensor Spires' pulses drawn now, by the voxel each was told at: `{node, share, reach}`, `share`
## 0 to 1 and `reach` in voxels, 0 until the view has sent the Spire's.
var _pulses := {}
## The one mesh every pulse's column is drawn with, and the one every ring is, one voxel across.
var _pulse_column: CylinderMesh = null
var _pulse_ring: CylinderMesh = null
## The two meshes every Sensor Spire's lamp shares, made with the first, and its paint by age step.
var _lamp_ball: SphereMesh = null
var _lamp_hoop: TorusMesh = null
var _lamp_paints := {}

## The tag of each cable the view says the seat was not told is cut (M7's sense4-own), by its id.
var _cable_tags := {}

## Each cable's ground, by its id: the voxel a thing would stand in over each column of its run,
## walked as the sim walks one, in order from its first end (`bridge.view_ground_line`); empty
## where the view holds no ground in some column of it. Read again only when the cable's ends
## move or the view brings chunks (`_ground_keys`, `_ground_stale`), never once a frame.
var _cable_ground := {}
var _ground_keys := {}
var _ground_stale := true

## The one node the cables' ribbons are drawn into, rebuilt once a view; its lowest and highest
## vertex, for a check.
var _ribbons: MeshInstance3D = null
var ribbon_low := INF
var ribbon_high := -INF

## How far a mark's dashes have run, in voxels; it grows by the frame's time and wraps at a dash
## and its gap.
var _pulse := 0.0

## The one node the cables' and the marks' lines are drawn into, made on first need.
var _links: MeshInstance3D = null

## How many points the last `_draw_links` drew, for the checks: a headless renderer keeps no
## mesh data to read back.
var link_points := 0
## How many vertices the cables' ribbons hold, three a triangle, for a check.
var ribbon_points := 0

@onready var bridge: Node = $Bridge
@onready var rig: Node3D = $CameraRig
@onready var _holder: Node3D = $Entities
@onready var _veil: Node3D = $Veil
@onready var _heard: Node3D = $Heard


## Reads the mesher's rules rows into the bridge. Returns whether it has a world to draw
## into.
func configure() -> bool:
	rig.ground_under = ground_under
	var report: Dictionary = bridge.configure(0, MesherRules.RULES_JSON)
	if not report.get("configured", false):
		printerr("[vista] configure refused: %s" % report.get("reason", ""))
	return report.get("attached", false)


## Takes what the bridge said about one view page. On a completing page the markers are
## replaced by its entity list.
func take_view(view: Dictionary) -> void:
	_veil.keep_still(false)
	# New chunks may change the ground under a cable: its ribbon is read again.
	var chunks: Variant = view.get("chunks", 0)
	if (chunks is int and chunks > 0) or (chunks is Array and not (chunks as Array).is_empty()):
		_ground_stale = true
	if view.has("entities"):
		var in_sight := _markers.duplicate()
		_show(view["entities"], false)
		_show_remembered(view.get("remembered", []), in_sight, view.get("in_push", false), view.get("in_lull", false))
	if view.has("heard"):
		_heard.take(view["heard"], bridge.view_extent())


## The ground the view has under a ray, for the camera's wheel: `hit`, and `at` in the world's
## axes (x, y up, z north), at the foot of the voxel `view_pick` answered, as a marker stands.
func ground_under(origin: Vector3, normal: Vector3) -> Dictionary:
	var picked: Dictionary = bridge.view_pick(origin, normal)
	if not picked.get("hit", false):
		return {"hit": false}
	var at: Vector3i = picked["at"]
	return {"hit": true, "at": Vector3(at.x + 0.5, at.z, at.y + 0.5)}


## Places every marker at once, with no easing, ends every fade and ring, and holds the veil's motes
## until the next page: for a still frame.
func settle_markers() -> void:
	for id in _markers:
		var marker: Dictionary = _markers[id]
		marker["node"].position = marker["target"]
	_draw_arrivals(INF)
	_veil.keep_still(true)


## News was brought to the Stake at `at`, as the bridge said (M7's sense4-news): one ring goes out
## from it.
func news_came_home(at: Vector3i) -> void:
	var ring := _ring(1)
	ring.name = "NewsRing"
	var band: TorusMesh = ring.mesh
	band.outer_radius = NEWS_RING_BAND
	(band.material as StandardMaterial3D).albedo_color = NEWS_RING_COLOUR
	ring.position = Vector3(at.x + 0.5, at.z + RING_LIFT, at.y + 0.5)
	add_child(ring)
	_news_rings.append({"node": ring, "share": 0.0})
	_draw_news_ring(ring, 0.0)


## The rings going out now, for a check.
func news_rings() -> Array:
	return _news_rings.map(func(one: Dictionary) -> MeshInstance3D: return one["node"])


## A Sensor Spire at `at` pulsed, as the bridge said (M7's sense4-spire): its column and its ring are
## drawn from their start. One is drawn at a place, the latest.
func spire_pulsed(at: Vector3i) -> void:
	if _pulses.has(at):
		(_pulses[at]["node"] as Node).queue_free()
	if _pulse_column == null:
		_pulse_column = _pulse_mesh(PULSE_COLUMN.x * 0.5, PULSE_COLUMN.y)
		_pulse_ring = _pulse_mesh(1.0, PULSE_BAND)
	var node := Node3D.new()
	node.name = "Pulse"
	node.position = Vector3(at.x + 0.5, at.z, at.y + 0.5)
	for part in [["Column", _pulse_column, PULSE_COLUMN.y * 0.5], ["PulseRing", _pulse_ring, 0.0]]:
		var shown := MeshInstance3D.new()
		shown.name = part[0]
		shown.mesh = part[1]
		shown.position.y = part[2]
		shown.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		node.add_child(shown)
	add_child(node)
	_pulses[at] = {"node": node, "share": 0.0, "reach": 0}
	_draw_pulse(at)


## The pulses drawn now, by the voxel each was told at, for a check.
func pulses() -> Dictionary:
	var out := {}
	for at in _pulses:
		out[at] = _pulses[at]["node"]
	return out


## An upright tube of light of `radius` and `height`, open at both ends.
static func _pulse_mesh(radius: float, height: float) -> CylinderMesh:
	var tube := CylinderMesh.new()
	tube.top_radius = radius
	tube.bottom_radius = radius
	tube.height = height
	tube.cap_top = false
	tube.cap_bottom = false
	tube.radial_segments = DANGER_SEGMENTS
	tube.rings = 1
	var paint := StandardMaterial3D.new()
	paint.albedo_color = PULSE_COLOUR
	paint.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	paint.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	paint.cull_mode = BaseMaterial3D.CULL_DISABLED
	tube.material = paint
	return tube


## Draws the pulse at `at` as far as it has come: its ring out to the reach over the first `PULSE_OUT`
## of its time, then both fading. The reach is the view's for the Sensor Spire standing there; until
## it has sent one there is a column and no ring.
func _draw_pulse(at: Vector3i) -> void:
	var one: Dictionary = _pulses[at]
	if one["reach"] == 0:
		one["reach"] = _pulse_reach_at(at)
	var share: float = one["share"]
	var ring: MeshInstance3D = one["node"].get_node("PulseRing")
	ring.visible = one["reach"] > 0
	if ring.visible:
		var out := maxf(float(one["reach"]) * minf(share / PULSE_OUT, 1.0), 1.0)
		ring.scale = Vector3(out, 1.0, out)
	_draw_share(one["node"], minf((1.0 - share) / (1.0 - PULSE_OUT), 1.0))


## The reach the view sent for the Sensor Spire drawn at `at`, in voxels; 0 where it drew none.
func _pulse_reach_at(at: Vector3i) -> int:
	for id in _markers:
		if _markers[id]["at"] == at and int(_markers[id]["pulse_reach"]) > 0:
			return int(_markers[id]["pulse_reach"])
	return 0


## How many contacts are still fading in, for a check.
func arriving() -> int:
	return _arriving.size()


## Moves what arrives on by `delta`, an infinite one to its end: the contacts fading in, the rings,
## the Sensor Spires' pulses, and the bridge's changed ground and veil.
func _draw_arrivals(delta: float) -> void:
	for id in _arriving.keys():
		var share := minf(float(_arriving[id]) + delta / MARK_FADE, 1.0)
		if _remembered.has(id):
			_draw_share(_remembered[id]["node"], share)
		if share < 1.0 and _remembered.has(id):
			_arriving[id] = share
		else:
			_arriving.erase(id)
	var going: Array[Dictionary] = []
	for one in _news_rings:
		var share := minf(float(one["share"]) + delta / NEWS_RING_LASTS, 1.0)
		if share < 1.0:
			one["share"] = share
			_draw_news_ring(one["node"], share)
			going.append(one)
		else:
			(one["node"] as Node).queue_free()
	_news_rings = going
	for at in _pulses.keys():
		var share := minf(float(_pulses[at]["share"]) + delta / PULSE_LASTS, 1.0)
		if share < 1.0:
			_pulses[at]["share"] = share
			_draw_pulse(at)
		else:
			(_pulses[at]["node"] as Node).queue_free()
			_pulses.erase(at)
	bridge.view_fade(delta)
	_veil.take(bridge.view_veil(), bridge)


## Draws `ring` `share` of its way out: wider and fainter.
static func _draw_news_ring(ring: MeshInstance3D, share: float) -> void:
	var reach := lerpf(1.0, NEWS_RING_REACH, share)
	ring.scale = Vector3(reach, ring.scale.y, reach)
	((ring.mesh as TorusMesh).material as StandardMaterial3D).albedo_color.a = 1.0 - share


## Draws `share` of every part of `figure`.
static func _draw_share(figure: Node, share: float) -> void:
	for part in figure.find_children("*", "GeometryInstance3D", true, false):
		(part as GeometryInstance3D).transparency = 1.0 - share


## How much of the ground of the column `x`, `y` (the sim's axes) is veiled, 0 to 1, for a check.
func veiled_at(x: int, y: int) -> float:
	return _veil.share_at(x, y)


## What was heard as it is drawn, for a check: `scripts/heard.gd`.
func heard() -> Node3D:
	return _heard


## Looks at the whole map, once a keyframe has told the bridge how big it is.
func frame_whole_map() -> void:
	var extent: Vector3i = bridge.view_extent()
	if extent != Vector3i.ZERO:
		rig.frame_extent(Vector3(extent))


## Opens the camera on this seat's own commander, clear of a panel `cover` pixels wide on the
## window's right; false, with the camera untouched, when the view shows no commander of this
## seat's. The commander is the view's own marker: nothing else is read.
func open_on_own_commander(cover: float) -> bool:
	var commander := my_commander()
	if commander == null:
		return false
	var extent: Vector3i = bridge.view_extent()
	rig.map_extent = Vector3(extent)
	rig.open_on(commander.global_position, cover)
	return true


## This seat's commander marker, or null when the view shows none.
func my_commander() -> Node3D:
	for id in _markers:
		var marker: Dictionary = _markers[id]
		if marker["kind"] == "unit" and marker["subtype"] == "commander" and marker["owner"] == my_seat:
			return marker["node"]
	return null


## The voxel this seat's commander stands on, in the sim's axes, as the view last said;
## `Vector3i(-1, -1, -1)` when the view shows none.
func my_commander_at() -> Vector3i:
	for id in _markers:
		var marker: Dictionary = _markers[id]
		if marker["kind"] == "unit" and marker["subtype"] == "commander" and marker["owner"] == my_seat:
			return marker["at"]
	return Vector3i(-1, -1, -1)


## The marker drawn for the entity the view calls `id`, or null when the view shows none:
## where the editor marks a named Attack target.
func marker_node(id: String) -> Node3D:
	if not _markers.has(id):
		return null
	return _markers[id]["node"]


## How many markers are drawn.
func marker_count() -> int:
	return _markers.size()


## The beacons drawn: `id` (the `b_NN` id `get_beacon` takes), `owner`, and `position`, the
## middle of the marker in the world, for the editor to pick by screen distance; `at`, the voxel
## the view names; `in_doubt` and `stripped` where sent (M6's tamp4a); `last_report` where the
## Stake is out of touch (M7's sense4-own); and its
## holdfast as the view sent it, `grade`, `pressed`, `entered`, `underwritten` and `guarantors`,
## each only where sent (S4's slice 2; M4's surety), which is how the editor knows a Stake's
## words and which presses to offer; and `study`, a Stake's study as sent, where sent (M5's
## study4b).
func beacons() -> Array:
	var out := []
	for id in _markers:
		var beacon := beacon_of(id)
		if not beacon.is_empty():
			out.append(beacon)
	return out


## One beacon as `beacons()` lists it, now; empty when the view draws no beacon by that id. The
## editor's beacon panel reads it each frame, so what it says follows the view (M5's study4b).
func beacon_of(id: String) -> Dictionary:
	if not _markers.has(id) or _markers[id]["kind"] != "beacon":
		return {}
	var marker: Dictionary = _markers[id]
	var node: Node3D = marker["node"]
	var beacon := {"id": id, "owner": marker["owner"], "at": marker["at"], "position": node.global_position + Vector3(0.0, 4.5, 0.0)}
	beacon.merge(marker["holdfast"])
	for key in ["in_doubt", "stripped"]:
		if (marker["tampering"] as Dictionary).has(key):
			beacon[key] = marker["tampering"][key]
	if (marker["news"] as Dictionary).has("last_report"):
		beacon["last_report"] = marker["news"]["last_report"]
	if not (marker["study"] as Dictionary).is_empty():
		beacon["study"] = (marker["study"] as Dictionary).duplicate(true)
	return beacon


## The structures drawn, neither a ruin nor a wall among them: a wall is ground, which the
## gateway never answers as a structure (decisions-log item 251), and is known by the look the
## gateway gives it, the slab `gateway.proto` defines as a wall's, not by a name of the
## vocabulary's. Each: `id`, `owner`, `at` (the voxel
## the view names) and `position`, the middle of the body as drawn, footprint and height, for the
## editor to pick by screen distance as it picks beacons; `arc`, the reach of the arc drawn on
## it, 0 for none, which is how the editor knows a structure takes a turn (decisions-log item 256);
## and `reach`, the reach of the danger area drawn about it, 0 for none (decisions-log item 307).
func structures() -> Array:
	var out := []
	for id in _markers:
		var marker: Dictionary = _markers[id]
		if marker["kind"] == "structure" and String((marker["look"] as Dictionary).get("shape", "")) != "slab":
			var body: Node3D = marker["node"].get_node("Body")
			out.append({"id": id, "owner": marker["owner"], "at": marker["at"], "position": body.global_position, "arc": int(marker["arc"]), "reach": int(marker["reach"])})
	return out


func _process(delta: float) -> void:
	var drained: Dictionary = bridge.view_drain(rig.camera.global_position)
	# A count past `int` is the bridge's refusal (S3's `fixp`): the drain is still owed, and the
	# log says the count could not be read; `pending` keeps its "not known" -1.
	var waiting: Variant = Values.int_of(drained.get("pending", pending))
	if waiting is int:
		pending = waiting
	else:
		pending = -1
		push_warning(Values.unreadable_text(Strings.text("value_pending"), waiting))
	var weight := 1.0 - exp(-EASE_RATE * delta)
	for id in _markers:
		var marker: Dictionary = _markers[id]
		var node: Node3D = marker["node"]
		var goal: Vector3 = marker["target"]
		var step := goal - node.position
		if marker["yaw"] != null:
			node.rotation.y = lerp_angle(node.rotation.y, float(marker["yaw"]), weight)
		elif Vector2(step.x, step.z).length() > TURN_AFTER:
			node.rotation.y = lerp_angle(node.rotation.y, atan2(step.x, step.z), weight)
		node.position = node.position.lerp(goal, weight)
	_draw_arrivals(delta)
	_veil.drift(delta)
	_heard.point(self, rig.camera)
	_pulse = fmod(_pulse + MARK_PULSE_RATE * delta, DASH * 2.0)
	_draw_links()


## The cables the view sent (S4's slice 3): `id`, `ends` (the two beacon ids), `whole`, `ground`
## (how many columns of ground its ribbon lies over; the watch pass's W5c), and `cut_at` where the
## view sent one, for the checks to read what is drawn.
func cables() -> Array:
	var out := []
	for id in _cables:
		var cable: Dictionary = _cables[id]
		var row := {"id": id, "ends": cable["ends"], "whole": cable["whole"], "ground": (_cable_ground.get(id, []) as Array).size()}
		if cable["cut_at"] != null:
			row["cut_at"] = cable["cut_at"]
		out.append(row)
	return out


## The Stakes the view says hold a mark of the unit the view calls `id`, as sent; empty for none.
func marked_by(id: String) -> Array:
	if not _markers.has(id):
		return []
	return _markers[id]["marked_by"]


## Redraws, each frame, what moves with the markers: the straight line of every cable whose run's
## ground the view does not hold (dashed when it is broken), the cross of every cut, over the
## column the view sent and on its ground when the run is held, and every mark's dashed line from
## its Stake's top to what it marked, a unit, a structure or a Stake, in sight or remembered, its
## dashes running towards it, or fainter and still where the view says the contact is unconfirmed; and
## the line from a commander at work by hand to its work (M6's tamp4b). A cable whose run's ground is
## held is a ribbon (`_build_ribbons`, once a view). A line from a Stake that is not drawn is not
## drawn either.
func _draw_links() -> void:
	if _links == null:
		_links = MeshInstance3D.new()
		_links.name = "Links"
		_links.mesh = ImmediateMesh.new()
		var paint := StandardMaterial3D.new()
		paint.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		paint.vertex_color_use_as_albedo = true
		paint.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
		# Drawn after the ribbons, so a cut's cross shows over its ribbon.
		paint.render_priority = 1
		_links.material_override = paint
		_holder.add_child(_links)
	var points := PackedVector3Array()
	var colours := PackedColorArray()
	var lift := Vector3(0.0, CABLE_LIFT, 0.0)
	for id in _cables:
		var cable: Dictionary = _cables[id]
		var ends: Array = cable["ends"]
		if ends.size() != 2 or not _is_kind(String(ends[0]), "beacon") or not _is_kind(String(ends[1]), "beacon"):
			continue
		var from: Vector3 = (_markers[String(ends[0])]["node"] as Node3D).position + lift
		var to: Vector3 = (_markers[String(ends[1])]["node"] as Node3D).position + lift
		var ground: Array = _cable_ground.get(id, [])
		if ground.size() < 2:
			if cable["whole"]:
				_line(points, colours, from, to, CABLE_COLOUR)
			else:
				_dashes(points, colours, from, to, CABLE_BROKEN_COLOUR)
		if cable["cut_at"] is Vector3i:
			var centre := _cut_centre(cable["cut_at"], ground, from, to)
			_line(points, colours, centre - Vector3(CUT_ARM, 0.0, CUT_ARM), centre + Vector3(CUT_ARM, 0.0, CUT_ARM), CUT_COLOUR)
			_line(points, colours, centre - Vector3(CUT_ARM, 0.0, -CUT_ARM), centre + Vector3(CUT_ARM, 0.0, -CUT_ARM), CUT_COLOUR)
		if cable["unreported"]:
			_dashes(points, colours, from + lift, to + lift, UNTOLD_COLOUR)
	# A surety's line, from each guarantor the view names to its ward, both drawn as beacons.
	for id in _markers:
		var ward: Dictionary = _markers[id]
		if ward["kind"] != "beacon":
			continue
		for guarantor in (ward["holdfast"] as Dictionary).get("guarantors", []):
			if not _is_kind(String(guarantor), "beacon"):
				continue
			var from: Vector3 = (_markers[String(guarantor)]["node"] as Node3D).position + lift
			_dashes(points, colours, from, (ward["node"] as Node3D).position + lift, SURETY_LINE_COLOUR)
	for id in _markers:
		var marker: Dictionary = _markers[id]
		var work: Dictionary = (marker["tampering"] as Dictionary).get("hand_work", {})
		if not work.is_empty():
			var place: Vector3i = work["at"]
			var hand: Vector3 = (marker["node"] as Node3D).position + Vector3(0.0, MARK_TO_LIFT, 0.0)
			var machine := Vector3(place.x + 0.5, place.z + MARK_TO_LIFT, place.y + 0.5)
			if work["working"]:
				_line(points, colours, hand, machine, WORK_COLOUR)
			else:
				_dashes(points, colours, hand, machine, WORK_COLOUR)
		_mark_lines(points, colours, marker["marked_by"], marker["node"], (marker["tampering"] as Dictionary).get("unconfirmed", false))
	for id in _remembered:
		var row: Dictionary = _remembered[id]["row"]
		_mark_lines(points, colours, row.get("marked_by", []), _remembered[id]["node"], row.get("unconfirmed", false))
	var mesh: ImmediateMesh = _links.mesh
	mesh.clear_surfaces()
	link_points = points.size()
	if points.is_empty():
		return
	mesh.surface_begin(Mesh.PRIMITIVE_LINES)
	for index in points.size():
		mesh.surface_set_color(colours[index])
		mesh.surface_add_vertex(points[index])
	mesh.surface_end()


## The line of each mark `stakes` hold of what `node` draws, from each Stake's top to it.
func _mark_lines(points: PackedVector3Array, colours: PackedColorArray, stakes: Array, node: Node3D, unconfirmed: bool) -> void:
	var body: Vector3 = (node.get_node("Body") as Node3D).position
	var to := node.transform * Vector3(body.x, MARK_TO_LIFT, body.z)
	for stake in stakes:
		if not _is_kind(String(stake), "beacon"):
			continue
		var top: Vector3 = (_markers[String(stake)]["node"] as Node3D).position + Vector3(0.0, MARK_FROM_LIFT, 0.0)
		_dashes(points, colours, top, to, UNCONFIRMED_LINE_COLOUR if unconfirmed else MARK_LINE_COLOUR, 0.0 if unconfirmed else _pulse)


## Builds every cable's ribbon over its run's ground into one mesh, once a view (`_show`): the
## triangles of `ribbon_geometry` and a line along their middle, so a cable never thins to
## nothing when the camera is far.
func _build_ribbons() -> void:
	if _ribbons == null:
		_ribbons = MeshInstance3D.new()
		_ribbons.name = "Ribbons"
		var paint := StandardMaterial3D.new()
		paint.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		paint.vertex_color_use_as_albedo = true
		paint.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
		paint.cull_mode = BaseMaterial3D.CULL_DISABLED
		_ribbons.material_override = paint
		_holder.add_child(_ribbons)
	var triangles := PackedVector3Array()
	var triangle_colours := PackedColorArray()
	var middle := PackedVector3Array()
	var middle_colours := PackedColorArray()
	for id in _cables:
		var ground: Array = _cable_ground.get(id, [])
		if ground.size() < 2:
			continue
		var whole: bool = _cables[id]["whole"]
		var built := ribbon_geometry(ground, CABLE_COLOUR if whole else CABLE_BROKEN_COLOUR, not whole)
		triangles.append_array(built["triangles"])
		triangle_colours.append_array(built["triangle_colours"])
		middle.append_array(built["middle"])
		middle_colours.append_array(built["middle_colours"])
	ribbon_points = triangles.size()
	ribbon_low = INF
	ribbon_high = -INF
	for point in triangles:
		ribbon_low = minf(ribbon_low, point.y)
		ribbon_high = maxf(ribbon_high, point.y)
	var mesh := ArrayMesh.new()
	for part in [[triangles, triangle_colours, Mesh.PRIMITIVE_TRIANGLES], [middle, middle_colours, Mesh.PRIMITIVE_LINES]]:
		if (part[0] as PackedVector3Array).is_empty():
			continue
		var arrays := []
		arrays.resize(Mesh.ARRAY_MAX)
		arrays[Mesh.ARRAY_VERTEX] = part[0]
		arrays[Mesh.ARRAY_COLOR] = part[1]
		mesh.add_surface_from_arrays(part[2], arrays)
	_ribbons.mesh = mesh


## A ribbon over `ground` (the sim-axes voxels a thing would stand in, one per column of a run,
## each touching the last by a face) in `colour`: on each column a flat piece RIBBON_LIFT over
## its ground, RIBBON_HALF_WIDTH either side of the run, reaching to the faces it shares with its
## neighbours, a square cap at its middle so a turn leaves no gap, and a riser at each shared face
## where the ground steps; with a line along the middle. `dashed`, every other column only, so
## each dash is one column long. Answers `triangles`, `triangle_colours`, `middle` and
## `middle_colours`.
static func ribbon_geometry(ground: Array, colour: Color, dashed: bool) -> Dictionary:
	var triangles := PackedVector3Array()
	var middle := PackedVector3Array()
	var count := ground.size()
	for index in count:
		if dashed and index % 2 == 1:
			continue
		var here := _over(ground[index])
		var cap := Vector3(RIBBON_HALF_WIDTH, 0.0, 0.0)
		var deep := Vector3(0.0, 0.0, RIBBON_HALF_WIDTH)
		_quad(triangles, here - cap - deep, here + cap - deep, here + cap + deep, here - cap + deep)
		for neighbour in [index - 1, index + 1]:
			if neighbour < 0 or neighbour >= count:
				continue
			var there := _over(ground[neighbour])
			var toward := Vector3(there.x - here.x, 0.0, there.z - here.z)
			if toward.length() <= 0.0:
				continue
			var side := Vector3(-toward.z, 0.0, toward.x).normalized() * RIBBON_HALF_WIDTH
			var face := here + toward * 0.5
			_quad(triangles, here - side, here + side, face + side, face - side)
			middle.append(here)
			middle.append(face)
			# The riser: from this column's height to the neighbour's, at the face they share,
			# drawn once a pair, by the lower index.
			if neighbour > index and not is_equal_approx(here.y, there.y):
				var up := Vector3(face.x, there.y, face.z)
				_quad(triangles, face - side, face + side, up + side, up - side)
				middle.append(face)
				middle.append(up)
	var triangle_colours := PackedColorArray()
	triangle_colours.resize(triangles.size())
	triangle_colours.fill(colour)
	var middle_colours := PackedColorArray()
	middle_colours.resize(middle.size())
	middle_colours.fill(colour)
	return {"triangles": triangles, "triangle_colours": triangle_colours, "middle": middle, "middle_colours": middle_colours}


## The quad `a b c d`, in order around it, as two triangles.
static func _quad(triangles: PackedVector3Array, a: Vector3, b: Vector3, c: Vector3, d: Vector3) -> void:
	for corner in [a, b, c, a, c, d]:
		triangles.append(corner)


## The middle of the column `at` names (sim axes), RIBBON_LIFT over the ground there, in the
## world's axes.
static func _over(at: Vector3i) -> Vector3:
	return Vector3(at.x + 0.5, at.z + RIBBON_LIFT, at.y + 0.5)


## Where a cut's cross stands: over the column `cut` names, CUT_LIFT over the ribbon when `ground`,
## the run's, holds that column (a cut is always on the run), otherwise on the straight line from
## `from` to `to` at that column, as the straight line is drawn.
static func _cut_centre(cut: Vector3i, ground: Array, from: Vector3, to: Vector3) -> Vector3:
	for at in ground:
		var held: Vector3i = at
		if held.x == cut.x and held.y == cut.y:
			return _over(held) + Vector3(0.0, CUT_LIFT, 0.0)
	var flat := Vector2(to.x - from.x, to.z - from.z)
	var along := 0.0
	if flat.length() > 0.0:
		along = clampf(Vector2(cut.x + 0.5 - from.x, cut.y + 0.5 - from.z).length() / flat.length(), 0.0, 1.0)
	return from.lerp(to, along)


## A planned cable's line into `mesh` (S4's slice 3): dashes in `colour` between the beacons
## the view calls `from` and `to`, where both are drawn; nothing where either is not, or where
## the view already sends a cable between the two, which `_draw_links` draws as it stands.
func planned_cable(mesh: ImmediateMesh, from: String, to: String, colour: Color) -> void:
	if not _is_kind(from, "beacon") or not _is_kind(to, "beacon"):
		return
	for id in _cables:
		var ends: Array = _cables[id]["ends"]
		if ends.size() == 2 and ((String(ends[0]) == from and String(ends[1]) == to) or (String(ends[0]) == to and String(ends[1]) == from)):
			return
	var lift := Vector3(0.0, CABLE_LIFT * 2.0, 0.0)
	var points := PackedVector3Array()
	var colours := PackedColorArray()
	_dashes(points, colours, (_markers[from]["node"] as Node3D).position + lift, (_markers[to]["node"] as Node3D).position + lift, colour)
	if points.is_empty():
		return
	mesh.surface_begin(Mesh.PRIMITIVE_LINES)
	for index in points.size():
		mesh.surface_set_color(colours[index])
		mesh.surface_add_vertex(points[index])
	mesh.surface_end()


## Whether the view draws a marker it calls `id` of kind `kind`.
func _is_kind(id: String, kind: String) -> bool:
	return _markers.has(id) and _markers[id]["kind"] == kind


## One line from `from` to `to` in `colour`, as two points of a line list.
static func _line(points: PackedVector3Array, colours: PackedColorArray, from: Vector3, to: Vector3, colour: Color) -> void:
	points.append(from)
	points.append(to)
	colours.append(colour)
	colours.append(colour)


## A dashed line from `from` to `to` in `colour`: dashes of `DASH` with gaps of `DASH`, the first
## starting `shift` along it (0 to two dashes), so a shift that grows makes the dashes run; or of
## `dash` where one is given.
static func _dashes(points: PackedVector3Array, colours: PackedColorArray, from: Vector3, to: Vector3, colour: Color, shift: float = 0.0, dash: float = DASH) -> void:
	var length := from.distance_to(to)
	if length <= 0.0:
		return
	var along := (to - from) / length
	var start := shift - dash * 2.0
	while start < length:
		var begin := maxf(start, 0.0)
		var end := minf(start + dash, length)
		if end > begin:
			_line(points, colours, from + along * begin, from + along * end, colour)
		start += dash * 2.0


func _show(entities: Array, snap: bool) -> void:
	var seen := {}
	_cables = {}
	for entity in entities:
		var id := String(entity["id"])
		var at: Vector3i = entity["at"]
		# A cable is a line between two beacons, drawn by `_draw_links` (S4's slice 3).
		if String(entity["kind"]) == "cable":
			_cables[id] = {"ends": entity.get("cable_ends", []), "whole": entity.get("whole", false), "cut_at": entity.get("cut_at", null), "unreported": entity.get("unreported", false)}
			continue
		# The sim's axes are x east, y north, z up; the world's are x, y up, z north. A
		# marker stands on the voxel it names, centred in it.
		var goal := Vector3(at.x + 0.5, at.z, at.y + 0.5)
		seen[id] = true
		if _markers.has(id) and not _same_look(_markers[id], entity):
			_markers[id]["node"].queue_free()
			_markers.erase(id)
		if not _markers.has(id):
			var node := _marker_for(entity)
			# A look this script cannot draw was said in the log; the entity is not drawn.
			if node == null:
				seen.erase(id)
				continue
			node.position = goal
			var named := node.get_node_or_null("Name") as Label3D
			if entity.has("yaw"):
				node.rotation.y = float(entity["yaw"])
			_holder.add_child(node)
			_markers[id] = {
				"node": node,
				"kind": String(entity["kind"]),
				"subtype": String(entity["subtype"]),
				"owner": String(entity["owner"]),
				"target": goal,
				"at": at,
				"yaw": null,
				"fill": node.get_node_or_null("Bar/Fill"),
				"ring": 0,
				"arc": 0,
				"reach": 0,
				"blast": 0,
				"pulse_reach": 0,
				"look": entity.get("look", {}),
				"title": String(entity.get("title", "")),
				"building": entity.get("building", false),
				"holdfast": {},
				"study": {},
				"line": String(entity.get("line", "")),
				"name": named.text if named != null else "",
				"tampering": {},
				"news": {},
				"colour": _fill_of(node).albedo_color,
				"marked_by": [],
			}
		var marker: Dictionary = _markers[id]
		marker["target"] = goal
		marker["at"] = at
		marker["marked_by"] = entity.get("marked_by", [])
		marker["yaw"] = float(entity["yaw"]) if entity.has("yaw") else null
		_set_bar(marker, entity)
		_set_ring(marker, entity)
		_set_arc(marker, entity)
		_set_danger(marker, entity)
		_set_holdfast(marker, entity)
		_set_study(marker, entity)
		_set_tampering(marker, entity)
		_set_news(marker, entity)
		# After the two it follows: an unconfirmed figure is hollow, and a last report's is ashed.
		_set_lamp(marker, entity)
		if snap:
			marker["node"].position = goal
	for id in _markers.keys():
		if not seen.has(id):
			_markers[id]["node"].queue_free()
			_markers.erase(id)
	# Each cable's run's ground: read again when its ends moved or the view brought chunks, and
	# kept otherwise; then the ribbons, once a view.
	var kept := {}
	var keys := {}
	for id in _cables:
		var ends: Array = _cables[id]["ends"]
		if ends.size() == 2 and _is_kind(String(ends[0]), "beacon") and _is_kind(String(ends[1]), "beacon"):
			var a: Vector3i = _markers[String(ends[0])]["at"]
			var b: Vector3i = _markers[String(ends[1])]["at"]
			var key := "%s|%s" % [a, b]
			keys[id] = key
			if not _ground_stale and _ground_keys.get(id, "") == key and _cable_ground.has(id):
				kept[id] = _cable_ground[id]
			else:
				kept[id] = bridge.view_ground_line(Vector2i(a.x, a.y), Vector2i(b.x, b.y))
	_cable_ground = kept
	_ground_keys = keys
	_ground_stale = false
	_build_ribbons()
	_tag_cables()


## Draws the contacts the seat remembers, `rows` as the bridge sent them (M7's sense4-seen): the
## complete list, so one that is not in it is gone, and nothing leaves by its age. A row that says
## the same but for its ages and its marks keeps its figure, and only its words change. A Stake's
## handle is said in a Lull alone: one first seen in a Push has no name to say until the next Lull.
## In a Push a new contact, or one at a new place, fades in; one drawn afresh meanwhile keeps its fade.
## One that was `in_sight` on the page before, by its id, is no news and is drawn whole.
func _show_remembered(rows: Array, in_sight: Dictionary, in_push: bool, in_lull: bool) -> void:
	var drawn := {}
	for row in rows:
		var id := String(row["id"])
		var node: Node3D = null
		if _remembered.has(id) and _same_memory(_remembered[id]["row"], row):
			node = _remembered[id]["node"]
		else:
			node = remembered_figure(row)
			# A look this script cannot draw was said in the log.
			if node == null:
				continue
			_holder.add_child(node)
			if in_push and not in_sight.has(id) and (not _remembered.has(id) or _remembered[id]["row"]["at"] != row["at"]):
				_arriving[id] = 0.0
			if _arriving.has(id):
				_draw_share(node, _arriving[id])
		var called := String(row["title"])
		if row["kind"] == "beacon":
			called = Strings.text("remembered_stake", {"name": id}) if in_lull else Strings.text("remembered_stake_unnamed")
		(node.get_node("Words") as Label3D).text = Strings.seen_words(called, row, in_push)
		drawn[id] = {"node": node, "row": row}
	for id in _remembered:
		if not drawn.has(id) or drawn[id]["node"] != _remembered[id]["node"]:
			(_remembered[id]["node"] as Node).queue_free()
		if not drawn.has(id):
			_arriving.erase(id)
	_remembered = drawn


## Whether two rows of one remembered contact are drawn by the same figure: every word of them but
## the ages, which are only said, and the marks, whose lines are drawn every frame.
static func _same_memory(was: Dictionary, now: Dictionary) -> bool:
	for key in ["kind", "subtype", "owner", "at", "title", "look", "step", "unconfirmed"]:
		if was.get(key) != now.get(key):
			return false
	return true


## The figure of a contact the seat remembers, from its `row`: its kind's own marker, where it was
## seen, with none of what only a thing in sight has; null for a look this script cannot draw.
func remembered_figure(row: Dictionary) -> Node3D:
	var shape := {"id": row["id"], "kind": row["kind"], "subtype": row["subtype"], "owner": row["owner"]}
	if row.has("look"):
		shape["look"] = row["look"]
	var node := _marker_for(shape)
	if node != null:
		dress_remembered(node, row)
	return node


## Dresses `node`, a figure with its `Body` in its owner's colour, as `row` is remembered: where it
## was seen, `Words` over it to fill in, and the ash of its step inside an outline, or hollow with
## the word where the row is unconfirmed.
static func dress_remembered(node: Node3D, row: Dictionary) -> void:
	var at: Vector3i = row["at"]
	node.position = Vector3(at.x + 0.5, at.z, at.y + 0.5)
	var body: MeshInstance3D = node.get_node("Body")
	var fill := _fill_of(node)
	var colour := fill.albedo_color
	fill.emission_enabled = false
	var words := _mark("Words", "", REPORT_COLOUR, NEWS_PIXEL, 0.0)
	words.position = Vector3(body.position.x, body.position.y * 2.0 + BAR_LIFT + NAME_LIFT, body.position.z)
	node.add_child(words)
	if row.get("unconfirmed", false):
		_set_hollow(node, colour, true)
		var tag := _unconfirmed_tag(true)
		tag.position = words.position
		node.add_child(tag)
		return
	node.add_child(_outline(body, colour))
	var step := String(row["step"])
	if REPORT_ASH.has(step):
		fill.albedo_color = colour.lerp(ASH_COLOUR, REPORT_ASH[step])
	else:
		push_warning(Strings.text("report_step_unnamed", {"step": step}))


## The remembered contacts drawn, by handle, each row as sent, for a check.
func remembered_rows() -> Dictionary:
	var out := {}
	for id in _remembered:
		out[id] = (_remembered[id]["row"] as Dictionary).duplicate(true)
	return out


## The figure drawn for the remembered contact the view calls `id`, or null.
func remembered_node(id: String) -> Node3D:
	return _remembered[id]["node"] if _remembered.has(id) else null


## The figure drawn for the Stake or the structure of `holder`'s the seat remembers at `at`, or null:
## how the editor, whose briefing tells the same contact by its place, draws none of its own over it.
func remembered_at(holder: String, at: Vector3i) -> Node3D:
	for id in _remembered:
		var row: Dictionary = _remembered[id]["row"]
		if row["kind"] != "unit" and row["owner"] == holder and row["at"] == at:
			return _remembered[id]["node"]
	return null


## Whether a drawn marker still has the shape and colour `entity` asks for: its kind, its
## subtype, its owner, its look, its title and whether it is going up are what `_marker_for`
## reads, and whether it has a bar.
func _same_look(marker: Dictionary, entity: Dictionary) -> bool:
	return (
		marker["kind"] == String(entity["kind"])
		and marker["subtype"] == String(entity["subtype"])
		and marker["owner"] == String(entity["owner"])
		and (marker["fill"] != null) == entity.has("hp")
		and marker["look"] == entity.get("look", {})
		and marker["title"] == String(entity.get("title", ""))
		and marker["building"] == entity.get("building", false)
		and marker["line"] == String(entity.get("line", ""))
	)


## Fills a marker's bar from the entity's `hp` over its `max_hp`, as the gateway sent them.
## The bridge refuses a page whose maximum is zero, so the division always has a divisor.
func _set_bar(marker: Dictionary, entity: Dictionary) -> void:
	var fill: MeshInstance3D = marker["fill"]
	if fill == null or not entity.has("hp"):
		return
	var share := float(entity["hp"]) / float(entity["max_hp"])
	var quad: QuadMesh = fill.mesh
	quad.size = Vector2(BAR_SIZE.x * share, BAR_SIZE.y)
	# Left-aligned in the billboard's own plane, so the bar empties towards its left end.
	quad.center_offset = Vector3(-BAR_SIZE.x * (1.0 - share) * 0.5, 0.0, BAR_GAP)


## Draws the beacon's ring at the radius the view sent, replacing the drawn one when the radius
## changes and taking it away when the view sends none. The bridge refuses a radius on anything
## but a beacon, and a radius of zero, so a ring is always a beacon's and always has a size.
func _set_ring(marker: Dictionary, entity: Dictionary) -> void:
	var radius: int = 0
	if entity.has("ring"):
		var read: Variant = Values.int_of(entity["ring"])
		if read is int:
			radius = read
		else:
			push_warning(Values.unreadable_text(Strings.text("value_ring"), read))
	if radius == int(marker["ring"]):
		return
	var node: Node3D = marker["node"]
	var drawn := node.get_node_or_null("Ring")
	if drawn != null:
		node.remove_child(drawn)
		drawn.queue_free()
	marker["ring"] = radius
	if radius > 0:
		node.add_child(_ring(radius))


## Draws a Sentry's arc at the reach the view sent beside its facing, replacing the drawn one
## when the reach changes and taking it away when the view sends none (decisions-log item 256).
## The bridge refuses a reach with no facing, and a reach of zero.
func _set_arc(marker: Dictionary, entity: Dictionary) -> void:
	var reach: int = 0
	if entity.has("arc"):
		var read: Variant = Values.int_of(entity["arc"])
		if read is int:
			reach = read
		else:
			push_warning(Values.unreadable_text(Strings.text("value_arc"), read))
	if reach == int(marker["arc"]):
		return
	var node: Node3D = marker["node"]
	var drawn := node.get_node_or_null("Arc")
	if drawn != null:
		node.remove_child(drawn)
		drawn.queue_free()
	marker["arc"] = reach
	if reach > 0:
		node.add_child(_arc(reach))


## Draws a gun's danger area at the reach and blast the view sent (decisions-log item 307),
## replacing the drawn one when either changes and taking it away when the view sends none. The
## bridge refuses a reach of zero, a blast with no reach, a reach on a unit and a reach beside an
## arc, so what is drawn is always an autocannon's, a mortar's or a core's.
func _set_danger(marker: Dictionary, entity: Dictionary) -> void:
	var reach: int = 0
	var blast: int = 0
	for key in ["reach", "blast"]:
		if not entity.has(key):
			continue
		var read: Variant = Values.int_of(entity[key])
		if not read is int:
			push_warning(Values.unreadable_text(Strings.text("value_" + key), read))
		elif key == "reach":
			reach = read
		else:
			blast = read
	# A blast is drawn only beside the reach it widens.
	if reach <= 0:
		blast = 0
	if reach == int(marker["reach"]) and blast == int(marker["blast"]):
		return
	var node: Node3D = marker["node"]
	var drawn := node.get_node_or_null("Danger")
	if drawn != null:
		node.remove_child(drawn)
		drawn.queue_free()
	marker["reach"] = reach
	marker["blast"] = blast
	if reach > 0:
		node.add_child(_danger(reach, blast))


## Puts a lamp on the tower of a structure the view sends a pulse's reach for, a Sensor Spire (M7's
## sense4-spire), see-through while it goes up, and takes it off when the view sends none. The lamp
## follows its tower: under the same ash at a last report, and its hoop alone where the figure is
## hollow. The bridge refuses a reach of zero, and one on anything but a structure.
func _set_lamp(marker: Dictionary, entity: Dictionary) -> void:
	var reach: int = 0
	if entity.has("pulse_reach"):
		var read: Variant = Values.int_of(entity["pulse_reach"])
		if read is int:
			reach = read
		else:
			push_warning(Values.unreadable_text(Strings.text("value_pulse_reach"), read))
	var node: Node3D = marker["node"]
	marker["pulse_reach"] = reach
	var lamp := node.get_node_or_null("Lamp")
	if reach == 0:
		if lamp != null:
			node.remove_child(lamp)
			lamp.queue_free()
		return
	if lamp == null:
		lamp = _lamp((node.get_node("Body") as Node3D).position)
		if marker["building"]:
			_draw_share(lamp, GOING_UP_ALPHA)
		node.add_child(lamp)
	(lamp.get_node("Ball") as Node3D).visible = not marker["tampering"].get("unconfirmed", false)
	var paint := _lamp_paint(String((marker["news"] as Dictionary).get("last_report", {}).get("step", "")))
	for part in lamp.get_children():
		(part as MeshInstance3D).material_override = paint


## A Sensor Spire's lamp over a tower whose middle is at `middle`: a ball in a hoop, of two meshes
## every lamp shares.
func _lamp(middle: Vector3) -> Node3D:
	if _lamp_ball == null:
		_lamp_ball = SphereMesh.new()
		_lamp_ball.radius = LAMP_BALL
		_lamp_ball.height = LAMP_BALL * 2.0
		_lamp_ball.radial_segments = 16
		_lamp_ball.rings = 8
		_lamp_hoop = TorusMesh.new()
		_lamp_hoop.inner_radius = LAMP_HOOP.x
		_lamp_hoop.outer_radius = LAMP_HOOP.y
		_lamp_hoop.rings = 24
		_lamp_hoop.ring_segments = 8
	var lamp := Node3D.new()
	lamp.name = "Lamp"
	lamp.position = Vector3(middle.x, middle.y * 2.0 + LAMP_LIFT, middle.z)
	for part in [["Ball", _lamp_ball], ["Hoop", _lamp_hoop]]:
		var shown := MeshInstance3D.new()
		shown.name = part[0]
		shown.mesh = part[1]
		lamp.add_child(shown)
	return lamp


## The paint every lamp at one age step shares: lit where `step` is empty, and ashed as the tower is
## at a last report's step.
func _lamp_paint(step: String) -> StandardMaterial3D:
	if not _lamp_paints.has(step):
		var paint := StandardMaterial3D.new()
		paint.albedo_color = Color(PULSE_COLOUR, 1.0).lerp(ASH_COLOUR, REPORT_ASH.get(step, 0.0))
		paint.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		_lamp_paints[step] = paint
	return _lamp_paints[step]


## A gun's danger area in the marker's own frame: a see-through sphere of `reach` voxels about
## the gun, the reach being a distance in three dimensions (the sim's range test, a squared
## distance), and, where `blast` is more than 0, a fainter shell the blast further out, the ground
## a shell bursting at the reach can still hurt. Ground the sphere passes through is ground it
## reaches. A drawing of what was sent.
static func _danger(reach: int, blast: int) -> Node3D:
	var area := Node3D.new()
	area.name = "Danger"
	area.position = Vector3(0.0, ARC_LIFT, 0.0)
	area.add_child(_shell(float(reach), ARC_COLOUR, "Reach"))
	if blast > 0:
		area.add_child(_shell(float(reach + blast), BLAST_COLOUR, "Blast"))
	return area


## A sphere of `radius` about the marker's own origin, from straight down to straight up over a
## whole turn, unshaded, see-through and drawn from inside as from outside.
static func _shell(radius: float, colour: Color, called: String) -> MeshInstance3D:
	var points := PackedVector3Array()
	for row in ARC_ROWS:
		var low := -PI / 2.0 + PI * float(row) / float(ARC_ROWS)
		var high := -PI / 2.0 + PI * float(row + 1) / float(ARC_ROWS)
		for step in DANGER_SEGMENTS:
			var turn := TAU * float(step) / float(DANGER_SEGMENTS)
			var next := TAU * float(step + 1) / float(DANGER_SEGMENTS)
			var a := _on_sphere(turn, low) * radius
			var b := _on_sphere(next, low) * radius
			var c := _on_sphere(next, high) * radius
			var d := _on_sphere(turn, high) * radius
			points.append_array([a, b, c, a, c, d])
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = points
	var sphere := ArrayMesh.new()
	sphere.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	var paint := StandardMaterial3D.new()
	paint.albedo_color = colour
	paint.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	paint.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	paint.cull_mode = BaseMaterial3D.CULL_DISABLED
	sphere.surface_set_material(0, paint)
	var shell := MeshInstance3D.new()
	shell.name = called
	shell.mesh = sphere
	return shell


## Draws a beacon's holdfast marks as the view sent them (S4's slice 2): `grade`, `pressed`,
## `entered` and the surety's `underwritten` and `guarantors` (M4), redrawn when any of them
## changes and taken away when the view sends none. The
## bridge refuses a grade anywhere but a beacon, a pressed grade no higher than the grade in
## force and a pip beside a vouched record, so the marks are always a beacon's.
func _set_holdfast(marker: Dictionary, entity: Dictionary) -> void:
	var sent := {}
	for key in ["grade", "pressed", "entered", "underwritten", "guarantors"]:
		if entity.has(key):
			sent[key] = entity[key]
	if sent == marker["holdfast"]:
		return
	var node: Node3D = marker["node"]
	var drawn := node.get_node_or_null("Holdfast")
	if drawn != null:
		node.remove_child(drawn)
		drawn.queue_free()
	marker["holdfast"] = sent
	if sent.has("grade"):
		var marks := _holdfast(sent)
		if marks != null:
			node.add_child(marks)


## The marks for one beacon's `sent` holdfast: the grade in force lit, the pressed grade hollow
## beside it, the pip under them when `entered` is true, and a surety's badge west of the grade:
## lit on a guarantor (`underwritten`), hollow on a ward (`guarantors` sent). A grade this build has no colour
## for draws nothing and says so, as a ghost state with no colour does.
static func _holdfast(sent: Dictionary) -> Node3D:
	var grade := String(sent["grade"])
	if not GRADE_COLOURS.has(grade):
		push_warning(Strings.text("holdfast_unnamed", {"grade": grade}))
		return null
	var marks := Node3D.new()
	marks.name = "Holdfast"
	marks.position = Vector3(0.0, HOLDFAST_LIFT, 0.0)
	marks.add_child(_diamond("Grade", GRADE_COLOURS[grade], 1.0, 0.0))
	if sent.has("pressed"):
		var pressed := String(sent["pressed"])
		if GRADE_COLOURS.has(pressed):
			marks.add_child(_diamond("Pressed", GRADE_COLOURS[pressed], HOLLOW_ALPHA, MARK_SPACING))
		else:
			push_warning(Strings.text("holdfast_unnamed", {"grade": pressed}))
	if sent.get("entered", false) == true:
		var ball := SphereMesh.new()
		ball.radius = PIP_RADIUS
		ball.height = PIP_RADIUS * 2.0
		var paint := StandardMaterial3D.new()
		paint.albedo_color = PIP_COLOUR
		paint.emission_enabled = true
		paint.emission = PIP_COLOUR
		paint.emission_energy_multiplier = 2.0
		ball.material = paint
		var pip := MeshInstance3D.new()
		pip.name = "Pip"
		pip.mesh = ball
		pip.position = Vector3(0.0, -MARK_EDGE, 0.0)
		marks.add_child(pip)
	if sent.get("underwritten", false) == true:
		marks.add_child(_diamond("Guarantor", SURETY_COLOUR, 1.0, -MARK_SPACING))
	elif not (sent.get("guarantors", []) as Array).is_empty():
		marks.add_child(_diamond("Ward", SURETY_COLOUR, HOLLOW_ALPHA, -MARK_SPACING))
	return marks


## One holdfast diamond: a cube of MARK_EDGE turned onto its corner, lit in `colour` at `alpha`
## (1 for the grade in force, HOLLOW_ALPHA for the pressed grade's hollow mark), `across` voxels
## east of the marks' middle.
static func _diamond(name: String, colour: Color, alpha: float, across: float) -> MeshInstance3D:
	var cube := BoxMesh.new()
	cube.size = Vector3(MARK_EDGE, MARK_EDGE, MARK_EDGE)
	var paint := StandardMaterial3D.new()
	paint.albedo_color = Color(colour.r, colour.g, colour.b, alpha)
	paint.emission_enabled = true
	paint.emission = colour
	paint.emission_energy_multiplier = 2.0 * alpha
	if alpha < 1.0:
		paint.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	cube.material = paint
	var diamond := MeshInstance3D.new()
	diamond.name = name
	diamond.mesh = cube
	diamond.position = Vector3(across, 0.0, 0.0)
	diamond.rotation = Vector3(0.0, 0.0, PI / 4.0)
	return diamond


## Draws the Ledger's book on a Stake as the view sent it (M5's study4): kept as `study` for the
## House panel, which `beacons()` hands the editor, and a badge for `book`, which the view sends
## in a Push only, redrawn when the study changes and taken away when the view sends none. The
## bridge refuses a study on anything but a beacon, so the badge is always a Stake's.
func _set_study(marker: Dictionary, entity: Dictionary) -> void:
	var sent: Dictionary = entity.get("study", {})
	if sent == marker["study"]:
		return
	var node: Node3D = marker["node"]
	var drawn := node.get_node_or_null("Book")
	if drawn != null:
		node.remove_child(drawn)
		drawn.queue_free()
	marker["study"] = sent
	if sent.has("book"):
		var badge := book_badge(String(sent["book"]))
		if badge != null:
			node.add_child(badge)


## The badge for a book named `book`: a slab above the holdfast marks, hollow for `not_yet`,
## lit for `due` and `marked`. A book this build has no colour for draws nothing and says so, as
## a grade with no colour does.
static func book_badge(book: String) -> MeshInstance3D:
	if not BOOK_COLOURS.has(book):
		push_warning(Strings.text("book_unnamed", {"book": book}))
		return null
	var colour: Color = BOOK_COLOURS[book]
	var alpha := HOLLOW_ALPHA if book == "not_yet" else 1.0
	var slab := BoxMesh.new()
	slab.size = BOOK_SIZE
	var paint := StandardMaterial3D.new()
	paint.albedo_color = Color(colour.r, colour.g, colour.b, alpha)
	paint.emission_enabled = true
	paint.emission = colour
	paint.emission_energy_multiplier = 2.0 * alpha
	if alpha < 1.0:
		paint.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	slab.material = paint
	var badge := MeshInstance3D.new()
	badge.name = "Book"
	badge.mesh = slab
	badge.position = Vector3(0.0, HOLDFAST_LIFT + BOOK_LIFT, 0.0)
	return badge


## Draws what the view sent of tampering on one marker (M6's tamp4a): `in_doubt`, `stripped`,
## `unconfirmed` and a commander's `hand_work`, redrawn when any of them changes and taken away
## when the view sends none. The bridge refuses each on anything the gateway never says it of, so
## a doubt is always a Stake's and the work always a commander's.
func _set_tampering(marker: Dictionary, entity: Dictionary) -> void:
	var sent := {}
	for key in ["in_doubt", "stripped", "unconfirmed", "hand_work"]:
		if entity.has(key):
			sent[key] = entity[key]
	if sent == marker["tampering"]:
		return
	var node: Node3D = marker["node"]
	var drawn := node.get_node_or_null("Tampering")
	if drawn != null:
		node.remove_child(drawn)
		drawn.queue_free()
	marker["tampering"] = sent
	var named := node.get_node_or_null("Name") as Label3D
	if named != null:
		named.text = Strings.text("structure_stripped", {"title": marker["name"]}) if sent.get("stripped", false) else marker["name"]
	_set_hollow(node, marker["colour"], sent.get("unconfirmed", false))
	if sent.is_empty():
		return
	var marks := _tampering(sent, named != null)
	var body: Node3D = node.get_node("Body")
	# Over a Stake's other marks; over anything else, clear of its bar and its name. A body's
	# middle stands half its height over the marker's feet.
	marks.position.y = TAMPER_LIFT if marker["kind"] == "beacon" else body.position.y * 2.0 + BAR_LIFT + NAME_LIFT * 2.0
	node.add_child(marks)


## The marks for one marker's `sent` tampering: a question mark for a Stake in doubt, an exclamation
## mark for a stripped gun, beside the doubt where a core has both, the word over an unconfirmed
## contact, clear of its name (`has_name`) and of any other mark, and the gateway's words for a
## commander's work with the time left.
static func _tampering(sent: Dictionary, has_name: bool) -> Node3D:
	var marks := Node3D.new()
	marks.name = "Tampering"
	var both: bool = sent.get("in_doubt", false) and sent.get("stripped", false)
	if sent.get("in_doubt", false):
		marks.add_child(_mark("Doubt", Strings.text("mark_doubt"), DOUBT_COLOUR, TAMPER_PIXEL, -TAMPER_SPACING if both else 0.0))
	if sent.get("stripped", false):
		marks.add_child(_mark("Stripped", Strings.text("mark_stripped"), STRIPPED_COLOUR, TAMPER_PIXEL, TAMPER_SPACING if both else 0.0))
	if sent.get("unconfirmed", false):
		marks.add_child(_unconfirmed_tag(has_name or sent.size() > 1))
	if sent.has("hand_work"):
		var work: Dictionary = sent["hand_work"]
		marks.add_child(_mark("Work", Strings.text("hand_work", {"title": work["title"], "left": work["left"]}), WORK_COLOUR, WORK_PIXEL, 0.0))
	return marks


## The word over an unconfirmed contact, `over_words` when others stand at its place or under it.
static func _unconfirmed_tag(over_words: bool) -> Label3D:
	var tag := _mark("Unconfirmed", Strings.text("mark_unconfirmed"), DOUBT_COLOUR, NEWS_PIXEL, 0.0)
	if over_words:
		tag.offset = Vector2(0.0, UNCONFIRMED_OFFSET)
	return tag


## Draws what the view sent of the seat's news of one marker (M7's sense4-own): `last_report`,
## `unreported` or `still_out`, never two of them (the bridge refuses the page), redrawn when it
## changes and taken away when the view sends none. Only the words change while a last report's age
## grows within its step.
func _set_news(marker: Dictionary, entity: Dictionary) -> void:
	var sent := {}
	for key in ["last_report", "unreported", "still_out"]:
		if entity.has(key):
			sent[key] = entity[key]
	if sent == marker["news"]:
		return
	var node: Node3D = marker["node"]
	var drawn := node.get_node_or_null("News")
	var was := String((marker["news"] as Dictionary).get("last_report", {}).get("step", ""))
	marker["news"] = sent
	var beacon: bool = marker["kind"] == "beacon"
	var step := String((sent.get("last_report", {}) as Dictionary).get("step", ""))
	if drawn != null and step != "" and step == was:
		(drawn.get_node("Words") as Label3D).text = _news_words(String(entity["id"]), beacon, sent)
		return
	if drawn != null:
		node.remove_child(drawn)
		drawn.queue_free()
	var body: MeshInstance3D = node.get_node("Body")
	var fill := _fill_of(node)
	fill.albedo_color = marker["colour"]
	if sent.is_empty():
		return
	var news := Node3D.new()
	news.name = "News"
	var words := _mark("Words", _news_words(String(entity["id"]), beacon, sent), REPORT_COLOUR if step != "" else UNTOLD_COLOUR, NEWS_PIXEL, 0.0)
	# Over a marker's other marks and words: a body's middle stands half its height over its feet.
	words.position.y = TAMPER_LIFT + BOOK_LIFT if beacon else body.position.y * 2.0 + BAR_LIFT + NAME_LIFT * 3.0
	news.add_child(words)
	if step != "":
		if not REPORT_ASH.has(step):
			push_warning(Strings.text("report_step_unnamed", {"step": step}))
		else:
			var ash: float = REPORT_ASH[step]
			if beacon:
				news.add_child(_sleeve(body, ash))
			else:
				fill.albedo_color = (marker["colour"] as Color).lerp(ASH_COLOUR, ash)
				news.add_child(_outline(body, marker["colour"]))
	elif sent.has("unreported"):
		news.add_child(_untold_outline(body))
	node.add_child(news)


## The words over a marker whose news the view sent, each time as the bridge handed it over.
static func _news_words(id: String, beacon: bool, sent: Dictionary) -> String:
	if sent.has("last_report"):
		return Strings.text("report_stake" if beacon else "report_unit", {"name": id, "age": sent["last_report"]["age"]})
	return Strings.text("report_untold" if sent.has("unreported") else "report_still_out")


## The paint of a marker's body, which its nose shares.
static func _fill_of(node: Node3D) -> StandardMaterial3D:
	return ((node.get_node("Body") as MeshInstance3D).mesh as PrimitiveMesh).material


## Ash on a Stake's post, from its foot up `share` of its height: over the post's glow, never a
## dimmer glow, which is a brownout's look.
static func _sleeve(body: MeshInstance3D, share: float) -> MeshInstance3D:
	var post := (body.mesh as BoxMesh).size
	var ash := BoxMesh.new()
	ash.size = Vector3(post.x + ASH_SLEEVE, post.y * share, post.z + ASH_SLEEVE)
	var paint := StandardMaterial3D.new()
	paint.albedo_color = ASH_COLOUR
	ash.material = paint
	var sleeve := MeshInstance3D.new()
	sleeve.name = "Ash"
	sleeve.mesh = ash
	sleeve.position = Vector3(0.0, ash.size.y * 0.5, 0.0)
	return sleeve


## An outline round `body` in `colour`: the body's own mesh grown a little, seen from inside.
static func _outline(body: MeshInstance3D, colour: Color) -> MeshInstance3D:
	var size := body.mesh.get_aabb().size
	var paint := StandardMaterial3D.new()
	paint.albedo_color = Color(colour.r, colour.g, colour.b)
	paint.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	paint.cull_mode = BaseMaterial3D.CULL_FRONT
	var outline := MeshInstance3D.new()
	outline.name = "Outline"
	outline.mesh = body.mesh
	outline.material_override = paint
	outline.position = body.position
	outline.scale = (size + Vector3.ONE * OUTLINE_WIDTH * 2.0) / size
	return outline


## A white dashed outline round `body`, along the edges of the box that holds it.
static func _untold_outline(body: MeshInstance3D) -> MeshInstance3D:
	var box := body.mesh.get_aabb().grow(UNTOLD_GAP)
	var points := PackedVector3Array()
	var colours := PackedColorArray()
	for from in 8:
		for axis in [1, 2, 4]:
			if (from & axis) == 0:
				_dashes(points, colours, box.get_endpoint(from), box.get_endpoint(from | axis), UNTOLD_COLOUR, 0.0, UNTOLD_DASH)
	var outline := _strips(points, UNTOLD_WIDTH, UNTOLD_COLOUR)
	outline.name = "Untold"
	outline.position = body.position
	return outline


## The lines of `points`, two points a line, `width` wide in `colour`: each two strips crossed at
## right angles, so it has its width from every side.
static func _strips(points: PackedVector3Array, width: float, colour: Color) -> MeshInstance3D:
	var strips := PackedVector3Array()
	for i in range(0, points.size(), 2):
		var from := points[i]
		var to := points[i + 1]
		var along := (to - from).normalized()
		var side := along.cross(Vector3.RIGHT if absf(along.y) > 0.9 else Vector3.UP).normalized()
		for across in [side, along.cross(side)]:
			var half: Vector3 = across * width * 0.5
			strips.append_array([from - half, from + half, to + half, from - half, to + half, to - half])
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = strips
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	var paint := StandardMaterial3D.new()
	paint.albedo_color = colour
	paint.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	paint.cull_mode = BaseMaterial3D.CULL_DISABLED
	mesh.surface_set_material(0, paint)
	var lines := MeshInstance3D.new()
	lines.mesh = mesh
	return lines


## Makes `node` hollow, the edges of its body and its nose in `colour` with neither drawn, or solid
## again.
static func _set_hollow(node: Node3D, colour: Color, hollow: bool) -> void:
	var drawn := node.get_node_or_null("Hollow")
	if (drawn != null) == hollow:
		return
	var points := PackedVector3Array()
	for part in ["Body", "Nose"]:
		var solid := node.get_node_or_null(part) as MeshInstance3D
		if solid == null:
			continue
		solid.visible = not hollow
		for point in _edges(solid.mesh):
			points.append(solid.position + point)
	if hollow:
		var frame := _strips(points, HOLLOW_WIDTH, Color(colour.r, colour.g, colour.b))
		frame.name = "Hollow"
		# The lowest edges lie on the ground, not half in it.
		frame.position = Vector3(0.0, HOLLOW_WIDTH, 0.0)
		node.add_child(frame)
	else:
		node.remove_child(drawn)
		drawn.queue_free()


## The edges of a marker's mesh about its own middle, two points an edge: a round one's two rims with
## uprights between them, and any other's box.
static func _edges(mesh: Mesh) -> PackedVector3Array:
	var points := PackedVector3Array()
	if mesh is CylinderMesh:
		var round_one: CylinderMesh = mesh
		var top := Vector3(0.0, round_one.height * 0.5, 0.0)
		for side in HOLLOW_SIDES:
			var here := _on_sphere(TAU * float(side) / float(HOLLOW_SIDES), 0.0)
			var next := _on_sphere(TAU * float(side + 1) / float(HOLLOW_SIDES), 0.0)
			points.append_array([here * round_one.top_radius + top, next * round_one.top_radius + top])
			points.append_array([here * round_one.bottom_radius - top, next * round_one.bottom_radius - top])
			if side % 3 == 0:
				points.append_array([here * round_one.bottom_radius - top, here * round_one.top_radius + top])
		return points
	var box := mesh.get_aabb()
	for from in 8:
		for axis in [1, 2, 4]:
			if (from & axis) == 0:
				points.append_array([box.get_endpoint(from), box.get_endpoint(from | axis)])
	return points


## Tags each cable the view says the seat was not told is cut, over its cut, or its middle where
## the view sent no cut; its dashes are `_draw_links`'.
func _tag_cables() -> void:
	for id in _cable_tags:
		(_cable_tags[id] as Node).queue_free()
	_cable_tags = {}
	for id in _cables:
		var cable: Dictionary = _cables[id]
		var ends: Array = cable["ends"]
		if not cable["unreported"] or ends.size() != 2 or not _is_kind(String(ends[0]), "beacon") or not _is_kind(String(ends[1]), "beacon"):
			continue
		var from: Vector3 = _markers[String(ends[0])]["target"]
		var to: Vector3 = _markers[String(ends[1])]["target"]
		var over := from.lerp(to, 0.5)
		if cable["cut_at"] is Vector3i:
			over = _cut_centre(cable["cut_at"], _cable_ground.get(id, []), from, to)
		var tag := _mark("Untold", Strings.text("report_untold"), UNTOLD_COLOUR, NEWS_PIXEL, 0.0)
		tag.position = over + Vector3(0.0, MARK_TO_LIFT, 0.0)
		_holder.add_child(tag)
		_cable_tags[id] = tag


## The news of the thing the view calls `id`, as sent; empty for none.
func news_of(id: String) -> Dictionary:
	if not _markers.has(id):
		return {}
	return (_markers[id]["news"] as Dictionary).duplicate(true)


## The cables tagged as untold, by id, for a check.
func untold_cables() -> Array:
	return _cable_tags.keys()


## One mark of words, facing the camera, `across` voxels east of the marks' middle.
static func _mark(called: String, text: String, colour: Color, pixel: float, across: float) -> Label3D:
	var label := Label3D.new()
	label.name = called
	label.text = text
	label.modulate = colour
	label.billboard = BaseMaterial3D.BILLBOARD_ENABLED
	label.pixel_size = pixel
	label.position = Vector3(across, 0.0, 0.0)
	return label


## What the marker the view calls `id` draws of tampering, as sent; empty for none.
func tampering_of(id: String) -> Dictionary:
	if not _markers.has(id):
		return {}
	return (_markers[id]["tampering"] as Dictionary).duplicate(true)


## The study the marker the view calls `id` keeps, as sent; empty for none.
func study_of(id: String) -> Dictionary:
	if not _markers.has(id):
		return {}
	return (_markers[id]["study"] as Dictionary).duplicate(true)


## The holdfast the marker the view calls `id` draws, as sent: `grade`, `pressed`, `entered`,
## `underwritten` and `guarantors` where sent; empty for none.
func holdfast_of(id: String) -> Dictionary:
	if not _markers.has(id):
		return {}
	return (_markers[id]["holdfast"] as Dictionary).duplicate()


## The space a Sentry's gun reaches, drawn translucent ahead of the marker along its own +z, the
## way a turned marker faces: the quarter between the two diagonals either side of it, seen from
## above, out to `reach` voxels in three dimensions (the sim's range test), so a quarter of a
## sphere: its curved face and its two flat sides. Ground the wedge passes through is ground it
## reaches. A drawing of what was sent.
static func _arc(reach: int) -> MeshInstance3D:
	var points := PackedVector3Array()
	var radius := float(reach)
	for row in ARC_ROWS:
		var low := -PI / 2.0 + PI * float(row) / float(ARC_ROWS)
		var high := -PI / 2.0 + PI * float(row + 1) / float(ARC_ROWS)
		for step in ARC_SEGMENTS:
			var turn := -ARC_HALF_TURN + 2.0 * ARC_HALF_TURN * float(step) / float(ARC_SEGMENTS)
			var next := -ARC_HALF_TURN + 2.0 * ARC_HALF_TURN * float(step + 1) / float(ARC_SEGMENTS)
			var a := _on_sphere(turn, low) * radius
			var b := _on_sphere(next, low) * radius
			var c := _on_sphere(next, high) * radius
			var d := _on_sphere(turn, high) * radius
			points.append_array([a, b, c, a, c, d])
		# The two flat sides, each a half disc standing on a diagonal.
		for side in [-ARC_HALF_TURN, ARC_HALF_TURN]:
			points.append_array([Vector3.ZERO, _on_sphere(side, low) * radius, _on_sphere(side, high) * radius])
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = points
	var wedge := ArrayMesh.new()
	wedge.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	var paint := StandardMaterial3D.new()
	paint.albedo_color = ARC_COLOUR
	paint.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	paint.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	paint.cull_mode = BaseMaterial3D.CULL_DISABLED
	wedge.surface_set_material(0, paint)
	var arc := MeshInstance3D.new()
	arc.name = "Arc"
	arc.mesh = wedge
	arc.position = Vector3(0.0, ARC_LIFT, 0.0)
	return arc


## The point of the unit sphere `turn` round from +z towards +x and `rise` up from level.
static func _on_sphere(turn: float, rise: float) -> Vector3:
	return Vector3(sin(turn) * cos(rise), sin(rise), cos(turn) * cos(rise))


## A planned Sentry's arc, as an outline into `mesh`: from `centre` (world axes) out `reach`
## voxels along the way `facing` points (quarter turns clockwise from north: north is the world's
## +z, east its +x), between the two diagonals either side of it, as a standing Sentry's arc is
## drawn (decisions-log item 256). `facing` is the file's, as the bridge read it, and `reach` the
## vocabulary's for its blueprint; either missing or unreadable draws nothing. A drawing of what
## the file and the vocabulary say, kept here so the editor's typed-input script converts nothing.
func planned_arc(mesh: ImmediateMesh, centre: Vector3, facing: Variant, reach: Variant) -> void:
	var quarters: Variant = Values.int_of(facing) if facing != null else null
	var depth: Variant = Values.int_of(reach) if reach != null else null
	# A facing past the four is the verifier's to refuse: no arc is drawn for it, never a wrapped one.
	if not (quarters is int and depth is int) or int(depth) <= 0 or int(quarters) < 0 or int(quarters) > 3:
		return
	var ahead := float(int(quarters)) * PI / 2.0
	mesh.surface_begin(Mesh.PRIMITIVE_LINES)
	var last := centre
	for step in PLANNED_ARC_STEPS + 1:
		var turn := ahead - ARC_HALF_TURN + 2.0 * ARC_HALF_TURN * float(step) / float(PLANNED_ARC_STEPS)
		var point := centre + Vector3(sin(turn), 0.0, cos(turn)) * float(depth)
		mesh.surface_add_vertex(last)
		mesh.surface_add_vertex(point)
		last = point
	mesh.surface_add_vertex(last)
	mesh.surface_add_vertex(centre)
	# The two flat sides' rims, from straight down to straight up on each diagonal: the reach is
	# a distance in three dimensions.
	for side in [ahead - ARC_HALF_TURN, ahead + ARC_HALF_TURN]:
		var below := centre + _on_sphere(side, -PI / 2.0) * float(depth)
		for row in PLANNED_ARC_STEPS:
			var rise := -PI / 2.0 + PI * float(row + 1) / float(PLANNED_ARC_STEPS)
			var point := centre + _on_sphere(side, rise) * float(depth)
			mesh.surface_add_vertex(below)
			mesh.surface_add_vertex(point)
			below = point
	mesh.surface_end()


## A planned turn's arc, as an outline into `mesh`: at `centre`, the world position of the turn's
## `tower` voxel, facing the way the file asks, out to the reach of the arc this vista draws on
## the structure standing on that column; nothing where none stands or none is drawn
## (decisions-log item 256). The reach is the view's, matched by column; nothing is named.
func planned_turn_arc(mesh: ImmediateMesh, tower: Vector3i, centre: Vector3, facing: Variant) -> void:
	for id in _markers:
		var marker: Dictionary = _markers[id]
		var at: Vector3i = marker["at"]
		if marker["kind"] == "structure" and int(marker["arc"]) > 0 and at.x == tower.x and at.y == tower.y:
			planned_arc(mesh, centre, facing, marker["arc"])
			return


## The reach of the arc drawn on the marker the view calls `id`, in voxels; 0 for none.
func arc_of(id: String) -> int:
	if not _markers.has(id):
		return 0
	return int(_markers[id]["arc"])


## The reach and the blast of the danger area drawn about the marker the view calls `id`, in
## voxels, `[reach, blast]`; 0 for none (decisions-log item 307).
func danger_of(id: String) -> Array:
	if not _markers.has(id):
		return [0, 0]
	return [int(_markers[id]["reach"]), int(_markers[id]["blast"])]


## A planned gun's danger area, as an outline into `mesh`: about `centre` (world axes), a level
## circle of `reach` voxels and two upright ones through it, north to south and east to west, the
## reach being a distance in three dimensions; and where `blast` is more than 0, the same three
## circles the blast further out, as a standing gun's is drawn (decisions-log item 307). `reach`
## and `blast` are the vocabulary's for its blueprint; a reach missing or unreadable draws nothing,
## and a blast so draws the reach alone. A drawing of what the vocabulary says, kept here so the
## editor's typed-input script converts nothing.
func planned_danger(mesh: ImmediateMesh, centre: Vector3, reach: Variant, blast: Variant) -> void:
	var near: Variant = Values.int_of(reach) if reach != null else null
	if not near is int or int(near) <= 0:
		return
	var radii := [float(int(near))]
	var far: Variant = Values.int_of(blast) if blast != null else null
	if far is int and int(far) > 0:
		radii.append(float(int(near) + int(far)))
	mesh.surface_begin(Mesh.PRIMITIVE_LINES)
	for radius in radii:
		for step in DANGER_SEGMENTS:
			var turn := TAU * float(step) / float(DANGER_SEGMENTS)
			var next := TAU * float(step + 1) / float(DANGER_SEGMENTS)
			# The level circle, then the upright ones: a full turn of rise on a fixed heading.
			mesh.surface_add_vertex(centre + _on_sphere(turn, 0.0) * float(radius))
			mesh.surface_add_vertex(centre + _on_sphere(next, 0.0) * float(radius))
			for heading in [0.0, PI / 2.0]:
				mesh.surface_add_vertex(centre + _on_sphere(heading, turn) * float(radius))
				mesh.surface_add_vertex(centre + _on_sphere(heading, next) * float(radius))
	mesh.surface_end()


## The commander's route, as lines into `mesh` through `places` (world axes) in `colour`: a stretch the
## gateway says crosses ground the seat has not seen (`unseen`, one word for each, as sent) in dashes,
## since its time is a bound, and every other solid (M7's sense4-spire).
func planned_route(mesh: ImmediateMesh, places: Array, unseen: Array, colour: Color) -> void:
	var points := PackedVector3Array()
	var colours := PackedColorArray()
	for index in range(1, places.size()):
		if index <= unseen.size() and unseen[index - 1]:
			_dashes(points, colours, places[index - 1], places[index], colour)
		else:
			_line(points, colours, places[index - 1], places[index], colour)
	if points.is_empty():
		return
	mesh.surface_begin(Mesh.PRIMITIVE_LINES)
	mesh.surface_set_color(colour)
	for point in points:
		mesh.surface_add_vertex(point)
	mesh.surface_end()


## A flat ring of `radius` voxels round the marker's feet, on the plane of its voxel.
func _ring(radius: int) -> MeshInstance3D:
	var band := TorusMesh.new()
	band.inner_radius = float(radius)
	band.outer_radius = float(radius) + RING_WIDTH
	band.rings = 128
	var paint := StandardMaterial3D.new()
	paint.albedo_color = RING_COLOUR
	paint.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	paint.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	band.material = paint
	var ring := MeshInstance3D.new()
	ring.name = "Ring"
	ring.mesh = band
	ring.position = Vector3(0.0, RING_LIFT, 0.0)
	# The ring lies flat whatever way the marker turns: a beacon never turns, and the band is
	# round, so its turn shows nothing.
	ring.scale = Vector3(1.0, 0.05, 1.0)
	return ring


## The radius of the ring drawn on the marker the view calls `id`, in voxels; 0 for none.
func ring_of(id: String) -> int:
	if not _markers.has(id):
		return 0
	return int(_markers[id]["ring"])


## The colour a thing of `holder`'s is drawn in, "" for nobody's.
func seat_colour(holder: String) -> Color:
	if holder == "":
		return NOBODY_COLOUR
	return OWN_COLOUR if holder == my_seat else OTHER_COLOUR


func _marker_for(entity: Dictionary) -> Node3D:
	var kind := String(entity["kind"])
	var material := StandardMaterial3D.new()
	material.albedo_color = seat_colour(String(entity["owner"]))
	var mesh: PrimitiveMesh = BoxMesh.new()
	var size := Vector3(1.0, 1.0, 1.0)
	# Where the body's middle sits over the marker's feet: half its height up, and for a look wider
	# than one voxel, across the voxels it spans from the one it names.
	var middle := Vector3.ZERO
	if kind == "beacon":
		size = Vector3(2.0, 9.0, 2.0)
		material.emission_enabled = true
		material.emission = BEACON_GLOW
		material.emission_energy_multiplier = 2.5
	elif kind == "structure" or kind == "ruin":
		var drawn := _look_mesh(entity)
		if drawn.is_empty():
			return null
		mesh = drawn[0]
		size = drawn[1]
		middle = Vector3((size.x - 1.0) * 0.5, 0.0, (size.z - 1.0) * 0.5)
		if kind == "ruin":
			material.albedo_color = RUIN_COLOUR
		if entity.get("building", false):
			# Going up, in the gateway's word: see-through until it stands.
			material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
			material.albedo_color.a = GOING_UP_ALPHA
	elif kind == "shell":
		var ball := SphereMesh.new()
		ball.radius = 0.4
		ball.height = 0.8
		mesh = ball
		size = Vector3(0.8, 0.8, 0.8)
		material.emission_enabled = true
		material.emission = SHELL_GLOW
		material.emission_energy_multiplier = 3.0
	elif kind == "wreck":
		size = Vector3(1.6, 0.5, 1.6)
		material.albedo_color = WRECK_COLOUR
	elif kind == "unit" and String(entity["subtype"]) == "commander":
		size = Vector3(1.6, 2.6, 1.6)
	if mesh is BoxMesh and not (kind == "structure" or kind == "ruin"):
		(mesh as BoxMesh).size = size
	mesh.material = material
	var body := MeshInstance3D.new()
	body.name = "Body"
	body.mesh = mesh
	body.position = middle + Vector3(0.0, size.y * 0.5, 0.0)
	var node := Node3D.new()
	node.name = String(entity["id"])
	node.add_child(body)
	if kind == "unit":
		# The way it faces: a nose on its front, which is the marker's +z.
		var nose := MeshInstance3D.new()
		nose.name = "Nose"
		var tip := BoxMesh.new()
		tip.size = Vector3(0.3, 0.3, 0.5)
		tip.material = material
		nose.mesh = tip
		nose.position = Vector3(0.0, size.y * 0.6, size.z * 0.5 + 0.25)
		node.add_child(nose)
	if entity.has("hp"):
		node.add_child(_bar(size.y + BAR_LIFT))
	var title := String(entity.get("title", ""))
	# A Proving House's line as sent (M5's study4), beside its name.
	if entity.has("line"):
		var line := "study_line_" + String(entity["line"])
		title = Strings.text("structure_line", {"title": title, "line": Strings.text(line) if Strings.TEXT.has(line) else String(entity["line"])})
	if (kind == "structure" or kind == "ruin") and title != "":
		node.add_child(_name(title, size.y + BAR_LIFT + NAME_LIFT))
	return node


## The mesh a structure's or a ruin's look names, and its size in the world's axes (x, y up, z
## north): a block, a tower, a dish or a slab filling the look's whole voxels as the view sent
## them. A look this build cannot name is a block, said in the log with its number; no look at all
## is one voxel's block, said too: neither is dropped, since the gateway decided it may be seen.
func _look_mesh(entity: Dictionary) -> Array:
	var look: Dictionary = entity.get("look", {})
	if look.is_empty():
		push_error("[vista] %s came with no look, and is not drawn" % String(entity["id"]))
		return []
	var edges := []
	for axis in ["x", "y", "z"]:
		var read: Variant = Values.int_of(look.get(axis))
		if not read is int:
			push_error(Values.unreadable_text(Strings.text("value_look"), read))
			return []
		edges.append(float(read))
	# The sim's x east, y north, z up are the world's x, z and y.
	var size := Vector3(edges[0], edges[2], edges[1])
	var across := minf(size.x, size.z)
	match String(look.get("shape", "")):
		"tower":
			var tower := CylinderMesh.new()
			tower.top_radius = across * TOWER_SHARE * 0.5
			tower.bottom_radius = across * TOWER_SHARE * 0.5
			tower.height = size.y
			return [tower, size]
		"dish":
			var dish := CylinderMesh.new()
			dish.top_radius = across * 0.5
			dish.bottom_radius = across * DISH_FOOT * 0.5
			dish.height = size.y * DISH_HEIGHT
			return [dish, Vector3(size.x, size.y * DISH_HEIGHT, size.z)]
		"block", "slab":
			var box := BoxMesh.new()
			box.size = size
			return [box, size]
	push_error("[vista] %s's look names no shape this script draws (%s), and is not drawn" % [String(entity["id"]), String(look.get("shape", ""))])
	return []


## A structure's name as the gateway wrote it (its `title`), `lift` voxels over its feet, facing
## the camera and drawn only within NAME_RANGE of it.
func _name(title: String, lift: float) -> Label3D:
	var label := Label3D.new()
	label.name = "Name"
	label.text = title
	label.billboard = BaseMaterial3D.BILLBOARD_ENABLED
	label.pixel_size = NAME_PIXEL
	label.position = Vector3(0.0, lift, 0.0)
	label.visibility_range_end = NAME_RANGE
	return label


## A hit-point bar `lift` voxels over the marker's feet: a back and a fill, both facing
## the camera.
func _bar(lift: float) -> Node3D:
	var bar := Node3D.new()
	bar.name = "Bar"
	bar.position = Vector3(0.0, lift, 0.0)
	for part in [["Back", BAR_BACK], ["Fill", BAR_FILL]]:
		var quad := QuadMesh.new()
		quad.size = BAR_SIZE
		var paint := StandardMaterial3D.new()
		paint.albedo_color = part[1]
		paint.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		paint.billboard_mode = BaseMaterial3D.BILLBOARD_ENABLED
		paint.no_depth_test = false
		if part[0] == "Fill":
			quad.center_offset = Vector3(0.0, 0.0, BAR_GAP)
			paint.render_priority = 1
		quad.material = paint
		var shown := MeshInstance3D.new()
		shown.name = part[0]
		shown.mesh = quad
		bar.add_child(shown)
	return bar
