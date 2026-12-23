# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# A seat's own things out of touch, drawn with NO host running (M7's sense4-own): the opening
# keyframe's ground (`fixtures/view_keyframe.jsonl`), then `fixtures/view_out_of_touch.jsonl`, a
# page of a Push written by hand in the wire's shape, since no gateway golden holds one. Four
# drones stand at their last reports, one at each step of age; the Stake `b_02` and its Sentry are
# cut off by the gap in their cable; and a Stake, the commander, a drone and a Sentry in touch
# stand beside them. Each page goes through `view_apply`, the live rig's own decode.
#
# Without `--shot=` it is a check: every thing the page draws at a last report says so, nothing
# else does, and the scene quits 0.
# COMPARED: `cargo xtask screenshot` renders it and compares it with
# `tests/golden/vista/expected.out_of_touch.png` (`xtask`'s SHOTS). By hand (godot/README.md):
#
#     godot --path godot --resolution 1280x720 -- --scene=res://scenes/out_of_touch_shot.tscn --shot=<png>
#
# Exit codes: 0 when everything was drawn as sent (and shot, when asked) with no caught panic,
# 1 when anything failed.

extends Node

const GROUND := "res://fixtures/view_keyframe.jsonl"
const PAGE := "res://fixtures/view_out_of_touch.jsonl"
const FIXTURE_SEAT := "seat.0"
## The words over each thing the page draws at a last report.
const WORDS := {
	"u_3": "last report 0:20 ago",
	"u_4": "last report 1:20 ago",
	"u_5": "last report 3:40 ago",
	"u_6": "last report 6:40 ago",
	"s_2": "last report 3:40 ago",
	"b_02": "b_02: no word for 3:40",
}
## Where the camera looks, in the world's axes, and from how far.
const FOCUS := Vector3(33.0, 30.0, 194.0)
const DISTANCE := 48.0
const SETTLE_DRAWS := 4
const DRAIN_LIMIT := 2000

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
	var ids := []
	for path in [GROUND, PAGE]:
		for line in FileAccess.get_file_as_string(path).split("\n", false):
			var view: Dictionary = vista.bridge.view_apply(line)
			if view.is_empty():
				_fail("a page of %s did not decode; the reason is in the log" % path)
				return
			vista.take_view(view)
			ids = view.get("entities", []).map(func(entity: Dictionary) -> String: return entity["id"])
	vista.settle_markers()
	var drawn := {}
	for id in ids:
		var marker: Node3D = vista.marker_node(id)
		if marker != null and marker.has_node("News/Words"):
			drawn[id] = (marker.get_node("News/Words") as Label3D).text
	if drawn != WORDS:
		_fail("the last reports are drawn %s, not %s" % [drawn, WORDS])
		return
	vista.rig.map_extent = Vector3(vista.bridge.view_extent())
	vista.rig.open_on(FOCUS, 0.0)
	vista.rig.distance = DISTANCE
	var draws := 0
	while vista.pending != 0 or draws == 0:
		await get_tree().process_frame
		draws += 1
		if draws > DRAIN_LIMIT:
			_fail("the drain queue never emptied: %d chunks still waiting" % vista.pending)
			return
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
		print("[out-of-touch-shot] %dx%d written to %s" % [image.get_width(), image.get_height(), shot])
	print("[out-of-touch-shot] %d things at their last reports; OK" % drawn.size())
	get_tree().quit(0)


func _fail(message: String) -> void:
	printerr("[out-of-touch-shot] FAILED: %s" % message)
	get_tree().quit(1)
