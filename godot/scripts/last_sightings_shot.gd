# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# What a seat remembers of the others, drawn with NO host running (M7's sense4-seen): the opening
# keyframe's ground (`fixtures/view_keyframe.jsonl`), then one `page` written by hand in the wire's
# shape, since no gateway golden holds one. Three scenes draw one each:
#
#   * `scenes/last_sightings_shot.tscn`, `fixtures/view_last_sightings.jsonl`: a page of a Push, four
#     raiders at the four steps of age, a commander, a mortar and a Stake;
#   * `scenes/unconfirmed_shot.tscn`, `fixtures/view_unconfirmed.jsonl`: a page of a Lull, unconfirmed
#     contacts, remembered and in sight, beside trusted ones, and two marked buildings;
#   * `scenes/veil_shot.tscn`, `fixtures/view_half_seen.jsonl` (M7's sense4-ground): a page of a Lull
#     half of whose map nobody has looked at, with contacts and a mark's line over both halves.
#
# Each page goes through `view_apply`, the live rig's own decode. Without `--shot=` it is a check:
# the words over each remembered contact are the scene's `words`, and the scene quits 0.
# COMPARED: `cargo xtask screenshot` renders each and compares it with
# `tests/golden/vista/expected.last_sightings.png`, `expected.unconfirmed.png` and `expected.veil.png`
# (`xtask`'s SHOTS).
# By hand (godot/README.md):
#
#     godot --path godot --resolution 1280x720 -- --scene=res://scenes/last_sightings_shot.tscn --shot=<png>
#
# Exit codes: 0 when everything was drawn as sent (and shot, when asked) with no caught panic,
# 1 when anything failed.

extends Node

const GROUND := "res://fixtures/view_keyframe.jsonl"
const FIXTURE_SEAT := "seat.0"
## Where the camera looks, in the world's axes.
const FOCUS := Vector3(33.0, 30.0, 194.0)
const SETTLE_DRAWS := 4
const DRAIN_LIMIT := 2000

## The page drawn over the ground, and the words over each contact it remembers, by handle.
@export var page := ""
@export var words := {}
## How far the camera stands off, in voxels.
@export var distance := 48.0

@onready var vista: Node3D = $Vista


func _ready() -> void:
	Engine.physics_jitter_fix = 0
	var shot := ""
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--shot="):
			shot = arg.trim_prefix("--shot=")
	if shot != "" and DisplayServer.get_name() == "headless":
		_fail("a screenshot needs a window; run this windowed, not with --headless")
		return
	vista.my_seat = FIXTURE_SEAT
	vista.configure()
	for path in [GROUND, page]:
		for line in FileAccess.get_file_as_string(path).split("\n", false):
			var view: Dictionary = vista.bridge.view_apply(line)
			if view.is_empty():
				_fail("a page of %s did not decode; the reason is in the log" % path)
				return
			vista.take_view(view)
	vista.settle_markers()
	var drawn := {}
	for id in vista.remembered_rows():
		drawn[id] = (vista.remembered_node(id).get_node("Words") as Label3D).text
	if drawn.is_empty() or drawn != words:
		_fail("the remembered contacts are drawn %s, not %s" % [drawn, words])
		return
	vista.rig.map_extent = Vector3(vista.bridge.view_extent())
	vista.rig.open_on(FOCUS, 0.0)
	vista.rig.distance = distance
	var draws := 0
	while vista.pending != 0 or draws == 0:
		await get_tree().process_frame
		draws += 1
		if draws > DRAIN_LIMIT:
			_fail("the drain queue never emptied: %d chunks still waiting" % vista.pending)
			return
	# The marks' dashes run with the clock, so they are held where they start.
	vista.set_process(false)
	vista._pulse = 0.0
	vista._draw_links()
	for i in SETTLE_DRAWS:
		await get_tree().process_frame
	var caught: Variant = vista.bridge.caught_panics()
	if not (caught is int) or caught != 0:
		_fail("%s panic(s) were caught at the bridge boundary" % str(caught))
		return
	if shot != "":
		await RenderingServer.frame_post_draw
		var image := get_viewport().get_texture().get_image()
		var error := image.save_png(shot)
		if error != OK:
			_fail("the PNG could not be written to %s (error %d)" % [shot, error])
			return
		print("[last-sightings-shot] %dx%d written to %s" % [image.get_width(), image.get_height(), shot])
	print("[last-sightings-shot] %d remembered contacts; OK" % drawn.size())
	get_tree().quit(0)


func _fail(message: String) -> void:
	printerr("[last-sightings-shot] FAILED: %s" % message)
	get_tree().quit(1)
