# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The veil over ground nobody of the seat's has looked at (M7's sense4-ground;
# docs/design/fog-brief.md, part 1): one decal over the whole map, which drains the ground of a cell
# never seen towards ash and darkens it, and ash motes that hang over it.
#
# Which cells are seen is the gateway's word, and how far each has faded is the bridge's
# (crates/client-gdext/src/veil.rs): this script lays the picture it is handed over the map. The
# decal takes the layer the bridge draws the ground on and no other, so no marker, word, cable or
# mark of the editor's is ever under it. The motes are drawn before every other see-through thing,
# so none is drawn over a word or a cable.

extends Node3D

## The colour a veiled cell is drawn towards, darker than the ash on old news (`REPORT_ASH` in
## vista.gd), and how much of its own colour it loses.
## PLACEHOLDER: the veil's drain and darkening — OWNER, at S6.
const VEIL_COLOUR := Color(0.25, 0.25, 0.255)
const VEIL_SHARE := 0.75
## The motes: how many of a layer hang over a cell, and how many turns a second each layer drifts by;
## how wide one is and how high over the ground it hangs, in voxels; their colour; how far a layer
## drifts, in voxels, and what share of that it rises and sinks by; and how far from the camera they
## begin to thin out and are gone, in voxels.
## PLACEHOLDER: the motes' number, size, colour and drift — OWNER, at S6.
const MOTES_A_CELL := 4
const MOTE_TURNS := [0.021, 0.029, 0.037]
const MOTE_SIZE := 0.22
const MOTE_LOW := 1.0
const MOTE_HIGH := 9.0
const MOTE_COLOUR := Color(0.74, 0.72, 0.68, 0.55)
const MOTE_DRIFT := 2.5
const MOTE_BOB := 0.3
const MOTE_NEAR := 70.0
const MOTE_FAR := 150.0
## Where the motes hang is chosen by this seed, the same in every match and every shot.
const MOTE_SEED := 351
## Drawn before everything else that is see-through, whose priority is 0 and a word's outline -1.
const MOTE_PRIORITY := -10
## The numbers a MultiMesh's buffer holds for one mote: its transform's twelve, row by row, and its
## colour's four.
const SPECK_FLOATS := 16
## A decal fades towards its top and bottom by this power of the way there; near nothing, it does not.
const NO_FADE := 0.00001

@onready var _ash: Decal = $Ash
@onready var _motes: Node3D = $Motes

## The picture as last handed over: its pixels along x, the border's two included, the columns of
## the map one stands for, and how much of each is veiled, 0 to 255.
var _across := 0
var _cell := 1
var _shares := PackedByteArray()
var _texture := ImageTexture.new()
## Each layer's motes as they were handed to the renderer.
var _specks: Array[PackedFloat32Array] = []
## How long the motes have drifted, on the frame's delta, and whether they are held where they
## start, as a still picture needs.
var _drifted := 0.0
var _held := false


func _ready() -> void:
	visible = false
	_ash.modulate = VEIL_COLOUR
	_ash.albedo_mix = VEIL_SHARE
	_ash.upper_fade = NO_FADE
	_ash.lower_fade = NO_FADE
	var speck := QuadMesh.new()
	speck.size = Vector2.ONE * MOTE_SIZE
	speck.material = _mote_material()
	for _layer in MOTE_TURNS:
		var motes := MultiMeshInstance3D.new()
		motes.multimesh = MultiMesh.new()
		motes.multimesh.transform_format = MultiMesh.TRANSFORM_3D
		motes.multimesh.use_colors = true
		motes.multimesh.mesh = speck
		motes.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		_motes.add_child(motes)


static func _mote_material() -> StandardMaterial3D:
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	material.vertex_color_use_as_albedo = true
	material.billboard_mode = BaseMaterial3D.BILLBOARD_ENABLED
	material.render_priority = MOTE_PRIORITY
	# The far distance first: thinned out from the near one to nothing at it.
	material.distance_fade_mode = BaseMaterial3D.DISTANCE_FADE_PIXEL_ALPHA
	material.distance_fade_min_distance = MOTE_FAR
	material.distance_fade_max_distance = MOTE_NEAR
	return material


## Draws the veil as `sent`, `bridge.view_veil()`'s answer: empty where nothing changed since the
## last one.
func take(sent: Dictionary, bridge: Node) -> void:
	if sent.is_empty():
		return
	var pixels: PackedByteArray = sent["pixels"]
	var before := _shares
	_shares = PackedByteArray()
	for at in range(1, pixels.size(), 2):
		_shares.append(pixels[at])
	visible = _shares.count(0) < _shares.size()
	if _shares.is_empty():
		return
	_across = sent["across"]
	_cell = sent["cell"]
	var down: int = sent["down"]
	# A decal takes a new picture when it is set and not when it is updated.
	_texture.set_image(Image.create_from_data(_across, down, false, Image.FORMAT_LA8, pixels))
	if sent["first"]:
		_lay(down, sent["layer"], bridge)
		before = PackedByteArray()
	_thin(before)


