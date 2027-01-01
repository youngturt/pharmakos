# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Heard gunfire, drawn with NO host running (M8's ears5): the opening keyframe's ground
# (`fixtures/view_keyframe.jsonl`), then the gateway's own pages of what a seat heard
# (`fixtures/view_heard.jsonl`), of which the last is a Push's: two patches heard in the last ten
# seconds, one over the other, one heard less than a minute ago, one a minute ago or more, and one
# that a scout has not reported, which the test switch shows. The words are those of the patch
# they stand beside. Each page goes through `view_apply`, the live rig's own decode.
#
# Without `--shot=` it is a check: the looks and the words are the last page's, and the scene quits 0.
# COMPARED: `cargo xtask screenshot` renders it and compares it with
# `tests/golden/vista/expected.heard.png` (`xtask`'s SHOTS). By hand (godot/README.md):
#
#     godot --path godot --resolution 1280x720 -- --scene=res://scenes/heard_shot.tscn --shot=<png>
#
# Exit codes: 0 when everything was drawn as sent (and shot, when asked) with no caught panic,
# 1 when anything failed.

extends Node

const GROUND := "res://fixtures/view_keyframe.jsonl"
const PAGES := "res://fixtures/view_heard.jsonl"
const FIXTURE_SEAT := "seat.0"
## Where the camera looks, in the world's axes, and from how far.
const FOCUS := Vector3(258.0, 30.0, 252.0)
const DISTANCE := 300.0
## The place the words are of and stand beside (the sim's axes), and what they are.
const COLUMN := Vector3i(228, 180, 30)
const WORDS := "Gunfire, faint, unconfirmed.\nHeard in the last ten seconds."
## How many squares a map has.
const ALL := 256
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
	for path in [GROUND, PAGES]:
		for line in FileAccess.get_file_as_string(path).split("\n", false):
			var view: Dictionary = vista.bridge.view_apply(line)
			if view.is_empty():
				_fail("a page of %s did not decode; the reason is in the log" % path)
				return
			vista.take_view(view)
	vista.settle_markers()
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
	# The words follow the cursor each frame, so they are held where the picture wants them.
	vista.set_process(false)
	var heard: Node3D = vista.heard()
	var words: String = heard.words_at(vista.bridge, COLUMN.x, COLUMN.y)
	heard.say(words, vista.rig.camera.unproject_position(Vector3(COLUMN.x, COLUMN.z, COLUMN.y)))
	var shown := {}
	for look in heard.looks(false):
		shown[look] = true
	if words != WORDS or shown.keys().size() != 4 or heard.looks(true).count(0) == ALL:
		_fail("what was heard is said as %s and drawn in the looks %s" % [words, shown.keys()])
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
		print("[heard-shot] %dx%d written to %s" % [image.get_width(), image.get_height(), shot])
	print("[heard-shot] what was heard is drawn and said; OK")
	get_tree().quit(0)


func _fail(message: String) -> void:
	printerr("[heard-shot] FAILED: %s" % message)
	get_tree().quit(1)
