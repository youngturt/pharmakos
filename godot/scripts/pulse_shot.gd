# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# A Sensor Spire's pulse, drawn with NO host running (M7's sense4-spire): the opening keyframe's
# ground (`fixtures/view_keyframe.jsonl`), then `fixtures/view_pulse.jsonl`, a page of a Push written
# by hand in the wire's shape, since no gateway golden holds one. The seat's own Sensor Spire pulses,
# its ring on its way out; one of its own going up, an enemy's and a Resonance Spire stand beside it.
# Each page goes through `view_apply`, the live rig's own decode.
#
# Without `--shot=` it is a check: one pulse is drawn, at the Spire, its ring as wide as the share of
# the sent reach it is held at, and the scene quits 0.
# COMPARED: `cargo xtask screenshot` renders it and compares it with
# `tests/golden/vista/expected.pulse.png` (`xtask`'s SHOTS). By hand (godot/README.md):
#
#     godot --path godot --resolution 1280x720 -- --scene=res://scenes/pulse_shot.tscn --shot=<png>
#
# Exit codes: 0 when everything was drawn as sent (and shot, when asked) with no caught panic,
# 1 when anything failed.

extends Node

const GROUND := "res://fixtures/view_keyframe.jsonl"
const PAGE := "res://fixtures/view_pulse.jsonl"
const FIXTURE_SEAT := "seat.0"
## The Sensor Spire that pulses, its reach as the page sends it, and how far out its ring is held.
const SPIRE := Vector3i(36, 190, 30)
const REACH := 48.0
const HELD := 0.3
## Where the camera looks, in the world's axes, and from how far.
const FOCUS := Vector3(36.0, 32.0, 190.0)
const DISTANCE := 42.0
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
	for path in [GROUND, PAGE]:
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
	# The pulse runs with the clock, so it is held on its way out.
	vista.set_process(false)
	vista.spire_pulsed(SPIRE)
	vista._draw_arrivals(vista.PULSE_LASTS * vista.PULSE_OUT * HELD)
	var drawn: Dictionary = vista.pulses()
	var ring: Node3D = drawn[SPIRE].get_node("PulseRing") if drawn.has(SPIRE) else null
	if drawn.size() != 1 or ring == null or not ring.visible or not is_equal_approx(ring.scale.x, REACH * HELD):
		_fail("the pulses are drawn at %s, the ring %s wide, not one at %s and %s" % [drawn.keys(), ring.scale.x if ring != null else 0.0, SPIRE, REACH * HELD])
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
		print("[pulse-shot] %dx%d written to %s" % [image.get_width(), image.get_height(), shot])
	print("[pulse-shot] one pulse, its ring %.1f voxels wide; OK" % ring.scale.x)
	get_tree().quit(0)


func _fail(message: String) -> void:
	printerr("[pulse-shot] FAILED: %s" % message)
	get_tree().quit(1)
