# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Heard gunfire over the ground (M8's ears5; docs/design/sensing.md, section 7): each patch the view
# sends shaded as its squares, whole, and the words of the one under the cursor.
#
# Which squares, how well and how long ago are the gateway's; what is drawn of each square, one look
# by the freshest patch that covers it, is the bridge's (crates/client-gdext/src/heard.rs). This
# script lays those looks over the map as one picture, so patches that overlap are no darker and
# nothing in a patch is marked: not its middle, not how many guns or patches there are, and not
# whose they are, which nobody knows. What the seat was not told, which only the gateway's test
# switch sends, is a picture of its own, in white stripes. As the veil's, each decal takes the layer
# the ground is drawn on and no other.

extends Node3D

const Strings := preload("res://scripts/strings.gd")

## The wash's colour, and how much of it is laid on a square at each look the bridge names, in its
## order: heard in the last ten seconds, then the four steps of age. The line along a wash's edge
## does not fade: on ground in sight the oldest wash is told by it.
## PLACEHOLDER: the wash over heard gunfire, its colour and its shares by age — owner, at S4's stage demo.
const WASH_COLOUR := Color(0.36, 0.44, 0.98)
const WASH_SHARE := [0.0, 0.42, 0.30, 0.21, 0.15, 0.11]
const EDGE_SHARE := 0.95
## What the seat was not told: white stripes, at the shares a wash of the same look has.
const UNTOLD_COLOUR := Color(1.0, 1.0, 1.0)
## How many squares the map is cut into along each side, how many pixels of the picture one takes on
## each, how wide its edge's line is and how wide a stripe and the gap after it are, in pixels: 24 to
## a square is one a voxel.
const ALONG := 16
const PIXELS := 24
const EDGE := 1
const STRIPE := 3
const STRIPE_EVERY := 8
## A decal fades towards its top and bottom by this power of the way there; near nothing, it does not.
const NO_FADE := 0.00001
## A wash stops this far inside the map's sides, in voxels: the walls there lie on them, and take none.
const MARGIN := 0.25
## The words stand this far from the cursor, in pixels.
const WORDS_OFFSET := Vector2(18.0, 14.0)

@onready var _told: Decal = $Told
@onready var _untold: Decal = $Untold
@onready var _words: Label = $Over/Words

## Each decal's looks as last drawn, a byte a square.
var _drawn := {}
## How many whole views were taken, and all that the words under the cursor went by as last looked for.
var _views := 0
var _pointed := []


func _ready() -> void:
	for decal in [_told, _untold]:
		decal.visible = false
		decal.upper_fade = NO_FADE
		decal.lower_fade = NO_FADE
		# Over the veil, and what was not told over what was.
		decal.sorting_offset = 1.0 if decal == _told else 2.0
	_words.visible = false


## Draws what a complete view says was heard, `sent` as the bridge hands it over.
func take(sent: Dictionary, extent: Vector3i) -> void:
	_views += 1
	_draw(_told, sent["told"], sent["layer"], extent, WASH_COLOUR, false)
	_draw(_untold, sent["unreported"], sent["layer"], extent, UNTOLD_COLOUR, true)


## Lays `looks`, the map's squares along x and then y from the lowest of each, over a map `extent`
## voxels big (the world's axes), unless they are what is drawn there.
func _draw(decal: Decal, looks: PackedByteArray, ground_layer: int, extent: Vector3i, colour: Color, striped: bool) -> void:
	if _drawn.get(decal) == looks:
		return
	_drawn[decal] = looks
	decal.visible = looks.count(0) < looks.size()
	if not decal.visible:
		return
	decal.cull_mask = ground_layer
	decal.size = Vector3(extent.x - 2.0 * MARGIN, extent.y + 2, extent.z - 2.0 * MARGIN)
	decal.position = Vector3(extent) * 0.5
	# A decal takes a new picture when it is set and not when it is updated.
	decal.texture_albedo = ImageTexture.create_from_image(picture(looks, colour, striped))