## Lays the decal and the motes over the map the bridge holds, whose cells are `_across` by `down`
## less the border, on the layer the ground is drawn on. A mote hangs over the ground of its own
## column; where the bridge holds none, or past the map's edge, its transform is all zeros but for
## the place, and `_thin` draws nothing of it.
func _lay(down: int, ground_layer: int, bridge: Node) -> void:
	var extent: Vector3i = bridge.view_extent()
	_ash.texture_albedo = _texture
	_ash.cull_mask = ground_layer
	_ash.size = Vector3(_across * _cell, extent.y + 2, down * _cell)
	_ash.position = Vector3((_across - 2) * _cell, extent.y, (down - 2) * _cell) * 0.5
	var chance := RandomNumberGenerator.new()
	chance.seed = MOTE_SEED
	_specks.clear()
	for layer in MOTE_TURNS.size():
		var specks := PackedFloat32Array()
		for row in down - 2:
			for mote in (_across - 2) * MOTES_A_CELL:
				var x := (floori(float(mote) / MOTES_A_CELL) + chance.randf()) * _cell
				var over := chance.randf_range(MOTE_LOW, MOTE_HIGH)
				var y := (row + chance.randf()) * _cell
				var column := Vector2i(floori(x), floori(y))
				var ground: Array = bridge.view_ground_line(column, column) if column.x < extent.x and column.y < extent.z else []
				var hung := 0.0 if ground.is_empty() else 1.0
				var up: float = over if ground.is_empty() else ground[0].z + over
				specks.append_array([hung, 0.0, 0.0, x, 0.0, hung, 0.0, up, 0.0, 0.0, hung, y, MOTE_COLOUR.r, MOTE_COLOUR.g, MOTE_COLOUR.b, 0.0])
		_specks.append(specks)
		_motes.get_child(layer).multimesh.instance_count = floori(float(specks.size()) / SPECK_FLOATS)


## Draws the motes over each cell as thick as it is veiled, where that is not what it was `before`,
## or everywhere where there is none before; nothing of a mote with no ground under it.
func _thin(before: PackedByteArray) -> void:
	for layer in _specks.size():
		var specks: PackedFloat32Array = _specks[layer]
		for row in floori(float(_shares.size()) / _across) - 2:
			for cell in _across - 2:
				var at := (row + 1) * _across + cell + 1
				if at < before.size() and before[at] == _shares[at]:
					continue
				var first := (row * (_across - 2) + cell) * MOTES_A_CELL
				for mote in MOTES_A_CELL:
					var speck := (first + mote) * SPECK_FLOATS
					specks[speck + SPECK_FLOATS - 1] = specks[speck] * MOTE_COLOUR.a * _shares[at] / 255.0
		_specks[layer] = specks
		_motes.get_child(layer).multimesh.buffer = specks


## Moves the motes on by `delta` seconds, unless they are held.
func drift(delta: float) -> void:
	if _held or not visible:
		return
	_drifted += delta
	_place()


## Holds the motes where they start, for a still picture, or lets them go.
func keep_still(still: bool) -> void:
	_held = still
	if still:
		_drifted = 0.0
		_place()


## Puts each layer of motes where its round has brought it.
func _place() -> void:
	for layer in _motes.get_child_count():
		var turn: float = _drifted * MOTE_TURNS[layer] * TAU
		_motes.get_child(layer).position = Vector3(sin(turn), MOTE_BOB * sin(turn * 2.0), cos(turn) - 1.0) * MOTE_DRIFT


## Each layer's motes, for a check: `at`, where one hangs, and `share`, how much of it is drawn.
func motes() -> Array:
	return _specks.map(func(specks: PackedFloat32Array) -> Array:
		return range(0, specks.size(), SPECK_FLOATS).map(func(at: int) -> Dictionary:
			return {"at": Vector3(specks[at + 3], specks[at + 7], specks[at + 11]), "share": specks[at + 15] / MOTE_COLOUR.a}))


## How much of the cell that holds the column `x`, `y` (the sim's axes) is veiled, 0 to 1, for a
## check.
func share_at(x: int, y: int) -> float:
	if _shares.is_empty():
		return 0.0
	return _shares[(floori(float(y) / _cell) + 1) * _across + floori(float(x) / _cell) + 1] / 255.0