## The picture of `looks` in `colour`: each square filled at its look's share, or `striped` at it, and
## a line along its sides where the next square's look is another.
static func picture(looks: PackedByteArray, colour: Color, striped: bool) -> Image:
	var side := ALONG * PIXELS
	var image := Image.create_empty(side, side, false, Image.FORMAT_RGBA8)
	# The colour everywhere, so that the filter blends no other in at an edge.
	image.fill(Color(colour, 0.0))
	var fills := {}
	for square in looks.size():
		var look := looks[square]
		if look == 0:
			continue
		if not fills.has(look):
			fills[look] = _fill(Color(colour, WASH_SHARE[look]), striped)
		var column := posmod(square, ALONG)
		var row := floori(float(square) / ALONG)
		var corner := Vector2i(column, row) * PIXELS
		image.blit_rect(fills[look], Rect2i(0, 0, PIXELS, PIXELS), corner)
		var line := Color(colour, EDGE_SHARE)
		var far := PIXELS - EDGE
		if column == 0 or looks[square - 1] != look:
			image.fill_rect(Rect2i(corner, Vector2i(EDGE, PIXELS)), line)
		if column == ALONG - 1 or looks[square + 1] != look:
			image.fill_rect(Rect2i(corner + Vector2i(far, 0), Vector2i(EDGE, PIXELS)), line)
		if row == 0 or looks[square - ALONG] != look:
			image.fill_rect(Rect2i(corner, Vector2i(PIXELS, EDGE)), line)
		if row == ALONG - 1 or looks[square + ALONG] != look:
			image.fill_rect(Rect2i(corner + Vector2i(0, far), Vector2i(PIXELS, EDGE)), line)
	return image


## One square of a wash, whole or in stripes that run on into the next.
static func _fill(colour: Color, striped: bool) -> Image:
	var fill := Image.create_empty(PIXELS, PIXELS, false, Image.FORMAT_RGBA8)
	fill.fill(colour)
	if striped:
		for y in PIXELS:
			for x in PIXELS:
				if posmod(x + y, STRIPE_EVERY) >= STRIPE:
					fill.set_pixel(x, y, Color(colour, 0.0))
	return fill


## Says what was heard over the ground under the cursor, beside it, or nothing where the cursor is on
## a control, off the map, or over ground nothing was heard from. The ground is looked for again only
## where the cursor, what it is on, the camera or the view has changed.
func point(vista: Node3D, camera: Camera3D) -> void:
	var said := ""
	var viewport := get_viewport()
	var cursor := viewport.get_mouse_position()
	var control := viewport.gui_get_hovered_control()
	var by := [_views, cursor, control != null, viewport.get_visible_rect(), camera.global_transform, camera.fov]
	if by == _pointed:
		return
	_pointed = by
	if (_told.visible or _untold.visible) and control == null and viewport.get_visible_rect().has_point(cursor):
		var ground: Dictionary = vista.ground_under(camera.project_ray_origin(cursor), camera.project_ray_normal(cursor))
		if ground["hit"]:
			said = words_at(vista.bridge, floori(ground["at"].x), floori(ground["at"].z))
	say(said, cursor)


## Shows `said` beside the point `at` of the screen, inside its right and lower edges; hides the words
## where it is empty.
func say(said: String, at: Vector2) -> void:
	_words.visible = said != ""
	if not _words.visible:
		return
	_words.text = said
	_words.reset_size()
	_words.position = (at + WORDS_OFFSET).min(get_viewport().get_visible_rect().size - _words.size).max(Vector2.ZERO)


## The words of what was heard from the column `x`, `y` (the sim's axes): of the freshest patch the
## seat was told that covers it, and of the freshest it was not told; empty for neither.
static func words_at(bridge: Node, x: int, y: int) -> String:
	var here: Dictionary = bridge.view_heard_at(x, y)
	var lines := PackedStringArray()
	for key in ["told", "unreported"]:
		if here.has(key):
			lines.append(Strings.heard_words(here[key], key == "unreported"))
	return "\n".join(lines)


## The looks drawn, for a check: a byte a square, of what the seat was told or was not.
func looks(unreported: bool) -> PackedByteArray:
	return _drawn.get(_untold if unreported else _told, PackedByteArray())


## How many whole views were taken, for a check.
func views() -> int:
	return _views


## The words on screen, for a check; empty for none.
func said() -> String:
	return _words.text if _words.visible else ""
