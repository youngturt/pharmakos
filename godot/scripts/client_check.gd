# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The headless client check: does the extension load, does the bridge marshal, and did it
# catch a panic doing it.
#
# This is T12's acceptance seen from inside the engine. Everything it asserts is already
# asserted by `cargo test`; what only this run can tell us is whether the cdylib LOADS —
# whether `PharmakosBridge` is a real class in this Godot rather than a placeholder. On a
# fresh checkout it is a placeholder unless `godot --headless --path godot --import` has
# run first, because a non-editor Godot run loads GDExtensions only from
# `res://.godot/extension_list.cfg`, which the editor writes when it scans the project and
# which is git-ignored. G1 lost four runs to that. `cargo xtask stage-client` runs the
# import before this scene, and `.github/workflows/ci.yml`'s client leg runs the pair.
#
# GDScript here is a VIEW and a REPORT and nothing else (AGENTS.md section 3 rule 4): it
# reads what the bridge returns and prints it. There is no rule, no arithmetic on $, kW or
# a duration, and no decision in this file — the one comparison it makes of the bridge's work is
# `caught_panics == 0`, which is the assertion itself.
#
# Since S3's `ed3a` it also draws the camera and the editor's panel at the owner's window, off
# screen in a SubViewport (`_check_the_view`), and measures them: walled floats and pixels, of
# the view and nothing else (decisions-log items 139 (2) and 155 (3)). `cargo xtask ci`'s
# `stage-client` step runs this scene, so these run locally as well as in CI.
#
# Exit codes: 0 when everything held, 1 when it did not, because a Godot run that prints a
# failure and exits 0 is the silent-catch problem wearing a different hat. `stage-client`
# also fails on any `SCRIPT ERROR` line Godot prints and goes on past, and on anything but one
# `[client-check] OK` line (`judge_client_check` in xtask/src/main.rs).

extends Node3D

## Item 54's rules rows, as canonical `gp.v1.RulesTable` JSON: the one pinned copy in
## godot/, shared with the vista (`scripts/mesher_rules.gd` says why it is a copy and
## which test pins it).
const MesherRules := preload("res://scripts/mesher_rules.gd")

## One chunk edge and one chunk's voxel count, as the mesher defines them.
##
## Not a rule and not a tuning value: the chunk edge is the 32 the whole design is written
## on (AGENTS.md section 1, "32 cubed copy-on-write chunks"), and these two names exist so
## the array sizes below say what they are. `crates/client-gdext`'s own tests assert the
## Rust side of the same pair.
const CHUNK_EDGE := 32
const CHUNK_VOLUME := 32768

## The floor the driven chunk is built at, and the square bitten out of its top layer.
##
## The bite is what makes the second upload a rebuild rather than a patch: it changes the
## geometry enough that the uploader's guards fire. Both branches have to happen for the
## engine side to be exercised rather than merely reached.
const FLOOR_DEPTH := 8
const BITE_FROM := 12
const BITE_TO := 20

## Full light, so the bake the mesher folds into the vertex colour is not zero everywhere.
const FULL_LIGHT := 15

## The vista and the editor, drawn off screen at the owner's window (S2's stage demo,
## decisions-log item 155 (3): about 1456 by 819). A SubViewport has the size it is given
## whatever the display server says, which a headless window may not (item 143 (2)).
const VistaScene := preload("res://scenes/vista.tscn")
const EditorPanel := preload("res://scripts/editor.gd")
const Lobby := preload("res://scripts/lobby.gd")
const LobbyScene := preload("res://scenes/lobby.tscn")
const InstanceLog := preload("res://scripts/instance_log.gd")
const ValueFieldScript := preload("res://scripts/value_field.gd")
const Wizard := preload("res://scripts/wizard.gd")
const Values := preload("res://scripts/values.gd")
const Rows := preload("res://scripts/rows.gd")
const RuleList := preload("res://scripts/rule_list.gd")
const Strings := preload("res://scripts/strings.gd")
const HostLink := preload("res://scripts/host_link.gd")
## The worst view page `crates/client-gdext/tests/transport.rs` builds, in bytes: the same page
## is built here and received through host_link.gd's own peer.
const WORST_PAGE_BYTES := 1230868
const OWNERS_WINDOW := Vector2i(1456, 819)
## A map as wide as the golden seed's, in voxels (x, up, north).
const MAP_EXTENT := Vector3(384.0, 64.0, 384.0)
## A structure in the map's far corner, where the whole-map framing draws it smallest, in the
## sim's axes (x east, y north, z up).
const FAR_STRUCTURE := Vector3i(40, 40, 10)
## How wide a structure's marker must be on screen, in pixels, to be told from its neighbour,
## and how many wheel notches may get from the whole map to that. Item 155 (3) 4: the demo's
## base kit could not be told apart at any zoom it reached.
const READABLE_PIXELS := 120.0
const NOTCHES_TO_READABLE := 16
## How far the point under the cursor may drift on screen while the wheel zooms on it, in
## pixels.
const CURSOR_DRIFT_PIXELS := 2.0
## The least one notch must change the camera's distance by, as a share: "the scroll wheel
## barely moves the view".
const ONE_NOTCH_SHARE := 0.2
## A low look across the map, where the plane under the focus runs out before the horizon.
const LOW_PITCH := -0.1
## The structure kinds as the gateway spells them (`crates/gateway/src/view.rs`), the base kit's
## anchor spacing in voxels, the one kind that stands apart from the kit (one to a beacon, S3's
## plan E4), and the least height a name may be read at, in pixels.
const KIT := ["generator", "autocannon", "mortar", "survey_post", "resonance_spire", "wall"]
## The kit's names as the gateway's view titles them (`ViewEntity.title`, the `view_built` golden),
## which the vista draws in place of the subtype (S3's `fixq-c`).
const KIT_TITLES := ["Generator", "Autocannon", "Mortar", "Survey post", "Resonance Spire", "Wall"]
const ANCHOR_SPACING := 4.0
const LONE_KIND := "resonance_spire"
const NAME_PIXELS_TALL := 10.0
## The S2 demo playbook's warnings, about as many rows as it opens, and the project's own window
## height, the smallest the panel is drawn at.
const OPEN_ROWS := 6
const SMALL_WINDOW_HEIGHT := 720.0
## Frames the panel's containers get to lay out before they are read.
const SETTLE_FRAMES := 5

func _ready() -> void:
	# G1 section 10.12: the physics jitter fix rewrites `delta` into a quantised estimate.
	# Nothing here is timed, but no measurement taken later may inherit a smoothed clock.
	# The authority is `project.godot`'s `[physics] common/physics_jitter_fix=0.0`, which
	# applies before any scene loads and which `godot_project.rs` asserts; this line is
	# belt and braces for a scene run with a project setting someone has edited.
	Engine.physics_jitter_fix = 0

	var failures: Array[String] = []

	# 1. The class exists. This is the check only a real Godot can make: if the import
	#    step did not run, `PharmakosBridge` is a placeholder and this is where it shows.
	if not ClassDB.class_exists("PharmakosBridge"):
		_fail("PharmakosBridge is not a registered class — the extension did not load. Run `godot --headless --path godot --import` first.")
		return
	var bridge := get_node_or_null("Bridge")
	if bridge == null:
		_fail("the scene has no Bridge node")
		return

	print("[client-check] upload path: %s" % bridge.upload_path())

	# 2. The rules table marshals, and the mesher's five parameters come out of it.
	var configured: Dictionary = bridge.configure(4, MesherRules.RULES_JSON)
	if not configured.get("configured", false):
		failures.append("configure() refused the rules table: %s" % configured.get("reason", ""))
	else:
		print("[client-check] rules: %s" % configured.get("rules", {}))
		print("[client-check] renderer attached: %s (%s)" % [
			configured.get("attached", false), configured.get("reason", "")])

	# 3. A gateway result decodes through the schema, and a field the schema does not
	#    declare is refused rather than stripped. The refusal prints a note, not an ERROR
	#    (F6, decisions-log item 126 (3)): it is the answer this probe asks for.
	var status: Variant = bridge.decode_result("get_status", '{"status":{"phase":"LULL","round":1}}')
	if typeof(status) != TYPE_DICTIONARY:
		failures.append("decode_result(get_status) did not return a dictionary")
	else:
		print("[client-check] get_status: %s" % status)
	var refused: Variant = bridge.decode_result("get_status", '{"status":{"phase":"LULL"},"nope":1}')
	if refused != null:
		failures.append("an unknown field was accepted; it must be refused with a pointer")

	# 4. The chunk transposition, on a length the mesher would refuse (a note, not an ERROR).
	var short := PackedByteArray()
	short.resize(16)
	if bridge.transpose_chunk(short).size() != 0:
		failures.append("a short chunk was padded instead of refused")

	# 5. The self-check itself: paths A and B over the same chunk set.
	var report: Dictionary = bridge.run_self_check()
	print("[client-check] self check: %s" % report)
	if not report.get("ok", false):
		failures.append("the self check failed: %s" % report.get("failures", ""))
	if not report.get("geometry_identical", false):
		failures.append("paths A and B produced different geometry")

	# 6. The engine side of the upload, which is the one thing in this file that
	#    `cargo test` cannot reach. Everything above runs identically with no engine in
	#    the loop — the self-check compares two PLAIN-DATA resident surfaces, not engine
	#    state. These calls are the only ones in the whole harness that reach a real
	#    `RenderingServer`: `mesh_create`, `mesh_add_surface_from_arrays`,
	#    `mesh_surface_set_material` with a RID taken from a material the renderer owns,
	#    `instance_create2`, the `mesh_get_surface` read-back that decides whether the
	#    in-place path is legal at all, and — where the read-back allows it — the region
	#    writes themselves.
	if configured.get("attached", false):
		_drive_the_engine_upload(bridge, failures)
	else:
		print("[client-check] no 3D world on this node, so the engine-side upload was not driven")

	# 6b. The vista and the panel, drawn at the owner's window (item 155 (3)).
	await _check_the_view(failures)

	# 7. The count the whole instrument exists for. gdext's catch at the `#[func]`
	#    boundary is silent, so a healthy-looking run with a non-zero count here is
	#    exactly the case this assertion is for. It is read AFTER the engine-side
	#    upload, so a panic inside a `RenderingServer` call is part of the verdict.
	# A count past what an int holds comes as the bridge's refusal, a Dictionary: a failure too.
	var caught: Variant = bridge.caught_panics()
	print("[client-check] %s" % bridge.panic_report())
	if not (caught is int) or caught != 0:
		failures.append("%s panic(s) were caught at the bridge boundary" % str(caught))

	if failures.is_empty():
		print("[client-check] OK")
		get_tree().quit(0)
	else:
		for failure in failures:
			printerr("[client-check] FAILED: %s" % failure)
		get_tree().quit(1)

## Drives three real uploads through the bridge, so the engine side runs.
##
## Three calls over the same chunk index, in the order that reaches every branch the
## uploader has:
##
##   1. nothing is resident, so the plan is CREATE — and it is the create arm that reads
##      the surface layout back out of the engine, which is the probe item 53's in-place
##      write is only ever allowed on;
##   2. a bite is taken out of the floor's top layer, which moves quads between face
##      directions; measured, that changes the VERTEX COUNT, which is the uploader's first
##      rebuild guard, so the plan is REBUILD — `mesh_clear` and a fresh
##      `mesh_add_surface_from_arrays` over the same RID. (A change that kept the count but
##      moved the index array would fire the second guard instead; the counters say which
##      fired, and the run reports `rebuilds_vertex_count: 1`.)
##   3. the same bitten geometry again, so nothing moved and the plan is PATCH — if the
##      read-back said the layout is the one a region write assumes.
##
## A floor of a different DEPTH would not do for step 2: it has the same vertex count and
## the same index array as the first, so it patches, and the rebuild arm would never run.
## That is not a guess — the first version of this check used two depths and reported one
## create and two patches.
##
## MEASURED, not assumed: headless Godot 4.7.2 is **not** a no-op here. The first run of
## this check on CI's Linux leg reported `surface_probe: strides 12/4, colour truncate` and
## two patches, which means `mesh_get_surface` returned a real surface layout and the
## in-place region writes executed against the rendering server. The comment this replaces
## predicted the opposite — that the dummy renderer would return nothing and the probe would
## refuse the in-place path — and the measurement says otherwise, so the measurement is what
## is written down.
##
## The assertion is still on `rebuilds + patches >= 2` rather than on a patch count. A
## platform whose headless server returned no surface layout would refuse the in-place path
## and rebuild instead, and that is a correct outcome, not a failure: what this run exists to
## show is that the calls execute against a real engine without panicking. The byte-for-byte
## equality of what the two paths leave resident is `run_self_check`'s to prove.
func _drive_the_engine_upload(bridge: Node, failures: Array[String]) -> void:
	var light := PackedByteArray()
	light.resize(CHUNK_VOLUME)
	light.fill(FULL_LIGHT)

	var whole: PackedByteArray = bridge.transpose_chunk(_sim_chunk(false))
	var bitten: PackedByteArray = bridge.transpose_chunk(_sim_chunk(true))
	if whole.size() != CHUNK_VOLUME or bitten.size() != CHUNK_VOLUME:
		failures.append("transpose_chunk refused a full-length chunk")
		return

	var created: Dictionary = bridge.upload_chunk(0, Vector3.ZERO, whole, light)
	var changed: Dictionary = bridge.upload_chunk(0, Vector3.ZERO, bitten, light)
	var repeated: Dictionary = bridge.upload_chunk(0, Vector3.ZERO, bitten, light)
	for report in [created, changed, repeated]:
		if report.is_empty():
			failures.append("upload_chunk returned nothing; its reason is in the log above")
			return
	if int(created.get("vertices", 0)) <= 0:
		failures.append("the first engine-side upload produced no geometry")

	var counters: Dictionary = bridge.upload_counters()
	print("[client-check] engine upload counters: %s" % counters)
	print("[client-check] upload budget: %s" % bridge.upload_budget())
	if int(counters.get("creates", 0)) < 1:
		failures.append("the engine-side upload never created a surface")
	if int(counters.get("rebuilds", 0)) < 1:
		failures.append("the bitten chunk did not rebuild: %s" % counters)
	var settled: int = int(counters.get("rebuilds", 0)) + int(counters.get("patches", 0))
	if settled < 2:
		failures.append("the two later uploads neither rebuilt nor patched: %s" % counters)

## One chunk in SIM voxel order: a flat floor, optionally with a bite out of its top layer.
##
## Sim order is east + 32*north + 1024*up (decisions-log item 92), so a floor FLOOR_DEPTH
## layers deep is exactly the first FLOOR_DEPTH slabs of 1024 bytes. The bridge transposes
## it into the mesher's order; this script does not, because deciding the order is the
## bridge's job and duplicating it here is how the two would drift.
##
## `bite` clears a square of the top layer. That is what moves quads between face
## directions and so changes the index array — the difference between a rebuild and a
## patch, and the only reason there are two shapes here at all.
func _sim_chunk(bite: bool) -> PackedByteArray:
	var chunk := PackedByteArray()
	chunk.resize(CHUNK_VOLUME)
	chunk.fill(0)
	var layer := CHUNK_EDGE * CHUNK_EDGE
	for index in range(FLOOR_DEPTH * layer):
		chunk[index] = 1
	if bite:
		var top := (FLOOR_DEPTH - 1) * layer
		for north in range(BITE_FROM, BITE_TO):
			for east in range(BITE_FROM, BITE_TO):
				chunk[top + north * CHUNK_EDGE + east] = 0
	return chunk

func _fail(message: String) -> void:
	printerr("[client-check] FAILED: %s" % message)
	get_tree().quit(1)


## The camera and the panel at the owner's window, in a SubViewport (see OWNERS_WINDOW).
func _check_the_view(failures: Array[String]) -> void:
	var stage := SubViewport.new()
	stage.size = OWNERS_WINDOW
	stage.own_world_3d = true
	stage.render_target_update_mode = SubViewport.UPDATE_DISABLED
	# The editor's popups are windows embedded in the stage, as the game window embeds them, so
	# input pushed into the stage reaches them as the window's input reaches them.
	stage.gui_embed_subwindows = true
	add_child(stage)
	var vista: Node3D = VistaScene.instantiate()
	stage.add_child(vista)
	# Nothing here drains a view or eases a marker: this check moves them by hand.
	vista.set_process(false)
	vista.my_seat = "seat.0"
	_check_the_wheel(vista, failures)
	await _check_the_name(vista, failures)
	_check_the_looks(vista, failures)
	var editor: CanvasLayer = CanvasLayer.new()
	editor.set_script(EditorPanel)
	stage.add_child(editor)
	editor.setup(vista)
	await _check_the_panel(editor, failures)
	await _check_the_size_meter(editor, failures)
	_check_the_box(editor, failures)
	_check_escape(editor, failures)
	await _check_an_action_pick_closes_the_menus(stage, editor, failures)
	await _check_the_entry_list(stage, editor, failures)
	_check_the_popups_are_opaque(editor, failures)
	await _check_the_build_marks(editor, failures)
	await _check_the_dormant_box(stage, editor, failures)
	_check_the_load_folder(editor, failures)
	_check_the_unreadable_counts(editor, failures)
	await _check_the_tall_entry_list(stage, editor, failures)
	await _check_the_rig_backed_panel(stage, editor, failures)
	await _check_the_value_field(stage, editor, failures)
	_check_the_refused_ghost_line(editor, failures)
	_check_the_ghost_states(editor, failures)
	_check_the_conflicts_left_out(failures)
	_check_a_cards_controls(failures)
	_check_the_refused_library_files(failures)
	stage.queue_free()
	_check_the_recap_words(failures)
	await _check_the_lobby_after_a_failure(failures)
	await _check_the_opponents(failures)
	await _check_the_stewards_draft(failures)
	_check_the_stewards_rule_list(failures)
	await _check_the_remembered_line(failures)
	_check_the_logs(failures)
	await _check_the_playtest_lobby(failures)
	await _check_the_director(failures)
	await _check_the_test_switch(failures)
	await _check_the_narrator(failures)
	await _check_the_sound(failures)
	await _check_news_arriving(failures)
	await _check_the_veil(failures)
	await _check_what_was_heard(failures)
	await _check_a_live_push_is_heard(failures)
	await _check_the_words_follow_the_cursor(failures)
	await _check_the_pulse(failures)
	_check_the_route_lines(failures)
	await _check_playtest_off_costs_nothing(failures)
	await _check_a_lost_release_counts_the_next_turn(failures)
	await _check_a_bad_link_keeps_the_rig(failures)
	await _check_export_after_a_stopped_match(failures)


## **The wheel reaches a readable structure** (item 155 (3) 4). From the whole map's framing,
## with the cursor on a structure in the far corner: one notch moves the view, the point under
## the cursor stays under it, and within NOTCHES_TO_READABLE notches the structure is
## READABLE_PIXELS wide. Measured through the real camera at the owner's window, not computed
## from the rig's constants.
func _check_the_wheel(vista: Node3D, failures: Array[String]) -> void:
	var rig: Node3D = vista.rig
	var camera: Camera3D = rig.camera
	rig.set_process(false)
	rig.frame_extent(MAP_EXTENT)
	var world := Vector3(FAR_STRUCTURE.x + 0.5, FAR_STRUCTURE.z, FAR_STRUCTURE.y + 0.5)
	# Level ground at the structure's feet, in place of a view this check has not fed. With no
	# ground answered the rig falls back on the plane through the focus: `_check_no_ground`.
	var ground := Plane(Vector3.UP, world)
	rig.ground_under = func(origin: Vector3, normal: Vector3) -> Dictionary:
		var met: Variant = ground.intersects_ray(origin, normal)
		return {"hit": met != null, "at": met}
	var whole := _structure_pixels(camera, world)
	var cursor := camera.unproject_position(world)
	if not Rect2(Vector2.ZERO, Vector2(OWNERS_WINDOW)).has_point(cursor):
		failures.append("the whole map's framing does not show the far structure: %s" % cursor)
		return
	print("[client-check] the whole map at %s: distance %.0f, the structure %.1f px wide at %s" % [OWNERS_WINDOW, rig.distance, whole, cursor])
	if whole >= READABLE_PIXELS:
		failures.append("the whole map already draws the structure %.1f px wide: the check below says nothing" % whole)
	var before: float = rig.distance
	_wheel_notch(rig, cursor, MOUSE_BUTTON_WHEEL_UP)
	if before - rig.distance < before * ONE_NOTCH_SHARE:
		failures.append("one wheel notch moved the camera from %.1f to %.1f, under %.0f%%" % [before, rig.distance, ONE_NOTCH_SHARE * 100.0])
	var notches := 1
	while _structure_pixels(camera, world) < READABLE_PIXELS and notches < NOTCHES_TO_READABLE:
		_wheel_notch(rig, cursor, MOUSE_BUTTON_WHEEL_UP)
		notches += 1
	var close := _structure_pixels(camera, world)
	var drift := camera.unproject_position(world).distance_to(cursor)
	print("[client-check] %d notch(es) on it: distance %.1f, the structure %.1f px wide, %.1f px from the cursor" % [notches, rig.distance, close, drift])
	if close < READABLE_PIXELS:
		failures.append("%d wheel notches left the structure %.1f px wide, under %.0f" % [notches, close, READABLE_PIXELS])
	if drift > CURSOR_DRIFT_PIXELS:
		failures.append("the wheel zoomed the structure %.1f px away from the cursor" % drift)
	# Its name is drawn at that distance, as the gateway titled it, and not from the whole map.
	vista.take_view({"entities": [{"id": "s_1", "kind": "structure", "subtype": "autocannon", "owner": "seat.0", "at": FAR_STRUCTURE, "title": "Autocannon", "look": {"shape": "tower", "x": 1, "y": 1, "z": 1}}]})
	var name_label: Label3D = vista.marker_node("s_1").get_node_or_null("Name")
	if name_label == null or name_label.text != "Autocannon":
		failures.append("the structure's marker carries no name: %s" % name_label)
	elif name_label.visibility_range_end < rig.distance or name_label.visibility_range_end >= before:
		failures.append("the name is drawn out to %.0f voxels, with the camera at %.1f and the whole map at %.0f" % [name_label.visibility_range_end, rig.distance, before])
	# A notch out moves the camera the other way; a fractional notch by its fraction.
	var near_here: float = rig.distance
	_wheel_notch(rig, cursor, MOUSE_BUTTON_WHEEL_DOWN)
	if rig.distance <= near_here:
		failures.append("a notch out did not move the camera out: %.1f from %.1f" % [rig.distance, near_here])
	_check_no_ground(rig, failures)
	var precise := InputEventMouseButton.new()
	precise.factor = 0.25
	if not is_equal_approx(rig.notches_of(precise), 0.25):
		failures.append("a quarter of a notch is read as %s" % rig.notches_of(precise))
	precise.factor = 0.0
	if not is_equal_approx(rig.notches_of(precise), 1.0):
		failures.append("a wheel that reports no factor is read as %s notches" % rig.notches_of(precise))


## Over the sky, or before the view is whole, there is no ground to zoom on: the wheel still
## zooms, on the level plane through the focus where the ray meets it over the map. Just below
## the horizon the ray meets that plane far off the map, and there the wheel zooms on the focus,
## which a notch must not throw off the map. Walks the screen's middle column up to find both.
func _check_no_ground(rig: Node3D, failures: Array[String]) -> void:
	rig.ground_under = func(_origin: Vector3, _normal: Vector3) -> Dictionary: return {"hit": false}
	rig.frame_extent(MAP_EXTENT)
	rig.pitch = LOW_PITCH
	rig._place()
	var over_map := Vector2(-1, -1)
	var off_map := Vector2(-1, -1)
	var plane := Plane(Vector3.UP, rig.focus)
	var column := OWNERS_WINDOW.x / 2
	for row in range(OWNERS_WINDOW.y - 1, -1, -1):
		var at := Vector2(column, row)
		var met: Variant = plane.intersects_ray(rig.camera.project_ray_origin(at), rig.camera.project_ray_normal(at))
		if met == null:
			continue
		if rig._over_the_map(met):
			over_map = at
		elif over_map.y >= 0.0:
			off_map = at
			break
	if over_map.y < 0.0 or off_map.y < 0.0:
		failures.append("the low camera found no row over the map (%s) or past it (%s)" % [over_map, off_map])
		return
	var pivot: Vector3 = rig._pivot_at(over_map)
	if not is_equal_approx(pivot.y, rig.focus.y) or not rig._over_the_map(pivot):
		failures.append("over the map with no ground the wheel zooms on %s" % pivot)
	if rig._pivot_at(off_map) != rig.focus:
		failures.append("past the map the wheel zooms on %s, not the focus %s" % [rig._pivot_at(off_map), rig.focus])
	var before: float = rig.distance
	var kept: Vector3 = rig.focus
	_wheel_notch(rig, off_map, MOUSE_BUTTON_WHEEL_UP)
	if rig.distance >= before:
		failures.append("with no ground the wheel did not zoom: %.1f from %.1f" % [rig.distance, before])
	if rig.focus != kept:
		failures.append("a notch just below the horizon threw the focus from %s to %s" % [kept, rig.focus])
	print("[client-check] the low camera: row %d is over the map, row %d is past it, and a notch there leaves the focus at %s" % [over_map.y, off_map.y, rig.focus])
	rig.frame_extent(MAP_EXTENT)
	rig.ground_under = Callable()
	var unframed := Vector3.ZERO
	rig.map_extent = unframed
	if rig._pivot_at(Vector2(OWNERS_WINDOW) * 0.5) != rig.focus:
		failures.append("with no map known the wheel zooms on %s, not the focus" % rig._pivot_at(Vector2(OWNERS_WINDOW) * 0.5))
	rig.map_extent = MAP_EXTENT


## **A structure's name fits its neighbour's and can be read** (item 155 (3) 4), for the kit's
## names as the gateway spells them: measured off the label itself, with the base kit's anchors
## ANCHOR_SPACING voxels apart, and, for the height, through the camera at the name's farthest
## drawn distance. PNG goldens are not this check's: how it looks is P6a's hand check.
func _check_the_name(vista: Node3D, failures: Array[String]) -> void:
	var entities := []
	for index in KIT.size():
		entities.append({"id": "s_%d" % index, "kind": "structure", "subtype": KIT[index], "owner": "seat.0", "at": Vector3i(100 + index * 4, 100, 10), "title": KIT_TITLES[index], "look": {"shape": "block", "x": 1, "y": 1, "z": 1}})
	vista.take_view({"entities": entities})
	vista.settle_markers()
	await get_tree().process_frame
	await get_tree().process_frame
	var rig: Node3D = vista.rig
	rig.frame_extent(MAP_EXTENT)
	for index in KIT.size():
		var label: Label3D = vista.marker_node("s_%d" % index).get_node("Name")
		# A billboard's box is as tall as it is wide, whichever way it turns, so its width is the
		# label's and its height is not: that is the font's line, read through the camera.
		var box: AABB = label.get_aabb()
		var line: float = ThemeDB.fallback_font.get_height(label.font_size) * label.pixel_size
		rig.focus = label.global_position
		rig.distance = label.visibility_range_end
		rig._place()
		var bottom: Vector2 = rig.camera.unproject_position(label.global_position)
		var top: Vector2 = rig.camera.unproject_position(label.global_position + rig.camera.global_basis.y * line)
		var pixels: float = bottom.distance_to(top)
		print("[client-check] the name `%s`: %.2f voxels wide, %.1f px tall at %.0f voxels off" % [KIT_TITLES[index], box.size.x, pixels, label.visibility_range_end])
		if box.size.x <= 0.0:
			failures.append("the name `%s` has no size: %s" % [KIT[index], box])
		elif KIT[index] != LONE_KIND and box.size.x > ANCHOR_SPACING:
			failures.append("the name `%s` is %.2f voxels wide, over its neighbour's at %.0f" % [KIT[index], box.size.x, ANCHOR_SPACING])
		if pixels < NAME_PIXELS_TALL:
			failures.append("the name `%s` is %.1f px tall at its farthest, under %.0f" % [KIT[index], pixels, NAME_PIXELS_TALL])
	vista.take_view({"entities": []})


## **Each structure is drawn by its look and named by its title** (S3's `fixq-c`, items 1 to 3;
## P6b finding 8: every structure was one cube named by its subtype). The gateway's `view_built`
## golden, through its byte copy and the bridge's own decoding: the autocannon is a tower and the
## mortar a dish, so they draw different meshes; the mortar going up is named in the gateway's
## going-up words and drawn see-through; the wall is a slab of its box, named "Wall". Then another
## seat's structure at half its hit points: its plain title, a partial bar, nothing see-through,
## because going up is the gateway's word and never read from hit points.
func _check_the_looks(vista: Node3D, failures: Array[String]) -> void:
	vista.configure()
	var built: Array = []
	for path in ["res://fixtures/view_keyframe.jsonl", "res://fixtures/view_built.jsonl"]:
		for line in FileAccess.get_file_as_string(path).split("\n", false):
			var view: Dictionary = vista.bridge.view_apply(line)
			if view.is_empty():
				failures.append("a page of %s did not decode" % path)
				return
			vista.take_view(view)
			if view.has("entities"):
				built = view["entities"]
	var body := func(id: String) -> MeshInstance3D:
		var node: Node3D = vista.marker_node(id)
		return node.get_node_or_null("Body") if node != null else null
	var name_of := func(id: String) -> String:
		var node: Node3D = vista.marker_node(id)
		var label: Label3D = node.get_node_or_null("Name") if node != null else null
		return label.text if label != null else ""
	var cannon: MeshInstance3D = body.call("s_3")
	var mortar: MeshInstance3D = body.call("s_4")
	var wall: MeshInstance3D = body.call("l_1")
	if cannon == null or mortar == null or wall == null:
		failures.append("the built view drew no autocannon, mortar or wall marker")
		return
	var tower := cannon.mesh as CylinderMesh
	var dish := mortar.mesh as CylinderMesh
	if tower == null or dish == null or tower.top_radius != tower.bottom_radius or dish.top_radius == dish.bottom_radius:
		failures.append("the autocannon (a tower) and the mortar (a dish) are not drawn as an upright and a bowl: %s, %s" % [cannon.mesh, mortar.mesh])
		failures.append("the autocannon (a tower) and the mortar (a dish) draw the same mesh: %s, %s" % [cannon.mesh, mortar.mesh])
	if not (wall.mesh is BoxMesh) or (wall.mesh as BoxMesh).size != Vector3(4, 2, 1):
		failures.append("the wall is not drawn as its 4 by 1 by 2 slab: %s" % [wall.mesh])
	for named in [["s_3", "Autocannon"], ["s_4", "Mortar, going up"], ["l_1", "Wall"], ["s_2", "Survey post"]]:
		if name_of.call(named[0]) != named[1]:
			failures.append("%s is named `%s`, not the gateway's `%s`" % [named[0], name_of.call(named[0]), named[1]])
	var paint: StandardMaterial3D = mortar.mesh.material
	if paint.transparency == BaseMaterial3D.TRANSPARENCY_DISABLED:
		failures.append("the mortar the gateway says is going up is drawn as standing")
	# Another seat's survey post, hit to half: plain, standing, a partial bar.
	var hit: Array = []
	# A fresh id, so the marker is drawn anew from this entity (fix pass 1, item 7: a redraw of the
	# same marker would not run `_marker_for`, and going up read from hit points would pass).
	for entity in built:
		var one: Dictionary = entity.duplicate()
		if String(one["id"]) == "s_2":
			one["id"] = "s_2_hit"
			one["hp"] = 100
		hit.append(one)
	vista.take_view({"entities": hit})
	var post: MeshInstance3D = body.call("s_2_hit")
	var fill: MeshInstance3D = vista.marker_node("s_2_hit").get_node_or_null("Bar/Fill")
	if name_of.call("s_2_hit") != "Survey post" or (post.mesh.material as StandardMaterial3D).transparency != BaseMaterial3D.TRANSPARENCY_DISABLED:
		failures.append("another seat's structure at half its hit points is named `%s` or drawn see-through" % name_of.call("s_2_hit"))
	if fill == null or (fill.mesh as QuadMesh).size.x >= vista.BAR_SIZE.x:
		failures.append("another seat's structure at half its hit points has no partial bar")
	print("[client-check] the built view: tower, dish and slab drawn by look; titles as sent; going up see-through")
	vista.take_view({"entities": []})


## One wheel notch at `at`, as the rig's `_unhandled_input` gets it.
func _wheel_notch(rig: Node3D, at: Vector2, button: MouseButton) -> void:
	var event := InputEventMouseButton.new()
	event.button_index = button
	event.pressed = true
	event.factor = 1.0
	event.position = at
	event.global_position = at
	rig._unhandled_input(event)


## How wide the vista's structure marker (three voxels across) is on screen, standing at `world`.
func _structure_pixels(camera: Camera3D, world: Vector3) -> float:
	var left := camera.unproject_position(world + Vector3(-1.5, 1.5, 0.0))
	var right := camera.unproject_position(world + Vector3(1.5, 1.5, 0.0))
	return left.distance_to(right)


## **The panel stays on screen** (item 139 (2) D, item 155 (3) 1): with the wizard open, a long
## refusal on the status line and rows with Fix buttons, the panel is its own width against the
## window's right edge, every control in it stays inside it, and a long sentence wraps.
func _check_the_panel(editor: CanvasLayer, failures: Array[String]) -> void:
	var long_words := "A sentence as long as the gateway may write one, with many ordinary words in it, so that it has to wrap inside the panel and may never run off the window's edge."
	var wizard := {
		"template_id": "a_template",
		"answered": true,
		"current": true,
		"why": long_words,
		"refusal": long_words,
		"pages": [{"pointer": "/seed", "label": long_words, "value": "{\"feature_id\":\"vent_150_13\"}", "suggested": true}],
	}
	var rows := [{"severity": "warning", "sentence": long_words, "code": "W0709", "pointer": "/declarative/route/0/place_beacon/at/voxel", "fixes": [{"title": long_words, "index": 0}]}]
	var state := {
		"changes": 1,
		"has_text": true,
		"status_key": "gateway_refused",
		"status_detail": long_words,
		"verdict": "quick",
		"rows": rows,
		"rows_current": true,
		"wizard": wizard,
		"templates": [{"id": "a_template", "title": long_words, "summary": long_words}],
		"library_refused": [],
		"prose": PackedStringArray([long_words]),
		"prose_current": true,
		"dormant": {"shown": true, "checked": false, "enabled": true},
		"this_round": long_words,
		"route": {"current": true, "reachable": true},
	}
	editor._draw_state(state)
	for _frame in SETTLE_FRAMES:
		await get_tree().process_frame
	var panel: Rect2 = editor.panel_rect()
	print("[client-check] the panel at %s: %s" % [OWNERS_WINDOW, panel])
	if not is_equal_approx(panel.end.x, float(OWNERS_WINDOW.x)) or not is_equal_approx(panel.size.x, EditorPanel.PANEL_WIDTH):
		failures.append("the panel is not its own width against the window's right edge: %s" % panel)
	for control in editor._panel.find_children("*", "Control", true, false):
		if not control.is_visible_in_tree():
			continue
		var rect: Rect2 = control.get_global_rect()
		if rect.position.x < panel.position.x - 0.5 or rect.end.x > panel.end.x + 0.5:
			failures.append("%s (%s) runs out of the panel: %s" % [control.get_class(), control.name, rect])
	if editor._status.get_line_count() < 2:
		failures.append("the status line's long sentence did not wrap")
	var fixes: Array = editor._rows.find_children("*", "Button", true, false)
	if fixes.is_empty() or fixes[0].size.y <= editor.panel_button("save").size.y:
		failures.append("a long Fix title did not wrap inside its button: %s" % [fixes])


## **The size meter** (S3's plan, E9): hidden with no budget; the verifier's numbers as they came;
## over budget the verifier's sentence; the bar's fill is the ProgressBar's own ratio, full past
## the budget.
func _check_the_size_meter(editor: CanvasLayer, failures: Array[String]) -> void:
	editor._draw_size({}, true, "")
	if editor._size_box.visible:
		failures.append("the size meter is drawn with no budget named")
	editor._draw_size({"units": 32, "budget": 128, "refusal": ""}, true, "")
	if not editor._size_box.visible or editor.size_text() != Strings.text("size_meter", {"units": 32, "budget": 128}):
		failures.append("the size meter says `%s`" % editor.size_text())
	if not is_equal_approx(editor._size_bar.ratio, 0.25):
		failures.append("the size bar's fill is %s at 32 of 128" % editor._size_bar.ratio)
	var said := "This playbook is larger than the seal allows."
	editor._draw_size({"units": 140, "budget": 128, "refusal": said}, true, "")
	if editor.size_text() != said:
		failures.append("over budget the size meter says `%s`, not the verifier's sentence" % editor.size_text())
	if not is_equal_approx(editor._size_bar.ratio, 1.0):
		failures.append("over budget the size bar is not full: %s" % editor._size_bar.ratio)
	# A report on an older text: the meter says what the verdict's line says for that wait, and
	# neither its count nor its refusal.
	var waiting := Strings.text("verdict_checking")
	editor._draw_size({"units": 140, "budget": 128, "refusal": said}, false, waiting)
	if editor.size_text() != waiting or editor._size_bar.modulate.a >= 1.0:
		failures.append("the size meter says `%s` of an older text" % editor.size_text())
	# Through the panel's own redraw: rows that describe an older text, rows the gateway
	# refused, and a Load refused, which leaves the text on screen the one that was counted.
	var size := {"units": 32, "budget": 128, "refusal": ""}
	var counted := Strings.text("size_meter", {"units": 32, "budget": 128})
	var refused := Strings.text("unchecked_refused", {"detail": "INTERNAL: no"})
	for case in [
		[{"has_text": true, "rows_current": false, "verdict": "quick", "size": size}, waiting],
		[{"has_text": true, "rows_current": false, "verdict": "quick", "size": size, "unchecked": {"rows": {"key": "refused", "detail": "INTERNAL: no"}}}, refused],
		[{"has_text": true, "rows_current": false, "verdict": "refused", "size": size}, counted],
		[{"has_text": true, "rows_current": true, "verdict": "quick", "size": size}, counted],
	]:
		editor._draw_state(case[0])
		if editor.size_text() != case[1]:
			failures.append("the panel's redraw of %s says `%s`, not `%s`" % [case[0], editor.size_text(), case[1]])
	# In sight with the rows open, at the top of a window smaller than the owner's.
	var rows := []
	for index in OPEN_ROWS:
		rows.append({"severity": "warning", "sentence": "A warning with enough words in it to take up the two lines most of them do on this panel.", "code": "W0709", "pointer": "/declarative/route/%d" % index, "fixes": []})
	editor._draw_state({"has_text": true, "rows_current": true, "verdict": "quick", "size": size, "rows": rows})
	for _frame in SETTLE_FRAMES:
		await get_tree().process_frame
	print("[client-check] the size meter ends %.0f px down" % editor.size_rect().end.y)
	if editor.size_rect().end.y > SMALL_WINDOW_HEIGHT:
		failures.append("with %d rows open the size meter ends at %.0f px, under a %.0f px window" % [OPEN_ROWS, editor.size_rect().end.y, SMALL_WINDOW_HEIGHT])
	var with_meter: float = editor._rows.get_global_rect().position.y
	editor._draw_state({"has_text": true, "rows_current": true, "verdict": "quick", "rows": rows})
	for _frame in SETTLE_FRAMES:
		await get_tree().process_frame
	if not is_equal_approx(editor._rows.get_global_rect().position.y, with_meter):
		failures.append("the size meter pushes the rows from %.0f px to %.0f" % [editor._rows.get_global_rect().position.y, with_meter])
	print("[client-check] with %d rows open the rows start %.0f px down, with the meter or without it" % [OPEN_ROWS, with_meter])


## **The unticked box is drawn** (finding M): an outline a player can see, clear inside.
func _check_the_box(editor: CanvasLayer, failures: Array[String]) -> void:
	if not editor._dormant.has_theme_icon_override("unchecked"):
		failures.append("the dormant checkbox draws Godot's default box, which hardly shows")
	var box: Image = EditorPanel.unticked_box(EditorPanel.BOX_COLOUR)
	if box.get_pixel(0, 0).a < 0.9 or box.get_pixel(box.get_width() / 2, box.get_height() / 2).a > 0.0:
		failures.append("the unticked box is not an outline, clear inside")


## **Escape closes the map menus** (finding I), through the one function both input paths call.
## `watch_check.gd` sends the key through the engine's input on a live menu.
func _check_escape(editor: CanvasLayer, failures: Array[String]) -> void:
	var escape := InputEventKey.new()
	escape.keycode = KEY_ESCAPE
	escape.pressed = true
	if editor.close_menu_on_escape(escape):
		failures.append("Escape with no menu open was taken")
	# The key reaching the window itself. A menu that gets the key closes itself, as a headless
	# run measures (watch_check.gd's step passes with or without this path), so this is the path
	# only this check holds.
	editor._menu.clear()
	editor._menu.add_item("x", EditorPanel.ITEM_GO)
	editor._menu.popup()
	if not editor.menu_open():
		failures.append("the map menu did not open for the Escape check")
		return
	var other := InputEventKey.new()
	other.keycode = KEY_A
	other.pressed = true
	if editor.close_menu_on_escape(other) or not editor.menu_open():
		failures.append("a key that is not Escape closed the map menu")
	editor._input(escape)
	if editor.menu_open():
		failures.append("Escape reaching the window did not close the map menu")


## **One value field for every typed value** (S3's `fixp`, P6b findings 1 and 2), driven as a
## person drives it, through the engine's input path: a click into a field holding "40", the keys
## "3" and "0", and a click on Send (or Enter) give one `sent` carrying "30". At P6b the SpinBox
## sent 40, or "4030". The second open after a use selects the old value on the first click too.
## The same through the editor's own popup, and through a wizard page.
func _check_the_value_field(stage: SubViewport, editor: CanvasLayer, failures: Array[String]) -> void:
	var holder := Control.new()
	holder.position = Vector2(40, 40)
	stage.add_child(holder)
	var field: HBoxContainer = ValueFieldScript.new("Send")
	holder.add_child(field)
	var heard: Array[String] = []
	field.sent.connect(func(text: String) -> void: heard.append(text))
	field.open("40", "%")
	await _settle()
	await _type_into(stage, field.field, "30")
	_click(stage, field.send.get_global_rect().get_center())
	if heard != ["30"]:
		failures.append("the value field's click, keys and Send sent %s, not [\"30\"]" % [heard])
	field.open("40", "%")
	await _settle()
	await _type_into(stage, field.field, "30")
	_key(stage, KEY_ENTER, 0)
	if heard != ["30", "30"]:
		failures.append("a second open, keys and Enter sent %s, not a second \"30\"" % [heard])
	if field.field.text != "30":
		failures.append("the field shows `%s` after typing over \"40\"" % field.field.text)
	# Tab's focus, keys, then a click to move the caret, then a key: the click places the caret
	# and selects nothing, so the typed text is kept (fix pass 1, item 2).
	field.open("40", "%")
	await _settle()
	field.field.grab_focus()
	await get_tree().process_frame
	for character in "12":
		_key(stage, OS.find_keycode_from_string(character), character.unicode_at(0))
	await _type_into(stage, field.field, "3")
	_key(stage, KEY_ENTER, 0)
	if heard != ["30", "30", "123"]:
		failures.append("Tab, \"12\", a click and \"3\" sent %s, not a third \"123\" (the field shows `%s`)" % [heard, field.field.text])
	if field.unit.text != "%" or not field.unit.visible:
		failures.append("the unit is not drawn beside the field as sent: `%s`" % field.unit.text)
	holder.queue_free()

	# The editor's popup, through the popup's own window.
	var sent: Array[String] = []
	var listen := func(text: String) -> void: sent.append(text)
	editor._number_field.sent.connect(listen)
	editor._open_number({"index": 0, "revision": 0, "pointer": "/x"}, {"has_min": true, "min": 0, "min_text": "0", "has_max": true, "max": 100, "max_text": "100", "value_text": "40", "value_title": "", "value_json": "40", "unit": "%", "display_unit": "%", "text": "40"})
	await _settle()
	var popup: PopupPanel = editor._number_popup
	if not popup.visible:
		failures.append("the number popup did not open")
	else:
		# Through the stage, which hands the input to the popup embedded in it, as the game window
		# does: a click into the field, the keys, a click on "Set this value"; then Enter.
		var inside := Vector2(popup.position)
		_click(stage, inside + editor._number_field.field.get_global_rect().get_center())
		for character in "30":
			_key(stage, OS.find_keycode_from_string(character), character.unicode_at(0))
		await get_tree().process_frame
		_click(stage, inside + editor._number_field.send.get_global_rect().get_center())
		if sent != ["30"]:
			failures.append("the editor's number popup sent %s, not [\"30\"] (the field shows `%s`)" % [sent, editor._number_field.field.text])
		_key(stage, KEY_ENTER, 0)
		if sent != ["30", "30"]:
			failures.append("Enter in the editor's number popup sent %s" % [sent])
		if editor._number_note.text != Strings.text("rule_number_bounds", {"min": 0, "max": 100, "unit": " %"}):
			failures.append("the number popup's note says `%s`, not the gateway's bounds" % editor._number_note.text)
	editor._number_field.sent.disconnect(listen)
	popup.hide()

	# S3's `zerotitle`: the bounds are said as the gateway wrote them, in the unit the field is
	# typed in (a duration's in seconds, never its milliseconds), and a 0 with words of its own is
	# said beside the number, which stays; the menu row says it too.
	editor._open_number({"index": 0, "revision": 0, "pointer": "/y"}, {"has_min": true, "min": 500, "min_text": "0.5", "has_max": false, "max_text": "", "value_text": "1.5", "value_title": "", "value_json": "1500", "unit": "ms", "display_unit": "s", "text": "1.5 s"})
	await _settle()
	if editor._number_note.text != Strings.text("rule_number_bounds", {"min": "0.5", "max": "-", "unit": " s"}):
		failures.append("a duration's bounds are said as `%s`, not in seconds as the gateway wrote them" % editor._number_note.text)
	editor._number_popup.hide()
	var zero := {"has_min": true, "min": 0, "min_text": "0", "has_max": true, "max": 100, "max_text": "100", "value_text": "0", "value_title": "retreat off", "value_json": "0", "unit": "%", "display_unit": "%", "text": "Retreat below HP", "editor": "number"}
	editor._open_number({}, zero)
	await _settle()
	var titled := Strings.text("rule_number_titled_beside", {"now": Strings.text("rule_number_titled", {"now": "0", "display_unit": " %", "title": "retreat off"}), "note": Strings.text("rule_number_bounds", {"min": "0", "max": "100", "unit": " %"})})
	if editor._number_note.text != titled:
		failures.append("a 0 with words of its own is said as `%s`, not `%s`" % [editor._number_note.text, titled])
	if editor._number_field.field.text != "0":
		failures.append("the titled value's field shows `%s`, not its number" % editor._number_field.field.text)
	editor._number_popup.hide()
	if editor.setting_value_text(zero) != Strings.text("menu_setting_titled", {"value": "0 %", "title": "retreat off"}):
		failures.append("the settings row says `%s`, not the number and the gateway's words for it" % editor.setting_value_text(zero))
	# A non-zero value whose shape names what a 0 does: the note says the 0's words beside the
	# bounds before the player types one (fix pass 1, item 3).
	var thirty := zero.duplicate()
	thirty["value_title"] = ""
	thirty["value_text"] = "30"
	thirty["zero_title"] = "retreat off"
	editor._open_number({}, thirty)
	await _settle()
	var told := Strings.text("rule_number_titled_beside", {"now": Strings.text("rule_number_bounds", {"min": "0", "max": "100", "unit": " %"}), "note": Strings.text("rule_number_zero", {"title": "retreat off"})})
	if editor._number_note.text != told:
		failures.append("a titled shape's 0 is not said before it is typed: `%s`, not `%s`" % [editor._number_note.text, told])
	editor._number_popup.hide()
	zero["value_title"] = ""
	zero["value_text"] = "30"
	if editor.setting_value_text(zero) != "30 %":
		failures.append("an untitled value's row says `%s`" % editor.setting_value_text(zero))
	var window := {"shape": "number", "title": "Within", "has_min": true, "min": 500, "min_text": "0.5", "has_max": true, "max": 90000, "max_text": "90", "unit": "ms", "display_unit": "s"}
	var line := Strings.text("picker_parameter_number", {"title": "Within", "bounds": Strings.text("picker_parameter_bounds", {"min": "0.5", "max": "90", "unit": " s"}), "unit": " s"})
	if editor.ConditionPicker.parameter_text(window) != line:
		failures.append("the picker says a duration's bounds as `%s`, not `%s`" % [editor.ConditionPicker.parameter_text(window), line])

	# A wizard page.
	var pages := VBoxContainer.new()
	pages.position = Vector2(40, 40)
	pages.custom_minimum_size = Vector2(380, 0)
	stage.add_child(pages)
	var asked: Array = []
	Wizard.fill(pages, "a template", {"answered": true, "current": true, "pages": [{"pointer": "/seed", "label": "Seed", "value": "40", "suggested": true}]}, func(pointer: String, text: String) -> void: asked.append([pointer, text]), func() -> void: pass, func() -> void: pass)
	await _settle()
	var page: Control = Wizard.page_controls(pages)[0]
	await _type_into(stage, page.get_meta("field"), "30")
	_click(stage, (page.get_meta("send") as Button).get_global_rect().get_center())
	if asked != [["/seed", "30"]]:
		failures.append("the wizard page's click, keys and Send asked %s, not [[\"/seed\", \"30\"]]" % [asked])
	pages.queue_free()

	# The card behind a suggestion, through the bridge's own decode of an answer and drawn as
	# sent on its own line beneath the why, and nothing when none came (S4's plan, section 8.4).
	var carded := VBoxContainer.new()
	stage.add_child(carded)
	var card := "2.5, \"cover vents\""
	var answer := JSON.stringify({"result": {"playbook_jsonc": "{}", "parameters": [], "why": "Because.", "why_card": card}})
	var decoded: Dictionary = (get_node("Bridge") as Node).editor_wizard_of_response(answer)
	if String(decoded.get("why_card", "")) != card:
		failures.append("the bridge carried the suggestion's card as `%s`" % String(decoded.get("why_card", "")))
	decoded["answered"] = true
	decoded["current"] = true
	Wizard.fill(carded, "", decoded, func(_pointer: String, _text: String) -> void: pass, func() -> void: pass, func() -> void: pass)
	if Wizard.why_card_text(carded) != Strings.text("wizard_why_card", {"card": card}):
		failures.append("the wizard drew the suggestion's card as `%s`" % Wizard.why_card_text(carded))
	var order: Array[String] = []
	for child in carded.get_children():
		if child.has_meta("why"):
			order.append("why")
		elif child.has_meta("why_card"):
			order.append("card")
	if order != ["why", "card"]:
		failures.append("the wizard drew the why and the card as %s, not the card beneath the why" % [order])
	Wizard.fill(carded, "", {"answered": true, "current": true, "why": "Because.", "pages": []}, func(_pointer: String, _text: String) -> void: pass, func() -> void: pass, func() -> void: pass)
	if Wizard.why_card_text(carded) != "":
		failures.append("the wizard drew a card no suggestion named: `%s`" % Wizard.why_card_text(carded))
	carded.queue_free()


## A click into `field` as a person makes it, then `text` typed key by key: the old value goes.
func _type_into(viewport: Viewport, field: LineEdit, text: String) -> void:
	_click(viewport, field.get_global_rect().get_center())
	for character in text:
		_key(viewport, OS.find_keycode_from_string(character), character.unicode_at(0))
	await get_tree().process_frame


## A left click at `at` in `viewport`'s coordinates: the mouse moves there, presses and releases.
func _click(viewport: Viewport, at: Vector2) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = at
	motion.global_position = at
	viewport.push_input(motion, true)
	for down in [true, false]:
		var event := InputEventMouseButton.new()
		event.button_index = MOUSE_BUTTON_LEFT
		event.pressed = down
		event.button_mask = MOUSE_BUTTON_MASK_LEFT if down else 0
		event.position = at
		event.global_position = at
		viewport.push_input(event, true)


## One key going down and up in `viewport`.
func _key(viewport: Viewport, keycode: Key, unicode: int) -> void:
	for down in [true, false]:
		var event := InputEventKey.new()
		event.keycode = keycode
		event.unicode = unicode
		event.pressed = down
		viewport.push_input(event, true)


func _settle() -> void:
	for _frame in SETTLE_FRAMES:
		await get_tree().process_frame


## **An action pick closes the map menus** (S3's `fixp`, P6b finding 3): a priority row and an
## enum setting's value in the Visit & change submenus, and a target choice, each reached and
## picked through the engine's input path, keys pushed into the stage, which hands them to the
## menu that holds the focus: Right opens a submenu as hovering does, Enter picks the row in focus
## (both through `PopupMenu`'s own activation, which runs Godot's hide-on-pick rule for the menu
## and its parents). After an action no map menu is open; a target choice leaves the beacon menu
## open, as the P6a fix asks.
func _check_an_action_pick_closes_the_menus(stage: SubViewport, editor: CanvasLayer, failures: Array[String]) -> void:
	var beacon := {"id": "b_00", "owner": "seat.0", "position": Vector3.ZERO}
	var detail := {"known": true, "id": "b_00", "priority": "normal", "settings": [{"title": "Rebuild", "pointer": "/build/rebuild_destroyed", "value_json": "true", "editor": "choice", "values": PackedStringArray(["true", "false"]), "titles": PackedStringArray(["yes", "no"])}], "targets": []}
	for case in ["priority", "setting", "target"]:
		# A frame between one menu's close and the next click, as a person's hand takes.
		await get_tree().process_frame
		editor._on_beacon_clicked(beacon, false, Vector2(300, 300))
		editor._visit_drawn = ""
		editor._fill_visit_menu({"beacon_detail": detail, "vocabulary": {}})
		await get_tree().process_frame
		var menu: PopupMenu = editor._menu
		if case == "target":
			await _pick(stage, menu, menu.get_item_index(EditorPanel.ITEM_SELECTOR), KEY_ENTER, failures)
			if not menu.visible:
				failures.append("a target choice closed the beacon menu")
			editor.close_menu()
			continue
		await _pick(stage, menu, _submenu_row(menu, editor._visit_menu), KEY_RIGHT, failures)
		if case == "priority":
			await _pick(stage, editor._visit_menu, editor._visit_menu.get_item_index(EditorPanel.ITEM_LOW), KEY_ENTER, failures)
		else:
			var settings: PopupMenu = editor._visit_submenus[0]
			await _pick(stage, editor._visit_menu, _submenu_row(editor._visit_menu, settings), KEY_RIGHT, failures)
			var values: PopupMenu = settings.get_child(0)
			await _pick(stage, settings, _submenu_row(settings, values), KEY_RIGHT, failures)
			await _pick(stage, values, 1, KEY_ENTER, failures)
		if editor.menu_open():
			failures.append("%s picked left a map menu open" % ("a priority row" if case == "priority" else "an enum setting's value"))
		editor.close_menu()


## Row `index` of `menu` put in focus, and `key` pushed into the stage; a menu that is not open
## for it is a failure.
func _pick(stage: SubViewport, menu: PopupMenu, index: int, key: Key, failures: Array[String]) -> void:
	if not menu.visible or index < 0:
		failures.append("a map menu was not open for its pick (row %d)" % index)
		return
	menu.set_focused_item(index)
	_key(stage, key, 0)
	await get_tree().process_frame


## The row of `menu` that opens `submenu`, or -1.
func _submenu_row(menu: PopupMenu, submenu: PopupMenu) -> int:
	for index in menu.item_count:
		if menu.get_item_submenu_node(index) == submenu:
			return index
	return -1


## **Lists of entries are drawn in a list that fits** (S3's `fixp`, P6b finding 5): the
## vocabulary's blueprints, from the gateway's committed answer, open beside the menu they were
## picked from, at most PANEL_WIDTH wide and inside the window, with the locked Resonance Spire's
## sentence under it; a click on that row (pushed into the stage) picks nothing, and a click on an
## open row picks it. At P6b a PopupMenu, which does not wrap, ran wider than the window.
func _check_the_entry_list(stage: SubViewport, editor: CanvasLayer, failures: Array[String]) -> void:
	var words: Dictionary = editor.bridge.editor_vocabulary_of_response(FileAccess.get_file_as_string("res://fixtures/vocabulary.json"))
	var blueprints: Array = words.get("blueprints", [])
	if blueprints.is_empty():
		failures.append("the vocabulary fixture listed no blueprint")
		return
	var picked: Array = []
	var listen := func(row: String, which: int) -> void: picked.append([row, which])
	editor.entry_picked.connect(listen)
	# Beside a menu near the window's right edge, where the old submenu ran off it.
	editor.open_entry_list(EditorPanel.ITEM_LIST_ADD_TARGET, blueprints, Rect2(Vector2(OWNERS_WINDOW.x - 200, 200), Vector2(180, 300)))
	await _settle()
	var popup: PopupPanel = editor._entry_popup
	var rect := Rect2(Vector2(popup.position), Vector2(popup.size))
	print("[client-check] the entry list: %s, %d rows" % [rect, editor.entry_rows().size()])
	if rect.size.x > EditorPanel.PANEL_WIDTH or not Rect2(Vector2.ZERO, Vector2(OWNERS_WINDOW)).encloses(rect):
		failures.append("the entry list %s is wider than %d or outside the window" % [rect, EditorPanel.PANEL_WIDTH])
	var spire: Control = null
	var sensor: Control = null
	var open_row: Control = null
	for row in editor.entry_rows():
		var entry: Dictionary = blueprints[int(row.get_meta("entry"))]
		if String(entry.get("name", "")) == "resonance_spire":
			spire = row
		elif String(entry.get("name", "")) == "sensor_spire":
			sensor = row
		elif String(entry.get("locked", "")) == "" and open_row == null:
			open_row = row
	if sensor == null or (sensor.get_child(0) as Button).text != "Sensor Spire":
		failures.append("the entry list has no Sensor Spire: %s" % [sensor])
	if spire == null or not spire.has_meta("locked") or not String(spire.get_meta("locked")).contains(String(blueprints[int(spire.get_meta("entry"))].get("locked", "?"))):
		failures.append("the locked Resonance Spire's row does not show its sentence")
	else:
		_click(stage, rect.position + (spire.get_child(0) as Control).get_global_rect().get_center())
		await get_tree().process_frame
		if not picked.is_empty():
			failures.append("a click on the locked Spire picked %s" % [picked])
	if open_row != null:
		_click(stage, rect.position + (open_row.get_child(0) as Control).get_global_rect().get_center())
		await get_tree().process_frame
		if picked != [["add_target", int(open_row.get_meta("entry"))]]:
			failures.append("a click on an open entry picked %s" % [picked])
	editor.entry_picked.disconnect(listen)
	popup.hide()


## **Popups draw an opaque panel** (S3's `fixp`, P6b finding 6): every popup the editor owns
## resolves its `panel` to a style that draws its centre at alpha 1. Measured on Godot 4.7.2 the
## default was a StyleBoxFlat at alpha 0.6, through which the map showed.
func _check_the_popups_are_opaque(editor: CanvasLayer, failures: Array[String]) -> void:
	var fallback: StyleBox = ThemeDB.get_default_theme().get_stylebox("panel", "PopupPanel")
	print("[client-check] Godot's own popup panel: %s, centre %s" % [fallback.get_class(), fallback.bg_color if fallback is StyleBoxFlat else "-"])
	for popup in editor.popups():
		var panel: StyleBox = popup.get_theme_stylebox("panel")
		if not (panel is StyleBoxFlat) or not panel.draw_center or panel.bg_color.a < 1.0:
			failures.append("%s draws a panel that is not opaque: %s" % [popup.get_class(), panel])


## **Build targets are marked on the map in the Lull** (S3's `fixp`, P6b finding 7): after the
## panel's redraw, one mark per target whose anchor can be drawn (a voxel), a wall's box outlined,
## and a line per target; an `on` vent the map does not list and an anchor the walk cannot read are
## said and not marked.
func _check_the_build_marks(editor: CanvasLayer, failures: Array[String]) -> void:
	var targets := [
		{"step": 1, "blueprint": "autocannon", "anchor": "voxel", "at": Vector3i(40, 41, 5), "has_box": false},
		{"step": 2, "blueprint": "wall", "anchor": "voxel", "at": Vector3i(10, 11, 4), "has_box": true, "box_min": Vector3i(10, 11, 3), "box_max": Vector3i(14, 11, 7)},
		{"step": 3, "blueprint": "generator", "anchor": "on", "feature": "vent_120_88", "has_box": false},
		{"step": 4, "blueprint": "mortar", "anchor": "unknown", "has_box": false},
	]
	editor._draw_state({"changes": 7, "has_text": true, "build_targets": targets})
	await get_tree().process_frame
	var marks: Array[Node] = editor.build_marks()
	if marks.size() != 2:
		failures.append("%d Build target marks for two drawable anchors" % marks.size())
	elif (marks[0] as Label3D).text != Strings.text("build_mark", {"step": 1, "blueprint": "autocannon"}):
		failures.append("the first Build mark says `%s`" % (marks[0] as Label3D).text)
	if (editor._build_boxes.mesh as ImmediateMesh).get_surface_count() != 1:
		failures.append("the wall's box is not outlined")
	var lines: PackedStringArray = editor.build_text().split("\n")
	if lines.size() != 4 or lines[2] != Strings.text("build_on_unlisted", {"step": 3, "blueprint": "generator", "feature": "vent_120_88"}) or lines[3] != Strings.text("build_unknown", {"step": 4, "blueprint": "mortar"}):
		failures.append("the Build target lines say `%s`" % editor.build_text())
	editor._draw_state({"changes": 8, "has_text": false})
	await get_tree().process_frame
	if not editor.build_marks().is_empty() or editor.build_text() != Strings.text("build_none"):
		failures.append("the Build marks outlived their text")


## **The dormant box: no click is lost without a word** (S3's `fixp`, P6b finding 9): the box
## shown and enabled, two press-and-release pairs at one point with no motion between them, pushed
## into the stage, give two `toggled`; a refusal the bridge names is said beside the box; and only
## the shut door disables it.
func _check_the_dormant_box(stage: SubViewport, editor: CanvasLayer, failures: Array[String]) -> void:
	editor._draw_state({"changes": 9, "has_text": true, "rows_current": true, "verdict": "quick", "dormant": {"shown": true, "checked": false, "enabled": true, "refused": ""}})
	await _settle()
	var box: CheckBox = editor._dormant
	var toggles: Array = []
	var listen := func(on: bool) -> void: toggles.append(on)
	box.toggled.connect(listen)
	var at := box.get_global_rect().get_center()
	var motion := InputEventMouseMotion.new()
	motion.position = at
	motion.global_position = at
	stage.push_input(motion, true)
	for _pair in 2:
		for down in [true, false]:
			var event := InputEventMouseButton.new()
			event.button_index = MOUSE_BUTTON_LEFT
			event.pressed = down
			event.button_mask = MOUSE_BUTTON_MASK_LEFT if down else 0
			event.position = at
			event.global_position = at
			stage.push_input(event, true)
		await get_tree().process_frame
	box.toggled.disconnect(listen)
	if toggles.size() != 2:
		failures.append("two clicks at one point on the dormant box gave %d toggled: %s" % [toggles.size(), toggles])
	if not editor.dormant_log(at).contains("inside true"):
		failures.append("the dormant box's log line does not place the press inside it: %s" % editor.dormant_log(at))
	editor._draw_state({"changes": 10, "has_text": true, "rows_current": true, "verdict": "quick", "dormant": {"shown": true, "checked": false, "enabled": true, "refused": "busy"}})
	if not editor._dormant_said.visible or editor._dormant_said.text != Strings.text("status_dormant_refused_busy"):
		failures.append("a refused click is not said beside the box: `%s`" % editor._dormant_said.text)
	editor._draw_state({"changes": 11, "has_text": false})


## **Load opens where the text's own file is** (S3's `fixp`): the folder of the text's file, or
## else of the last file Loaded or Saved this match.
func _check_the_load_folder(editor: CanvasLayer, failures: Array[String]) -> void:
	var folder := ProjectSettings.globalize_path("res://fixtures")
	editor.aim_load({"file": folder.path_join("needs_a_fix.jsonc"), "last_file": "C:/elsewhere/x.jsonc"})
	if editor._load_dialog.current_dir.trim_suffix("/") != folder.trim_suffix("/"):
		failures.append("Load opens in `%s`, not the text's file's folder `%s`" % [editor._load_dialog.current_dir, folder])
	var other := ProjectSettings.globalize_path("res://scripts")
	editor.aim_load({"file": "", "last_file": other.path_join("x.jsonc")})
	if editor._load_dialog.current_dir.trim_suffix("/") != other.trim_suffix("/"):
		failures.append("with no file of its own Load opens in `%s`, not the last file's folder `%s`" % [editor._load_dialog.current_dir, other])
	if EditorPanel.load_folder({}) != "":
		failures.append("with no file at all Load names a folder: `%s`" % EditorPanel.load_folder({}))


## **No integer reader can fail at run time** (S3's `fixp`, the `godot_int` sweep's GDScript
## half): the bridge's refusal of a count past `int`, `{"not_an_int": "<digits>"}`, fed to each
## drawing path that reads one, is said as unreadable on its line, and no script error is raised.
func _check_the_unreadable_counts(editor: CanvasLayer, failures: Array[String]) -> void:
	var refusal := {"not_an_int": "18446744073709551615"}
	var digits := "18446744073709551615"
	if Values.int_of(7) != 7 or Values.int_of(refusal) is int:
		failures.append("Values.int_of does not tell a count from the bridge's refusal")
	editor._draw_meter({"answers": refusal})
	if not editor.meter_text().contains(digits):
		failures.append("the meter says `%s` of an unreadable answer count" % editor.meter_text())
	var chip := EditorPanel.chip_line({"step": refusal, "now": {}, "failure": "no_target", "matched": 0})
	if not chip.contains(digits):
		failures.append("a chip says `%s` of an unreadable step" % chip)
	editor._draw_attack([{"aim": "selector", "step": refusal}])
	if not editor._attack_label.text.contains(digits):
		failures.append("an Attack line says `%s` of an unreadable step" % editor._attack_label.text)
	editor._draw_build([{"step": refusal, "blueprint": "wall", "anchor": "unknown", "has_box": false}])
	if not editor.build_text().contains(digits):
		failures.append("a Build line says `%s` of an unreadable step" % editor.build_text())
	if not EditorPanel.picking_on({"picking": refusal}):
		failures.append("an unreadable picking index does not leave the click to the bridge")
	editor._draw_state({"changes": 12, "has_text": true, "undo_depth": refusal, "picking": refusal, "rows_current": true, "verdict": "quick", "rows": [{"severity": "warning", "sentence": "A row.", "code": "W0709", "pointer": "/x", "fixes": [{"title": "Fix it", "index": refusal}]}], "rule_list": {"lines": [{"segments": [{"text": "A line.", "chip": refusal}], "rule": refusal, "in_rule": -1}], "rules": [], "chips": [], "slots": []}, "prose_current": true, "rules_rendering": 3})
	if editor._undo_button.disabled or not editor._undo_button.tooltip_text.contains(digits):
		failures.append("an unreadable undo depth is not said on Undo: `%s`" % editor._undo_button.tooltip_text)
	var fix_said := false
	for label in editor._rows.find_children("*", "Label", true, false):
		if (label as Label).text.contains(digits):
			fix_said = true
	if not fix_said or not Rows.fix_buttons(editor._rows).is_empty():
		failures.append("a fix with an unreadable number is not said as unreadable, or is a button")
	var rule_said := false
	for label in editor._rules_box.find_children("*", "Label", true, false):
		if (label as Label).text.contains(digits):
			rule_said = true
	if not rule_said:
		failures.append("the rule list does not say an unreadable index")
	editor._draw_state({"changes": 13, "has_text": false})


## **The rig-backed checks** (fix pass 1, items 1 and 5), through the bridge's own rig and editor:
## a value field's refusal said in its popup, one field's answer kept from the next field, the
## dormant box's click while its edit is on its way, the Ready line after an accepted seal, and
## Load's folder from its own button.
func _check_the_rig_backed_panel(stage: SubViewport, editor: CanvasLayer, failures: Array[String]) -> void:
	var bridge: Node = editor.bridge
	if not await _rig_begin(bridge):
		failures.append("the rig-backed editor never held its text with its rule list rendered: %s" % bridge.editor_state().get("status_key", ""))
		return
	await _check_the_field_refusal_and_its_owner(stage, editor, bridge, failures)
	await _check_the_dormant_box_through_the_rig(stage, editor, bridge, failures)
	await _check_the_planning_wire(stage, editor, bridge, failures)
	await _check_the_lists(editor, bridge, failures)
	await _check_a_stakes_holdfast(editor, bridge, failures)
	_check_a_guns_danger_area(editor, failures)
	_check_a_stakes_study(editor, failures)
	await _check_the_roll_and_the_network(editor, bridge, failures)
	await _check_a_surety(editor, bridge, failures)
	await _check_tampering(editor, bridge, failures)
	_check_own_out_of_touch(editor.vista, failures)
	_check_last_sightings(editor, bridge, failures)
	_check_a_marked_building(editor.vista, failures)
	await _check_units_still_out(editor, bridge, failures)
	_check_a_cable_is_a_ribbon_over_the_ground(editor.vista, failures)
	await _check_the_ready_line_through_the_rig(bridge, failures)
	await _check_load_through_its_button(stage, editor, bridge, failures)
	await _check_the_transport(bridge, failures)
	_check_a_close_on_a_message_is_said(bridge, failures)
	_check_the_saves(editor, bridge, failures)
	_check_the_limit_is_named(bridge, failures)


## A value field's "abc" goes to the gateway as typed (S3's `fixq-c`: the gateway reads typed
## numbers), and its refusal is said in the popup in the gateway's words. Then chip A
## sends 500 and, before the gateway answers, the person opens field B, a Visit & change number
## setting (the rule list takes no edit while A's is on its way), and types in it: A's refusal,
## and A's landing, are not B's to say, and B stays open with what was typed. Last, an edit of
## another control re-renders the list under an open chip field: it stays open, its text kept.
func _check_the_field_refusal_and_its_owner(stage: SubViewport, editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	var pct := _chip_index(bridge, "/cmdr_hp_pct/pct")
	if pct < 0:
		failures.append("the rendered rule list has no number chip to edit")
		return
	bridge.editor_describe_beacon("b_00")
	if not await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("beacon_detail", {}).get("known", false) and state.get("rules_editable", false)):
		failures.append("the rig-backed editor never read b_00's detail with its rule list editable")
		return
	var settings: Array = bridge.editor_state().get("beacon_detail", {}).get("settings", [])
	var setting := -1
	for index in settings.size():
		if String(settings[index].get("editor", "")) == "number":
			setting = index
	if setting < 0:
		failures.append("b_00's detail lists no number setting")
		return
	editor._visit_beacon = "b_00"
	var popup: PopupPanel = editor._number_popup
	editor._on_rule_chip(pct)
	await _settle()
	await _type_in_popup(stage, editor, "abc")
	_click(stage, Vector2(popup.position) + editor._number_field.send.get_global_rect().get_center())
	await _settle()
	await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("field", {}).get("state", "")) == "refused")
	await _settle()
	if not popup.visible or editor._number_said.text != Strings.text("rule_refused", {"detail": "INVALID_ARGUMENT: `abc` is not a number"}):
		failures.append("\"abc\" in the value field's popup says `%s` (open %s), not the gateway's refusal" % [editor._number_said.text, popup.visible])
	if _typed.is_empty() or _typed[-1] != "abc":
		failures.append("\"abc\" did not go to the gateway as typed: %s" % [_typed])
	for landed in [false, true]:
		if not await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false)):
			failures.append("the rule list never took an edit again")
			return
		editor._on_rule_chip(pct)
		await _settle()
		await _type_in_popup(stage, editor, "500")
		_click(stage, Vector2(popup.position) + editor._number_field.send.get_global_rect().get_center())
		if not await _rig_until(bridge, func(_state: Dictionary) -> bool: return not _held.is_empty(), func(method: String) -> bool: return method == "set_value_text"):
			failures.append("chip A's edit never went out")
			return
		# Field B opens before the gateway answers A, and the person types in it.
		editor._on_setting(setting)
		await _settle()
		await _type_in_popup(stage, editor, "7")
		_release(bridge, "" if landed else _refusal("INVALID_ARGUMENT", "out of range"))
		await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("prose_current", false) and not state.get("busy", true))
		await _settle()
		if not popup.visible or editor._number_field.field.text != "7" or editor._number_said.visible:
			failures.append("A's %s reached field B: open %s, `%s`, said `%s`" % ["landing" if landed else "refusal", popup.visible, editor._number_field.field.text, editor._number_said.text])
		# A frame between a popup's close and its next open, as a hand takes: a popup opened in
		# the frame it closed closes itself again.
		popup.hide()
		await _settle()
	# An open chip field, and another control's edit landing under it: the list re-renders, and the
	# field stays open on the chip at the same pointer with what was typed in it.
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
	editor._on_rule_chip(pct)
	await _settle()
	await _type_in_popup(stage, editor, "9")
	var before := int(bridge.editor_state().get("rules_rendering", -1))
	editor.act("go", {"beacon": "b_00"})
	await _rig_until(bridge, func(state: Dictionary) -> bool: return int(state.get("rules_rendering", -1)) != before and state.get("prose_current", false) and not state.get("busy", true))
	await _settle()
	if not popup.visible or editor._number_field.field.text != "9" or int(editor._number_chip.get("revision", -1)) == before:
		failures.append("a re-render under an open chip field closed it or kept the old rendering: open %s, `%s`" % [popup.visible, editor._number_field.field.text])
	popup.hide()


## The value field's popup: a click into its field, then `text` key by key, through the stage.
func _type_in_popup(stage: SubViewport, editor: CanvasLayer, text: String) -> void:
	var inside := Vector2(editor._number_popup.position)
	_click(stage, inside + editor._number_field.field.get_global_rect().get_center())
	for character in text:
		_key(stage, OS.find_keycode_from_string(character), character.unicode_at(0))
	await get_tree().process_frame


## E0601 on the rows: the box is shown and takes a click; while that click's edit is on its way a
## second click at the same point reaches the bridge, which refuses it as busy, said beside the
## box. Reaches the bridge's `dormant()` and `set_allow_dormant` through the rig.
func _check_the_dormant_box_through_the_rig(stage: SubViewport, editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	_diagnostics = "{\"code\":\"E0601\",\"severity\":\"error\",\"path\":\"/declarative/route/0\",\"beginner\":\"Short of power.\",\"suggestions\":[{\"title\":\"Allow dormant beacons\",\"json_patch\":\"[{\\\"op\\\":\\\"add\\\",\\\"path\\\":\\\"/declarative/options\\\",\\\"value\\\":{\\\"allow_dormant_beacons\\\":true}}]\",\"applicability\":\"maybe_incorrect\"}]}"
	bridge.editor_load(RIG_TEXT.to_utf8_buffer())
	if not await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rows_current", false) and state.get("dormant", {}).get("shown", false)):
		failures.append("E0601 never showed the dormant box through the rig")
		return
	await _settle()
	var box: CheckBox = editor._dormant
	var toggles: Array = []
	var listen := func(on: bool) -> void: toggles.append(on)
	box.toggled.connect(listen)
	var at := box.get_global_rect().get_center()
	_click(stage, at)
	await _rig_until(bridge, func(_state: Dictionary) -> bool: return not _held.is_empty(), func(method: String) -> bool: return method == "patch_plan")
	await _settle()
	_click(stage, at)
	await _settle()
	box.toggled.disconnect(listen)
	if toggles.size() != 2:
		failures.append("two clicks on the dormant box, the second while the first's edit was on its way, gave %d toggled" % toggles.size())
	if String(bridge.editor_state().get("dormant", {}).get("refused", "")) != "busy" or editor._dormant_said.text != Strings.text("status_dormant_refused_busy"):
		failures.append("the click while the edit was on its way is not said beside the box: `%s`" % editor._dormant_said.text)
	_release(bridge, "")
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not state.get("busy", true) and state.get("rows_current", false))
	_diagnostics = ""


## **The editor's planning wire, through the panel** (S3's `fixq-c`; the run sheet's set-ups and
## #183/#188's owed gaps, each red on `main`):
## * a duration chip is a number field typed in seconds, pre-filled with the gateway's own "120"
##   and its unit `s`, and "3" goes to `set_value_text` as typed (item 7: it was read-only);
## * a choice chip's menu draws the gateway's titles, never a value's JSON (item 6);
## * Queue a structure lists the Queue's own entries, each kind no queue takes locked with the
##   verifier's sentence (item 5: it listed Add a build target's);
## * the Remove list draws each target's line, the gateway's words (item 6: it drew JSON);
## * Add a rule, clicked, asks `new_rule`; Remove, clicked, sends one `remove` at the rule's
##   pointer (item 8: no control did either);
## * the picker lists the groups, and a group pick writes its skeleton (item 16);
## * a wall's Build target takes two ground clicks and the gateway's box (item 4).
func _check_the_planning_wire(stage: SubViewport, editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	bridge.editor_load(RIG_TEXT.to_utf8_buffer())
	if not await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false) and state.get("vocabulary", {}).get("known", false)):
		failures.append("the planning wire: the rule list never took an edit")
		return
	await _settle()
	var popup: PopupPanel = editor._number_popup
	# A duration, typed in seconds.
	var timeout := _chip_index(bridge, "/route/0/timeout_ms")
	var chip: Dictionary = bridge.editor_state().get("rule_list", {}).get("chips", [])[timeout] if timeout >= 0 else {}
	if String(chip.get("editor", "")) != "number" or String(chip.get("display_unit", "")) != "s":
		failures.append("the duration chip is not a number typed in seconds: %s" % [chip])
	else:
		editor._on_rule_chip(timeout)
		await _settle()
		if editor._number_field.field.text != "120" or editor._number_field.unit.text != "s":
			failures.append("the duration's field shows `%s %s`, not the gateway's `120 s`" % [editor._number_field.field.text, editor._number_field.unit.text])
		await _type_in_popup(stage, editor, "3")
		_typed.clear()
		_click(stage, Vector2(popup.position) + editor._number_field.send.get_global_rect().get_center())
		await _rig_until(bridge, func(state: Dictionary) -> bool: return not state.get("busy", true) and not _typed.is_empty())
		if _typed != ["3"]:
			failures.append("the duration's \"3\" did not go to `set_value_text` as typed: %s" % [_typed])
		popup.hide()
		await _settle()
	# Past the chip's bounds: the client compares nothing, so the gateway is asked and its refusal
	# is said in the popup (fix pass 1, item 4).
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
	await _settle()
	var pct := _chip_index(bridge, "/cmdr_hp_pct/pct")
	editor._on_rule_chip(pct)
	await _settle()
	await _type_in_popup(stage, editor, "150")
	_typed.clear()
	_click(stage, Vector2(popup.position) + editor._number_field.send.get_global_rect().get_center())
	await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("field", {}).get("state", "")) == "refused")
	await _settle()
	if _typed != ["150"] or editor._number_said.text != Strings.text("rule_refused", {"detail": "INVALID_ARGUMENT: `150` is above the most this takes, `100` %"}):
		failures.append("a value past its bounds was not the gateway's to refuse: asked %s, said `%s`" % [_typed, editor._number_said.text])
	popup.hide()
	await _settle()
	# A paste past the gateway's message cap is not sent: the popup says so, and the seat
	# connection stays up (fix pass 1, item 1).
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
	await _settle()
	editor._on_rule_chip(pct)
	await _settle()
	_typed.clear()
	editor._number_field.field.text = "1".repeat(300000)
	_click(stage, Vector2(popup.position) + editor._number_field.send.get_global_rect().get_center())
	await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("field", {}).get("state", "")) == "refused")
	await _settle()
	if not _typed.is_empty() or not editor._number_said.text.begins_with("Not sent:") or int(bridge.watch_state().get("unsent_seat", 0)) < 1 or int(bridge.watch_state().get("drops_seat", -1)) != 0:
		failures.append("a paste past the message cap went out or was not said: asked %d, said `%s`, %s" % [_typed.size(), editor._number_said.text.left(80), bridge.watch_state()])
	popup.hide()
	await _settle()
	# A choice, drawn by its titles.
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
	await _settle()
	var priority := _chip_index(bridge, "/initial/priority")
	editor._on_rule_chip(priority)
	await _settle()
	var drawn: Array[String] = []
	for item in editor._choice_menu.item_count:
		drawn.append(editor._choice_menu.get_item_text(item))
	if drawn != ["low", "normal", "high"]:
		failures.append("the priority's menu draws %s, not the gateway's titles" % [drawn])
	editor._choice_menu.hide()
	# The Queue's own list, and the Remove list's lines, for the Build beacon b_01.
	bridge.editor_describe_beacon("b_01")
	if not await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("beacon_detail", {}).get("id", "")) == "b_01"):
		failures.append("the planning wire: b_01's detail never came")
		return
	editor._visit_beacon = "b_01"
	var vocabulary: Dictionary = bridge.editor_state().get("vocabulary", {})
	editor.open_entry_list(EditorPanel.ITEM_LIST_QUEUE, vocabulary.get(String(EditorPanel.ENTRY_LISTS[EditorPanel.ITEM_LIST_QUEUE][1]), []), Rect2(Vector2(200, 300), Vector2(180, 200)))
	await _settle()
	var queued: Array = vocabulary.get("queue_blueprints", [])
	var rows: Array = editor.entry_rows()
	var generator_locked := false
	for row in rows:
		var at := int(row.get_meta("entry"))
		if at < queued.size() and String(queued[at].get("name", "")) == "generator":
			generator_locked = row.has_meta("locked")
	if rows.size() != queued.size() or not generator_locked:
		failures.append("Queue a structure lists %d rows of the Queue's %d, the Generator locked %s" % [rows.size(), queued.size(), generator_locked])
	editor._entry_popup.hide()
	editor._visit_drawn = ""
	editor._fill_visit_menu(bridge.editor_state())
	var lines: Array[String] = []
	for submenu in editor._visit_submenus:
		if (submenu as PopupMenu).id_pressed.get_connections().size() > 0 and submenu.get_parent() == editor._visit_menu:
			for item in (submenu as PopupMenu).item_count:
				lines.append((submenu as PopupMenu).get_item_text(item))
	var targets: Array = bridge.editor_state().get("beacon_detail", {}).get("targets", [])
	for target in targets:
		var line := String(target.get("line", ""))
		if line == "" or "{" in line or not lines.has(line):
			failures.append("the Remove list does not draw the target's line `%s`: %s" % [line, lines])
	# Add a rule and Remove one, through their own buttons.
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
	await _settle()
	var add: Button = null
	var remove: Button = null
	for button in editor._rules_box.find_children("*", "Button", true, false):
		if (button as Button).has_meta("rule_add"):
			add = button
		elif (button as Button).has_meta("rule_remove") and remove == null:
			remove = button
	if add == null or remove == null:
		failures.append("the rule list has no Add a rule or no Remove button")
	else:
		var asked := _new_rules
		editor.panel_scroll().ensure_control_visible(add)
		await _settle()
		_click(stage, add.get_global_rect().get_center())
		await _rig_until(bridge, func(state: Dictionary) -> bool: return _new_rules > asked and not state.get("busy", true))
		if _new_rules != asked + 1:
			failures.append("Add a rule, clicked, asked `new_rule` %d times" % (_new_rules - asked))
		await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
		await _settle()
		for button in editor._rules_box.find_children("*", "Button", true, false):
			if (button as Button).has_meta("rule_remove"):
				remove = button
				break
		var rule := int(remove.get_meta("rule_remove"))
		var pointer := String(bridge.editor_state().get("rule_list", {}).get("rules", [])[rule].get("pointer", ""))
		_patches.clear()
		editor.panel_scroll().ensure_control_visible(remove)
		await _settle()
		_click(stage, remove.get_global_rect().get_center())
		await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
		var sent: Variant = JSON.parse_string(_patches[0]) if not _patches.is_empty() else null
		if not (sent is Array and sent.size() == 1 and String(sent[0].get("op", "")) == "remove" and String(sent[0].get("path", "")) == pointer):
			failures.append("Remove, clicked, sent %s, not one `remove` at %s" % [_patches, pointer])
	# A group from the picker.
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
	await _settle()
	var slots: Array = bridge.editor_state().get("rule_list", {}).get("slots", [])
	var slot := -1
	for index in slots.size():
		if slots[index].get("pickable", false):
			slot = index
			break
	editor.open_condition_picker(slot)
	await _settle()
	var group_row: TreeItem = null
	for row in editor._picker_tree.get_root().get_children():
		if row.get_text(0) == Strings.text("picker_groups"):
			group_row = row.get_child(0)
	if group_row == null or group_row.get_text(0) != "All of these":
		failures.append("the picker lists no group, or not as the gateway titles it")
	else:
		group_row.select(0)
		_patches.clear()
		editor._on_picker_use()
		await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
		if _patches.is_empty() or not ("\"all\"" in _patches[0] and "\"items\"" in _patches[0]):
			failures.append("a group pick sent %s, not the group's skeleton" % [_patches])
	editor._picker_popup.hide()
	# A wall: two ground clicks, and the gateway's box in the row.
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
	await _settle()
	var blueprints: Array = vocabulary.get("blueprints", [])
	var wall := -1
	for index in blueprints.size():
		if String(blueprints[index].get("anchor_shape", "")) == "box":
			wall = index
	if wall < 0 or not bridge.editor_visit_row("b_01", "add_target", wall):
		failures.append("Add a build target took no wall: %s" % bridge.editor_state().get("status_key", ""))
		return
	_walls.clear()
	_patches.clear()
	bridge.editor_pick({"voxel": Vector3i(10, 10, 4)})
	if String(bridge.editor_state().get("status_key", "")) != "wall_second" or not bridge.editor_state().get("anchoring", false):
		failures.append("the wall's first corner did not ask for the second: %s" % bridge.editor_state().get("status_key", ""))
	bridge.editor_pick({"voxel": Vector3i(12, 11, 4)})
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
	if _walls.size() != 1 or not ("\"corner_a\"" in _walls[0] and "\"corner_b\"" in _walls[0]):
		failures.append("the two corners did not ask `compose_wall_box` once: %s" % [_walls])
	if _patches.is_empty() or not ("\"wall_box\"" in _patches[0] and "\"add_build_target\"" in _patches[0]):
		failures.append("the wall's row is not the gateway's target: %s" % [_patches])
	# A point target: one ground click asks the gateway for the target on that column, and the
	# row is its answer, anchored on the ground it read, not the clicked voxel (decisions-log
	# item 246).
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not state.get("busy", true))
	var point := -1
	for index in blueprints.size():
		if String(blueprints[index].get("anchor_shape", "")) == "point" and String(blueprints[index].get("locked", "")) == "":
			point = index
			break
	if point < 0 or not bridge.editor_visit_row("b_01", "add_target", point):
		failures.append("Add a build target took no point target: %s" % bridge.editor_state().get("status_key", ""))
		return
	_points.clear()
	_patches.clear()
	bridge.editor_pick({"voxel": Vector3i(10, 12, 9)})
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
	if _points.size() != 1:
		failures.append("one ground click did not ask `compose_build_target` once: %s" % [_points])
	var row := "" if _patches.is_empty() else _patches[0].replace(" ", "")
	if not ("\"add_build_target\"" in row and "\"z\":4" in row and not "\"z\":9" in row):
		failures.append("the point target's row is not the gateway's target: %s" % [_patches])
	# A structure of the seat's own, through the map as a click reaches it: the vista draws a
	# Sentry and a wall of the seat's own; a click on the Sentry's body through `map_click`
	# opens its menu with the one entry, Recycle this structure, whose pick asks the gateway once
	# for the clicked column, and the step is the gateway's answer: a visit to the beacon it is
	# homed to, with the row naming the voxel it stands in (decisions-log item 251). The wall is
	# ground, which the gateway never answers as a structure, so the pick passes it by.
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not state.get("busy", true))
	if not await _check_the_structure_menu(editor, bridge, failures):
		return
	# The panel back at its top, as the checks after this one find it.
	editor.panel_scroll().scroll_vertical = 0
	await _settle()
	print("[client-check] the planning wire: a duration typed in seconds, titles, the Queue's list, target lines, Add and Remove rule, a group, a wall's box, a point target")


## **Recycle a structure from the map** (decisions-log item 251), for `_check_the_planning_wire`.
## Returns false when a step failed, with the reason recorded.
func _check_the_structure_menu(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> bool:
	var vista: Node3D = editor.vista
	var sentry_at := Vector3i(20, 20, 4)
	vista.rig.frame_extent(Vector3(64, 16, 64))
	vista.take_view({"entities": [
		{"id": "s_own", "kind": "structure", "subtype": "sentry", "owner": vista.my_seat, "at": sentry_at, "title": "Sentry", "look": {"shape": "tower", "x": 1, "y": 1, "z": 1}},
		{"id": "s_wall", "kind": "structure", "subtype": "wall", "owner": vista.my_seat, "at": Vector3i(44, 44, 4), "title": "", "look": {"shape": "slab", "x": 1, "y": 1, "z": 1}},
	]})
	vista.settle_markers()
	var listed: Array = vista.structures().map(func(one: Dictionary) -> String: return String(one["id"]))
	if listed != ["s_own"]:
		failures.append("the vista's structures to pick are %s, not the Sentry alone (a wall is ground)" % [listed])
	var camera: Camera3D = vista.rig.camera
	var on_sentry := camera.unproject_position((vista.marker_node("s_own").get_node("Body") as Node3D).global_position)
	var on_wall := camera.unproject_position((vista.marker_node("s_wall").get_node("Body") as Node3D).global_position)
	if not editor._own_structure_under(camera, on_wall).is_empty():
		failures.append("a click on the seat's own wall picks it as a structure to recycle")
	_recycles.clear()
	_patches.clear()
	var taken: bool = editor.map_click(on_sentry, false)
	var menu: PopupMenu = editor._menu
	if not taken or not menu.visible or menu.item_count != 1 or menu.get_item_index(EditorPanel.ITEM_RECYCLE_STRUCTURE) != 0:
		failures.append("a click on the seat's own Sentry at %s opened no menu of Recycle alone (taken %s, %d items)" % [on_sentry, taken, menu.item_count])
		editor.close_menu()
		vista.take_view({"entities": []})
		return false
	editor._on_menu(EditorPanel.ITEM_RECYCLE_STRUCTURE)
	if editor.menu_open():
		failures.append("Recycle this structure, picked, left the map menu open")
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
	vista.take_view({"entities": []})
	var asked := "" if _recycles.is_empty() else _recycles[0].replace(" ", "").replace("\n", "")
	if _recycles.size() != 1 or not ("\"x\":%d,\"y\":%d" % [sentry_at.x, sentry_at.y]) in asked:
		failures.append("one Recycle did not ask `compose_recycle_structure` once for the Sentry's column: %s" % [_recycles])
	var recycle := "" if _patches.is_empty() else _patches[0].replace(" ", "")
	if not ("\"recycle_structure\"" in recycle and "\"b_02\"" in recycle and "\"z\":4" in recycle):
		failures.append("the recycle step is not the gateway's visit: %s" % [_patches])
	return await _check_a_sentrys_turn(editor, bridge, sentry_at, failures)


## **Turn a Sentry from the map, and its arc drawn** (decisions-log item 256): a structure the
## view sends an arc for draws it at the reach sent and offers Recycle and the four Turns; Turn it
## to face east asks `compose_turn_sentry` once, for its column and that facing, and the step is
## the gateway's visit.
func _check_a_sentrys_turn(editor: CanvasLayer, bridge: Node, sentry_at: Vector3i, failures: Array[String]) -> bool:
	var vista: Node3D = editor.vista
	vista.take_view({"entities": [
		{"id": "s_own", "kind": "structure", "subtype": "sentry", "owner": vista.my_seat, "at": sentry_at, "title": "Sentry", "look": {"shape": "tower", "x": 1, "y": 1, "z": 1}, "yaw": 0.0, "arc": 16},
	]})
	vista.settle_markers()
	if vista.arc_of("s_own") != 16 or vista.marker_node("s_own").get_node_or_null("Arc") == null:
		failures.append("the Sentry's arc of reach 16 is drawn at %d" % vista.arc_of("s_own"))
	var camera: Camera3D = vista.rig.camera
	var on_sentry := camera.unproject_position((vista.marker_node("s_own").get_node("Body") as Node3D).global_position)
	_turns.clear()
	_patches.clear()
	var taken: bool = editor.map_click(on_sentry, false)
	var menu: PopupMenu = editor._menu
	var offered: Array = []
	for index in menu.item_count:
		offered.append(menu.get_item_id(index))
	var wanted := [EditorPanel.ITEM_RECYCLE_STRUCTURE]
	for index in EditorPanel.TURNS.size():
		wanted.append(EditorPanel.ITEM_TURN_FIRST + index)
	if not taken or not menu.visible or offered != wanted:
		failures.append("a click on the seat's own Sentry with an arc offered %s, not Recycle and the four Turns" % [offered])
		editor.close_menu()
		vista.take_view({"entities": []})
		return false
	editor._on_menu(EditorPanel.ITEM_TURN_FIRST + 1)
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
	vista.take_view({"entities": []})
	var asked := "" if _turns.is_empty() else _turns[0].replace(" ", "").replace("\n", "")
	if _turns.size() != 1 or not ("\"x\":%d,\"y\":%d" % [sentry_at.x, sentry_at.y]) in asked or not ("\"rotation_quarter_turns\":1" in asked):
		failures.append("Turn it to face east did not ask `compose_turn_sentry` once for the Sentry's column, facing east: %s" % [_turns])
	var turn := "" if _patches.is_empty() else _patches[0].replace(" ", "")
	if not ("\"install_rote\"" in turn and "\"b_02\"" in turn and "\"tower\"" in turn):
		failures.append("the turn step is not the gateway's visit: %s" % [_patches])
	if vista.arc_of("s_own") != 0:
		failures.append("the arc stayed drawn once the view sent no Sentry")
	return true


## **A cable is a ribbon over the ground of its run** (the watch pass's W5c, decisions-log item
## 284). The geometry on its own: over a run that steps up three voxels and turns, every vertex
## stands RIBBON_LIFT over the ground of a column it touches, a riser climbs the step, and a
## broken cable draws fewer triangles. Then with the committed keyframe's chunks held: a whole
## cable between two beacons over held ground is a ribbon at the ground's height plus its lift, in
## its own mesh, and no straight line is drawn for it; and a mark's dashes run with the frame's
## time.
func _check_a_cable_is_a_ribbon_over_the_ground(vista: Node3D, failures: Array[String]) -> void:
	var stepped := [Vector3i(0, 0, 4), Vector3i(1, 0, 4), Vector3i(1, 1, 7), Vector3i(2, 1, 7)]
	var built: Dictionary = vista.ribbon_geometry(stepped, vista.CABLE_COLOUR, false)
	var heights := {}
	for at in stepped:
		heights[float((at as Vector3i).z) + vista.RIBBON_LIFT] = true
	var climbs := false
	for point in built["triangles"]:
		var standing := false
		for height in heights:
			standing = standing or is_equal_approx(point.y, height)
		if not standing:
			failures.append("the ribbon: a vertex at %s stands on no column's ground" % point)
			break
		climbs = climbs or is_equal_approx(point.y, 7.0 + vista.RIBBON_LIFT)
	if not climbs or (built["middle"] as PackedVector3Array).is_empty():
		failures.append("the ribbon: no riser climbs the step, or no middle line is drawn")
	var broken: Dictionary = vista.ribbon_geometry(stepped, vista.CABLE_BROKEN_COLOUR, true)
	if (broken["triangles"] as PackedVector3Array).size() >= (built["triangles"] as PackedVector3Array).size():
		failures.append("the ribbon: a broken cable draws as much as a whole one")
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		vista.bridge.view_apply(line)
	var picked: Array = vista.bridge.view_ground_line(Vector2i(350, 24), Vector2i(366, 24))
	if picked.size() < 2:
		failures.append("the ribbon: the keyframe holds no ground between (350, 24) and (366, 24): %s" % [picked])
		vista.take_view({"entities": []})
		return
	var held: Vector3i = picked[0]
	var beacon := func(id: String, x: int) -> Dictionary:
		return {"id": id, "kind": "beacon", "subtype": "", "owner": vista.my_seat, "at": Vector3i(x, 24, held.z), "title": "Beacon"}
	var cable := {"id": "c_9", "kind": "cable", "subtype": "cable", "owner": vista.my_seat, "at": Vector3i(350, 24, held.z), "title": "Cable", "cable_ends": ["b_90", "b_91"], "whole": true}
	vista.take_view({"entities": [beacon.call("b_90", 350), beacon.call("b_91", 366), cable]})
	vista.settle_markers()
	vista._draw_links()
	var cables: Array = vista.cables()
	var lowest := INF
	for at in picked:
		lowest = minf(lowest, float((at as Vector3i).z))
	if cables.size() != 1 or int(cables[0].get("ground", 0)) != picked.size() or vista.ribbon_points == 0 or vista.link_points != 0:
		failures.append("the ribbon: a whole cable over held ground lies over %s columns with %d ribbon and %d line points" % [cables, vista.ribbon_points, vista.link_points])
	elif not is_equal_approx(vista.ribbon_low, lowest + vista.RIBBON_LIFT):
		failures.append("the ribbon lies at %f, not %f over the ground" % [vista.ribbon_low, lowest + vista.RIBBON_LIFT])
	else:
		print("[client-check] the ribbon: %d columns, %d vertices, from %.2f to %.2f" % [picked.size(), vista.ribbon_points, vista.ribbon_low, vista.ribbon_high])
	var before: float = vista._pulse
	vista._process(0.1)
	if is_equal_approx(vista._pulse, before):
		failures.append("the mark's dashes did not run with the frame's time")
	vista.take_view({"entities": []})


## A Stake's study as the view sends it (M5's study4b): the gateway's own study pages, through
## the bridge, handed to GDScript with every key the panel reads; the House panel's lines, each
## witness on its own line and each as sent, in a Lull, in a Push and for an online Stake, with
## the gateway's sentence between the heading and the study and drawn again as the view changes;
## the book badge drawn in a Push and redrawn or taken away as the view changes; a Proving House
## named with its line; and a choice's locked value greyed with its reason and its lock's kind,
## never hidden, on a chip and in a setting's submenu alike.
func _check_a_stakes_study(editor: CanvasLayer, failures: Array[String]) -> void:
	var vista: Node3D = editor.vista
	# The gateway's own pages (`tests/golden/gateway/view_study/`), through the bridge.
	# Its chunks are left out, so the opening keyframe's ground goes first, as the ring shot's does.
	vista.configure()
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		vista.bridge.view_apply(line)
	var told := []
	for line in FileAccess.get_file_as_string("res://fixtures/view_study.jsonl").split("\n", false):
		var page: Dictionary = vista.bridge.view_apply(line)
		var by_id := {}
		for entity in page.get("entities", []):
			by_id[String(entity["id"])] = entity
		told.append(by_id)
	var sent_lull := {"standing": "online", "proof": []}
	var sent_push := {"run": "0:00", "standing": "online", "countersigned": false, "book": "due", "challenges_passed": 0, "proof": [{"line": "judgement", "kept": "0", "loose": "5"}]}
	if told.size() != 2 or told[0].get("b_00", {}).get("study") != sent_lull or told[1].get("b_00", {}).get("study") != sent_push:
		failures.append("the study: the bridge hands over %s" % [told.map(func(page: Dictionary) -> Variant: return page.get("b_00", {}).get("study"))])
	for page in told:
		if String(page.get("s_1", {}).get("line", "")) != "judgement" or page.get("s_1", {}).has("study") or page.get("b_00", {}).has("line"):
			failures.append("the study: the House and the core are handed over as %s and %s" % [page.get("s_1"), page.get("b_00")])
	var look := {"shape": "block", "x": 2, "y": 2, "z": 2}
	var in_push := {"run": "3:12", "standing": "witnessed", "countersigned": false, "book": "due", "challenges_passed": 2, "proof": [{"line": "judgement", "kept": "40", "loose": "5"}]}
	var in_lull := {"standing": "offline", "proof": []}
	var online := {"run": "0:05", "standing": "online", "countersigned": true, "book": "not_yet", "challenges_passed": 0, "proof": [{"line": "kin", "kept": "0", "loose": "18446744073709551615"}]}
	var view := func(first: Dictionary) -> Dictionary:
		var core := {"id": "b_00", "kind": "beacon", "subtype": "", "owner": vista.my_seat, "at": Vector3i(40, 40, 30), "title": "Beacon", "grade": "unkeyed"}
		if not first.is_empty():
			core["study"] = first
		return {"entities": [
			core,
			{"id": "b_01", "kind": "beacon", "subtype": "", "owner": vista.my_seat, "at": Vector3i(60, 40, 30), "title": "Beacon", "grade": "unkeyed", "study": in_lull},
			{"id": "b_02", "kind": "beacon", "subtype": "", "owner": vista.my_seat, "at": Vector3i(80, 40, 30), "title": "Beacon", "grade": "unkeyed", "study": online},
			{"id": "s_house", "kind": "structure", "subtype": "proving_house", "owner": vista.my_seat, "at": Vector3i(44, 40, 30), "title": "Proving House", "look": look, "line": "judgement"},
		]}
	var badge := func(id: String) -> String:
		var drawn: Node = vista.marker_node(id).get_node_or_null("Book")
		if drawn == null:
			return ""
		return "%s %s" % [((drawn as MeshInstance3D).mesh.material as StandardMaterial3D).albedo_color, snappedf(drawn.position.y, 0.01)]
	vista.take_view(view.call(in_push))
	vista.settle_markers()
	var due := "%s %s" % [vista.BOOK_COLOURS["due"], snappedf(vista.HOLDFAST_LIFT + vista.BOOK_LIFT, 0.01)]
	if badge.call("b_00") != due or badge.call("b_01") != "" or vista.study_of("b_00") != in_push:
		failures.append("the study: b_00's book is drawn `%s`, not `%s`, b_01's `%s` (none in a Lull), and kept %s" % [badge.call("b_00"), due, badge.call("b_01"), vista.study_of("b_00")])
	var hollow: Color = vista.BOOK_COLOURS["not_yet"]
	hollow.a = vista.HOLLOW_ALPHA
	var not_yet := "%s %s" % [hollow, snappedf(vista.HOLDFAST_LIFT + vista.BOOK_LIFT, 0.01)]
	if badge.call("b_02") != not_yet:
		failures.append("the study: a book not yet due is drawn `%s`, not `%s`" % [badge.call("b_02"), not_yet])
	var house: Node = vista.marker_node("s_house").get_node_or_null("Name")
	var named := Strings.text("structure_line", {"title": "Proving House", "line": Strings.text("study_line_judgement")})
	if house == null or (house as Label3D).text != named:
		failures.append("the study: the Proving House is named `%s`, not `%s`" % [(house as Label3D).text if house != null else "nothing", named])
	# The House panel, as `beacon_of()` hands the Stake to the editor; each line built here from
	# the string table's rows, not through the panel's own helper.
	var headed := func(id: String) -> String:
		return Strings.text("beacon_holdfast", {"heading": Strings.text("beacon_heading", {"id": id}), "grade": Strings.text("holdfast_grade_unkeyed")})
	var push_study := [Strings.text("study_run", {"run": "3:12"}), Strings.text("study_log_online"), Strings.text("study_network_witnessed"), Strings.text("study_not_countersigned"), Strings.text("study_book_due"), Strings.text("study_challenges", {"count": 2}), Strings.text("study_bench", {"line": Strings.text("study_line_judgement"), "kept": "40", "loose": "5"})]
	var cases := [
		["b_00", "", [headed.call("b_00")] + push_study],
		["b_00", "Yours.", [headed.call("b_00"), "Yours."] + push_study],
		["b_01", "", [headed.call("b_01"), Strings.text("study_no_run"), Strings.text("study_log_offline"), Strings.text("study_network_unwitnessed"), Strings.text("study_push_only"), Strings.text("study_no_bench")]],
		["b_02", "", [headed.call("b_02"), Strings.text("study_run", {"run": "0:05"}), Strings.text("study_log_online"), Strings.text("study_network_unwitnessed"), Strings.text("study_countersigned"), Strings.text("study_book_not_yet"), Strings.text("study_challenges", {"count": 0}), Strings.text("study_bench", {"line": Strings.text("study_line_kin"), "kept": "0", "loose": "18446744073709551615"})]],
	]
	for one in cases:
		var panel := EditorPanel.beacon_panel(vista.beacon_of(one[0]), one[1])
		if panel != "\n".join(PackedStringArray(one[2])):
			failures.append("the study: %s's panel with `%s` says `%s`" % [one[0], one[1], panel])
	# The open panel follows the view: a mark against the book is said at the editor's next
	# frame, and its badge redrawn.
	editor._heading_id = "b_00"
	# The bridge's own sentence, which the editor's frame reads again from its state.
	var said_of := String(editor.bridge.editor_state().get("beacon_prose", ""))
	editor._heading_prose = said_of
	editor._draw_heading()
	var marked := in_push.duplicate(true)
	marked["book"] = "marked"
	vista.take_view(view.call(marked))
	vista.settle_markers()
	editor._process(0.0)
	var marked_panel := "\n".join(PackedStringArray(([headed.call("b_00"), said_of] if said_of != "" else [headed.call("b_00")]) + push_study)).replace(Strings.text("study_book_due"), Strings.text("study_book_marked"))
	if editor._beacon_label.text != marked_panel:
		failures.append("the study: the open panel says `%s` once there is a mark against the book" % editor._beacon_label.text)
	editor._heading_id = ""
	editor._heading_prose = ""
	var marked_drawn := "%s %s" % [vista.BOOK_COLOURS["marked"], snappedf(vista.HOLDFAST_LIFT + vista.BOOK_LIFT, 0.01)]
	var books: int = vista.marker_node("b_00").get_children().filter(func(child: Node) -> bool: return String(child.name).begins_with("Book")).size()
	if badge.call("b_00") != marked_drawn or books != 1:
		failures.append("the study: a marked book is drawn `%s` in %d badges, not `%s` in one" % [badge.call("b_00"), books, marked_drawn])
	vista.take_view(view.call({}))
	vista.settle_markers()
	if badge.call("b_00") != "" or not vista.study_of("b_00").is_empty() or vista.beacon_of("b_00").has("study"):
		failures.append("the study: a study the view dropped still draws `%s`" % badge.call("b_00"))
	if vista.book_badge("unnamed") != null:
		failures.append("the study: a book this build has no colour for is drawn")
	vista.take_view({"entities": []})
	vista.settle_markers()
	# A choice's locked value: greyed, its reason and its lock's kind its tooltip, never hidden,
	# each value's id its index, on a chip and in a setting's submenu (the held value locked).
	var reason := "needs the alg Clear blast"
	var tooltip := "%s\n%s" % [reason, Strings.text("lock_alg")]
	for row in ["", "menu_setting_value"]:
		var menu := PopupMenu.new()
		var locked_at := 1 if row == "" else 0
		var locked := PackedStringArray(["", ""])
		var locks := PackedStringArray(["", ""])
		locked[locked_at] = reason
		locks[locked_at] = "alg"
		EditorPanel.fill_choice(menu, {"values": PackedStringArray(["\"A\"", "\"B\""]), "titles": PackedStringArray(["a", "b"]), "locked": locked, "locks": locks, "value_json": "\"A\""}, row)
		var title := "b" if locked_at == 1 else "a"
		if row != "":
			title = Strings.text(row, {"value": title})
		var drawn := [menu.item_count, menu.get_item_id(0), menu.get_item_id(1), menu.is_item_checked(0), menu.is_item_disabled(locked_at), menu.is_item_disabled(1 - locked_at), menu.get_item_tooltip(locked_at), menu.get_item_text(locked_at)]
		if drawn != [2, 0, 1, true, true, false, tooltip, Strings.text("choice_locked", {"title": title})]:
			failures.append("the study: a locked choice in `%s` is drawn %s" % [row, drawn])
		menu.free()
	if Strings.locked_tooltip("from S6", "") != "from S6" or Strings.locked_tooltip("from S6", "stage") != "from S6\n" + Strings.text("lock_stage"):
		failures.append("the study: a lock's tooltip is `%s` and `%s`" % [Strings.locked_tooltip("from S6", ""), Strings.locked_tooltip("from S6", "stage")])


## A Stake's holdfast (S4's slice 2), drawn as the view sent it: the grade in force as a lit mark
## on every beacon, the hollow mark where a pressed grade was sent, the pip where `entered` is
## true; the heading says it in the string table's words; and Visit & change offers Vouch only
## where the pip was sent, its click sending one visit whose one row is the press.
## **A gun's danger area** (decisions-log item 307): a mortar the view sends a reach and a
## blast for is drawn as a sphere of the reach and a shell the blast further out, a core with the
## reach alone, and a structure the view sends none for with none; a reach the next view widens is
## redrawn as one area of the new size, and one it drops is taken away. A planned gun's area is
## three circles at the reach, three more at the reach and blast where its blueprint has a blast,
## and nothing without a reach, and Build's drawing of a planned mortar reaches as far as both.
## Install a rote's line says the grades a rote spares the seat's own units at, as sent, under the
## rote's title in the list.
func _check_a_guns_danger_area(editor: CanvasLayer, failures: Array[String]) -> void:
	var vista: Node3D = editor.vista
	var look := {"shape": "block", "x": 1, "y": 1, "z": 1}
	var mortar := func(extra: Dictionary) -> Dictionary:
		var entity := {"id": "s_mortar", "kind": "structure", "subtype": "mortar", "owner": vista.my_seat, "at": Vector3i(20, 20, 4), "title": "Mortar", "look": look}
		entity.merge(extra)
		return entity
	# Each part's width across, which a sphere of radius r spans as 2r.
	var widths := func(id: String) -> Dictionary:
		var out := {}
		var area: Node = vista.marker_node(id).get_node_or_null("Danger")
		if area != null:
			for part in area.get_children():
				out[String(part.name)] = snappedf((part as MeshInstance3D).mesh.get_aabb().size.x, 0.01)
		return out
	vista.take_view({"entities": [
		mortar.call({"reach": 40, "blast": 3}),
		{"id": "b_00", "kind": "beacon", "subtype": "", "owner": vista.my_seat, "at": Vector3i(40, 40, 4), "title": "Beacon", "grade": "unkeyed", "reach": 24},
		{"id": "s_gen", "kind": "structure", "subtype": "generator", "owner": vista.my_seat, "at": Vector3i(30, 20, 4), "title": "Generator", "look": look},
	]})
	vista.settle_markers()
	for drawn in [["s_mortar", [40, 3], {"Reach": 80.0, "Blast": 86.0}], ["b_00", [24, 0], {"Reach": 48.0}], ["s_gen", [0, 0], {}]]:
		var id := String(drawn[0])
		if vista.danger_of(id) != drawn[1] or widths.call(id) != drawn[2]:
			failures.append("%s's danger area is %s drawn %s across, not %s drawn %s across" % [id, vista.danger_of(id), widths.call(id), drawn[1], drawn[2]])
	vista.take_view({"entities": [mortar.call({"reach": 50, "blast": 3})]})
	vista.settle_markers()
	var areas: int = vista.marker_node("s_mortar").get_children().filter(func(child: Node) -> bool: return String(child.name).begins_with("Danger")).size()
	if vista.danger_of("s_mortar") != [50, 3] or areas != 1 or widths.call("s_mortar") != {"Reach": 100.0, "Blast": 106.0}:
		failures.append("a widened reach is drawn as %s in %d areas, %s across" % [vista.danger_of("s_mortar"), areas, widths.call("s_mortar")])
	vista.take_view({"entities": [mortar.call({})]})
	vista.settle_markers()
	if vista.danger_of("s_mortar") != [0, 0] or vista.marker_node("s_mortar").get_node_or_null("Danger") != null:
		failures.append("a reach the view dropped is still drawn: %s" % [vista.danger_of("s_mortar")])
	# The farthest point of an outline from `centre`.
	var farthest := func(mesh: ImmediateMesh, centre: Vector3) -> float:
		var most := 0.0
		for surface in mesh.get_surface_count():
			for point in (mesh.surface_get_arrays(surface)[Mesh.ARRAY_VERTEX] as PackedVector3Array):
				most = maxf(most, point.distance_to(centre))
		return snappedf(most, 0.01)
	for planned in [[40, 3, 2, 43.0], [24, null, 1, 24.0], [null, 3, 0, 0.0]]:
		var mesh := ImmediateMesh.new()
		vista.planned_danger(mesh, Vector3.ZERO, planned[0], planned[1])
		var points: int = 0 if mesh.get_surface_count() == 0 else (mesh.surface_get_arrays(0)[Mesh.ARRAY_VERTEX] as PackedVector3Array).size()
		if points != int(planned[2]) * 3 * vista.DANGER_SEGMENTS * 2 or farthest.call(mesh, Vector3.ZERO) != planned[3]:
			failures.append("a planned gun of reach %s and blast %s is drawn in %d points reaching %s, not %d radii of three circles reaching %s" % [planned[0], planned[1], points, farthest.call(mesh, Vector3.ZERO), planned[2], planned[3]])
	# Build's own drawing of a planned mortar, from the reach and blast its blueprint sends.
	var vocabulary: Dictionary = editor._vocabulary
	editor._vocabulary = {"blueprints": [{"name": "mortar", "reach": 40, "blast": 3}]}
	var at := Vector3i(12, 14, 6)
	editor._draw_build([{"step": 0, "blueprint": "mortar", "anchor": "voxel", "at": at, "has_box": false}])
	var reached: float = farthest.call(editor._build_boxes.mesh, editor._world(at))
	editor._vocabulary = vocabulary
	editor._draw_build([])
	if reached != 43.0:
		failures.append("Build draws a planned mortar reaching %s, not its reach and blast, 43" % reached)
	var Editor: GDScript = editor.get_script()
	for said in [
		[{"title": "Mortar, kin", "spares": ["vouched", "commissioned"]}, Strings.text("rote_spares", {"grades": "%s, %s" % [Strings.text("holdfast_grade_vouched"), Strings.text("holdfast_grade_commissioned")]})],
		[{"title": "Mortar, stand down", "spares": ["unkeyed", "vouched", "commissioned"]}, Strings.text("rote_spares_every")],
		[{"title": "Mortar, basic", "spares": []}, Strings.text("rote_spares_none")],
		[{"title": "Build"}, ""],
	]:
		if Editor.spares_text(said[0]) != said[1]:
			failures.append("Install a rote's line for %s is %s, not %s" % [said[0], Editor.spares_text(said[0]), said[1]])
		var row: Control = editor._entry(said[0], 0)
		var line: Label = row.get_node_or_null("Spares")
		var shown := "" if line == null else line.text
		row.free()
		if shown != said[1]:
			failures.append("Install a rote's list shows `%s` under %s, not `%s`" % [shown, said[0]["title"], said[1]])
	vista.take_view({"entities": []})
	vista.settle_markers()
	print("[client-check] a gun's danger area: reach and blast drawn as sent, a planned gun's circles, a rote's spares line")


func _check_a_stakes_holdfast(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	var vista: Node3D = editor.vista
	var beacon := func(id: String, owner: String, extra: Dictionary) -> Dictionary:
		var entity := {"id": id, "kind": "beacon", "subtype": "", "owner": owner, "at": Vector3i(40, 40, 30), "title": "Beacon"}
		entity.merge(extra)
		return entity
	vista.take_view({"entities": [
		beacon.call("b_00", vista.my_seat, {"grade": "unkeyed", "entered": true}),
		beacon.call("b_02", vista.my_seat, {"grade": "vouched"}),
		beacon.call("b_03", vista.my_seat, {"grade": "unkeyed", "pressed": "vouched", "entered": false}),
		beacon.call("e_09", "seat.9", {"grade": "vouched"}),
	]})
	vista.settle_markers()
	for drawn in [["b_00", ["Grade", "Pip"]], ["b_02", ["Grade"]], ["b_03", ["Grade", "Pressed"]], ["e_09", ["Grade"]]]:
		var marks: Node = vista.marker_node(String(drawn[0])).get_node_or_null("Holdfast")
		var names: Array = []
		if marks != null:
			for child in marks.get_children():
				names.append(String(child.name))
		if names != drawn[1]:
			failures.append("the holdfast: %s draws %s, not %s" % [drawn[0], names, drawn[1]])
	var heading := EditorPanel.beacon_heading({"id": "b_03", "grade": "unkeyed", "pressed": "vouched", "entered": false})
	var said := Strings.text("beacon_holdfast_not_entered", {"said": Strings.text("beacon_holdfast_pressed", {"said": Strings.text("beacon_holdfast", {"heading": Strings.text("beacon_heading", {"id": "b_03"}), "grade": Strings.text("holdfast_grade_unkeyed")}), "pressed": Strings.text("holdfast_grade_vouched")})})
	if heading != said:
		failures.append("the holdfast: the heading says `%s`, not `%s`" % [heading, said])
	if EditorPanel.beacon_heading({"id": "b_09"}) != Strings.text("beacon_heading", {"id": "b_09"}):
		failures.append("the holdfast: a beacon sent no grade is headed with words of one")
	# The click as the map makes it: the beacon as `vista.beacons()` lists it, holdfast keys and
	# all, through `_on_beacon_clicked`, which opens the menu and reads the pip.
	var listed := {}
	for one in vista.beacons():
		listed[String(one["id"])] = one
	if not listed.has("b_00") or listed["b_00"].get("entered", false) != true or listed["b_02"].has("entered") or String(listed["e_09"].get("grade", "")) != "vouched":
		failures.append("the holdfast: the beacons listed carry %s" % [listed])
		vista.take_view({"entities": []})
		return
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
	for id in ["b_02", "b_00"]:
		editor._on_beacon_clicked(listed[id], false, Vector2(10, 10))
		if not await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("beacon_detail", {}).get("id", "")) == id):
			failures.append("the holdfast: %s's detail never came" % id)
			editor.close_menu()
			vista.take_view({"entities": []})
			return
		editor._visit_drawn = ""
		editor._fill_visit_menu(bridge.editor_state())
		var offered: bool = editor._visit_menu.get_item_index(EditorPanel.ITEM_VOUCH) >= 0
		if offered != (id == "b_00"):
			failures.append("the holdfast: Vouch is %s on %s" % ["offered" if offered else "not offered", id])
		# The panel after the editor's own frames: the heading, then the gateway's sentence of this
		# beacon, never another's (M5's study4b).
		await get_tree().process_frame
		await get_tree().process_frame
		var prose := String(bridge.editor_state().get("beacon_prose", ""))
		if prose == "" or editor._beacon_label.text != EditorPanel.beacon_panel(listed[id], prose):
			failures.append("the holdfast: %s is headed `%s` with the prose `%s`" % [id, editor._beacon_label.text, prose])
	_patches.clear()
	editor._on_menu(EditorPanel.ITEM_VOUCH)
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
	var sent: Variant = JSON.parse_string(_patches[0]) if not _patches.is_empty() else null
	var row: Variant = null
	if sent is Array and sent.size() == 1:
		var value: Dictionary = sent[0].get("value", {})
		var rows: Array = value.get("interface", {}).get("rows", [])
		if JSON.stringify(value.get("interface", {}).get("beacon", {})) == JSON.stringify({"beacon_id": "b_00"}):
			row = rows[0] if rows.size() == 1 else null
	if not (row is Dictionary and JSON.stringify(row) == JSON.stringify({"press": {"kind": "VOUCH"}})):
		failures.append("the holdfast: Vouch sent %s, not one visit to b_00 whose one row is the press" % [_patches])
	# Once the text holds the vouch, the same pip offers no second one. This rig's gateway answers
	# a patch with the text unpatched, so the text the real gateway would answer is loaded here.
	bridge.editor_load(VOUCHED_TEXT.to_utf8_buffer())
	if not await _rig_until(bridge, func(state: Dictionary) -> bool: return (state.get("planned_vouches", []) as Array).has("b_00") and not state.get("busy", true)):
		failures.append("the holdfast: the text's vouch at b_00 was never read back")
	editor._on_beacon_clicked(listed["b_00"], false, Vector2(10, 10))
	editor._visit_drawn = ""
	editor._fill_visit_menu(bridge.editor_state())
	if editor._visit_menu.get_item_index(EditorPanel.ITEM_VOUCH) >= 0:
		failures.append("the holdfast: Vouch is offered again on b_00 once the text vouches there")
	editor.close_menu()
	bridge.editor_load(RIG_TEXT.to_utf8_buffer())
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not state.get("busy", true))
	vista.take_view({"entities": []})


## The roll and the network as drawn (S4's slice 3, cab4): a cable is a line between the two
## beacons it names, never a marker of its own, its first gap drawn where the view sent one; a
## unit's marks are carried as sent; Commission is offered on a Stake whose record holds a vouch
## and Strike on one whose record holds a commission, each by the grades the view sent; and
## Commission's click sends one visit to that Stake whose one row is the press.
func _check_the_roll_and_the_network(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	var vista: Node3D = editor.vista
	var beacon := func(id: String, x: int, extra: Dictionary) -> Dictionary:
		var entity := {"id": id, "kind": "beacon", "subtype": "", "owner": vista.my_seat, "at": Vector3i(x, 40, 30), "title": "Beacon"}
		entity.merge(extra)
		return entity
	vista.take_view({"entities": [
		beacon.call("b_00", 40, {"grade": "vouched"}),
		beacon.call("b_02", 50, {"grade": "commissioned"}),
		{"id": "u_1", "kind": "unit", "subtype": "drone", "owner": "seat.9", "at": Vector3i(45, 44, 30), "title": "Drone", "marked_by": ["b_02"]},
		{"id": "c_1", "kind": "cable", "subtype": "cable", "owner": vista.my_seat, "at": Vector3i(40, 40, 30), "title": "Cable", "cable_ends": ["b_00", "b_02"], "whole": false, "cut_at": Vector3i(44, 40, 29)},
	]})
	vista.settle_markers()
	if vista.marker_node("c_1") != null:
		failures.append("the network: a cable was drawn as a marker of its own")
	var cables: Array = vista.cables()
	if cables.size() != 1 or JSON.stringify(cables[0].get("ends", [])) != JSON.stringify(["b_00", "b_02"]) or cables[0].get("whole", true) != false or cables[0].get("cut_at") != Vector3i(44, 40, 29):
		failures.append("the network: the cables drawn are %s" % [cables])
	if JSON.stringify(vista.marked_by("u_1")) != JSON.stringify(["b_02"]):
		failures.append("the network: u_1 is marked by %s" % [vista.marked_by("u_1")])
	# Each line on its own: the cut cable's dashes with its cross, then the mark's dashes alone,
	# then a whole cable's one solid line (two points), or its ribbon where the view holds the
	# ground under it (the watch pass's W5c; `_check_a_cable_is_a_ribbon_over_the_ground`).
	var ends := [beacon.call("b_00", 40, {"grade": "vouched"}), beacon.call("b_02", 50, {"grade": "commissioned"})]
	var drawn_points := func(extra: Dictionary) -> int:
		var entities: Array = ends.duplicate()
		entities.append(extra)
		vista.take_view({"entities": entities})
		vista.settle_markers()
		vista._draw_links()
		return vista.link_points
	# Where the view holds the ground under the run, the cable is a ribbon (W5c) and draws no
	# straight line; where it holds none, the straight line as before.
	var ribbon: bool = vista.bridge.view_ground_line(Vector2i(40, 30), Vector2i(50, 30)).size() >= 2
	var cut: int = drawn_points.call({"id": "c_1", "kind": "cable", "subtype": "cable", "owner": vista.my_seat, "at": Vector3i(40, 40, 30), "title": "Cable", "cable_ends": ["b_00", "b_02"], "whole": false, "cut_at": Vector3i(44, 40, 30)})
	var marked: int = drawn_points.call({"id": "u_1", "kind": "unit", "subtype": "drone", "owner": "seat.9", "at": Vector3i(45, 44, 30), "title": "Drone", "marked_by": ["b_02"]})
	var solid: int = drawn_points.call({"id": "c_1", "kind": "cable", "subtype": "cable", "owner": vista.my_seat, "at": Vector3i(40, 40, 30), "title": "Cable", "cable_ends": ["b_00", "b_02"], "whole": true})
	var cut_ok := cut == 4 if ribbon else cut > 4
	var solid_ok := solid == 0 if ribbon else solid == 2
	if not cut_ok or marked < 2 or not solid_ok:
		failures.append("the network: the lines drawn hold %d points for a cut cable, %d for a mark and %d for a whole one" % [cut, marked, solid])
	vista.take_view({"entities": ends})
	vista.settle_markers()
	var listed := {}
	for one in vista.beacons():
		listed[String(one["id"])] = one
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
	for row in [["b_00", true, false], ["b_02", false, true]]:
		var id := String(row[0])
		editor._on_beacon_clicked(listed[id], false, Vector2(10, 10))
		if not await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("beacon_detail", {}).get("id", "")) == id):
			failures.append("the network: %s's detail never came" % id)
			editor.close_menu()
			vista.take_view({"entities": []})
			return
		editor._visit_drawn = ""
		editor._fill_visit_menu(bridge.editor_state())
		var commission: bool = editor._visit_menu.get_item_index(EditorPanel.ITEM_COMMISSION) >= 0
		var strike: bool = editor._visit_menu.get_item_index(EditorPanel.ITEM_STRIKE) >= 0
		if commission != bool(row[1]) or strike != bool(row[2]):
			failures.append("the network: on %s Commission is %s and Strike %s" % [id, commission, strike])
	editor._on_beacon_clicked(listed["b_00"], false, Vector2(10, 10))
	await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("beacon_detail", {}).get("id", "")) == "b_00")
	_patches.clear()
	editor._on_menu(EditorPanel.ITEM_COMMISSION)
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
	var sent: Variant = JSON.parse_string(_patches[0]) if not _patches.is_empty() else null
	var press: Variant = null
	if sent is Array and sent.size() == 1:
		var value: Dictionary = sent[0].get("value", {})
		var rows: Array = value.get("interface", {}).get("rows", [])
		if JSON.stringify(value.get("interface", {}).get("beacon", {})) == JSON.stringify({"beacon_id": "b_00"}):
			press = rows[0] if rows.size() == 1 else null
	if not (press is Dictionary and JSON.stringify(press) == JSON.stringify({"press": {"kind": "COMMISSION"}})):
		failures.append("the network: Commission sent %s, not one visit to b_00 whose one row is the press" % [_patches])
	# Once the text commissions b_00, Commission is not offered again there and Strike is. This
	# rig's gateway answers a patch with the text unpatched, so the text is loaded here.
	bridge.editor_load(COMMISSIONED_TEXT.to_utf8_buffer())
	if not await _rig_until(bridge, func(state: Dictionary) -> bool: return (state.get("planned_commissions", []) as Array).has("b_00") and not state.get("busy", true)):
		failures.append("the network: the text's commission at b_00 was never read back")
	editor._on_beacon_clicked(listed["b_00"], false, Vector2(10, 10))
	if not await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("beacon_detail", {}).get("id", "")) == "b_00" and not state.get("busy", true)):
		failures.append("the network: b_00's detail never came after the reload")
	editor._visit_drawn = ""
	editor._fill_visit_menu(bridge.editor_state())
	if editor._visit_menu.get_item_index(EditorPanel.ITEM_COMMISSION) >= 0 or editor._visit_menu.get_item_index(EditorPanel.ITEM_STRIKE) < 0:
		failures.append("the network: once the text commissions b_00, its menu offers Commission %s and Strike %s" % [editor._visit_menu.get_item_index(EditorPanel.ITEM_COMMISSION) >= 0, editor._visit_menu.get_item_index(EditorPanel.ITEM_STRIKE) >= 0])
	editor.close_menu()
	bridge.editor_load(RIG_TEXT.to_utf8_buffer())
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not state.get("busy", true))
	vista.take_view({"entities": []})
	vista._draw_links()


## A surety as drawn and written (M4's `sur4`): a guarantor's badge lit and a ward's hollow,
## each drawn from what the view sent, a dashed line from each guarantor the view names to its
## ward and none to a guarantor not drawn, and the heading's words for both; Underwrite offered
## on a Stake whose record holds a hand vouch and the view tells no pledge, never on a ward (its
## Vouched is no hand's, so Commission is not offered there either, while Vouch is) nor on a
## guarantor; its click sends one visit whose one row is the press; and once the text
## underwrites the Stake, no second Underwrite is offered there.
func _check_a_surety(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	var vista: Node3D = editor.vista
	var beacon := func(id: String, x: int, extra: Dictionary) -> Dictionary:
		var entity := {"id": id, "kind": "beacon", "subtype": "", "owner": vista.my_seat, "at": Vector3i(x, 40, 30), "title": "Beacon"}
		entity.merge(extra)
		return entity
	var plain: Dictionary = beacon.call("b_00", 40, {"grade": "vouched"})
	var ward: Dictionary = beacon.call("b_02", 50, {"grade": "vouched", "entered": true, "guarantors": ["b_03"]})
	var guarantor: Dictionary = beacon.call("b_03", 60, {"grade": "vouched", "underwritten": true})
	vista.take_view({"entities": [plain, ward, guarantor]})
	vista.settle_markers()
	for drawn in [["b_00", ["Grade"]], ["b_02", ["Grade", "Pip", "Ward"]], ["b_03", ["Grade", "Guarantor"]]]:
		var marks: Node = vista.marker_node(String(drawn[0])).get_node_or_null("Holdfast")
		var names: Array = []
		if marks != null:
			for child in marks.get_children():
				names.append(String(child.name))
		if names != drawn[1]:
			failures.append("the surety: %s draws %s, not %s" % [drawn[0], names, drawn[1]])
	vista._draw_links()
	var line: int = vista.link_points
	var lost: Dictionary = ward.duplicate()
	lost["guarantors"] = ["b_09"]
	vista.take_view({"entities": [plain, lost, guarantor]})
	vista.settle_markers()
	vista._draw_links()
	if line < 2 or vista.link_points != 0:
		failures.append("the surety: the line holds %d points to a guarantor drawn and %d to one not drawn" % [line, vista.link_points])
	var heading := EditorPanel.beacon_heading(ward)
	var said := Strings.text("beacon_holdfast_ward", {"said": Strings.text("beacon_holdfast_entered", {"said": Strings.text("beacon_holdfast", {"heading": Strings.text("beacon_heading", {"id": "b_02"}), "grade": Strings.text("holdfast_grade_vouched")})}), "guarantors": "b_03"})
	if heading != said:
		failures.append("the surety: the ward is headed `%s`, not `%s`" % [heading, said])
	var pledger := EditorPanel.beacon_heading(guarantor)
	var pledged_said := Strings.text("beacon_holdfast_guarantor", {"said": Strings.text("beacon_holdfast", {"heading": Strings.text("beacon_heading", {"id": "b_03"}), "grade": Strings.text("holdfast_grade_vouched")})})
	if pledger != pledged_said:
		failures.append("the surety: the guarantor is headed `%s`, not `%s`" % [pledger, pledged_said])
	vista.take_view({"entities": [plain, ward, guarantor]})
	vista.settle_markers()
	var listed := {}
	for one in vista.beacons():
		listed[String(one["id"])] = one
	if listed["b_03"].get("underwritten", false) != true or JSON.stringify(listed["b_02"].get("guarantors", [])) != JSON.stringify(["b_03"]):
		failures.append("the surety: the beacons listed carry %s" % [listed])
		vista.take_view({"entities": []})
		return
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
	# On the ward: Vouch, and neither Commission nor Underwrite; on the plain Stake, Underwrite.
	for row in [["b_02", true, false, false], ["b_00", false, true, true]]:
		var id := String(row[0])
		editor._on_beacon_clicked(listed[id], false, Vector2(10, 10))
		if not await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("beacon_detail", {}).get("id", "")) == id):
			failures.append("the surety: %s's detail never came" % id)
			editor.close_menu()
			vista.take_view({"entities": []})
			return
		editor._visit_drawn = ""
		editor._fill_visit_menu(bridge.editor_state())
		var offered := [EditorPanel.ITEM_VOUCH, EditorPanel.ITEM_COMMISSION, EditorPanel.ITEM_UNDERWRITE].map(func(item: int) -> bool: return editor._visit_menu.get_item_index(item) >= 0)
		if offered != [row[1], row[2], row[3]]:
			failures.append("the surety: on %s Vouch, Commission and Underwrite are offered %s" % [id, offered])
	_patches.clear()
	editor._on_menu(EditorPanel.ITEM_UNDERWRITE)
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
	var sent: Variant = JSON.parse_string(_patches[0]) if not _patches.is_empty() else null
	var press: Variant = null
	if sent is Array and sent.size() == 1:
		var value: Dictionary = sent[0].get("value", {})
		var rows: Array = value.get("interface", {}).get("rows", [])
		if JSON.stringify(value.get("interface", {}).get("beacon", {})) == JSON.stringify({"beacon_id": "b_00"}):
			press = rows[0] if rows.size() == 1 else null
	if not (press is Dictionary and JSON.stringify(press) == JSON.stringify({"press": {"kind": "UNDERWRITE"}})):
		failures.append("the surety: Underwrite sent %s, not one visit to b_00 whose one row is the press" % [_patches])
	# Once the text underwrites b_00, no second Underwrite is offered there; nor on a Stake the
	# view tells as a guarantor. This rig's gateway answers a patch with the text unpatched, so
	# the text is loaded here.
	bridge.editor_load(UNDERWRITTEN_TEXT.to_utf8_buffer())
	if not await _rig_until(bridge, func(state: Dictionary) -> bool: return (state.get("planned_underwrites", []) as Array).has("b_00") and not state.get("busy", true)):
		failures.append("the surety: the text's underwrite at b_00 was never read back")
	var pledged: Dictionary = listed["b_00"].duplicate()
	pledged["underwritten"] = true
	for told in [listed["b_00"], pledged]:
		editor._on_beacon_clicked(told, false, Vector2(10, 10))
		await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("beacon_detail", {}).get("id", "")) == "b_00" and not state.get("busy", true))
		editor._visit_drawn = ""
		editor._fill_visit_menu(bridge.editor_state())
		if editor._visit_menu.get_item_index(EditorPanel.ITEM_UNDERWRITE) >= 0:
			failures.append("the surety: Underwrite is offered again on b_00 told %s" % [told])
		bridge.editor_load(RIG_TEXT.to_utf8_buffer())
		await _rig_until(bridge, func(state: Dictionary) -> bool: return not state.get("busy", true))
	editor.close_menu()
	vista.take_view({"entities": []})
	vista._draw_links()


## **A seat's own things out of touch** (M7's `sense4-own`), from the shot's page through the
## bridge: each stands at its last report, under more ash at each step the page names, with an
## outline in the seat's colour and its age in words; the cut-off Stake keeps its glow and its
## panel says so; and nothing in touch changes. Then an age that grows within its step redraws the
## words alone, one that reaches the next step lays that step's ash on the same marker, and a page
## that says nothing of the news takes all of it away.
func _check_own_out_of_touch(vista: Node3D, failures: Array[String]) -> void:
	vista.configure()
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		vista.bridge.view_apply(line)
	vista.take_view({"entities": []})
	var page := FileAccess.get_file_as_string("res://fixtures/view_out_of_touch.jsonl")
	var view: Dictionary = vista.bridge.view_apply(page)
	vista.take_view(view)
	vista.settle_markers()
	var paint := func(id: String) -> StandardMaterial3D: return ((vista.marker_node(id).get_node("Body") as MeshInstance3D).mesh as PrimitiveMesh).material
	var own: Color = vista.OWN_COLOUR
	var last := 0.0
	for case in [["u_3", "fresh", "0:20"], ["u_4", "a_minute", "1:20"], ["u_5", "three_minutes", "3:40"], ["u_6", "older", "6:40"]]:
		var id: String = case[0]
		if vista.news_of(id) != {"last_report": {"step": case[1], "age": case[2]}}:
			failures.append("out of touch: %s's news is %s, not %s" % [id, vista.news_of(id), case])
			continue
		var share: float = vista.REPORT_ASH[case[1]]
		var words: Label3D = vista.marker_node(id).get_node("News/Words")
		var outline: MeshInstance3D = vista.marker_node(id).get_node("News/Outline")
		if share <= last or share >= 1.0 or not (paint.call(id) as StandardMaterial3D).albedo_color.is_equal_approx(own.lerp(vista.ASH_COLOUR, share)):
			failures.append("out of touch: %s at `%s` is not under more ash than the step before" % [id, case[1]])
		if words.text != "last report %s ago" % case[2] or (outline.material_override as StandardMaterial3D).albedo_color != own:
			failures.append("out of touch: %s says `%s`, or has no outline in its seat's colour" % [id, words.text])
		last = share
	# A structure as a unit is, at its own step.
	var sentry_words: Label3D = vista.marker_node("s_2").get_node("News/Words")
	if vista.news_of("s_2") != {"last_report": {"step": "three_minutes", "age": "3:40"}} or sentry_words.text != "last report 3:40 ago" or not vista.marker_node("s_2").has_node("News/Outline") or not (paint.call("s_2") as StandardMaterial3D).albedo_color.is_equal_approx(own.lerp(vista.ASH_COLOUR, vista.REPORT_ASH["three_minutes"])):
		failures.append("out of touch: the Sentry says `%s`, or is not under its step's ash" % sentry_words.text)
	# Where the page says each stands, and nowhere else.
	var count := 0
	for entity in view["entities"]:
		if entity["kind"] == "cable":
			continue
		count += 1
		var at: Vector3i = entity["at"]
		var feet: Vector3 = vista.marker_node(entity["id"]).position
		if Vector3i(int(floor(feet.x)), int(floor(feet.z)), int(round(feet.y))) != at:
			failures.append("out of touch: %s stands at %s, not at %s" % [entity["id"], feet, at])
		if not entity.has("last_report") and vista.marker_node(entity["id"]).has_node("News"):
			failures.append("out of touch: %s is in touch and drawn as if not" % entity["id"])
	if vista.marker_count() != count:
		failures.append("out of touch: %d markers for the page's %d things" % [vista.marker_count(), count])
	var post: StandardMaterial3D = paint.call("b_02")
	var lit: StandardMaterial3D = paint.call("b_01")
	if not post.emission_enabled or post.emission != lit.emission or post.emission_energy_multiplier != lit.emission_energy_multiplier or post.albedo_color != lit.albedo_color:
		failures.append("out of touch: the cut-off Stake's glow is not the one it had")
	var ash: MeshInstance3D = vista.marker_node("b_02").get_node_or_null("News/Ash")
	var tall := ((vista.marker_node("b_02").get_node("Body") as MeshInstance3D).mesh as BoxMesh).size.y
	if ash == null or not is_equal_approx((ash.mesh as BoxMesh).size.y, tall * float(vista.REPORT_ASH["three_minutes"])) or vista.ring_of("b_02") > 0:
		failures.append("out of touch: the cut-off Stake's post has no ash of its step, or a ring no view sent")
	var panel := EditorPanel.beacon_panel(vista.beacon_of("b_02"), "")
	if not panel.ends_with("; no word for 3:40") or "no word" in EditorPanel.beacon_panel(vista.beacon_of("b_01"), ""):
		failures.append("out of touch: the cut-off Stake's panel says `%s`" % panel)
	var kept: Node = vista.marker_node("u_4").get_node("News/Outline")
	vista.take_view(vista.bridge.view_apply(page.replace("\"last_report_age_ms\": 80000", "\"last_report_age_ms\": 81000")))
	if (vista.marker_node("u_4").get_node("News/Words") as Label3D).text != "last report 1:21 ago" or vista.marker_node("u_4").get_node("News/Outline") != kept:
		failures.append("out of touch: a report a second older is not drawn by its words alone")
	# The same markers a step on, as they are when time passes in a Push.
	var standing: Node = vista.marker_node("u_4")
	var aged := page.replace("\"last_report_age_ms\": 80000,\"age_step\": \"a_minute\"", "\"last_report_age_ms\": 180000,\"age_step\": \"three_minutes\"")
	aged = aged.replace("\"grade\": \"vouched\",\"last_report_age_ms\": 220000,\"age_step\": \"three_minutes\"", "\"grade\": \"vouched\",\"last_report_age_ms\": 360000,\"age_step\": \"older\"")
	vista.take_view(vista.bridge.view_apply(aged))
	if vista.marker_node("u_4") != standing or (standing.get_node("News/Words") as Label3D).text != "last report 3:00 ago" or not (paint.call("u_4") as StandardMaterial3D).albedo_color.is_equal_approx(own.lerp(vista.ASH_COLOUR, vista.REPORT_ASH["three_minutes"])):
		failures.append("out of touch: a standing drone a step older is not under that step's ash")
	ash = vista.marker_node("b_02").get_node("News/Ash")
	if not is_equal_approx((ash.mesh as BoxMesh).size.y, tall * float(vista.REPORT_ASH["older"])):
		failures.append("out of touch: the ash on a standing Stake a step older has not climbed its post")
	var found := RegEx.create_from_string(",\"last_report_age_ms\": [0-9]+,\"age_step\": \"[a-z_]+\"")
	vista.take_view(vista.bridge.view_apply(found.sub(page, "", true)))
	for id in ["u_3", "u_4", "u_5", "u_6", "s_2", "b_02"]:
		if vista.marker_node(id).has_node("News") or not vista.news_of(id).is_empty() or (id != "b_02" and (paint.call(id) as StandardMaterial3D).albedo_color != own):
			failures.append("out of touch: %s is back in touch and still drawn as if not" % id)
	vista.take_view({"entities": []})
	vista.settle_markers()
	print("[client-check] out of touch: four steps of ash, a cut-off Stake with its glow, each at its last report")


## **The units still out in a Lull** (M7's `sense4-own`): the panel shows the gateway's sentence
## of them as the briefing worded it, and nothing when it told none; and a unit the view says is
## still out stands where it is with its tag, in its own colour.
func _check_units_still_out(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("units_out", "")) != "")
	editor._draw_state(bridge.editor_state())
	if editor.units_out_text() != UNITS_OUT:
		failures.append("units still out: the panel says `%s`, not the gateway's `%s`" % [editor.units_out_text(), UNITS_OUT])
	editor._draw_units_out("")
	if editor.units_out_text() != "" or editor._units_out_box.visible:
		failures.append("units still out: the box stays with nothing to say")
	editor._draw_state(bridge.editor_state())
	var vista: Node3D = editor.vista
	var view := func(out: String) -> Dictionary: return vista.bridge.view_apply("{\"entities\":[{\"id\":\"u_3\",\"kind\":\"unit\",\"subtype\":\"mining_drone\",\"owner\":\"seat.0\",\"at\":{\"x\":42,\"y\":186,\"z\":30},\"title\":\"Mining drone\"%s}],\"next_cursor\":\"c9\",\"complete\":true,\"_status\":{\"phase\":\"lull\",\"phase_remaining_ms\":180000,\"round\":2}}" % out)
	vista.take_view(view.call(",\"out_ms\":41000"))
	vista.settle_markers()
	var unit: Node3D = vista.marker_node("u_3")
	var paint: StandardMaterial3D = ((unit.get_node("Body") as MeshInstance3D).mesh as PrimitiveMesh).material
	if not unit.has_node("News/Words") or (unit.get_node("News/Words") as Label3D).text != Strings.text("report_still_out") or unit.get_node("News").get_child_count() != 1 or paint.albedo_color != vista.OWN_COLOUR or unit.position != Vector3(42.5, 30.0, 186.5):
		failures.append("units still out: the unit is not drawn as it stands, at %s, with its tag alone" % unit.position)
	vista.take_view(view.call(""))
	if vista.marker_node("u_3").has_node("News"):
		failures.append("units still out: the tag stays once the unit has reported")
	vista.take_view({"entities": []})
	vista.settle_markers()
	print("[client-check] units still out: `%s`, and the unit's tag" % UNITS_OUT)


## **The test switch** (M7's `sense4-own`), in the real lobby: there is no button, no banner and no
## request while the view says the match has none; a press asks the gateway and changes nothing
## drawn; the button, the banner and the white dashed outlines follow the view that says it is on,
## in a Push alone, and the banner stands for as long as the outlines do; and a match let go takes
## the button away.
func _check_the_test_switch(failures: Array[String]) -> void:
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	var bridge: Node = lobby.vista.bridge
	var vista: Node3D = lobby.vista
	var button: Button = lobby._test_view_button
	await _rig_begin(bridge)
	var asked := func() -> Array:
		var out := []
		for frame in bridge.watch_outbox():
			var request: Dictionary = JSON.parse_string(String(frame[1]))
			if request.get("method", "") == "set_unreported_view":
				out.append(request["params"])
			bridge.watch_receive(int(frame[0]), _answer(String(frame[1]), ""))
		return out
	# A press as the engine makes one: a toggle turns, then says it was pressed.
	var press := func() -> void:
		button.set_pressed_no_signal(not button.button_pressed)
		button.pressed.emit()
	var ground: Dictionary = {}
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		ground = bridge.view_apply(line)
	lobby._on_received({"view": ground, "phase_changed": true, "phase": "push", "events": []})
	if button.visible or lobby._banner.visible or bridge.watch_command("test_view", 1) or not (asked.call() as Array).is_empty():
		failures.append("the test switch: it is offered, or asked for, where the view says there is none")
	var on := FileAccess.get_file_as_string("res://fixtures/view_test_switch.jsonl")
	var off := on.replace("\"unreported_view_on\": true", "\"unreported_view_on\": false").replace(",\"unreported\": true", "")
	lobby._on_received({"view": bridge.view_apply(off), "events": []})
	if not button.visible or button.button_pressed or lobby._banner.visible:
		failures.append("the test switch: a view that says it is off draws the button %s, down %s, the banner %s" % [button.visible, button.button_pressed, lobby._banner.visible])
	press.call()
	var sent: Array = asked.call()
	if sent != [{"on": true}] or button.button_pressed or lobby._banner.visible:
		failures.append("the test switch: a press sent %s, and what is drawn follows the press and not the view" % [sent])
	lobby._on_received({"view": bridge.view_apply(on), "events": []})
	vista.settle_markers()
	if not button.button_pressed or not lobby._banner.visible or lobby._banner.text != Strings.text("lobby_test_view_banner"):
		failures.append("the test switch: a view that says it is on draws no banner")
	var outlined := ["b_01", "b_02", "u_1", "u_2", "u_3", "u_7", "u_8", "s_1", "s_3"].filter(func(id: String) -> bool: return vista.marker_node(id).has_node("News/Untold") and (vista.marker_node(id).get_node("News/Words") as Label3D).text == Strings.text("report_untold"))
	if outlined != ["b_02", "u_3", "u_7", "s_3"] or vista.untold_cables() != ["c_1"]:
		failures.append("the test switch: the untold things drawn are %s and %s" % [outlined, vista.untold_cables()])
	for id in outlined:
		# Whole edges would be one dash each, twelve in all; a dash is two strips of two triangles.
		var dashes := (vista.marker_node(id).get_node("News/Untold") as MeshInstance3D).mesh as ArrayMesh
		var fill := dashes.surface_get_material(0) as StandardMaterial3D
		if dashes.surface_get_array_len(0) <= 12 * 12 or fill.albedo_color != Color.WHITE:
			failures.append("the test switch: %s's outline is not dashed, or not white" % id)
	# The cable's tag is over its cut, which the page puts off its middle.
	var tag: Vector3 = (vista._cable_tags["c_1"] as Node3D).position
	if not is_equal_approx(tag.x, 28.5) or not is_equal_approx(tag.z, 197.5):
		failures.append("the test switch: the untold cable's tag is at %s, not over its cut" % tag)
	vista._draw_links()
	var white := 0
	for colour in (vista._links.mesh as ImmediateMesh).surface_get_arrays(0)[Mesh.ARRAY_COLOR]:
		if colour == vista.UNTOLD_COLOUR:
			white += 1
	if white <= 2:
		failures.append("the test switch: the untold cable has no white dashes")
	# The Push ends: the outlines are drawn until the recap's own view, and so is the banner.
	lobby._on_received({"phase_changed": true, "phase": "recap", "events": []})
	if not lobby._banner.visible or not vista.marker_node("u_7").has_node("News/Untold"):
		failures.append("the test switch: its banner and its outlines do not leave together")
	lobby._on_received({"view": bridge.view_apply(on.replace(",\"unreported\": true", "").replace("\"phase\": \"push\"", "\"phase\": \"recap\"")), "events": []})
	if lobby._banner.visible or not button.button_pressed or vista.marker_node("u_7").has_node("News"):
		failures.append("the test switch: its banner stands outside a Push")
	lobby._on_received({"phase_changed": true, "phase": "push", "events": []})
	lobby._on_received({"view": bridge.view_apply(on), "events": []})
	# A first page that says it is off turns the button; the list drawn is still the last one's.
	lobby._on_received({"view": bridge.view_apply("{\"next_cursor\":\"p2\",\"unreported_view_available\":true,\"_status\":{\"phase\":\"push\",\"round\":2}}"), "events": []})
	if button.button_pressed or not lobby._banner.visible or not vista.marker_node("u_7").has_node("News/Untold"):
		failures.append("the test switch: its banner leaves before the outlines, over a view of two pages")
	lobby._on_received({"view": bridge.view_apply(on), "events": []})
	press.call()
	sent = asked.call()
	if sent != [{"on": false}]:
		failures.append("the test switch: a press while it is on sent %s" % [sent])
	lobby._on_received({"view": bridge.view_apply(off), "events": []})
	vista._draw_links()
	if button.button_pressed or lobby._banner.visible or vista.marker_node("u_7").has_node("News") or not vista.untold_cables().is_empty():
		failures.append("the test switch: off again, its banner or an outline stays")
	lobby._on_received({"view": bridge.view_apply(on), "events": []})
	lobby._offer_chooser(false)
	if button.visible or not lobby._banner.visible:
		failures.append("the test switch: a match let go leaves its button, or its last view with no banner")
	lobby.queue_free()
	await get_tree().process_frame
	print("[client-check] the test switch: offered, drawn and turned as the view says")


## The points of the lines `vista` draws between things in `colour`, with the marks' pulse at `pulse`.
## A colour read back is rounded to a byte.
func _line_points(vista: Node3D, colour: Color, pulse: float) -> Array:
	vista._pulse = pulse
	vista._draw_links()
	var mesh: ImmediateMesh = vista._links.mesh
	if mesh.get_surface_count() == 0:
		return []
	var arrays := mesh.surface_get_arrays(0)
	var out := []
	for index in arrays[Mesh.ARRAY_VERTEX].size():
		var got: Color = arrays[Mesh.ARRAY_COLOR][index]
		if absf(got.r - colour.r) + absf(got.g - colour.g) + absf(got.b - colour.b) + absf(got.a - colour.a) < 0.02:
			out.append(arrays[Mesh.ARRAY_VERTEX][index])
	return out


## Where the one line of `label` lies in the label's own plane, from its foot to its head, in voxels.
func _label_rows(label: Label3D) -> Vector2:
	var font := label.font if label.font != null else ThemeDB.fallback_font
	var half := font.get_height(label.font_size) * 0.5
	return Vector2(label.offset.y - half, label.offset.y + half) * label.pixel_size


## **What a seat remembers of the others** (M7's `sense4-seen`), from the shots' pages through the
## bridge: each contact stands where it was last seen, in its kind's shape inside an outline in its
## owner's colour, under more ash at each step the page names, with its ages in words, both where the
## page tells both. A step changes the look; an age a day older changes the words alone; a contact is
## drawn once, whatever changes, and as a marker again when it is seen. An unconfirmed one, remembered
## or in sight, is hollow with the word over it, and solid again without. Then the editor's: a gun and
## a Stake the briefing remembers have the same look, are hidden where the view remembers them too, and
## keep their click either way.
func _check_last_sightings(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	var vista: Node3D = editor.vista
	editor._draw_remembered([])
	editor._draw_remembered_stakes([])
	var page := FileAccess.get_file_as_string("res://fixtures/view_last_sightings.jsonl")
	var show := func(text: String) -> void:
		vista.take_view(vista.bridge.view_apply(text))
		vista.settle_markers()
	var body := func(id: String) -> MeshInstance3D: return vista.remembered_node(id).get_node("Body")
	var paint := func(id: String) -> StandardMaterial3D: return ((body.call(id) as MeshInstance3D).mesh as PrimitiveMesh).material
	var words := func(id: String) -> String: return (vista.remembered_node(id).get_node("Words") as Label3D).text
	# Every figure standing under the vista that is no marker: one a remembered contact.
	var figures := func() -> int: return vista._holder.get_children().filter(func(one: Node) -> bool: return one.has_node("Words") and not one.is_queued_for_deletion()).size()
	show.call(page)
	var enemy: Color = vista.OTHER_COLOUR
	var last := 0.0
	for case in [["u_21", "fresh", "Raider, seen 0:20 ago"], ["u_22", "a_minute", "Raider, seen 1:20 ago"], ["u_23", "three_minutes", "Raider, seen 3:40 ago, told 1:00 ago"], ["u_24", "older", "Raider, seen 6:40 ago"], ["u_25", "a_minute", "Commander, seen 2:10 ago"], ["s_31", "three_minutes", "Mortar, seen 4:00 ago, told 1:00 ago"], ["v_1", "older", "Stake, seen 6:20 ago"]]:
		var id: String = case[0]
		if vista.remembered_node(id) == null or vista.remembered_rows()[id]["step"] != case[1]:
			failures.append("last sightings: %s is not drawn, or not at `%s`" % [id, case[1]])
			return
		var share: float = vista.REPORT_ASH[case[1]]
		var outline := vista.remembered_node(id).get_node_or_null("Outline") as MeshInstance3D
		if not (paint.call(id) as StandardMaterial3D).albedo_color.is_equal_approx(enemy.lerp(vista.ASH_COLOUR, share)) or (paint.call(id) as StandardMaterial3D).emission_enabled or (id in ["u_21", "u_22", "u_23", "u_24"] and share <= last) or share >= 1.0:
			failures.append("last sightings: %s at `%s` is not under its step's ash" % [id, case[1]])
		if outline == null or (outline.material_override as StandardMaterial3D).albedo_color != enemy or words.call(id) != case[2]:
			failures.append("last sightings: %s says `%s`, or has no outline in its owner's colour" % [id, words.call(id)])
		last = share
	var stands: Vector3 = vista.remembered_node("u_23").position
	if stands != Vector3(42.5, 30.0, 196.5) or not (body.call("s_31") as MeshInstance3D).mesh is CylinderMesh or ((body.call("u_25") as MeshInstance3D).mesh as BoxMesh).size != ((vista.marker_node("u_1").get_node("Body") as MeshInstance3D).mesh as BoxMesh).size or ((body.call("v_1") as MeshInstance3D).mesh as BoxMesh).size != ((vista.marker_node("b_01").get_node("Body") as MeshInstance3D).mesh as BoxMesh).size:
		failures.append("last sightings: a contact stands at %s, or a mortar, a commander or a Stake has not its own shape" % stands)
	if vista.marker_count() != 3 or figures.call() != 7 or not vista.beacons().filter(func(one: Dictionary) -> bool: return one["owner"] != vista.my_seat).is_empty() or not vista.structures().is_empty():
		failures.append("last sightings: %d figures and %d markers, or a memory is listed as in sight" % [figures.call(), vista.marker_count()])
	var kept: Node = vista.remembered_node("u_22")
	show.call(page.replace("\"seen_age_ms\": 80000", "\"seen_age_ms\": 86480000"))
	if vista.remembered_node("u_22") != kept or words.call("u_22") != "Raider, seen 1441:20 ago" or figures.call() != 7:
		failures.append("last sightings: a contact a day older is not drawn by its words alone: `%s`" % words.call("u_22"))
	show.call(page.replace("\"seen_age_ms\": 80000,\"age_step\": \"a_minute\"", "\"seen_age_ms\": 300000,\"age_step\": \"older\""))
	if not (paint.call("u_22") as StandardMaterial3D).albedo_color.is_equal_approx(enemy.lerp(vista.ASH_COLOUR, vista.REPORT_ASH["older"])) or figures.call() != 7:
		failures.append("last sightings: a contact two steps older has not that step's ash, or is drawn %d times over" % (figures.call() - 6))
	show.call(page)
	show.call(page.replace("{\"x\": 42,\"y\": 190", "{\"x\": 45,\"y\": 191"))
	if vista.remembered_node("u_22").position != Vector3(45.5, 30.0, 191.5) or figures.call() != 7:
		failures.append("last sightings: a contact last seen at another place stands at %s, or is drawn %d times over" % [vista.remembered_node("u_22").position, figures.call() - 6])
	# A recap names no Stake either: the next Lull does.
	show.call(page.replace("\"phase\": \"push\"", "\"phase\": \"recap\""))
	if words.call("v_1") != "Stake, last seen 6:20 ago":
		failures.append("last sightings: a recap calls a Stake `%s`" % words.call("v_1"))
	# Seen again: a row that leaves the memories for the things in sight.
	var row := RegEx.create_from_string("[{]\"id\": \"u_21\".*?\"age_step\": \"fresh\"[}],").search(page).get_string()
	var again := page.replace(row, "").replace("\"entities\": [", "\"entities\": [{\"id\": \"u_21\",\"kind\": \"unit\",\"subtype\": \"raider\",\"owner\": \"seat.1\",\"at\": {\"x\": 42,\"y\": 184,\"z\": 30},\"title\": \"Raider\"},")
	show.call(again)
	if vista.marker_node("u_21") == null or vista.remembered_node("u_21") != null or figures.call() != 6:
		failures.append("last sightings: a contact seen again is drawn as a memory too, or not at all")
	# A Lull's page of unconfirmed contacts beside trusted ones.
	var lull := FileAccess.get_file_as_string("res://fixtures/view_unconfirmed.jsonl")
	show.call(lull)
	for case in [["u_44", "Raider, last seen 0:45 ago, told 0:15 ago"], ["s_45", "Mortar, last seen 1:40 ago"], ["e_03", "Stake e_03, last seen 4:00 ago, told 1:00 ago"]]:
		var node: Node3D = vista.remembered_node(case[0])
		var frame := node.get_node_or_null("Hollow") as MeshInstance3D
		var tag := node.get_node_or_null("Unconfirmed") as Label3D
		if frame == null or (frame.mesh.surface_get_material(0) as StandardMaterial3D).albedo_color != enemy or node.get_node("Body").visible or node.has_node("Outline") or tag == null or tag.text != "unconfirmed" or words.call(case[0]) != case[1]:
			failures.append("last sightings: %s is not hollow in its owner's colour with the word, or says `%s`" % [case[0], words.call(case[0])])
			continue
		# Both labels turn to the camera about one place, so apart in their own plane is apart from
		# every angle.
		var under: Vector2 = _label_rows(node.get_node("Words"))
		var over: Vector2 = _label_rows(tag)
		if tag.position != (node.get_node("Words") as Label3D).position or over.x <= under.y or under.y <= under.x:
			failures.append("last sightings: %s's word spans %s and the ages under it %s" % [case[0], over, under])
	var trusted: Node3D = vista.remembered_node("u_43")
	if trusted.has_node("Hollow") or trusted.has_node("Unconfirmed") or not trusted.get_node("Body").visible or words.call("u_43") != "Raider, last seen 0:45 ago" or not vista.marker_node("u_42").has_node("Hollow") or vista.marker_node("s_41").has_node("Hollow"):
		failures.append("last sightings: a trusted contact is drawn as an unconfirmed one, or one in sight is not")
	# In sight, the word stands over a structure's name and over another mark, and by itself over a bar.
	show.call(lull.replace("\"title\": \"Generator\",\"marked_by\"", "\"unconfirmed\": true,\"title\": \"Generator\",\"marked_by\""))
	var generator: Node3D = vista.marker_node("s_41")
	var at_name: float = generator.get_node("Tampering").position.y - (generator.get_node("Name") as Node3D).position.y
	var beside_doubt: Label3D = vista._tampering({"in_doubt": true, "unconfirmed": true}, false).get_node("Unconfirmed")
	if at_name < 0.0 or _label_rows(generator.get_node("Tampering/Unconfirmed")).x <= _label_rows(generator.get_node("Name")).y or beside_doubt.offset.y <= 0.0 or (vista.marker_node("u_42").get_node("Tampering/Unconfirmed") as Label3D).offset.y != 0.0:
		failures.append("last sightings: the word over a contact in sight is not clear of its name or of another mark, or floats over a contact with neither")
	(beside_doubt.get_parent() as Node).free()
	show.call(lull.replace(",\"unconfirmed\": true", ""))
	if vista.remembered_node("u_44").has_node("Hollow") or not vista.remembered_node("u_44").get_node("Body").visible or vista.marker_node("u_42").has_node("Hollow") or not vista.marker_node("u_42").get_node("Body").visible:
		failures.append("last sightings: a contact no longer unconfirmed is still hollow")
	# The briefing tells two of them too, and the view may tell them after it does.
	var gun := {"owner": "seat.1", "machine": "mortar", "at": Vector3i(39, 212, 30), "seen": "1:40", "step": "a_minute", "unconfirmed": true}
	var stake := {"owner": "seat.1", "name": "e_03", "at": Vector3i(27, 200, 30), "seen": "4:00", "told": "1:00", "step": "three_minutes", "unconfirmed": true}
	var alone := {"owner": "seat.1", "machine": "sentry", "at": Vector3i(20, 190, 30), "seen": "3:20", "step": "three_minutes"}
	show.call(lull.replace("\"id\": \"e_03\"", "\"id\": \"e_04\"").replace("{\"x\": 27,\"y\": 200", "{\"x\": 27,\"y\": 230").replace("{\"x\": 39,\"y\": 212", "{\"x\": 39,\"y\": 230"))
	# The editor's own frame, which draws the bridge's lists again where they changed.
	editor._process(0.0)
	editor._draw_remembered([gun, alone])
	editor._draw_remembered_stakes([stake])
	var guns: Array = editor._remembered_marks.get_children()
	var post: Node3D = editor._remembered_stake_marks.get_child(0)
	var sentry_paint: StandardMaterial3D = (((guns[1] as Node3D).get_node("Body") as MeshInstance3D).mesh as BoxMesh).material
	if not guns[0].visible or not post.visible or not post.has_node("Hollow") or (post.get_node("Words") as Label3D).text != "Stake e_03, last seen 4:00 ago, told 1:00 ago" or (guns[0].get_node("Words") as Label3D).text != "Mortar, last seen 1:40 ago":
		failures.append("last sightings: a memory of the briefing's the view does not tell is not drawn in the same look and words")
	if not sentry_paint.albedo_color.is_equal_approx(enemy.lerp(vista.ASH_COLOUR, vista.REPORT_ASH["three_minutes"])) or not guns[1].has_node("Outline"):
		failures.append("last sightings: a gun the briefing alone remembers is not under its step's ash inside an outline")
	var camera: Camera3D = vista.rig.camera
	var rig: Node3D = vista.rig
	var looked := [rig.focus, rig.distance]
	var look_at := func(focus: Vector3, distance: float) -> void:
		rig.focus = focus
		rig.distance = distance
		rig._place()
	var middle := func(figure: Node3D) -> Vector2: return camera.unproject_position((figure.get_node("Body") as Node3D).global_position)
	var picked := func(at: Vector2) -> Vector3i: return editor._enemy_gun_under(camera, at).get("at", Vector3i.ZERO)
	look_at.call(Vector3(33.0, 30.0, 200.0), 48.0)
	if picked.call(middle.call(post)) != stake["at"] or picked.call(middle.call(guns[0])) != gun["at"]:
		failures.append("last sightings: a click on a gun or a Stake the briefing alone remembers is not taken")
	show.call(lull)
	editor._process(0.0)
	if editor._remembered_marks.get_children() != guns or guns[0].visible or post.visible or not guns[1].visible:
		failures.append("last sightings: a contact the view and the briefing both remember is drawn twice, or one the briefing alone does is hidden")
	if picked.call(middle.call(vista.remembered_node("e_03"))) != stake["at"]:
		failures.append("last sightings: a click on a remembered Stake the view draws is not taken")
	# So near that the mortar's own middle and the hidden box's are two places to click.
	look_at.call(Vector3(39.5, 30.0, 212.5), 12.0)
	var on_mortar: Vector2 = middle.call(vista.remembered_node("s_45"))
	if on_mortar.distance_to(middle.call(guns[0])) <= editor.PICK_PIXELS or picked.call(on_mortar) != gun["at"]:
		failures.append("last sightings: a click on the mortar the view draws is not taken, or is no nearer it than the hidden box")
	# The briefing's list drawn again while the view tells the gun is hidden as it is drawn.
	editor._draw_remembered([])
	editor._draw_remembered([gun, alone])
	guns = editor._remembered_marks.get_children()
	if guns[0].visible or not guns[1].visible:
		failures.append("last sightings: a gun the view tells is drawn twice when the briefing's list is drawn again")
	# A unit there, and another seat's mortar, are not the briefing's gun.
	show.call(lull.replace("\"subtype\": \"mortar\",\"owner\": \"seat.1\"", "\"subtype\": \"mortar\",\"owner\": \"seat.2\"").replace("{\"x\": 42,\"y\": 192", "{\"x\": 39,\"y\": 212"))
	editor._process(0.0)
	if vista.remembered_rows()["u_43"]["at"] != gun["at"] or vista.remembered_rows()["s_45"]["owner"] != "seat.2" or not guns[0].visible or post.visible:
		failures.append("last sightings: the briefing's gun is hidden by a unit or by another seat's gun at its place")
	rig.focus = looked[0]
	rig.distance = looked[1]
	rig._place()
	editor._draw_remembered(bridge.editor_state().get("remembered_guns", []))
	editor._draw_remembered_stakes(bridge.editor_state().get("remembered_stakes", []))
	vista.take_view({"entities": []})
	vista.settle_markers()
	if figures.call() != 0:
		failures.append("last sightings: a contact the view stopped sending is still drawn")
	print("[client-check] last sightings: four steps of ash by the step sent, both ages, unconfirmed hollow, each contact once")


## **A marked building or Stake has the mark line a unit has** (M7's `sense4-seen`), in sight or
## remembered: dashes from the top of the Stake that marked it, running, or fainter and still where
## the view calls it unconfirmed.
func _check_a_marked_building(vista: Node3D, failures: Array[String]) -> void:
	var lull := FileAccess.get_file_as_string("res://fixtures/view_unconfirmed.jsonl")
	vista.take_view(vista.bridge.view_apply(lull))
	vista.settle_markers()
	var top: Vector3 = vista.marker_node("b_01").position + Vector3(0.0, vista.MARK_FROM_LIFT, 0.0)
	# How many of `points` lie on the line to each of `ends`, and how many on none of them.
	var on := func(points: Array, ends: Array) -> Array:
		var out := ends.map(func(_end: Vector3) -> int: return 0) + [0]
		for point in points:
			var found := ends.find_custom(func(end: Vector3) -> bool: return Geometry3D.get_closest_point_to_segment(point, top, end).distance_to(point) < 0.01)
			out[found] += 1
		return out
	var lift := Vector3(0.0, vista.MARK_TO_LIFT, 0.0)
	var buildings := [vista.marker_node("s_41").position + lift, vista.remembered_node("s_46").position + lift]
	var counts: Array = on.call(_line_points(vista, vista.MARK_LINE_COLOUR, 0.0), buildings)
	if counts[0] == 0 or counts[1] == 0 or counts[2] != 0 or _line_points(vista, vista.MARK_LINE_COLOUR, 0.0) == _line_points(vista, vista.MARK_LINE_COLOUR, vista.DASH):
		failures.append("a marked building: the marks' points on the lines to the one in sight, the remembered one and neither are %s, or the dashes do not run" % [counts])
	# A Stake in sight as well, and a remembered row that is unconfirmed.
	var marked := lull.replace("\"title\": \"Generator\",\"look\"", "\"unconfirmed\": true,\"title\": \"Generator\",\"look\"").replace("\"entities\": [", "\"entities\": [{\"id\": \"e_05\",\"kind\": \"beacon\",\"subtype\": \"\",\"owner\": \"seat.1\",\"at\": {\"x\": 20,\"y\": 190,\"z\": 30},\"title\": \"Beacon\",\"grade\": \"unkeyed\",\"marked_by\": [\"b_01\"]},")
	vista.take_view(vista.bridge.view_apply(marked))
	vista.settle_markers()
	var ends := [vista.marker_node("e_05").position + lift, vista.marker_node("s_41").position + lift]
	counts = on.call(_line_points(vista, vista.MARK_LINE_COLOUR, 0.0), ends)
	var still: Array = _line_points(vista, vista.UNCONFIRMED_LINE_COLOUR, 0.0)
	var faint: Array = on.call(still, [vista.remembered_node("s_46").position + lift, vista.marker_node("u_42").position + lift])
	if counts[0] == 0 or counts[1] == 0 or counts[2] != 0 or faint[0] == 0 or faint[1] == 0 or faint[2] != 0 or still != _line_points(vista, vista.UNCONFIRMED_LINE_COLOUR, vista.DASH):
		failures.append("a marked building: a marked Stake has no line (%s), or an unconfirmed building's is not fainter and still (%s)" % [counts, faint])
	vista.take_view({"entities": []})
	vista.settle_markers()
	vista._draw_links()
	print("[client-check] a marked building: a line to each marked building and Stake, in sight or remembered")


## **Tampering, drawn and asked for** (M6's `tamp4b`). The gateway's own pages through the bridge:
## a commander's work with its clock, a Stake in doubt, a stripped Sentry, an unconfirmed contact.
## Then each drawn: the marks over each thing, the stripped gun's name, the panel's words, the work's
## line and an unconfirmed contact's still mark lines, all taken away when the view stops saying so.
## Then the clicks: an enemy gun offers both strips and a Stake one, a generator none, each asking
## `compose_tamper` for its column; a remembered gun is drawn in the Lull and offers them too; and a
## scan is offered once and writes one press.
func _check_tampering(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	var vista: Node3D = editor.vista
	vista.configure()
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		vista.bridge.view_apply(line)
	var told := []
	for line in FileAccess.get_file_as_string("res://fixtures/view_tamper.jsonl").split("\n", false):
		var said := {}
		for entity in vista.bridge.view_apply(line).get("entities", []):
			var words := {}
			for key in ["in_doubt", "stripped", "unconfirmed", "hand_work"]:
				if entity.has(key):
					words[key] = entity[key]
			if not words.is_empty():
				said[String(entity["id"])] = words
		told.append(said)
	var work := {"stake": "e_01", "at": Vector3i(363, 359, 29), "working": true, "left": "0:07", "title": "Stripping a Sentry"}
	var wanted := [{"u_1": {"hand_work": work}}, {"b_00": {"in_doubt": true}, "s_1": {"stripped": true}}, {"b_00": {"in_doubt": true}, "u_5": {"unconfirmed": true}}]
	if told != wanted:
		failures.append("tampering: the bridge hands over %s, not %s" % [told, wanted])
	var tower := {"shape": "tower", "x": 1, "y": 1, "z": 1}
	var about := work.duplicate()
	about["at"] = Vector3i(60, 40, 30)
	var view := func(tampered: bool) -> Dictionary:
		var core := {"id": "b_00", "kind": "beacon", "subtype": "", "owner": vista.my_seat, "at": Vector3i(40, 40, 30), "title": "Beacon", "grade": "vouched"}
		var gun := {"id": "s_1", "kind": "structure", "subtype": "sentry", "owner": vista.my_seat, "at": Vector3i(44, 40, 30), "title": "Sentry", "look": tower, "yaw": 0.0, "arc": 16}
		var contact := {"id": "u_5", "kind": "unit", "subtype": "drone", "owner": "seat.9", "at": Vector3i(48, 40, 30), "title": "Drone", "marked_by": ["b_00"]}
		var commander := {"id": "u_1", "kind": "unit", "subtype": "commander", "owner": vista.my_seat, "at": Vector3i(52, 40, 30), "title": "Commander"}
		if tampered:
			core.merge({"in_doubt": true, "stripped": true})
			gun["stripped"] = true
			contact["unconfirmed"] = true
			commander["hand_work"] = about
		return {"entities": [core, gun, contact, commander]}
	var marks := func(id: String) -> Dictionary:
		var out := {}
		var drawn: Node = vista.marker_node(id).get_node_or_null("Tampering")
		if drawn != null:
			for mark in drawn.get_children():
				out[String(mark.name)] = (mark as Label3D).text
		return out
	var named := func() -> String: return (vista.marker_node("s_1").get_node("Name") as Label3D).text
	var heading := Strings.text("beacon_holdfast", {"heading": Strings.text("beacon_heading", {"id": "b_00"}), "grade": Strings.text("holdfast_grade_vouched")})
	var lines := func(colour: Color, pulse: float) -> Array: return _line_points(vista, colour, pulse)
	vista.take_view(view.call(false))
	vista.settle_markers()
	var counted: Array = lines.call(vista.MARK_LINE_COLOUR, 0.0)
	if counted.is_empty() or counted == lines.call(vista.MARK_LINE_COLOUR, vista.DASH) or not lines.call(vista.WORK_COLOUR, 0.0).is_empty():
		failures.append("tampering: a counted mark's line does not run, or a work line is drawn with no work")
	vista.take_view(view.call(true))
	vista.settle_markers()
	for drawn in [["b_00", {"Doubt": "?", "Stripped": "!"}], ["s_1", {"Stripped": "!"}], ["u_5", {"Unconfirmed": "unconfirmed"}], ["u_1", {"Work": "Stripping a Sentry: 0:07"}]]:
		if marks.call(drawn[0]) != drawn[1]:
			failures.append("tampering: %s draws %s, not %s" % [drawn[0], marks.call(drawn[0]), drawn[1]])
	if not vista.marker_node("u_5").has_node("Hollow") or vista.marker_node("s_1").has_node("Hollow"):
		failures.append("tampering: the unconfirmed contact is not hollow, or another thing is")
	if named.call() != "Sentry (stripped)":
		failures.append("tampering: a stripped Sentry is named `%s`" % named.call())
	var panel := EditorPanel.beacon_panel(vista.beacon_of("b_00"), "")
	var words := Strings.text("beacon_stripped", {"said": Strings.text("beacon_in_doubt", {"said": heading})})
	if panel != words:
		failures.append("tampering: the Stake's panel says `%s`, not `%s`" % [panel, words])
	# An unconfirmed mark's line is fainter and still; the work's is whole while it is done, and in
	# dashes until it starts.
	var still: Array = lines.call(vista.UNCONFIRMED_LINE_COLOUR, 0.0)
	if still.is_empty() or still != lines.call(vista.UNCONFIRMED_LINE_COLOUR, vista.DASH) or not lines.call(vista.MARK_LINE_COLOUR, 0.0).is_empty():
		failures.append("tampering: an unconfirmed contact's mark line is not fainter and still: %s" % [still])
	var whole: Array = lines.call(vista.WORK_COLOUR, 0.0)
	about["working"] = false
	vista.take_view(view.call(true))
	vista.settle_markers()
	var dashes: Array = lines.call(vista.WORK_COLOUR, 0.0)
	about["working"] = true
	if whole.size() != 2 or dashes.size() <= 2:
		failures.append("tampering: the line to the work holds %d points at work and %d before, not one line and then dashes" % [whole.size(), dashes.size()])
	vista.take_view(view.call(false))
	vista.settle_markers()
	if vista.marker_node("u_5").has_node("Hollow") or not vista.marker_node("u_5").get_node("Body").visible:
		failures.append("tampering: a contact confirmed again is still hollow")
	var left := ["b_00", "s_1", "u_5", "u_1"].filter(func(id: String) -> bool: return not marks.call(id).is_empty() or not vista.tampering_of(id).is_empty())
	if not left.is_empty() or named.call() != "Sentry" or EditorPanel.beacon_panel(vista.beacon_of("b_00"), "") != heading:
		failures.append("tampering: words the view dropped are still drawn on %s, and the Sentry is named `%s`" % [left, named.call()])
	await _check_a_strip(editor, bridge, failures)
	await _check_a_scan(editor, bridge, failures)
	vista.take_view({"entities": []})
	vista.settle_markers()
	vista._draw_links()
	print("[client-check] tampering: a Stake in doubt, a stripped gun, an unconfirmed contact and a commander's work are drawn as sent; a remembered gun or Stake is drawn and clicked; a strip is the gateway's visit; a scan is one press")


## The strip's clicks (M6's `tamp4b`): see [method _check_tampering].
func _check_a_strip(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	var vista: Node3D = editor.vista
	var camera: Camera3D = vista.rig.camera
	var ahead := camera.global_position - camera.global_basis.z * 60.0
	var middle := Vector3i(int(ahead.x), int(ahead.z), int(ahead.y))
	var tower := {"shape": "tower", "x": 1, "y": 1, "z": 1}
	var remembered_at := middle + Vector3i(0, 0, 14)
	await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false) and not state.get("busy", true))
	var items := func() -> Array:
		return range(editor._menu.item_count).map(func(index: int) -> int: return editor._menu.get_item_id(index))
	var gun := {"id": "s_e", "kind": "structure", "subtype": "mortar", "owner": "seat.9", "at": middle, "title": "Mortar", "look": tower, "reach": 40}
	var stake := {"id": "e_09", "kind": "beacon", "subtype": "", "owner": "seat.9", "at": middle, "title": "Beacon", "grade": "vouched"}
	var generator := {"id": "s_g", "kind": "structure", "subtype": "generator", "owner": "seat.9", "at": middle, "title": "Generator", "look": tower}
	var both := [EditorPanel.ITEM_STRIP_MACHINE, EditorPanel.ITEM_STRIP_STAKE]
	var sentry := {"id": "s_s", "kind": "structure", "subtype": "sentry", "owner": "seat.9", "at": middle, "title": "Sentry", "look": tower, "yaw": 0.0, "arc": 16}
	for case in [[gun, both, "strip_machine"], [sentry, both, "strip_machine"], [stake, [EditorPanel.ITEM_STRIP_STAKE], "strip_stake"]]:
		vista.take_view({"entities": [case[0]]})
		vista.settle_markers()
		var body: Node3D = vista.marker_node(String(case[0]["id"])).get_node("Body")
		_strips.clear()
		_patches.clear()
		if not editor.map_click(camera.unproject_position(body.global_position), false) or items.call() != case[1]:
			failures.append("a strip: a click on %s offers %s, not %s" % [case[0]["id"], items.call(), case[1]])
			editor.close_menu()
			continue
		editor._on_menu(int(case[1][0]))
		await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
		var asked := "" if _strips.is_empty() else _strips[0].replace(" ", "").replace("\n", "")
		if _strips.size() != 1 or not ("\"x\":%d,\"y\":%d" % [middle.x, middle.y]) in asked or not ("\"act\":\"%s\"" % case[2]) in asked:
			failures.append("a strip: the click on %s asked %s, not one `%s` for its column" % [case[0]["id"], _strips, case[2]])
		var step := "" if _patches.is_empty() else _patches[0].replace(" ", "")
		if not ("\"tamper\"" in step and "\"e_01\"" in step and "\"strip_1\"" in step):
			failures.append("a strip: the step is not the gateway's visit: %s" % [_patches])
	vista.take_view({"entities": [generator]})
	vista.settle_markers()
	var on_generator := camera.unproject_position((vista.marker_node("s_g").get_node("Body") as Node3D).global_position)
	if not editor._enemy_gun_under(camera, on_generator).is_empty():
		failures.append("a strip: an enemy generator is picked as a gun")
	vista.take_view({"entities": []})
	vista.settle_markers()
	# The guns the stand-in's briefing tells: the one out of sight alone is drawn, in the Lull.
	var drawn: Array = editor._remembered_marks.get_children().map(func(one: Node) -> String: return (one.get_node("Words") as Label3D).text)
	if drawn != ["Sentry, last seen 0:45 ago"] or bridge.editor_state().get("remembered_guns", []) != [{"owner": "seat.9", "machine": "sentry", "at": Vector3i(4, 5, 6), "seen": "0:45", "step": "fresh"}]:
		failures.append("a strip: the remembered guns are drawn %s from %s" % [drawn, bridge.editor_state().get("remembered_guns")])
	for case in [["sentry", both], ["core", [EditorPanel.ITEM_STRIP_STAKE]]]:
		editor._draw_remembered([{"owner": "seat.9", "machine": case[0], "at": remembered_at, "seen": "0:45", "step": "fresh"}])
		if not editor.map_click(camera.unproject_position(editor._world(remembered_at)), false) or items.call() != case[1] or editor._menu_target != {"voxel": remembered_at}:
			failures.append("a strip: a click on a remembered %s offers %s at %s, not %s" % [case[0], items.call(), editor._menu_target, case[1]])
		editor.close_menu()
	# The Stakes the stand-in's briefing tells (known2): the one out of sight alone is drawn, in
	# the Lull; a click on it offers its whole Stake, and the strip is asked at its column.
	var posts: Array = editor._remembered_stake_marks.get_children().map(func(one: Node) -> String: return (one.get_node("Words") as Label3D).text)
	if posts != ["Stake e_03, last seen 1:30 ago"] or bridge.editor_state().get("remembered_stakes", []) != [{"owner": "seat.9", "name": "e_03", "at": Vector3i(10, 11, 12), "seen": "1:30", "step": "a_minute"}]:
		failures.append("a strip: the remembered Stakes are drawn %s from %s" % [posts, bridge.editor_state().get("remembered_stakes")])
	editor._draw_remembered([])
	editor._draw_remembered_stakes([{"owner": "seat.9", "name": "e_03", "at": remembered_at, "seen": "1:30", "step": "a_minute"}])
	_strips.clear()
	_patches.clear()
	var post: Node3D = editor._remembered_stake_marks.get_child(0).get_node("Body")
	if not editor.map_click(camera.unproject_position(post.global_position), false) or items.call() != [EditorPanel.ITEM_STRIP_STAKE] or editor._menu_target != {"voxel": remembered_at} or editor._beacon_label.text != "Stake e_03, last seen 1:30 ago":
		failures.append("a strip: a click on a remembered Stake offers %s at %s under `%s`" % [items.call(), editor._menu_target, editor._beacon_label.text])
		editor.close_menu()
	else:
		editor._on_menu(EditorPanel.ITEM_STRIP_STAKE)
		await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
		var asked := "" if _strips.is_empty() else _strips[0].replace(" ", "").replace("\n", "")
		if _strips.size() != 1 or not ("\"x\":%d,\"y\":%d" % [remembered_at.x, remembered_at.y]) in asked or not "\"act\":\"strip_stake\"" in asked:
			failures.append("a strip: the click on a remembered Stake asked %s, not one `strip_stake` for its column" % [_strips])
	# A vent beside a gun keeps its click, and the gun its own: a remembered gun is drawn where the
	# Stake was, since the strip's await may have redrawn both lists from the bridge.
	editor._draw_remembered_stakes([])
	editor._draw_remembered([{"owner": "seat.9", "machine": "sentry", "at": remembered_at, "seen": "0:45", "step": "fresh"}])
	var beside := {"at": remembered_at + Vector3i(2, 0, 0)}
	var on_gun: Vector2 = camera.unproject_position(editor._world(remembered_at))
	var on_vent: Vector2 = camera.unproject_position(editor._world(beside["at"]))
	var picked: Dictionary = editor._enemy_gun_under(camera, on_gun)
	if picked.is_empty() or not editor._gun_is_nearer(camera, on_gun, picked, beside) or editor._gun_is_nearer(camera, on_vent, picked, beside) or not editor._gun_is_nearer(camera, on_vent, picked, {}):
		failures.append("a strip: a gun beside a vent does not leave the vent its click")
	editor._draw_remembered(bridge.editor_state().get("remembered_guns", []))
	editor._draw_remembered_stakes(bridge.editor_state().get("remembered_stakes", []))


## The scan's row (M6's `tamp4b`): see [method _check_tampering].
func _check_a_scan(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	var vista: Node3D = editor.vista
	vista.take_view({"entities": [{"id": "b_00", "kind": "beacon", "subtype": "", "owner": vista.my_seat, "at": Vector3i(40, 40, 30), "title": "Beacon", "grade": "vouched", "in_doubt": true}]})
	vista.settle_markers()
	bridge.editor_load(RIG_TEXT.to_utf8_buffer())
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not state.get("busy", true) and state.get("rules_editable", false))
	var offered := func() -> bool:
		editor._on_beacon_clicked(vista.beacon_of("b_00"), false, Vector2(10, 10))
		await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("beacon_detail", {}).get("id", "")) == "b_00" and not state.get("busy", true))
		editor._visit_drawn = ""
		editor._fill_visit_menu(bridge.editor_state())
		return editor._visit_menu.get_item_index(EditorPanel.ITEM_SCAN) >= 0
	if not await offered.call():
		failures.append("a scan: none is offered on a Stake in doubt")
	vista.take_view({"entities": [{"id": "b_00", "kind": "beacon", "subtype": "", "owner": vista.my_seat, "at": Vector3i(40, 40, 30), "title": "Beacon", "grade": "vouched"}]})
	vista.settle_markers()
	if not await offered.call():
		failures.append("a scan: none is offered on a Stake in no doubt, whose scan is a countersign")
	_patches.clear()
	editor._on_menu(EditorPanel.ITEM_SCAN)
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
	var step := "" if _patches.size() != 1 else _patches[0].replace(" ", "").replace("\n", "")
	if not "\"interface\":{\"beacon\":{\"beacon_id\":\"b_00\"},\"rows\":[{\"press\":{\"kind\":\"SCAN\"}}]}" in step:
		failures.append("a scan: the row sent %s, not one visit to b_00 whose one row is the press" % [_patches])
	bridge.editor_load(SCANNED_TEXT.to_utf8_buffer())
	if not await _rig_until(bridge, func(state: Dictionary) -> bool: return (state.get("planned_scans", []) as Array).has("b_00") and not state.get("busy", true)):
		failures.append("a scan: the text's scan at b_00 was never read back")
	if await offered.call():
		failures.append("a scan: a second is offered on b_00")
	editor.close_menu()
	bridge.editor_load(RIG_TEXT.to_utf8_buffer())
	await _rig_until(bridge, func(state: Dictionary) -> bool: return not state.get("busy", true))


## A beacon's lists (S3's `edlists`), through the rig: the core's empty protected areas draw the
## gateway's word for an empty list and offer no clear; `b_02`'s two areas draw each line as sent
## and the clear in the gateway's words, and the clear's click sends one visit whose row writes the
## list's own clear flag, `true`.
func _check_the_lists(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	for beacon in ["b_00", "b_02"]:
		await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("rules_editable", false))
		bridge.editor_describe_beacon(beacon)
		if not await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("beacon_detail", {}).get("id", "")) == beacon):
			failures.append("the lists: %s's detail never came" % beacon)
			return
		var lists: Array = bridge.editor_state().get("beacon_detail", {}).get("lists", [])
		if lists.size() != 1:
			failures.append("the lists: %s's detail holds %d lists, not its writ's one" % [beacon, lists.size()])
			return
		var list: Dictionary = lists[0]
		editor._visit_beacon = beacon
		editor._visit_drawn = ""
		editor._fill_visit_menu(bridge.editor_state())
		var submenu: PopupMenu = null
		for at in editor._visit_menu.item_count:
			if editor._visit_menu.get_item_text(at) == Strings.text("menu_list", {"title": list.get("title", "")}):
				submenu = editor._visit_menu.get_item_submenu_node(at)
		if submenu == null:
			failures.append("the lists: %s's menu has no `%s`" % [beacon, list.get("title", "")])
			return
		var drawn: Array[String] = []
		for item in submenu.item_count:
			if not submenu.is_item_separator(item):
				drawn.append(submenu.get_item_text(item))
		var lines: PackedStringArray = list.get("lines", PackedStringArray())
		var empty := String(list.get("empty_title", ""))
		var clear_title := String(list.get("clear_title", ""))
		# The gateway sends the clear only beside entries and the empty word only with none (fix
		# pass 1, W1); the panel draws what was sent.
		if (lines.is_empty() and (empty == "" or clear_title != "")) or (not lines.is_empty() and (empty != "" or clear_title == "")):
			failures.append("the lists: %s's row sends lines %s, empty `%s`, clear `%s`" % [beacon, lines, empty, clear_title])
			return
		var expected: Array[String] = []
		for line in lines:
			expected.append(Strings.text("menu_list_line", {"line": line}))
		if empty != "":
			expected.append(Strings.text("menu_list_empty", {"empty": empty}))
		if clear_title != "":
			expected.append(Strings.text("menu_list_clear", {"clear": clear_title}))
		if drawn != expected:
			failures.append("the lists: %s draws %s, not %s" % [beacon, drawn, expected])
			return
		if clear_title == "":
			if bridge.editor_visit_row(beacon, "clear_list", 0):
				failures.append("the lists: %s's list offers no clear, and one asked for anyway was taken" % beacon)
			continue
		_patches.clear()
		submenu.id_pressed.emit(EditorPanel.LIST_CLEAR_ID)
		await _rig_until(bridge, func(state: Dictionary) -> bool: return not _patches.is_empty() and not state.get("busy", true))
		var sent: Variant = JSON.parse_string(_patches[0]) if not _patches.is_empty() else null
		var row: Variant = null
		if sent is Array and sent.size() == 1:
			var rows: Array = sent[0].get("value", {}).get("interface", {}).get("rows", [])
			row = rows[0] if rows.size() == 1 else null
		if not (row is Dictionary and JSON.stringify(row) == JSON.stringify({"set_mandate_settings": {"build": {"clear_protected_areas": true}}})):
			failures.append("the lists: the clear sent %s, not one row writing its own flag" % [_patches])
	print("[client-check] the lists: an empty list says the gateway's word and offers no clear; a list draws its lines and its clear, which writes its own flag")


## The Ready line from the gateway's word on the seal (S3's `fixq-c`, item 13: the rig's reading of
## the seat's `get_status`, the one source): the filing sentence before a seal, and after the
## gateway accepted one this round, and said so on `get_status`, that Ready keeps it. The editor
## keeps no seal of its own, so its state names none.
func _check_the_ready_line_through_the_rig(bridge: Node, failures: Array[String]) -> void:
	_sealed = false
	await _rig_until(bridge, func(_state: Dictionary) -> bool: return bridge.watch_state().has("sealed_this_round"))
	if Lobby.ready_line(bridge.watch_state()) != Strings.text("lobby_ready_help"):
		failures.append("before a seal the Ready line says `%s`" % Lobby.ready_line(bridge.watch_state()))
	bridge.editor_submit()
	if not await _rig_until(bridge, func(_state: Dictionary) -> bool: return bridge.watch_state().get("sealed_this_round", false)):
		failures.append("an accepted seal never showed as this round's on the gateway's word")
	if Lobby.ready_line(bridge.watch_state()) != Strings.text("lobby_ready_sealed"):
		failures.append("after an accepted seal the Ready line says `%s`" % Lobby.ready_line(bridge.watch_state()))
	if bridge.editor_state().has("sealed_this_round"):
		failures.append("the editor still keeps a seal of its own beside the gateway's")


## Load, pressed through its own button, opens in the folder of the file the text came from.
func _check_load_through_its_button(stage: SubViewport, editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	var path := ProjectSettings.globalize_path("res://fixtures/needs_a_fix.jsonc")
	if not editor.load_file(path) or not await _rig_until(bridge, func(state: Dictionary) -> bool: return String(state.get("file", "")) == path):
		failures.append("the rig-backed editor never took `%s` as the text's file" % path)
		return
	editor._load_dialog.current_dir = ProjectSettings.globalize_path("res://scripts")
	var load: Button = null
	for button in editor._panel.find_children("*", "Button", true, false):
		if (button as Button).text == Strings.text("load"):
			load = button
	if load == null:
		failures.append("the panel has no Load button")
		return
	_click(stage, load.get_global_rect().get_center())
	await _settle()
	if editor._load_dialog.current_dir.trim_suffix("/") != path.get_base_dir().trim_suffix("/"):
		failures.append("Load, pressed, opens in `%s`, not the text's file's folder" % editor._load_dialog.current_dir)
	editor._load_dialog.hide()


## **The entry list scrolls when it is taller than the window** (fix pass 1, item 6): 40 entries
## in a window 600 pixels tall stay inside it, in a frame that scrolls.
func _check_the_tall_entry_list(stage: SubViewport, editor: CanvasLayer, failures: Array[String]) -> void:
	var kept := stage.size
	stage.size = Vector2i(OWNERS_WINDOW.x, 600)
	await _settle()
	var entries: Array = []
	for index in 40:
		entries.append({"name": "e%d" % index, "title": "Entry %d" % index, "locked": ""})
	editor.open_entry_list(EditorPanel.ITEM_LIST_QUEUE, entries, Rect2(Vector2(200, 300), Vector2(180, 200)))
	await _settle()
	var popup: PopupPanel = editor._entry_popup
	var rect := Rect2(Vector2(popup.position), Vector2(popup.size))
	print("[client-check] 40 entries in a 600 px window: %s" % rect)
	if not Rect2(Vector2.ZERO, Vector2(stage.size)).encloses(rect):
		failures.append("40 entries in a 600 px window run outside it: %s" % rect)
	if editor._entry_scroll.get_v_scroll_bar().max_value <= editor._entry_scroll.size.y:
		failures.append("40 entries in a 600 px window do not scroll")
	popup.hide()
	stage.size = kept
	await _settle()


## --- The rig-backed checks (fix pass 1, item 5) ---------------------------------------------
##
## These reach the Rust they pin: the bridge's own watch rig and editor, both connections open,
## and this script standing where the gateway would, answering each frame the rig sends with a
## result of the gateway's shape (`_answer`). A check may hold a frame back (`hold`), answer it
## later (`_release`), and drives the panel with input pushed into the stage.

## The Lull footer every answer carries.
const LULL_FOOTER := {"phase": "lull", "phase_remaining_ms": 180000, "round": 1}
## The gateway's sentence of the units still out, as the stand-in's briefing words it.
const UNITS_OUT := "Still out, their news not in yet: 2 mining drones of b_02, the first gone 41 s ago."
## The playbook the rig-backed checks open: any text, since this stand-in answers every check.
const RIG_TEXT := "{\"declarative\":{\"route\":[]}}"

## Frames held back by a check, `[link, request]` each.
var _held: Array = []
## What the stand-in's `verify_plan` reports: diagnostics as JSON text, and whether it qualifies.
var _diagnostics := ""
## Every `patch_plan` the stand-in answered, its `json_patch` as sent.
## A text whose one step underwrites at b_00, as the gateway would answer the Underwrite click's
## patch.
const UNDERWRITTEN_TEXT := "{\"declarative\": {\"route\": [{\"interface\": {\"beacon\": {\"beacon_id\": \"b_00\"}, \"rows\": [{\"press\": {\"kind\": \"UNDERWRITE\"}}]}}]}}\n"
## A text whose one step scans b_00 by hand, as the gateway would answer the scan click's patch.
const SCANNED_TEXT := "{\"declarative\": {\"route\": [{\"interface\": {\"beacon\": {\"beacon_id\": \"b_00\"}, \"rows\": [{\"press\": {\"kind\": \"SCAN\"}}]}}]}}\n"
const COMMISSIONED_TEXT := "{\"declarative\": {\"route\": [{\"interface\": {\"beacon\": {\"beacon_id\": \"b_00\"}, \"rows\": [{\"press\": {\"kind\": \"COMMISSION\"}}]}}]}}\n"
## A text whose one step vouches at b_00, as the gateway would answer the Vouch click's patch.
const VOUCHED_TEXT := "{\"declarative\": {\"route\": [{\"interface\": {\"beacon\": {\"beacon_id\": \"b_00\"}, \"rows\": [{\"press\": {\"kind\": \"VOUCH\"}}]}}]}}\n"
var _patches: Array[String] = []
## Whether the stand-in accepted a submission: its `get_status` then says this seat is sealed.
var _sealed := false
## Every `set_value_text`'s `typed`, as sent; every `compose_wall_box` request's text; and how
## many `new_rule` calls the stand-in answered.
var _typed: Array[String] = []
var _walls: Array[String] = []
## Every `compose_build_target` request's text.
var _points: Array[String] = []
## Every `compose_recycle_structure` request's text.
var _recycles: Array[String] = []
## Every `compose_turn_sentry` request's text (decisions-log item 256).
var _turns: Array[String] = []
## Every `compose_tamper` request's text (M6's `tamp4b`).
var _strips: Array[String] = []
var _new_rules := 0


## Starts the bridge's watch rig with both connections open, opens RIG_TEXT in the editor, and
## answers until the editor holds it with its rule list rendered.
func _rig_begin(bridge: Node) -> bool:
	_held.clear()
	_patches.clear()
	_diagnostics = ""
	bridge.configure(4, MesherRules.RULES_JSON)
	bridge.watch_begin()
	bridge.watch_opened(0)
	bridge.watch_opened(1)
	bridge.editor_seat("seat.0")
	bridge.editor_load(RIG_TEXT.to_utf8_buffer())
	return await _rig_until(bridge, func(state: Dictionary) -> bool: return state.get("has_text", false) and state.get("prose_current", false) and state.get("rows_current", false))


## Answers the rig's frames until `done` holds of the editor state, or about four seconds pass.
## `hold` is called with each request's method; a true answer keeps the frame back in `_held`.
func _rig_until(bridge: Node, done: Callable, hold: Callable = Callable()) -> bool:
	for _frame in 240:
		for frame in bridge.watch_outbox():
			var link := int(frame[0])
			var text := String(frame[1])
			var request: Dictionary = JSON.parse_string(text)
			if hold.is_valid() and hold.call(String(request.get("method", ""))):
				_held.append([link, text])
				continue
			bridge.watch_receive(link, _answer(text, ""))
		if done.call(bridge.editor_state()):
			return true
		await get_tree().process_frame
	return false


## Answers the first held frame with the refusal `error` (a JSON-RPC error object as text), or
## with its usual result when `error` is "".
func _release(bridge: Node, error: String) -> void:
	if _held.is_empty():
		return
	var held: Array = _held.pop_front()
	bridge.watch_receive(int(held[0]), _answer(String(held[1]), error))


## The stand-in's answer to the request `text`, as a JSON-RPC frame's text: `error` when one is
## given, otherwise a result of the shape the gateway answers that method with, and the Lull
## footer. Written as text, never through JSON.stringify of parsed numbers, which GDScript holds
## as floats and would write as "1.0".
func _answer(text: String, error: String) -> String:
	var found := RegEx.create_from_string("\"id\": *([0-9]+)").search(text)
	var id := found.get_string(1) if found != null else "0"
	var head := "{\"jsonrpc\":\"2.0\",\"id\":%s," % id
	if error != "":
		return head + "\"error\":" + error + "}"
	var request: Dictionary = JSON.parse_string(text)
	var params: Dictionary = request.get("params", {})
	var footer := "\"_status\":{\"phase\":\"lull\",\"phase_remaining_ms\":180000,\"round\":1}"
	var body := ""
	match String(request.get("method", "")):
		"get_view":
			body = "\"next_cursor\":\"c1\",\"complete\":true,"
		"verify_plan":
			body = "\"report\":{\"qualifies\":true,\"depth\":\"%s\",\"diagnostics\":[%s]}," % [String(params.get("depth", "quick")), _diagnostics]
		"patch_plan":
			_patches.append(String(params.get("json_patch", "")))
			body = "\"playbook_jsonc\":%s,\"inverse_json_patch\":\"[]\"," % JSON.stringify(String(params.get("playbook_jsonc", "")) + " ")
		"render_plan":
			return _fixture("res://fixtures/rule_list_render.json", id)
		"get_vocabulary":
			return _fixture("res://fixtures/vocabulary.json", id)
		"submit_plan":
			body = "\"report\":{\"qualifies\":true,\"depth\":\"full\",\"diagnostics\":[]},\"accepted\":true,"
			_sealed = true
		"get_status":
			body = "\"preset\":\"custom\",\"sealed_this_round\":%s," % ("true" if _sealed else "false")
		"get_briefing":
			# Two units still out, counted and said (M7's sense4-own).
			body = "\"prose\":\"Round 1 of 3, the Lull. %s\",\"units_out\":[{\"beacon_id\":\"b_02\",\"subtype\":\"mining_drone\",\"count\":2,\"longest_out_ms\":41000}]," % UNITS_OUT
			# An enemy gun in live sight, which the view draws, and one seen 45 s ago (M6); and so
			# an enemy Stake (known2).
			body += "\"notes\":\"\",\"known_guns\":[{\"owner\":\"seat.9\",\"machine\":\"sentry\",\"at\":{\"x\":1,\"y\":2,\"z\":3},\"sighting_age_ms\":0,\"age_step\":\"fresh\",\"in_sight\":true},{\"owner\":\"seat.9\",\"machine\":\"sentry\",\"at\":{\"x\":4,\"y\":5,\"z\":6},\"sighting_age_ms\":45000,\"age_step\":\"fresh\"}],\"known_stakes\":[{\"owner\":\"seat.9\",\"name\":\"e_02\",\"at\":{\"x\":7,\"y\":8,\"z\":9},\"sighting_age_ms\":0,\"age_step\":\"fresh\",\"in_sight\":true},{\"owner\":\"seat.9\",\"name\":\"e_03\",\"at\":{\"x\":10,\"y\":11,\"z\":12},\"sighting_age_ms\":90000,\"age_step\":\"a_minute\"}],"
		"list_drafts":
			body = "\"drafts\":[],"
		"list_templates":
			body = "\"templates\":[],"
		"get_map_summary":
			body = "\"features\":[],"
		"get_beacon":
			# Seat 0's Build beacon `b_01`, with its targets; `b_02`, with two protected areas (S3's
			# `edlists`); any other, the core.
			var asked := String(params.get("beacon_id", ""))
			if asked == "b_02":
				return _fixture("res://fixtures/beacon_lists.json", id)
			return _fixture("res://fixtures/beacon_build.json" if asked == "b_01" else "res://fixtures/beacon_core.json", id)
		"set_value_text":
			# The gateway reads the typed text (S3's `fixq`): digits are written, anything else
			# refused in its words, as `set_value_text` refuses.
			var typed := String(params.get("typed", ""))
			_typed.append(typed)
			if not typed.is_valid_int():
				return head + "\"error\":" + _refusal("INVALID_ARGUMENT", "`%s` is not a number" % typed) + "}"
			# The bound is the gateway's (fix pass 1, item 4): a percentage past 100 is refused.
			if String(params.get("pointer", "")).ends_with("/pct") and typed.to_int() > 100:
				return head + "\"error\":" + _refusal("INVALID_ARGUMENT", "`%s` is above the most this takes, `100` %%" % typed) + "}"
			body = "\"playbook_jsonc\":%s,\"inverse_json_patch\":\"[]\"," % JSON.stringify(String(params.get("playbook_jsonc", "")) + " ")
		"new_rule":
			_new_rules += 1
			body = "\"playbook_jsonc\":%s,\"inverse_json_patch\":\"[]\",\"rule_pointer\":\"/declarative/handlers/1\",\"rule_id\":\"rule_2\"," % JSON.stringify(String(params.get("playbook_jsonc", "")) + " ")
		"compose_build_target":
			# The target on the clicked column, anchored on the ground the gateway reads.
			_points.append(text)
			body = "\"target\":{\"blueprint_id\":%s,\"anchor\":{\"voxel\":{\"x\":10,\"y\":12,\"z\":4}}}," % JSON.stringify(String(params.get("blueprint_id", "")))
		"compose_recycle_structure":
			# The visit for the structure on the clicked column: the beacon it is homed to, and
			# the row naming the voxel it stands in.
			_recycles.append(text)
			body = "\"beacon_id\":\"b_02\",\"row\":{\"structure\":{\"x\":11,\"y\":12,\"z\":4}},\"blueprint_id\":\"sentry\","
		"compose_turn_sentry":
			# The visit that turns the Sentry on the clicked column: its home beacon, and the
			# install row's turn naming the voxel it stands in and the facing asked.
			_turns.append(text)
			body = "\"beacon_id\":\"b_02\",\"row\":{\"turn\":{\"tower\":{\"x\":11,\"y\":12,\"z\":4},\"rotation_quarter_turns\":1}},"
		"compose_tamper":
			# The visit that strips what stands on the clicked column: the enemy Stake by the
			# seat's handle, and the row.
			_strips.append(text)
			body = "\"beacon_id\":\"e_01\",\"row\":{\"act\":\"strip_machine\",\"machine\":{\"x\":11,\"y\":12,\"z\":4}},\"title\":\"Strip the Sentry at (11, 12)\","
		"compose_wall_box":
			_walls.append(text)
			body = "\"target\":{\"blueprint_id\":\"wall\",\"anchor\":{\"voxel\":{\"x\":10,\"y\":10,\"z\":4}},\"wall_box\":{\"min\":{\"x\":10,\"y\":10,\"z\":4},\"max\":{\"x\":12,\"y\":11,\"z\":6}}},"
		"estimate_route", "resolve_refs":
			return head + "\"error\":" + _refusal("NOT_FOUND", "the stand-in prices nothing") + "}"
	return head + "\"result\":{" + body + footer + "}}"


## A JSON-RPC error object as the gateway writes one: its own code under `data`.
func _refusal(code: String, message: String) -> String:
	return "{\"code\":-32000,\"message\":%s,\"data\":{\"code\":%s}}" % [JSON.stringify(message), JSON.stringify(code)]


## A committed gateway answer's text, its id set to `id`.
func _fixture(path: String, id: String) -> String:
	return RegEx.create_from_string("\"id\": *[0-9]+").sub(FileAccess.get_file_as_string(path), "\"id\":" + id)


## The rule-list chip whose pointer ends in `suffix`, by its index in the bridge's list, or -1.
func _chip_index(bridge: Node, suffix: String) -> int:
	var chips: Array = bridge.editor_state().get("rule_list", {}).get("chips", [])
	for index in chips.size():
		if String(chips[index].get("pointer", "")).ends_with(suffix):
			return index
	return -1


## **A ground menu whose ghost was refused from the start stays open** (fix pass 2 item 1, the L4
## fix's regression): a ground click whose preview the bridge refuses at once (here there is no
## rig, as in a Push the door refuses it) keeps its menu after a redraw with no ghost, as the
## menus always did (item 139 (2)); only a menu whose line was filled from a ghost that then went
## closes.
func _check_the_refused_ghost_line(editor: CanvasLayer, failures: Array[String]) -> void:
	editor._on_ground_clicked(Vector3i(4, 4, 4), Vector2(200, 200))
	if not editor.menu_open():
		failures.append("the ground menu did not open for the refused-ghost check")
		return
	editor._draw_ghost({})
	if not editor.menu_open():
		failures.append("a ground menu whose ghost was never asked closed at the next redraw")
	if EditorPanel.ghost_went(true, true, null) or not EditorPanel.ghost_went(true, true, Vector3i(4, 4, 4)):
		failures.append("ghost_went does not close exactly a menu whose ghost existed and went")
	editor.close_menu()


## **A ghost the report's cap may hide is not known** (S3's `vcap`): the bridge's `unknown`
## is drawn in its own colour with the report's words, never as legal, illegal or waiting; and a
## state the bridge names that the editor has no colour for is said and hidden, never drawn as
## another.
func _check_the_ghost_states(editor: CanvasLayer, failures: Array[String]) -> void:
	var colours := {}
	for state in ["waiting", "legal", "illegal", "unknown"]:
		editor._draw_ghost({"at": Vector3i(4, 4, 4), "state": state, "sentence": "2 more `E0403` findings are not shown."})
		var material: StandardMaterial3D = editor._ghost.material_override
		if not editor._ghost.visible:
			failures.append("the %s ghost is not drawn" % state)
		colours[state] = material.albedo_color
	for other in ["waiting", "legal", "illegal"]:
		if colours["unknown"] == colours[other]:
			failures.append("the unknown ghost is drawn in the %s ghost's colour" % other)
	editor._draw_ghost({"at": Vector3i(4, 4, 4), "state": "unknown", "sentence": "2 more `E0403` findings are not shown."})
	if editor._ghost_label.text != Strings.text("ghost_unknown", {"sentence": "2 more `E0403` findings are not shown."}):
		failures.append("the unknown ghost says `%s`" % editor._ghost_label.text)
	editor._draw_ghost({"at": Vector3i(4, 4, 4), "state": "sideways"})
	if editor._ghost.visible:
		failures.append("a ghost state with no colour is drawn")
	if editor._ghost_label.text != Strings.text("ghost_unnamed", {"state": "sideways"}):
		failures.append("a ghost state with no colour says `%s`" % editor._ghost_label.text)
	editor._draw_ghost({})


## **Conflicts the report left out are said under the list** (S3's `vcap`): the bridge's
## `conflicts_more`, the report's own words, is a note under the rule list; with none, no note.
func _check_the_conflicts_left_out(failures: Array[String]) -> void:
	var words := "9 more `W0702` findings are not shown."
	for more in [words, ""]:
		var box := VBoxContainer.new()
		add_child(box)
		RuleList.fill(box, {"lines": [], "rules": [], "chips": []}, 0, true, -1, [], {}, func(_chip: int) -> void: pass, func(_from: int, _from_at: String, _to: int, _to_at: String, _rendering: int) -> void: pass, Callable(), Callable(), Callable(), false, more)
		var said := false
		for child in box.get_children():
			if child is Label and (child as Label).text == words:
				said = true
		if said != (more != ""):
			failures.append("conflicts left out `%s`: the note is %s" % [more, "drawn" if said else "missing"])
		box.queue_free()


## **A card's controls** (decisions-log item 255): each card the rule list sends on a line gets a
## row under it, its title as sent and Up, Down, Copy and Remove; Up takes no click on a card the
## gateway sent nothing before, Down none on one with nothing after; and a press calls back with
## the card's index, its pointer, the rendering and the edit's name.
func _check_a_cards_controls(failures: Array[String]) -> void:
	var box := VBoxContainer.new()
	add_child(box)
	var pressed: Array = []
	var saved: Array = []
	var list := {
		"lines": [{"segments": [{"text": "1. a visit", "chip": -1}], "rule": 0, "in_rule": 0}],
		"rules": [{"pointer": "/declarative/route/0", "parent": "/declarative/route", "line": 0, "line_count": 1}],
		"chips": [],
		"members": [
			{"pointer": "/r/cards/0", "list": "/r/cards", "line": 0, "place": 1, "rule": 0, "title": "card 1 of the rote r", "has_before": false, "has_after": true},
			{"pointer": "/r/cards/1", "list": "/r/cards", "line": 0, "place": 2, "rule": 0, "title": "card 2 of the rote r", "has_before": true, "has_after": false},
		],
	}
	RuleList.fill(box, list, 7, true, -1, [], {}, func(_chip: int) -> void: pass, func(_from: int, _from_at: String, _to: int, _to_at: String, _rendering: int) -> void: pass, Callable(), Callable(), Callable(), false, "", func(member: int, pointer: String, rendering: int, edit: String) -> void: pressed.append([member, pointer, rendering, edit]), func(list_at: String, rendering: int) -> void: saved.append([list_at, rendering]))
	# One Save to library, after the rote's last card, naming its list as sent and the rendering
	# it was drawn from (decisions-log item 263).
	var saves: Array = []
	for child in box.get_children():
		if child.has_meta("rote_save"):
			saves.append(child)
	if saves.size() != 1:
		failures.append("the rote drew %d Save buttons, not one after its last card" % saves.size())
	else:
		(saves[0] as Button).pressed.emit()
		if saved != [["/r/cards", 7]]:
			failures.append("Save to library called back with %s" % [saved])
	var rows: Array = []
	for child in box.get_children():
		if child.has_meta("card"):
			rows.append(child)
	if rows.size() != 2:
		failures.append("the two cards drew %d rows" % rows.size())
		box.queue_free()
		return
	for index in rows.size():
		var row: Node = rows[index]
		var title: String = (row.get_child(0) as Label).text
		if title != "card %d of the rote r" % (index + 1):
			failures.append("card %d is titled `%s`" % [index + 1, title])
		var buttons := {}
		for child in row.get_children():
			if child is Button:
				buttons[String(child.get_meta("card_edit"))] = child
		if (buttons["earlier"] as Button).disabled != (index == 0) or (buttons["later"] as Button).disabled != (index == 1):
			failures.append("card %d's Up and Down take clicks where the gateway sent no card" % (index + 1))
		(buttons["copy"] as Button).pressed.emit()
	if pressed != [[0, "/r/cards/0", 7, "copy"], [1, "/r/cards/1", 7, "copy"]]:
		failures.append("the cards' Copy called back with %s" % [pressed])
	box.queue_free()


## **The library files the template list refused are said, as sent** (S3's `leftout`): one line
## per entry of the editor state's `library_refused`, first and in its order, each in its
## reason's words with the count as it came, beside the templates or with none; with no entry,
## no line.
func _check_the_refused_library_files(failures: Array[String]) -> void:
	var refused := [{"reason": "too_large", "count": 2}, {"reason": "not_a_playbook", "count": 1}, {"reason": "unreadable", "count": 3}]
	var expected: Array[String] = [
		Strings.text("library_refused_too_large", {"count": "2"}),
		Strings.text("library_refused_not_a_playbook", {"count": "1"}),
		Strings.text("library_refused_unreadable", {"count": "3"}),
	]
	for line in expected:
		if line.begins_with("library_refused_") or line.contains("{count}"):
			failures.append("a refused-file line has no words of its own: `%s`" % line)
	var templates := [{"id": "a_template", "title": "A", "summary": "One."}]
	for listed in [templates, []]:
		for sent in [refused, []]:
			var box := VBoxContainer.new()
			add_child(box)
			EditorPanel.fill_templates(box, listed, true, {}, {}, func(_id: String) -> void: pass, sent)
			var drawn := EditorPanel.refused_in(box)
			var want: Array[String] = expected if not sent.is_empty() else ([] as Array[String])
			if drawn != want:
				failures.append("with %d templates and %d refused entries the lines are %s, not %s" % [listed.size(), sent.size(), drawn, want])
			var first: Node = box.get_child(0) if box.get_child_count() > 0 else null
			if not sent.is_empty() and not (first is Label and first.has_meta("reason")):
				failures.append("the refused-file lines are not drawn first")
			box.queue_free()
	# No silent default (fix pass 1): no list, not a list, an entry with no reason or count, a
	# reason the bridge does not send, or a count of nought is drawn as the bridge's refusal,
	# one line, never as no files and never skipped.
	var unread: Array[String] = [Strings.text("library_refused_unread")]
	for sent in [null, 5, [{"count": 1}], [{"reason": "too_large"}], [{"reason": "sideways", "count": 1}], [{"reason": "too_large", "count": 0}], [{"reason": "too_large", "count": "2"}]]:
		var box := VBoxContainer.new()
		add_child(box)
		EditorPanel.fill_templates(box, templates, true, {}, {}, func(_id: String) -> void: pass, sent)
		var drawn := EditorPanel.refused_in(box)
		if drawn != unread:
			failures.append("the refused library files %s are drawn as %s, not the bridge's refusal" % [sent, drawn])
		box.queue_free()
	if Strings.text("library_refused_unread") == "library_refused_unread":
		failures.append("the bridge's refusal of the refused files has no words")


## **Every seat's tally at the match's end** (item 155 (3) 7): the gateway's prose, then one frame
## a seat, each number as it came; between rounds, the prose alone.
func _check_the_recap_words(failures: Array[String]) -> void:
	# The Ready line says what Ready will do now (S3's `fixp`, P6b finding 4).
	if Lobby.ready_line({}) != Strings.text("lobby_ready_asking"):
		failures.append("with the gateway's word not yet told the Ready line says `%s`" % Lobby.ready_line({}))
	if Lobby.ready_line({"sealed_this_round": false}) != Strings.text("lobby_ready_help"):
		failures.append("with nothing sealed the Ready line says `%s`" % Lobby.ready_line({"sealed_this_round": false}))
	if Lobby.ready_line({"sealed_this_round": true}) != Strings.text("lobby_ready_sealed"):
		failures.append("with this round's seal the Ready line says `%s`" % Lobby.ready_line({"sealed_this_round": true}))
	var between := {"round": 2, "prose": "Words.", "seat_tallies": []}
	if Lobby.recap_text_of(between) != Strings.text("lobby_recap", {"round": 2, "prose": "Words."}):
		failures.append("the recap between rounds says `%s`" % Lobby.recap_text_of(between))
	var ended := {"round": 3, "prose": "Words.", "seat_tallies": [
		{"seat": "seat.0", "kills": 3, "shared_kills": 1, "value_destroyed_dollars": 60, "losses": 2},
		{"seat": "seat.1", "kills": 0, "shared_kills": 0, "value_destroyed_dollars": 0, "losses": 3},
	]}
	var words := Lobby.recap_text_of(ended)
	for seat in ended["seat_tallies"]:
		var line := Strings.text("lobby_recap_tally", {"seat": seat["seat"], "kills": seat["kills"], "shared_kills": seat["shared_kills"], "value": seat["value_destroyed_dollars"], "losses": seat["losses"]})
		if not words.contains(line):
			failures.append("the match's end does not say `%s`: `%s`" % [line, words])
	# The memos in the rig's three groups (the watch pass's W5b, decisions-log item 285): this
	# settlement's under the memos' heading, then the earlier ones under "Earlier notes", then a
	# save's that kept no round, each heading only when it has memos.
	var noted := {"round": 3, "prose": "Words.", "seat_tallies": [], "memos": [
		{"id": "first_death", "text": "Old.", "when": "earlier"},
		{"id": "dark_stake", "text": "New.", "when": "this"},
		{"id": "power_shortfall", "text": "Unkept.", "when": "not_kept"},
	]}
	var memo := func(text: String) -> String: return Strings.text("lobby_recap_memo", {"text": text})
	var expected := "\n".join([
		Strings.text("lobby_recap", {"round": 3, "prose": "Words."}),
		Strings.text("lobby_recap_memos"), memo.call("New."),
		Strings.text("lobby_recap_memos_earlier"), memo.call("Old."),
		Strings.text("lobby_recap_memos_not_kept"), memo.call("Unkept."),
	])
	if Lobby.recap_text_of(noted) != expected:
		failures.append("the recap's memos read `%s`, not `%s`" % [Lobby.recap_text_of(noted), expected])
	noted["memos"] = [{"id": "dark_stake", "text": "New.", "when": "this"}]
	if Lobby.recap_text_of(noted).contains(Strings.text("lobby_recap_memos_earlier")):
		failures.append("the recap heads earlier notes it has none of")


## **After a failure the chooser comes back with a button its words name** (S3's `prob`, fix
## pass 1). The real lobby, with no host: its link's failure is played to it in the three ways
## a match can fail - a Resume refused before any announce, a resumed match that failed after
## its announce, and a new match that failed after its announce - and each time the failure is
## shown as it came, the chooser is shown with New match, Resume only when a line is remembered
## and the failure was not that line's refused Resume, and the chooser and the watch strip are
## never shown together. The remembered line the announces write is removed afterwards.
func _check_the_lobby_after_a_failure(failures: Array[String]) -> void:
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	var cases := [
		{"name": "a Resume refused before its announce", "resuming": true, "announce": false, "resume": false},
		{"name": "a resumed match failed after its announce", "resuming": true, "announce": true, "resume": true},
		{"name": "a new match failed after its announce", "resuming": false, "announce": true, "resume": true},
	]
	for case in cases:
		lobby._started = true
		lobby._resuming = case["resuming"]
		lobby._chooser.visible = false
		lobby._line = "check\tline"
		if case["announce"]:
			lobby._on_announced("check")
			if lobby._resuming:
				failures.append("%s: the announce left `_resuming` set" % case["name"])
			if lobby._chooser.visible:
				failures.append("%s: the chooser shows beside the watch strip" % case["name"])
		var reason := "the host said no (%s)" % case["name"]
		lobby._on_failed(reason)
		await get_tree().process_frame
		var new_shown := false
		for child in lobby._chooser.get_children():
			if child is Button and child.visible and (child as Button).text == Lobby.new_match_text():
				new_shown = true
		if not lobby._chooser.visible or not new_shown:
			failures.append("%s: no chooser with New match after the failure" % case["name"])
		if lobby._strip.visible or lobby.editor.visible:
			failures.append("%s: the watch strip or the editor stays beside the chooser" % case["name"])
		if lobby._resume_button.visible != case["resume"]:
			failures.append("%s: Resume is %s" % [case["name"], "shown" if lobby._resume_button.visible else "hidden"])
		if not String(lobby._status.text).contains(reason):
			failures.append("%s: the failure is not shown as it came: `%s`" % [case["name"], lobby._status.text])
		if lobby._started:
			failures.append("%s: the lobby still counts a match as started" % case["name"])
	if FileAccess.file_exists(Lobby.REMEMBERED):
		DirAccess.remove_absolute(ProjectSettings.globalize_path(Lobby.REMEMBERED))
	lobby.queue_free()
	await get_tree().process_frame


## **A save is said as the bridge's write answered** (S3's `fixq-c`, fix passes 3 to 5, item A).
## The write is the operating system's atomic replace, in Rust (`crates/client-gdext/src/write.rs`),
## whose every step and failure `tests/write.rs` holds on the three systems; this check holds what
## is Godot's: Save (one path, `save_file`) refused for a target that is a folder and for a missing
## folder (the same on every system), each said on the status line in its row's words, the old
## file's bytes and the editor's file as they were; a save that lands whole, a player's own file
## beside it untouched; and a `write_<name>` row in the string table for every failure the bridge
## can answer.
func _check_the_saves(editor: CanvasLayer, bridge: Node, failures: Array[String]) -> void:
	var folder := ProjectSettings.globalize_path("user://client_check_saves")
	if DirAccess.make_dir_recursive_absolute(folder) != OK:
		failures.append("the save check could not make %s" % folder)
		return
	var text: PackedByteArray = bridge.editor_bytes()
	if text.is_empty():
		failures.append("the save check found no text on screen")
		return
	var old := "the old file\n".to_utf8_buffer()
	var held := folder + "/held.jsonc"
	var players := held + ".bak"
	var players_bytes := "the player's own copy\n".to_utf8_buffer()
	var a_folder := folder + "/a_folder.jsonc"
	if not _plain_write(held, old, failures) or not _plain_write(players, players_bytes, failures) or DirAccess.make_dir_recursive_absolute(a_folder) != OK:
		failures.append("the save check could not set up %s" % folder)
		return
	var before: Dictionary = bridge.editor_state()
	for case in [["a target that is a folder", a_folder, "write_is_folder"], ["a folder that does not exist", folder + "/no_such_folder/x.jsonc", "write_missing_folder"]]:
		if editor.save_file(case[1]):
			failures.append("a save to %s went ahead" % case[0])
			continue
		var said: String = editor.status_text()
		var words := Strings.text(String(case[2]), {"path": "", "error": "", "step": ""}).get_slice("{", 0).strip_edges()
		if not said.begins_with(Strings.text("status_save_not_done", {"why": ""})) or not said.contains(String(TEXT_OF[case[2]])):
			failures.append("a save to %s is not said in its row's words (`%s`): `%s`" % [case[0], words, said])
		var after: Dictionary = bridge.editor_state()
		if after.get("file", "") != before.get("file", "") or after.get("last_file", "") != before.get("last_file", ""):
			failures.append("a refused save to %s moved the editor's file" % case[0])
		if FileAccess.get_file_as_bytes(held) != old:
			failures.append("a refused save to %s changed %s" % [case[0], held])
	if not editor.save_file(held):
		failures.append("a save to %s did not land: `%s`" % [held, editor.status_text()])
	elif FileAccess.get_file_as_bytes(held) != text:
		failures.append("a save to %s did not write the text on screen whole" % held)
	if String(bridge.editor_state().get("file", "")) != held:
		failures.append("a save that landed did not make %s the text's file" % held)
	if FileAccess.get_file_as_bytes(players) != players_bytes:
		failures.append("a save touched the player's own %s" % players)
	for name in bridge.file_failure_names():
		if not Strings.TEXT.has("write_" + name):
			failures.append("the string table has no words for the write failure `%s`" % name)
	for path in [held, players]:
		if FileAccess.file_exists(path) and DirAccess.remove_absolute(path) != OK:
			failures.append("the save check could not remove %s" % path)
	for path in [a_folder, folder]:
		if DirAccess.remove_absolute(path) != OK:
			failures.append("the save check could not remove %s" % path)


## The fixed part of each write row the save check looks for: the words after `{path}`.
const TEXT_OF := {
	"write_is_folder": "is a folder, so nothing was written",
	"write_missing_folder": "does not exist, so nothing was written",
}


## `bytes` written to `path` for a check's set-up, every Error checked.
func _plain_write(path: String, bytes: PackedByteArray, failures: Array[String]) -> bool:
	var file := FileAccess.open(path, FileAccess.WRITE)
	if file == null:
		failures.append("could not open %s to set a check up (error %d)" % [path, FileAccess.get_open_error()])
		return false
	var stored := file.store_buffer(bytes)
	file.close()
	if not stored:
		failures.append("could not write %s to set a check up" % path)
	return stored


## **The remembered line is whole or absent, and forgetting it is said when it fails** (S3's
## `fixq-c`, fix passes 3 to 5, items 1b and 1c). The real lobby, pointed at a file of the check's
## own: its reader takes an absent file, an empty one and a folder as no match; remembering writes
## the line whole through the bridge, its bytes exactly what `main`'s writer wrote (the line and a
## newline, by `store_string`), and a line that cannot be written (a folder in the way) is said and
## claims no match; forgetting removes the file, and a removal that fails (a folder in the way) is
## said. What the write does on disk is `tests/write.rs`'s.
func _check_the_remembered_line(failures: Array[String]) -> void:
	var folder := ProjectSettings.globalize_path("user://client_check_lobby")
	if DirAccess.make_dir_recursive_absolute(folder) != OK:
		failures.append("the remembered-line check could not make %s" % folder)
		return
	var path := folder + "/last_match.txt"
	var lobby: Node = LobbyScene.instantiate()
	lobby.remembered = path
	add_child(lobby)
	await get_tree().process_frame
	var line := "check-match\t0x1\t2\t0\t30000\t6\tcustom"
	var state := {"round": 1, "phase": "lull"}
	if lobby.remembered_line() != "":
		failures.append("an absent remembered file reads as `%s`" % lobby.remembered_line())
	if _plain_write(path, PackedByteArray(), failures) and lobby.remembered_line() != "":
		failures.append("an empty remembered file reads as `%s`" % lobby.remembered_line())
	if DirAccess.remove_absolute(path) != OK or DirAccess.make_dir_recursive_absolute(path) != OK:
		failures.append("the remembered-line check could not set up a folder at %s" % path)
	elif lobby.remembered_line() != "":
		failures.append("a folder at the remembered file reads as `%s`" % lobby.remembered_line())
	# Remembering into a folder: not written, said, and no match claimed.
	lobby._line = line
	lobby._remember()
	if not lobby.status_line(state).contains(Strings.text("lobby_not_remembered", {"why": ""})) or lobby.remembered_line() != "":
		failures.append("a line that could not be remembered is not said, or a match is claimed: `%s`" % lobby.status_line(state))
	# Forgetting a folder in the way: said, and not forgotten.
	lobby._forget()
	if lobby._forgotten or not lobby.status_line(state).contains(Strings.text("lobby_not_forgotten", {"why": ""})):
		failures.append("a remembered line that could not be forgotten is not said: `%s`" % lobby.status_line(state))
	if DirAccess.remove_absolute(path) != OK:
		failures.append("the remembered-line check could not remove the folder at %s" % path)
	# Remembering, whole, byte for byte what `main`'s writer wrote.
	lobby._remember()
	var mains := folder + "/mains_writer.txt"
	var file := FileAccess.open(mains, FileAccess.WRITE)
	if file == null or not file.store_string(line + "\n"):
		failures.append("the remembered-line check could not write main's bytes to %s" % mains)
	if file != null:
		file.close()
	if FileAccess.get_file_as_bytes(path) != FileAccess.get_file_as_bytes(mains) or lobby._remember_failed != "":
		failures.append("the remembered line's bytes are not main's: `%s` (%s)" % [FileAccess.get_file_as_string(path), lobby._remember_failed])
	if lobby.remembered_line() != line:
		failures.append("the remembered line reads back as `%s`" % lobby.remembered_line())
	# Forgetting, removed.
	lobby._forget()
	if FileAccess.file_exists(path) or not lobby._forgotten or lobby._forget_failed != "":
		failures.append("an ended match was not forgotten by removing its file (%s)" % lobby._forget_failed)
	for leftover in [path, mains]:
		if FileAccess.file_exists(leftover) and DirAccess.remove_absolute(leftover) != OK:
			failures.append("the remembered-line check could not remove %s" % leftover)
	if DirAccess.remove_absolute(folder) != OK:
		failures.append("the remembered-line check could not remove %s" % folder)
	lobby.queue_free()
	await get_tree().process_frame


## **The refusal names the limit** (fix pass 2, item 3; review 3's G3): once the editor is set up,
## the too-large words carry the shared cap the bridge passed through, never an empty `{limit}`.
func _check_the_limit_is_named(bridge: Node, failures: Array[String]) -> void:
	var cap := str(bridge.watch_transport_limits().get("message_bytes", ""))
	var said := Strings.text("status_call_too_large", {"detail": "5"})
	if cap == "" or Strings.message_limit != cap or not said.contains(cap) or said.contains("{limit}"):
		failures.append("the too-large words do not name the cap `%s`: `%s`" % [cap, said])


## **What a peer takes, and what it does past that** (S3's `fixq-c`, fix pass 3, item 3).
## Through a peer host_link.gd makes (`new_peer`, from the bridge's limits) and its own reader
## (`packets_of`): the worst view page `tests/transport.rs` builds arrives whole, as one message;
## a message one byte past the inbound buffer is never handed over, cut or whole, and Godot
## closes the peer with 1009.
func _check_the_transport(bridge: Node, failures: Array[String]) -> void:
	var limits: Dictionary = bridge.watch_transport_limits()
	# A missing size refuses the peer in words, never a default (fix pass 4).
	var missing: Dictionary = HostLink.new_peer({"outbound_bytes": limits.get("outbound_bytes")})
	if missing.has("peer") or not String(missing.get("refusal", "")).contains("inbound_bytes"):
		failures.append("a peer with no inbound size was made: %s" % missing)
	var page := _worst_page()
	if page.to_utf8_buffer().size() != WORST_PAGE_BYTES:
		failures.append("the worst view page is %d bytes here, not the %d tests/transport.rs builds" % [page.to_utf8_buffer().size(), WORST_PAGE_BYTES])
	var got: Dictionary = await _receive(limits, page)
	var texts: Array = got.get("texts", [])
	if texts.size() != 1 or String(texts[0]) != page:
		failures.append("the worst view page did not arrive whole: %d message(s), %s byte(s)" % [texts.size(), [] if texts.is_empty() else [String(texts[0]).length()]])
	var past := "x".repeat(int(limits.get("inbound_bytes", 0)) + 1)
	got = await _receive(limits, past)
	texts = got.get("texts", [])
	if not texts.is_empty():
		failures.append("a message past the inbound buffer was handed over (%d message(s), the first %d bytes)" % [texts.size(), String(texts[0]).length()])
	if got.get("state", -1) != WebSocketPeer.STATE_CLOSED or got.get("code", -1) != 1009:
		failures.append("a message past the inbound buffer did not close the peer with 1009: %s" % got)
	print("[client-check] the transport: the %d-byte worst page whole; past the %d-byte buffer, nothing handed over and the peer closed with %s (`%s`)" % [WORST_PAGE_BYTES, int(limits.get("inbound_bytes", 0)), got.get("code", -1), got.get("reason", "")])


## `text` sent once from a local server to a peer `host_link.gd` makes, read through its own
## reader: `texts` handed over, the peer's `state`, its close `code` and `reason`.
func _receive(limits: Dictionary, text: String) -> Dictionary:
	var server := TCPServer.new()
	if server.listen(0, "127.0.0.1") != OK:
		return {"texts": [], "state": -1, "code": -1, "reason": "no local port"}
	var made: Dictionary = HostLink.new_peer(limits)
	if not made.has("peer"):
		server.stop()
		return {"texts": [], "state": -1, "code": -1, "reason": String(made.get("refusal", ""))}
	var client: WebSocketPeer = made["peer"]
	if client.connect_to_url("ws://127.0.0.1:%d/" % server.get_local_port()) != OK:
		server.stop()
		return {"texts": [], "state": -1, "code": -1, "reason": "no connection"}
	var sender: WebSocketPeer = null
	var sent := false
	var texts: Array[String] = []
	for frame in 600:
		if sender == null and server.is_connection_available():
			sender = WebSocketPeer.new()
			sender.outbound_buffer_size = text.to_utf8_buffer().size() + 1024
			if sender.accept_stream(server.take_connection()) != OK:
				break
		if sender != null:
			sender.poll()
		client.poll()
		if not sent and sender != null and sender.get_ready_state() == WebSocketPeer.STATE_OPEN and client.get_ready_state() == WebSocketPeer.STATE_OPEN:
			if sender.send_text(text) != OK:
				break
			sent = true
		if client.get_ready_state() == WebSocketPeer.STATE_OPEN:
			texts.append_array(HostLink.packets_of(client))
		if not texts.is_empty() or (sent and client.get_ready_state() == WebSocketPeer.STATE_CLOSED):
			break
		await get_tree().process_frame
	var answer := {"texts": texts, "state": client.get_ready_state(), "code": client.get_close_code(), "reason": client.get_close_reason(), "sent": sent}
	server.stop()
	return answer


## The worst view page, as `crates/client-gdext/tests/transport.rs` builds it and as the gateway
## spells every answer on the wire (`rpc::render`: the canonical writer, two-space indent, one
## entry per line, a trailing newline, which Godot's own `JSON.stringify` with that indent writes
## byte for byte): four chunks of 65 535 bytes of runs, every other chunk of the map one run, and
## 2 000 entities of the committed golden's shape.
static func _worst_page() -> String:
	var chunks := []
	for at in 288:
		chunks.append({"origin": {"x": at * 32, "y": 352, "z": 32}, "voxels_rle": "A".repeat(87380 if at < 4 else 4)})
	var entity := {"id": "s_4000", "kind": "structure", "subtype": "mortar", "owner": "seat.0", "at": {"x": 365, "y": 30, "z": 36}, "hp": 1, "max_hp": 400, "building": true, "look": {"shape": "dish", "x": 1, "y": 1, "z": 1}, "title": "Mortar, going up"}
	var entities := []
	for index in 2000:
		entities.append(entity)
	var page := {"jsonrpc": "2.0", "id": 999999, "result": {"at_ms": 480000, "chunks": chunks, "entities": entities, "next_cursor": "c".repeat(64), "complete": true}}
	return JSON.stringify(page, "  ", false) + "\n"


## **A close on a message is said, with the connection's state** (fix passes 3 to 5, item 3).
## A 1009 with no call in flight carried nothing, so nothing is said as closed on a message; the
## rig's reconnect policy has the link opened again at once (its first retry); and the words for a
## close the rig did record (on the map view or an editor call, `tests` in `rig.rs`) name the code
## and the connection's state, as the bridge's `closed_on` gives them.
func _check_a_close_on_a_message_is_said(bridge: Node, failures: Array[String]) -> void:
	bridge.watch_dropped(1, 1009)
	if bridge.watch_state().has("closed_on"):
		failures.append("a 1009 close that carried no call is said as a close on a message: %s" % bridge.watch_state().get("closed_on"))
	if String(bridge.watch_link_action(1)) != "connect":
		failures.append("the seat link's first reconnect is not due at once: %s" % bridge.watch_link_action(1))
	bridge.watch_opened(1)
	var closed := {"connection": "seat", "code": 1009, "call": "view", "open": false}
	var said := Lobby.closed_on_line({"closed_on": closed})
	if not said.contains("1009") or not said.contains(Strings.text("link_reopening")) or not said.contains(Strings.text("call_word_view")):
		failures.append("a 1009 close is not said with its code, its call and the connection's state: `%s`" % said)
	closed["open"] = true
	said = Lobby.closed_on_line({"closed_on": closed})
	if not said.contains(Strings.text("link_open")):
		failures.append("a connection open again after a close on a message is not said so: `%s`" % said)


## **Each instance keeps its own log** (finding N): a second logger starting leaves the first's
## file whole and still written, each process's path is its own, and the prune keeps KEPT.
func _check_the_logs(failures: Array[String]) -> void:
	var folder := "user://client_check_logs"
	DirAccess.make_dir_recursive_absolute(folder)
	var first_path := "%s/client-1.log" % folder
	var second_path := "%s/client-2.log" % folder
	var first := InstanceLog.new(first_path)
	first._log_message("first, before\n", false)
	var second := InstanceLog.new(second_path)
	second._log_message("second\n", false)
	first._log_message("first, after\n", false)
	first._log_error("f", "file", 1, "code", "said", false, 0, [])
	var first_says := FileAccess.get_file_as_string(first_path)
	var second_says := FileAccess.get_file_as_string(second_path)
	if not ("first, before" in first_says and "first, after" in first_says and "ERROR: said" in first_says) or "second" in first_says:
		failures.append("the first instance's log is not its own whole: `%s`" % first_says)
	if second_says.strip_edges() != "second":
		failures.append("the second instance's log is not its own: `%s`" % second_says)
	if InstanceLog.path_of(1) == InstanceLog.path_of(2):
		failures.append("two processes name one log file")
	first = null
	second = null
	for number in InstanceLog.KEPT + 2:
		FileAccess.open("%s/client-%d.log" % [folder, number + 10], FileAccess.WRITE).close()
	InstanceLog.prune(folder)
	var left := DirAccess.get_files_at(folder)
	if left.size() != InstanceLog.KEPT:
		failures.append("the prune left %d logs, not %d: %s" % [left.size(), InstanceLog.KEPT, left])
	for name in left:
		DirAccess.remove_absolute("%s/%s" % [folder, name])
	DirAccess.remove_absolute(folder)


## **The match's sounds** (the watch pass's W3, decisions-log item 282): the lobby's sound node
## has a pool for each of the bridge's eleven sounds, as many players as its `voices` say, each an
## `AudioStreamWAV` of the bridge's samples on the SFX bus, and the SFX and Music buses are sent
## to Master, with a hard limiter on SFX. Outside a Push nothing is heard: two views through the
## bridge with a structure going up make no cue. Its rig answered with a Push footer, a third
## view with a new structure going up makes a `hammer` cue, which the lobby's own frame plays at
## that structure. More of one sound in a frame than it starts are counted as crowded, a full pool
## nearer than the cue as busy. The strip's Volume and Mute set the Master bus, a volume of
## nothing muting it. The checks run on the dummy audio driver, so this is what is played and
## where, never what is heard.
func _check_the_sound(failures: Array[String]) -> void:
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	var sound: Node3D = lobby.sound()
	var bridge: Node = lobby.vista.bridge
	var bank: Array = bridge.sound_bank()
	if bank.size() != 11 or sound.sounds().size() != 11:
		failures.append("the sound bank holds %d sounds and the node plays %d, not 11" % [bank.size(), sound.sounds().size()])
	for entry in bank:
		var name := String(entry["name"])
		var players: Array = sound.players(name)
		if players.size() != int(entry["voices"]) or players.is_empty():
			failures.append("`%s` has %d players for %d voices" % [name, players.size(), int(entry["voices"])])
			continue
		var stream: AudioStreamWAV = (players[0] as AudioStreamPlayer3D).stream
		var pcm: PackedByteArray = entry["pcm"]
		if stream.format != AudioStreamWAV.FORMAT_16_BITS or stream.stereo or stream.mix_rate != int(entry["rate"]) or stream.data != pcm or pcm.size() < 4000:
			failures.append("`%s` is not the bridge's 16-bit mono wave: %d bytes" % [name, pcm.size()])
		if String((players[0] as AudioStreamPlayer3D).bus) != "SFX":
			failures.append("`%s` does not play on the SFX bus" % name)
	for bus in ["SFX", "Music"]:
		var index := AudioServer.get_bus_index(bus)
		if index == -1 or AudioServer.get_bus_send(index) != "Master":
			failures.append("the %s bus is missing or not sent to Master" % bus)
	var sfx := AudioServer.get_bus_index("SFX")
	var limited := false
	for effect in AudioServer.get_bus_effect_count(sfx):
		limited = limited or AudioServer.get_bus_effect(sfx, effect) is AudioEffectHardLimiter
	if not limited:
		failures.append("the SFX bus has no hard limiter")
	# Outside a Push: the views are remembered, nothing is heard.
	var site := Vector3i(-1, -1, -1)
	var keyframe := FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false)
	var built := FileAccess.get_file_as_string("res://fixtures/view_built.jsonl").split("\n", false)
	for line in keyframe:
		bridge.view_apply(line)
	if not bridge.sound_cues().is_empty():
		failures.append("a view outside a Push was heard")
	# Into a Push: the rig's frames answered with a Push footer.
	bridge.watch_begin()
	bridge.watch_opened(0)
	bridge.watch_opened(1)
	for _frame in 60:
		for frame in bridge.watch_outbox():
			bridge.watch_receive(int(frame[0]), _answer(String(frame[1]), "").replace("\"phase\":\"lull\"", "\"phase\":\"push\""))
		if String(bridge.watch_state().get("phase", "")) == "push":
			break
		await get_tree().process_frame
	if String(bridge.watch_state().get("phase", "")) != "push":
		failures.append("the sound check could not put its rig in a Push: %s" % bridge.watch_state())
	for line in keyframe:
		bridge.view_apply(line)
	for line in built:
		var view: Dictionary = bridge.view_apply(line)
		for entity in view.get("entities", []):
			if entity.get("building", false):
				site = entity["at"]
	var played: int = sound.played
	lobby._sound.play_cues()
	var goal := Vector3(site.x + 0.5, site.z, site.y + 0.5)
	var playing: Array = sound.players("hammer").filter(func(player: AudioStreamPlayer3D) -> bool: return player.playing)
	if site == Vector3i(-1, -1, -1) or sound.played != played + 1 or playing.is_empty() or not (playing[0] as AudioStreamPlayer3D).global_position.is_equal_approx(goal):
		failures.append("a structure going up in a Push did not play a `hammer` at %s through the lobby's frame (played %d)" % [goal, sound.played - played])
	else:
		print("[client-check] the sounds: %d made, a `hammer` played at %s" % [bank.size(), goal])
	# Crowded and busy.
	var crowded: int = sound.crowded
	for player in sound.players("kill"):
		(player as AudioStreamPlayer3D).stop()
	var listener := Vector3.ZERO
	for x in 4:
		sound.play_at("kill", Vector3(x, 0, 0), listener)
	var busy: int = sound.busy
	sound.play_at("kill", Vector3(9000, 0, 0), listener)
	if sound.busy != busy + 1:
		failures.append("a cue farther than every player of its full pool was played, not counted as busy")
	sound.play_at("kill", Vector3(0.5, 0, 0), listener)
	if sound.busy != busy + 1:
		failures.append("a cue nearer than a playing player of its full pool did not take it")
	if sound.crowded != crowded:
		failures.append("play_at counted a crowd")
	var master := AudioServer.get_bus_index("Master")
	lobby._volume.value = 0.5
	if not is_equal_approx(AudioServer.get_bus_volume_db(master), linear_to_db(0.5)) or AudioServer.is_bus_mute(master):
		failures.append("the Volume slider did not set the Master bus: %f dB" % AudioServer.get_bus_volume_db(master))
	lobby._volume.value = 0.0
	if not AudioServer.is_bus_mute(master):
		failures.append("a volume of nothing did not mute the Master bus")
	lobby._volume.value = 0.8
	lobby._mute.button_pressed = true
	if not AudioServer.is_bus_mute(master):
		failures.append("Mute did not silence the Master bus")
	lobby._mute.button_pressed = false
	if AudioServer.is_bus_mute(master):
		failures.append("Mute off left the Master bus silent")
	lobby.queue_free()
	await get_tree().process_frame


## **News arriving** (M7's `sense4-news`), through the lobby's own frames. In a Push, three late rows
## of one homecoming give one ring and one `knock` at the Stake the gateway named, no sound of what
## they tell, and the camera to that Stake; the same rows read again give nothing. The contacts a
## page remembers fade in, a page that says the same starts none again, and one at a new place fades
## in alone, while one that walks out of sight does not; ground that changed cross-fades, and its
## first drawing in a match does not. A still picture ends all of it, and a Lull fades nothing in.
func _check_news_arriving(failures: Array[String]) -> void:
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	var vista: Node3D = lobby.vista
	var bridge: Node = vista.bridge
	# This check moves the frames by hand.
	lobby.set_process(false)
	vista.set_process(false)
	vista.my_seat = "seat.0"
	bridge.watch_begin()
	bridge.watch_opened(0)
	bridge.watch_opened(1)
	# The ground's first drawing.
	var drain := func() -> void:
		while int(bridge.view_drain(vista.rig.camera.global_position).get("pending", 0)) > 0:
			pass
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		vista.take_view(bridge.view_apply(line))
	drain.call()
	var first: int = bridge.view_fade(0.0)
	var stake := Vector3i(28, 182, 30)
	var late := []
	for case in [["unit_destroyed", 200], ["loss_reported", 240], ["killing_shot", 250]]:
		late.append("{\"at_ms\":61000,\"kind\":\"%s\",\"text\":\"late\",\"seen_ms\":9000,\"at\":{\"x\":%d,\"y\":180,\"z\":30},\"told_at\":{\"x\":28,\"y\":182,\"z\":30}}" % case)
	var fed := [0]
	var turn := func() -> void:
		for frame in bridge.watch_outbox():
			var answer := _answer(String(frame[1]), "").replace("\"phase\":\"lull\"", "\"phase\":\"push\"")
			# The match moved, so the feed is asked again.
			if "\"advance_push\"" in String(frame[1]):
				var asked := RegEx.create_from_string("\"ms\": *([0-9]+)").search(String(frame[1])).get_string(1)
				answer = answer.replace("\"result\":{", "\"result\":{\"advanced_ms\":%s," % asked)
			if "\"get_segment_feed\"" in String(frame[1]):
				answer = answer.replace("\"result\":{", "\"result\":{\"events\":[%s],\"next_cursor\":\"f\"," % ",".join(late))
				fed[0] += 1
			lobby._on_received(bridge.watch_receive(int(frame[0]), answer))
	for _frame in 240:
		turn.call()
		if fed[0] > 0 and bridge.director_on():
			break
		await get_tree().process_frame
	if fed[0] == 0 or not bridge.director_on():
		failures.append("news arriving: the check could not put its rig in a Push with a feed: %s" % bridge.watch_state())
		lobby.queue_free()
		return
	var foot := Vector3(stake.x + 0.5, stake.z, stake.y + 0.5)
	var rings: Array = vista.news_rings()
	if rings.size() != 1 or not Vector2(rings[0].position.x, rings[0].position.z).is_equal_approx(Vector2(foot.x, foot.z)):
		failures.append("news arriving: %d ring(s) went out, not one from the Stake" % rings.size())
	var cues: Array = bridge.sound_cues()
	if cues.size() != 1 or String(cues[0]["sound"]) != "knock" or cues[0]["at"] != stake:
		failures.append("news arriving: the ear heard %s, not one knock at the Stake" % [cues])
	var shot: Dictionary = bridge.director_shot()
	if shot.get("at") != stake or shot.get("drift", true):
		failures.append("news arriving: the camera's shot is %s, not the Stake" % shot)
	# The same rows read again.
	var read: int = fed[0]
	for _frame in 240:
		turn.call()
		if fed[0] > read:
			break
		await get_tree().process_frame
	if fed[0] == read or vista.news_rings().size() != 1 or not bridge.sound_cues().is_empty():
		failures.append("news arriving: the feed read %d time(s) gave %d rings" % [fed[0], vista.news_rings().size()])
	# The ground changes.
	for line in FileAccess.get_file_as_string("res://fixtures/view_built.jsonl").split("\n", false):
		vista.take_view(bridge.view_apply(line))
	drain.call()
	var changed: int = bridge.view_fade(0.0)
	if first != 0 or changed < 1:
		failures.append("news arriving: %d chunk(s) faded in at the first drawing and %d at a change" % [first, changed])
	# The contacts.
	var page := FileAccess.get_file_as_string("res://fixtures/view_last_sightings.jsonl")
	var shown := func(id: String) -> float: return 1.0 - (vista.remembered_node(id).get_node("Body") as GeometryInstance3D).transparency
	vista.settle_markers()
	if bridge.view_fade(0.0) != 0 or not vista.news_rings().is_empty():
		failures.append("news arriving: a still picture left a fade or a ring")
	vista.take_view(bridge.view_apply(page))
	if vista.arriving() != 7 or not is_zero_approx(shown.call("u_22")):
		failures.append("news arriving: %d of 7 contacts are fading in, one %f drawn" % [vista.arriving(), shown.call("u_22")])
	vista.news_came_home(stake)
	var ring: MeshInstance3D = vista.news_rings()[0]
	var wide := ring.scale.x
	vista._draw_arrivals(vista.MARK_FADE * 0.5)
	vista.take_view(bridge.view_apply(page))
	if not is_equal_approx(shown.call("u_22"), 0.5) or ring.scale.x <= wide or vista.news_rings().size() != 1:
		failures.append("news arriving: half the time on, a contact is %f drawn and the ring %f wide" % [shown.call("u_22"), ring.scale.x])
	vista._draw_arrivals(vista.MARK_FADE)
	if vista.arriving() != 0 or not is_equal_approx(shown.call("u_22"), 1.0) or not vista.news_rings().is_empty():
		failures.append("news arriving: past its time %d contact(s) and %d ring(s) are not done" % [vista.arriving(), vista.news_rings().size()])
	vista.take_view(bridge.view_apply(page.replace("{\"x\": 42,\"y\": 190", "{\"x\": 45,\"y\": 191")))
	if vista.arriving() != 1 or not is_zero_approx(shown.call("u_22")):
		failures.append("news arriving: a contact at a new place does not fade in alone: %d" % vista.arriving())
	vista.settle_markers()
	# One contact comes into sight and walks out of it again: no news.
	var contact := "{\"id\": \"u_21\",\"kind\": \"unit\",\"subtype\": \"raider\",\"owner\": \"seat.1\",\"at\": {\"x\": 42,\"y\": 184,\"z\": 30},\"title\": \"Raider\""
	var met := page.replace(contact + ",\"seen_age_ms\": 20000,\"age_step\": \"fresh\"},", "").replace("\"entities\": [", "\"entities\": [%s}," % contact)
	vista.take_view(bridge.view_apply(met))
	var in_sight: bool = vista.marker_node("u_21") != null and vista.remembered_node("u_21") == null
	vista.settle_markers()
	vista.take_view(bridge.view_apply(page))
	if not in_sight or vista.arriving() != 0 or not is_equal_approx(shown.call("u_21"), 1.0):
		failures.append("news arriving: a contact that walked out of sight (seen: %s) fades in as news: %d" % [in_sight, vista.arriving()])
	vista.take_view(bridge.view_apply(FileAccess.get_file_as_string("res://fixtures/view_unconfirmed.jsonl")))
	if vista.arriving() != 0:
		failures.append("news arriving: %d contact(s) fade in in a Lull" % vista.arriving())
	# A new match on the same vista: its ground is drawn at once, over a fade and over the old ground.
	var ground := func(fixture: String) -> void:
		for line in FileAccess.get_file_as_string(fixture).split("\n", false):
			vista.take_view(bridge.view_apply(line))
		drain.call()
	ground.call("res://fixtures/view_keyframe.jsonl")
	var again: int = bridge.view_fade(0.0)
	bridge.watch_begin()
	var ended: int = bridge.view_fade(0.0)
	ground.call("res://fixtures/view_built.jsonl")
	var afresh: int = bridge.view_fade(0.0)
	if again < 1 or ended != 0 or afresh != 0:
		failures.append("news arriving: of %d chunk(s) fading %d still are in a new match, and %d fade in at its first drawing" % [again, ended, afresh])
	print("[client-check] news arriving: one ring, one knock and the camera at %s; %d chunk(s) cross-fade" % [stake, changed])
	lobby.queue_free()
	await get_tree().process_frame


## **The veil** (M7's `sense4-ground`), over the map the opening keyframe says seven cells of are seen:
## a seen cell is clear and one never seen is not, from the first page on; a cell newly seen clears
## over the fade's time, and one no longer seen closes again; cells of another map leave the veil as
## it is, and a full list clears all of it. The ground alone is on the layer the decal takes, with
## an editor open and its marks drawn. The motes hang over the ground of their own columns, over each
## cell as thick as it is veiled, and a still picture holds them where they start. A new match has
## none of it until its own cells are sent, and no mote hangs where the client holds no ground.
func _check_the_veil(failures: Array[String]) -> void:
	var vista: Node3D = VistaScene.instantiate()
	add_child(vista)
	vista.configure()
	var bridge: Node = vista.bridge
	# This check moves the frames by hand.
	vista.set_process(false)
	bridge.watch_begin()
	var veil: Node3D = vista.get_node("Veil")
	var decal: Decal = veil.get_node("Ash")
	if veil.visible or vista.veiled_at(100, 100) != 0.0:
		failures.append("the veil: it is drawn before any cell is sent")
	var core := Vector2i(358, 24)
	var far := Vector2i(100, 100)
	var page := func(width: int, count: int, seen: int, chunks := "") -> Dictionary:
		var cells := PackedByteArray()
		cells.resize(count)
		cells.fill(seen)
		return bridge.view_apply("{\"next_cursor\":\"c\",\"complete\":true,\"chunks\":[%s],\"seen_cells\":{\"width\":%d,\"cells\":\"%s\"},\"_status\":{\"phase\":\"lull\",\"round\":3}}" % [chunks, width, Marshalls.raw_to_base64(cells)])
	# The ground of one chunk alone, the first of the keyframe's: a mote over it, and none elsewhere.
	var keyframe := FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl")
	var chunk := RegEx.create_from_string("\\{\\s*\"origin\":\\s*\\{[^}]*\\}[^}]*\\}").search(keyframe).get_string()
	vista.take_view(page.call(24, 576, 0, chunk))
	vista._process(0.0)
	var held := 0
	var bare := 0
	for motes in veil.motes():
		for one in motes:
			var known: bool = one["at"].x < 32.0 and one["at"].z < 32.0
			held += int(known)
			bare += int(is_equal_approx(one["share"], 1.0) != known or (not known and one["share"] != 0.0))
	if vista.veiled_at(far.x, far.y) != 1.0 or held == 0 or bare != 0:
		failures.append("the veil: %d motes are wrong where one chunk's ground is held, under %d" % [bare, held])
	bridge.watch_begin()
	for line in keyframe.split("\n", false):
		vista.take_view(bridge.view_apply(line))
	vista._process(0.0)
	if not veil.visible or vista.veiled_at(core.x, core.y) != 0.0 or vista.veiled_at(far.x, far.y) != 1.0:
		failures.append("the veil: the core's ground is %f veiled and ground never seen %f" % [vista.veiled_at(core.x, core.y), vista.veiled_at(far.x, far.y)])
	var reach := AABB(decal.position - decal.size * 0.5, decal.size)
	if not reach.encloses(AABB(Vector3.ZERO, MAP_EXTENT)):
		failures.append("the veil: the decal covers %s, not the map" % reach)
	# Every node the vista and the editor draw is on a layer the decal does not take.
	vista.take_view(bridge.view_apply(FileAccess.get_file_as_string("res://fixtures/view_unconfirmed.jsonl")))
	vista.settle_markers()
	var editor: CanvasLayer = CanvasLayer.new()
	editor.set_script(EditorPanel)
	add_child(editor)
	editor.setup(vista)
	editor.set_process(false)
	var place := Vector3i(far.x, far.y, 30)
	var corner := place + Vector3i(4, 0, 4)
	editor._draw_build([{"step": 1, "blueprint": "wall", "anchor": "voxel", "at": place, "has_box": true, "box_min": place, "box_max": corner}])
	editor._draw_attack([{"step": 2, "aim": "voxel", "at": place}])
	editor._draw_route({"current": true, "points": [place, corner], "legs": PackedInt64Array([1000])}, true, "")
	editor._draw_ghost({"at": place, "state": "legal"})
	if editor.build_marks().size() != 1 or editor._attack_marks.get_child_count() != 1 or editor._route_labels.get_child_count() != 1 or not editor._ghost.visible or [editor._route_mesh, editor._build_boxes].any(func(drawn: MeshInstance3D) -> bool: return drawn.mesh.get_surface_count() != 1):
		failures.append("the veil: the editor's marks are not all drawn over it")
	var veiled := vista.find_children("*", "GeometryInstance3D", true, false).filter(func(one: GeometryInstance3D) -> bool: return (one.layers & decal.cull_mask) != 0)
	if not veiled.is_empty() or decal.cull_mask == 0:
		failures.append("the veil: %d node(s) that are not the ground lie under it" % veiled.size())
	editor.queue_free()
	# The motes: over the ground of their own columns, as thick as their cell is veiled, and still.
	var layers: Array = veil.get_node("Motes").get_children()
	var hung := 0
	var astray := 0
	for motes in veil.motes():
		for one in motes:
			var at: Vector3 = one["at"]
			var column := Vector2i(floori(at.x), floori(at.z))
			hung += 1
			var ground: Array = bridge.view_ground_line(column, column)
			var over: float = at.y - ground[0].z if ground.size() == 1 else INF
			if over < veil.MOTE_LOW - 0.001 or over > veil.MOTE_HIGH + 0.001 or not is_equal_approx(one["share"], vista.veiled_at(column.x, column.y)):
				astray += 1
	if hung != 576 * veil.MOTES_A_CELL * layers.size() or astray != 0:
		failures.append("the veil: %d of %d motes are not where the veil hangs" % [astray, hung])
	vista._process(3.0)
	if layers.any(func(motes: Node3D) -> bool: return motes.position != Vector3.ZERO):
		failures.append("the veil: the motes drift in a still picture")
	# Cells newly seen, and one no longer seen: what the commander alone had in sight.
	vista.take_view(page.call(24, 576, 1))
	vista._process(0.5)
	var half: float = vista.veiled_at(far.x, far.y)
	if half <= 0.3 or half >= 0.7 or layers.all(func(motes: Node3D) -> bool: return motes.position == Vector3.ZERO):
		failures.append("the veil: half a second on, a cell newly seen is %f veiled" % half)
	print("[client-check] the veil: two pages of cells that are not the map's are refused below, which is the check")
	if not page.call(24, 552, 0).is_empty() or not page.call(12, 576, 0).is_empty():
		failures.append("the veil: cells of another map were taken")
	vista._process(0.6)
	if veil.visible or vista.veiled_at(far.x, far.y) != 0.0 or vista.veiled_at(core.x, core.y) != 0.0:
		failures.append("the veil: a map all of it seen is %f veiled" % vista.veiled_at(far.x, far.y))
	vista.take_view(page.call(24, 576, 0))
	vista._process(1.1)
	if not veil.visible or vista.veiled_at(core.x, core.y) != 1.0:
		failures.append("the veil: ground no longer seen is %f veiled" % vista.veiled_at(core.x, core.y))
	bridge.watch_begin()
	vista._process(0.0)
	if veil.visible or vista.veiled_at(core.x, core.y) != 0.0:
		failures.append("the veil: a new match begins under the last one's")
	print("[client-check] the veil: clear over the core, whole over ground never seen, %f half a second after it is" % half)
	vista.queue_free()
	await get_tree().process_frame


## **Heard gunfire** (M8's `ears5`), from the gateway's own pages (`view_heard.jsonl`): every square a
## patch of the page covers is shaded by the look of the freshest that covers it and no other square
## is, each whole square of one colour inside its edge's line, so a patch has no mark in it and two of
## one look are one wash; what the seat was not told is a striped picture of its own. Under the cursor
## are the words of the freshest patch there, always "unconfirmed" and never a count; none is said off
## the patches. In a Push a patch that begins to be heard now is one `thud` at the ground in its
## middle, and one last heard more than ten seconds before, or sent again, is none. A view with none heard takes the wash away, and
## the wash lies on the ground's layer alone.
func _check_what_was_heard(failures: Array[String]) -> void:
	var vista: Node3D = VistaScene.instantiate()
	add_child(vista)
	vista.configure()
	var bridge: Node = vista.bridge
	# This check moves the frames by hand.
	vista.set_process(false)
	bridge.watch_begin()
	bridge.watch_opened(0)
	bridge.watch_opened(1)
	for _frame in 60:
		for frame in bridge.watch_outbox():
			bridge.watch_receive(int(frame[0]), _answer(String(frame[1]), "").replace("\"phase\":\"lull\"", "\"phase\":\"push\""))
		if String(bridge.watch_state().get("phase", "")) == "push":
			break
		await get_tree().process_frame
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		vista.take_view(bridge.view_apply(line))
	var heard: Node3D = vista.heard()
	var told: Decal = heard.get_node("Told")
	var untold: Decal = heard.get_node("Untold")
	if told.visible or untold.visible or heard.words_at(bridge, 200, 200) != "":
		failures.append("what was heard: something is drawn or said before any is sent")
	var pages := FileAccess.get_file_as_string("res://fixtures/view_heard.jsonl").split("\n", false)
	# The looks by the wire's own words, as `heard.gd` lists their shares.
	var look_of := func(row: Dictionary) -> int:
		return 1 if row.get("now", false) else 2 + ["fresh", "a_minute", "three_minutes", "older"].find(row["age_step"])
	var thuds := []
	var none := "{\"next_cursor\":\"c\",\"complete\":true,\"_status\":{\"phase\":\"push\",\"round\":3}}"
	var heard_now := func() -> Array:
		return bridge.sound_cues().filter(func(cue: Dictionary) -> bool: return cue["sound"] == "thud").map(func(cue: Dictionary) -> Vector3i: return cue["at"])
	for line in pages:
		vista.take_view(bridge.view_apply(line))
		var rows: Array = JSON.parse_string(line)["heard"]
		for unreported in [false, true]:
			var drawn: PackedByteArray = heard.looks(unreported)
			var astray := 0
			for square in 256:
				var want := 0
				for row in rows:
					var bits := Marshalls.base64_to_raw(row["patch"])
					if row.get("unreported", false) == unreported and (bits[square >> 3] >> (square & 7)) & 1 == 1:
						want = look_of.call(row) if want == 0 else mini(want, look_of.call(row))
				astray += int(drawn[square] != want)
			if drawn.size() != 256 or astray != 0:
				failures.append("what was heard: %d squares are not drawn as sent, unreported %s" % [astray, unreported])
		thuds.append(heard_now.call())
		# A Push's first view may still tell the last one's as heard now, so it is only remembered: here
		# the first page and the last. After a view of the same Push with none, the last page has two that
		# begin, each played at its own middle; what a scout alone heard is never one.
		if thuds.size() == 3:
			if thuds != [[], [], []]:
				failures.append("what was heard: a first view of a Push, or a Lull's, is heard as %s" % [thuds])
			bridge.view_apply(none)
			bridge.view_apply(line)
			thuds[2] = heard_now.call()
	var columns: Array = thuds[2].map(func(at: Vector3i) -> Vector2i: return Vector2i(at.x, at.y))
	if columns != [Vector2i(216, 216), Vector2i(233, 185)]:
		failures.append("what was heard: the thuds of the three pages are %s" % [thuds])
	for at in thuds[2]:
		var ground: Array = bridge.view_ground_line(Vector2i(at.x, at.y), Vector2i(at.x, at.y))
		if ground.size() != 1 or ground[0] != at:
			failures.append("what was heard: a thud at %s is not on its ground %s" % [at, ground])
	# A Push that ends between the pages of a held listing: a row of the second heard now is of that Push.
	var rows: Array = JSON.parse_string(pages[2])["heard"]
	var switch := ",\"unreported_view_available\":true,\"unreported_view_on\":true"
	var part := func(of: Array, phase: String) -> String:
		return "{\"next_cursor\":\"c\",\"complete\":%s,\"heard\":[%s]%s,\"_status\":{\"phase\":\"%s\",\"round\":3}}" % [phase == "recap", ",".join(of.map(func(row: Dictionary) -> String: return JSON.stringify(row))), switch, phase]
	if bridge.view_apply(part.call(rows.slice(0, 1), "push")).is_empty() or bridge.view_apply(part.call(rows.slice(1), "recap")).is_empty() or not bridge.sound_cues().is_empty():
		failures.append("what was heard: a listing whose Push ended between its pages is refused, or heard again")
	vista.take_view(bridge.view_apply(pages[2]))
	if bridge.sound_cues().any(func(cue: Dictionary) -> bool: return cue["sound"] == "thud"):
		failures.append("what was heard: gunfire that goes on is heard again")
	# The pictures: each square one colour inside its edge's line.
	for one in [[told, heard.WASH_COLOUR, false], [untold, heard.UNTOLD_COLOUR, true]]:
		var image: Image = heard.picture(heard.looks(one[2]), one[1], one[2])
		var marked := 0
		var lines := 0
		for square in 256:
			var look: int = heard.looks(one[2])[square]
			var corner := Vector2i(square & 15, square >> 4) * int(heard.PIXELS)
			for step in range(heard.EDGE, heard.PIXELS - heard.EDGE):
				var pixel := image.get_pixelv(corner + Vector2i(step, int(heard.PIXELS) >> 1))
				var share: float = heard.WASH_SHARE[look]
				if one[2] and posmod(step + (int(heard.PIXELS) >> 1), heard.STRIPE_EVERY) >= heard.STRIPE:
					share = 0.0
				marked += int(absf(pixel.a - share) > 0.003)
			# Along the wash's outer side, the edge's line in the wash's own colour.
			if look != 0 and ((square & 15) == 0 or heard.looks(one[2])[square - 1] == 0):
				var line := image.get_pixelv(corner + Vector2i(0, int(heard.PIXELS) >> 1))
				lines += 1
				marked += int(absf(line.a - heard.EDGE_SHARE) > 0.003 or Vector3(line.r - one[1].r, line.g - one[1].g, line.b - one[1].b).length() > 0.01)
		if marked != 0 or lines == 0 or not (one[0] as Decal).visible or image.get_size() != Vector2i.ONE * int(heard.ALONG * heard.PIXELS):
			failures.append("what was heard: %d pixels of a wash, unreported %s, are not its square's own" % [marked, one[2]])
		var reach := AABB(one[0].position - one[0].size * 0.5, one[0].size)
		# As far as the map's own sides but for a hair, so the walls there, which face out, take none.
		var inside := AABB(Vector3(1.0, 0.0, 1.0), MAP_EXTENT - Vector3(2.0, 0.0, 2.0))
		if not reach.encloses(inside) or reach.position.x <= 0.0 or reach.position.z <= 0.0 or reach.end.x >= MAP_EXTENT.x or reach.end.z >= MAP_EXTENT.z or one[0].global_basis != Basis.IDENTITY:
			failures.append("what was heard: the wash covers %s, turned %s, not the map" % [reach, one[0].global_basis])
		var under := vista.find_children("*", "GeometryInstance3D", true, false).filter(func(node: GeometryInstance3D) -> bool: return (node.layers & one[0].cull_mask) != 0)
		if one[0].cull_mask == 0 or not under.is_empty():
			failures.append("what was heard: %d node(s) that are not the ground lie under the wash" % under.size())
	var shares: Array = heard.WASH_SHARE.slice(1)
	var fading := shares.duplicate()
	fading.sort()
	fading.reverse()
	if shares != fading or shares.back() <= 0.0 or shares[0] >= heard.EDGE_SHARE or heard.WASH_SHARE[0] != 0.0 or shares.any(func(share: float) -> bool: return shares.count(share) != 1):
		failures.append("what was heard: the shares by age are %s, under an edge of %s" % [shares, heard.EDGE_SHARE])
	if told.sorting_offset >= untold.sorting_offset or told.sorting_offset <= 0.0:
		failures.append("what was heard: what was not told is not drawn over what was, or either under the veil")
	var said := {
		Vector2i(216, 216): "Gunfire, faint, unconfirmed.\nHeard in the last ten seconds.",
		Vector2i(130, 218): "Gunfire, clear, unconfirmed.\nHeard less than a minute ago.",
		Vector2i(200, 60): "Gunfire, faint, unconfirmed.\nHeard a minute ago or more.",
		Vector2i(340, 300): "Unreported: gunfire, clear, unconfirmed.\nHeard less than a minute ago.",
		Vector2i(20, 20): "",
		Vector2i(-1, 200): "",
		Vector2i(384, 200): "",
	}
	for column in said:
		var words: String = heard.words_at(bridge, column.x, column.y)
		if words != said[column]:
			failures.append("what was heard: over %s is said `%s`, not `%s`" % [column, words, said[column]])
	heard.say(said[Vector2i(216, 216)], Vector2(5000, 5000))
	var box: Label = heard.get_node("Over/Words")
	if heard.said() == "" or box.position != (get_viewport().get_visible_rect().size - box.size).max(Vector2.ZERO) or box.mouse_filter != Control.MOUSE_FILTER_IGNORE:
		failures.append("what was heard: the words stand at %s, off the screen or under the mouse" % box.get_rect())
	vista.rig.frame_extent(MAP_EXTENT)
	heard.point(vista, vista.rig.camera)
	print("[client-check] heard gunfire: %d squares washed, a thud at %s, `%s` said" % [256 - heard.looks(false).count(0), columns, said[Vector2i(216, 216)].replace("\n", " ")])
	vista.take_view(bridge.view_apply(none))
	heard.point(vista, vista.rig.camera)
	if told.visible or untold.visible or heard.said() != "" or heard.words_at(bridge, 216, 216) != "":
		failures.append("what was heard: a view with none leaves the last one's")
	vista.queue_free()
	await get_tree().process_frame


## **A live Push is heard** (M8's `ears5`): what the view alone tells, through the rig's own frames and
## not `view_apply`, since the rig says which page begins the view afresh. A hit, a shot, a structure
## going up and gunfire that begins are one sound each, in the view that first tells them, however many
## whole views came before it. A keyframe, asked for after the gateway refused a cursor as stale, plays
## nothing of what it holds, and the view after it is heard again. Nor does a Push's first view play
## the last Push's gunfire, still "now" because no time passes in a Lull. A view this client cannot read
## is said on the lobby's line, until one is read again.
func _check_a_live_push_is_heard(failures: Array[String]) -> void:
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	lobby.set_process(false)
	var vista: Node3D = lobby.vista
	vista.set_process(false)
	var bridge: Node = vista.bridge
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		vista.take_view(bridge.view_apply(line))
	bridge.watch_begin()
	bridge.watch_opened(0)
	bridge.watch_opened(1)
	# Each view: the gun's hit points, whether it fired, the sites going up, and the squares heard now.
	var push := [
		[90, false, [], []],
		[90, false, [], []],
		[50, false, [], []],
		[50, true, [], []],
		[50, false, ["s_1"], []],
		[50, false, ["s_1"], [17]],
		[50, false, ["s_1"], [17]],
		"stale",
		[10, true, ["s_1", "s_2"], [17, 200]],
		[5, false, ["s_1", "s_2"], [17, 200]],
	]
	var want := [[], [], ["hit"], ["shot"], ["hammer"], ["thud"], [], [], ["hit"]]
	var got := await _play_views(vista, "push", push)
	if got != want:
		failures.append("a live Push: its views are heard as %s, not %s" % [got, want])
	var quiet := await _play_views(vista, "lull", [[5, false, ["s_1", "s_2"], []]])
	var next := await _play_views(vista, "push", [[5, false, ["s_1", "s_2"], [17, 200]], [5, false, ["s_1", "s_2"], [17, 200]], [5, false, ["s_1", "s_2"], [17, 60, 200]]])
	if quiet != [[]] or next != [[], [], ["thud"]]:
		failures.append("a live Push: after a Lull heard as %s the next one's views are heard as %s" % [quiet, next])
	print("[client-check] a live Push, view by view: %s, then a Lull %s and a Push %s" % [got, quiet, next])
	var line := func() -> String: return lobby.status_line(bridge.watch_state())
	var words: String = Strings.text("lobby_view_unread")
	var before: String = line.call()
	print("[client-check] a live Push: a view with a patch cut short is refused below, which is the check")
	var broken := await _play_views(vista, "push", ["broken"])
	var during: String = line.call()
	bridge.view_apply("{\"next_cursor\":\"c\",\"complete\":true,\"_status\":{\"phase\":\"push\",\"round\":1}}")
	if broken != [["refused"]] or words in before or not words in during or words in line.call():
		failures.append("a live Push: a view that cannot be read is said as `%s`, then `%s`" % [during, line.call()])
	lobby.queue_free()
	await get_tree().process_frame


## Answers the rig's calls in `phase`, its views in turn with `views` (`_check_a_live_push_is_heard`),
## one "stale" being the gateway's refusal of the cursor and one "broken" a view with a patch cut
## short, and returns the sounds of each view answered.
func _play_views(vista: Node3D, phase: String, views: Array) -> Array:
	var bridge: Node = vista.bridge
	var left := views.duplicate()
	var played := []
	for _frame in 6000:
		for frame in bridge.watch_outbox():
			var text := String(frame[1])
			var request: Dictionary = JSON.parse_string(text)
			var answer := _answer(text, "")
			var method := String(request["method"])
			if method == "advance_push":
				answer = answer.replace("\"result\":{", "\"result\":{\"advanced_ms\":%d," % int(request["params"]["ms"]))
			elif method == "get_view" and String(bridge.watch_state().get("phase", "")) == phase and not left.is_empty():
				var next: Variant = left.pop_front()
				match next:
					"stale": answer = _answer(text, _refusal("STALE_SNAPSHOT", "the cursor is stale"))
					"broken": answer = answer.replace("\"result\":{", "\"result\":{\"heard\":[{\"kind\":\"gunfire\",\"patch\":\"AQ==\",\"strength\":\"faint\",\"age_step\":\"fresh\"}],")
					_: answer = _view_answer(int(request["id"]), next)
				var view: Dictionary = bridge.watch_receive(int(frame[0]), answer.replace("\"phase\":\"lull\"", "\"phase\":\"%s\"" % phase)).get("view", {})
				vista.take_view(view)
				var cues: Array = bridge.sound_cues()
				if not next is String or next == "broken":
					played.append(["refused"] if view.is_empty() else cues.map(func(cue: Dictionary) -> String: return cue["sound"]))
				continue
			bridge.watch_receive(int(frame[0]), answer.replace("\"phase\":\"lull\"", "\"phase\":\"%s\"" % phase))
		if left.is_empty():
			break
		await get_tree().process_frame
	return played


## **The words follow the cursor** (M8's `ears5`), by the mouse's own events in a viewport of the screen's
## size: over a square of a patch are the words of that square, east and north not taken for one another;
## over a panel there are none, nor off every patch. Where neither the cursor, the camera nor the view has
## changed the ground is not looked for again.
func _check_the_words_follow_the_cursor(failures: Array[String]) -> void:
	var stage := SubViewport.new()
	stage.size = Vector2i(1280, 720)
	stage.render_target_update_mode = SubViewport.UPDATE_DISABLED
	add_child(stage)
	var vista: Node3D = VistaScene.instantiate()
	stage.add_child(vista)
	vista.configure()
	vista.set_process(false)
	var bridge: Node = vista.bridge
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		vista.take_view(bridge.view_apply(line))
	vista.take_view(bridge.view_apply(FileAccess.get_file_as_string("res://fixtures/view_heard.jsonl").split("\n", false)[2]))
	vista.rig.frame_extent(MAP_EXTENT)
	await get_tree().process_frame
	var camera: Camera3D = vista.rig.camera
	var heard: Node3D = vista.heard()
	var over := func(column: Vector2i) -> Vector2:
		var ground: Vector3i = bridge.view_ground_line(column, column)[0]
		return camera.unproject_position(Vector3(ground.x + 0.5, ground.z, ground.y + 0.5))
	var said_at := func(at: Vector2) -> String:
		var motion := InputEventMouseMotion.new()
		motion.position = at
		motion.global_position = at
		stage.push_input(motion)
		heard.point(vista, camera)
		return heard.said()
	var square := Vector2i(130, 218)
	var words := {}
	for column: Vector2i in [square, Vector2i(square.y, square.x), Vector2i(20, 20)]:
		words[column] = said_at.call(over.call(column))
		if words[column] != heard.words_at(bridge, column.x, column.y):
			failures.append("the cursor: over the ground at %s is said `%s`" % [column, words[column]])
	if not "clear" in words[square] or not "faint" in words[Vector2i(square.y, square.x)] or words[Vector2i(20, 20)] != "":
		failures.append("the cursor: the words are %s" % words)
	var panel := Panel.new()
	stage.add_child(panel)
	panel.position = over.call(square) - Vector2(20.0, 20.0)
	panel.size = Vector2(40.0, 40.0)
	await get_tree().process_frame
	if said_at.call(over.call(square)) != "":
		failures.append("the cursor: over a panel is said `%s`" % heard.said())
	panel.free()
	await get_tree().process_frame
	if said_at.call(over.call(square)) != words[square]:
		failures.append("the cursor: with the panel gone is said `%s`" % heard.said())
	heard.say("still", Vector2.ZERO)
	heard.point(vista, camera)
	var still: String = heard.said()
	camera.global_position.y += 1.0
	heard.point(vista, camera)
	if still != "still" or heard.said() != words[square]:
		failures.append("the cursor: unmoved it is `%s`, and with the camera moved `%s`" % [still, heard.said()])
	print("[client-check] the cursor over heard gunfire: %s" % words)
	stage.queue_free()
	await get_tree().process_frame


## A whole view of one gun and some sites, as `_check_a_live_push_is_heard` lists one.
func _view_answer(id: int, one: Array) -> String:
	var thing := "{\"id\":\"%s\",\"kind\":\"structure\",\"subtype\":\"sentry\",\"owner\":\"seat.0\",\"at\":{\"x\":%d,\"y\":180,\"z\":30},\"hp\":%d,\"max_hp\":100,\"title\":\"Sentry\",\"look\":{\"shape\":\"tower\",\"x\":2,\"y\":2,\"z\":3}%s}"
	var things := [thing % ["g_1", 200, one[0], ",\"fired\":true" if one[1] else ""]]
	for site in one[2]:
		things.append(thing % [site, 100 + 10 * things.size(), 1, ",\"building\":true"])
	var heard := []
	for square: int in one[3]:
		var bits := PackedByteArray()
		bits.resize(32)
		bits[square >> 3] = 1 << (square & 7)
		heard.append("{\"kind\":\"gunfire\",\"patch\":\"%s\",\"strength\":\"faint\",\"age_step\":\"fresh\",\"now\":true}" % Marshalls.raw_to_base64(bits))
	return "{\"jsonrpc\":\"2.0\",\"id\":%d,\"result\":{\"next_cursor\":\"c%d\",\"complete\":true,\"entities\":[%s],\"heard\":[%s],\"_status\":{\"phase\":\"lull\",\"phase_remaining_ms\":180000,\"round\":1}}}" % [id, id, ",".join(things), ",".join(heard)]


## **A Sensor Spire's pulse** (M7's `sense4-spire`), through the lobby's own frames, in a Push. The view
## alone draws no pulse, and puts a lamp on each Sensor Spire and on nothing else, the Resonance Spire
## of the same look included; the lamp is see-through while its Spire goes up, under the tower's own
## ash at a last report, and a hoop alone on an unconfirmed one. A feed line that a Spire pulsed, the seat's own or an enemy's, draws one
## column at the place it gives and one ring that goes out to the reach the view sent for the Spire
## there, and is heard there once; the two are drawn alike, and are gone when their time is over. A
## line at a place where the view drew no Spire draws a column and no ring. Both are whole until the
## ring is out, and then fade.
func _check_the_pulse(failures: Array[String]) -> void:
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	var vista: Node3D = lobby.vista
	var bridge: Node = vista.bridge
	# This check moves the frames by hand.
	lobby.set_process(false)
	vista.set_process(false)
	vista.my_seat = "seat.0"
	bridge.watch_begin()
	bridge.watch_opened(0)
	bridge.watch_opened(1)
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		vista.take_view(bridge.view_apply(line))
	# One enemy Spire of another reach, so the ring is shown to follow what was sent.
	var page := FileAccess.get_file_as_string("res://fixtures/view_pulse.jsonl")
	var nearer := page.replace("\"pulse_reach_voxels\": 48}]", "\"pulse_reach_voxels\": 20}]")
	vista.take_view(bridge.view_apply(nearer))
	var lit := []
	for one in vista.structures():
		if vista.marker_node(one["id"]).has_node("Lamp"):
			lit.append(one["id"])
	if lit != ["s_1", "s_3", "s_4"] or not vista.pulses().is_empty():
		failures.append("the pulse: a view lit a lamp on %s, not each Sensor Spire, and drew %d pulse(s)" % [lit, vista.pulses().size()])
		lobby.queue_free()
		return
	# How a lamp is drawn: whether its ball and its hoop are, how see-through each is, and its colour.
	var lamp_of := func(id: String) -> Array:
		var ball: MeshInstance3D = vista.marker_node(id).get_node("Lamp/Ball")
		var hoop: MeshInstance3D = vista.marker_node(id).get_node("Lamp/Hoop")
		var paint := ball.material_override as StandardMaterial3D
		return [ball.visible, hoop.visible, snappedf(ball.transparency, 0.01), snappedf(hoop.transparency, 0.01), paint.albedo_color if paint == hoop.material_override else null]
	var lit_colour := Color(vista.PULSE_COLOUR, 1.0)
	var whole := [true, true, 0.0, 0.0, lit_colour]
	var rising: float = snappedf(1.0 - vista.GOING_UP_ALPHA, 0.01)
	if lamp_of.call("s_1") != whole or lamp_of.call("s_4") != whole or lamp_of.call("s_3") != [true, true, rising, rising, lit_colour]:
		failures.append("the pulse: the lamps are drawn %s and %s, and %s going up" % [lamp_of.call("s_1"), lamp_of.call("s_4"), lamp_of.call("s_3")])
	var own := Vector3i(36, 190, 30)
	var enemy := Vector3i(42, 196, 30)
	var nobody := Vector3i(20, 170, 30)
	var rows := [own, enemy, nobody].map(func(at: Vector3i) -> String: return "{\"at_ms\":61000,\"kind\":\"sensor_spire_pulsed\",\"text\":\"pulsed\",\"at\":{\"x\":%d,\"y\":%d,\"z\":%d}}" % [at.x, at.y, at.z])
	var fed := [0]
	var turn := func() -> void:
		for frame in bridge.watch_outbox():
			var answer := _answer(String(frame[1]), "").replace("\"phase\":\"lull\"", "\"phase\":\"push\"")
			# The match moved, so the feed is asked again.
			if "\"advance_push\"" in String(frame[1]):
				var asked := RegEx.create_from_string("\"ms\": *([0-9]+)").search(String(frame[1])).get_string(1)
				answer = answer.replace("\"result\":{", "\"result\":{\"advanced_ms\":%s," % asked)
			if "\"get_segment_feed\"" in String(frame[1]):
				answer = answer.replace("\"result\":{", "\"result\":{\"events\":[%s],\"next_cursor\":\"f\"," % ",".join(rows))
				fed[0] += 1
			lobby._on_received(bridge.watch_receive(int(frame[0]), answer))
	for _frame in 240:
		turn.call()
		if not vista.pulses().is_empty():
			break
		await get_tree().process_frame
	var drawn: Dictionary = vista.pulses()
	if drawn.size() != 3 or not drawn.has_all([own, enemy, nobody]):
		failures.append("the pulse: three lines drew pulses at %s (%s)" % [drawn.keys(), bridge.watch_state()])
		lobby.queue_free()
		return
	var cues: Array = bridge.sound_cues()
	if cues.size() != 3 or cues.any(func(cue: Dictionary) -> bool: return String(cue["sound"]) != "swell"):
		failures.append("the pulse: the ear heard %s, not one swell at each" % [cues])
	# Each ring's width at a share of its time: nothing much at first, then the reach sent.
	var wide := func(at: Vector3i) -> float:
		var ring: MeshInstance3D = drawn[at].get_node("PulseRing")
		return ring.scale.x * (ring.mesh as CylinderMesh).top_radius if ring.visible else 0.0
	# The rig's own polls brought pages with no Spire in them, so no ring is drawn until one has it.
	var before: Array = [own, enemy, nobody].map(wide)
	vista.take_view(bridge.view_apply(nearer))
	vista._draw_arrivals(0.0)
	var first: Array = [own, enemy, nobody].map(wide)
	vista._draw_arrivals(vista.PULSE_LASTS * vista.PULSE_OUT * 0.5)
	var half: Array = [own, enemy, nobody].map(wide)
	vista._draw_arrivals(vista.PULSE_LASTS * vista.PULSE_OUT * 0.5)
	var full: Array = [own, enemy, nobody].map(wide)
	if before != [0.0, 0.0, 0.0] or first != [1.0, 1.0, 0.0] or not is_equal_approx(half[0], 24.0) or not is_equal_approx(half[1], 10.0) or not is_equal_approx(full[0], 48.0) or not is_equal_approx(full[1], 20.0) or full[2] != 0.0:
		failures.append("the pulse: the rings are %s, then %s, %s and %s wide, not out to 48, 20 and nothing" % [before, first, half, full])
	# Whole while the ring goes out, then fading.
	var clear := func() -> Array:
		return [drawn[own].get_node("Column").transparency, drawn[own].get_node("PulseRing").transparency]
	var out: Array = clear.call()
	vista._draw_arrivals(vista.PULSE_LASTS * (1.0 - vista.PULSE_OUT) * 0.5)
	var fading: Array = clear.call()
	if out.any(func(one: float) -> bool: return not is_zero_approx(one)) or fading.any(func(one: float) -> bool: return not is_equal_approx(one, 0.5)):
		failures.append("the pulse: its column and ring are %s see-through with the ring out and %s halfway through the fade" % [out, fading])
	for at in drawn:
		var node: Node3D = drawn[at]
		var column: MeshInstance3D = node.get_node("Column")
		if not node.position.is_equal_approx(Vector3(at.x + 0.5, at.z, at.y + 0.5)) or not column.visible or node.get_child_count() != 2 or column.mesh != drawn[own].get_node("Column").mesh:
			failures.append("the pulse: at %s it is drawn at %s with %d parts, not as the seat's own is" % [at, node.position, node.get_child_count()])
	# The same lines read again draw nothing new.
	var read: int = fed[0]
	for _frame in 240:
		turn.call()
		if fed[0] > read:
			break
		await get_tree().process_frame
	if fed[0] == read or vista.pulses().size() != 3 or vista.pulses()[own] != drawn[own] or not bridge.sound_cues().is_empty():
		failures.append("the pulse: the feed read again drew or sounded one twice")
	# A second at one place while the first is drawn takes its place.
	vista.spire_pulsed(own)
	if vista.pulses().size() != 3 or vista.pulses()[own] == drawn[own]:
		failures.append("the pulse: a second at one Spire is drawn beside the first")
	vista._draw_arrivals(vista.PULSE_LASTS)
	await get_tree().process_frame
	if not vista.pulses().is_empty() or not vista.find_children("Pulse*", "Node3D", true, false).is_empty():
		failures.append("the pulse: past its time %d are drawn" % vista.pulses().size())
	# The lamp follows its tower: ashed at a last report, hollow while unconfirmed, and lit again after.
	var told := page.replace("\"hp\": 500,\"max_hp\": 500,\"pulse_reach_voxels\": 48},{\"id\": \"s_2\"", "\"pulse_reach_voxels\": 48,\"last_report_age_ms\": 400000,\"age_step\": \"older\"},{\"id\": \"s_2\"")
	told = told.replace("\"pulse_reach_voxels\": 48}]", "\"pulse_reach_voxels\": 48,\"marked_by\": [\"b_01\"],\"unconfirmed\": true}]")
	vista.take_view(bridge.view_apply(told))
	var ashed := [true, true, 0.0, 0.0, lit_colour.lerp(vista.ASH_COLOUR, vista.REPORT_ASH["older"])]
	if not vista.marker_node("s_1").has_node("News/Outline") or not vista.marker_node("s_4").has_node("Hollow") or lamp_of.call("s_1") != ashed or lamp_of.call("s_4") != [false, true, 0.0, 0.0, lit_colour]:
		failures.append("the pulse: the lamp at a last report is drawn %s and an unconfirmed one %s" % [lamp_of.call("s_1"), lamp_of.call("s_4")])
	vista.take_view(bridge.view_apply(page))
	if lamp_of.call("s_1") != whole or lamp_of.call("s_4") != whole:
		failures.append("the pulse: once told and confirmed the lamps are drawn %s and %s" % [lamp_of.call("s_1"), lamp_of.call("s_4")])
	# A Spire the view drops the reach of has no lamp.
	vista.take_view(bridge.view_apply(page.replace(",\"pulse_reach_voxels\": 48", "")))
	if vista.marker_node("s_1") == null or vista.marker_node("s_1").has_node("Lamp"):
		failures.append("the pulse: a lamp stands where the view sends no reach")
	print("[client-check] the pulse: a column and a ring at each line's place, %s voxels wide, gone after %.1f s" % [full, vista.PULSE_LASTS])
	lobby.queue_free()
	await get_tree().process_frame


## **A route's lines** (M7's `sense4-spire`; decisions-log item 57): a leg the gateway says crosses
## ground the seat has not seen is drawn in dashes, and every other solid. The first leg here runs
## east and the second north, so each point says which leg it is of.
func _check_the_route_lines(failures: Array[String]) -> void:
	var vista: Node3D = VistaScene.instantiate()
	add_child(vista)
	vista.set_process(false)
	var corner := Vector3(20.0, 0.0, 0.0)
	var places := [Vector3.ZERO, corner, Vector3(20.0, 0.0, 30.0)]
	var drawn := func(unseen: Array) -> Array:
		var mesh := ImmediateMesh.new()
		vista.planned_route(mesh, places, unseen, Color.WHITE)
		var points: PackedVector3Array = mesh.surface_get_arrays(0)[Mesh.ARRAY_VERTEX]
		var covered := [0.0, 0.0]
		for index in range(0, points.size(), 2):
			covered[1 if points[index + 1].z > 0.0 else 0] += points[index].distance_to(points[index + 1])
		return [points.size(), covered[0] < 20.0 * 0.7, covered[1] < 30.0 * 0.7]
	for case in [[[false, false], [false, false]], [[true, false], [true, false]], [[false, true], [false, true]]]:
		var got: Array = drawn.call(case[0])
		if [got[1], got[2]] != case[1] or (case[0] == [false, false] and got[0] != 4):
			failures.append("a route whose legs are unseen as %s is drawn in dashes as %s, in %d points" % [case[0], [got[1], got[2]], got[0]])
	vista.queue_free()


## **The narrator** (the watch pass's W4, decisions-log item 286): with nothing sent, nothing
## is on screen and every reason a caption goes unshown is counted from zero.
func _check_the_narrator(failures: Array[String]) -> void:
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	var bridge: Node = lobby.vista.bridge
	if lobby._caption.visible:
		failures.append("the lobby shows a caption before any match")
	if not bridge.narrator_caption().is_empty():
		failures.append("the narrator shows a caption nothing sent: %s" % bridge.narrator_caption())
	var unshown: Dictionary = bridge.narrator_unshown()
	for why in ["not_watching", "unranked", "stale", "crowded", "cleared", "repeated"]:
		if int(unshown.get(why, -1)) != 0:
			failures.append("the narrator's `%s` count starts at %s" % [why, unshown.get(why, "nothing")])
	lobby.queue_free()
	await get_tree().process_frame


## **The director camera** (the watch pass's W2, decisions-log item 281): the strip's Director
## toggle takes no press before a Push and is on at a Push's start; given a view that shows the
## seat's own beacon, the bridge's first shot cuts there and the lobby hands it to the rig without
## raising `moved`, so Playtest mode does not count it as the player's. Input sent through the
## viewport, as the engine routes it: a modifier key alone keeps it on; a key hands the camera
## back, and so does a left-click, read before the editor's map click can take it. Follow and the
## Push's end switch it off; switched off by its own toggle, it stays off at the next Push, and
## a new match forgets that. `takes_camera` is read over its cases. The bridge answers no shot
## while it is off.
func _check_the_director(failures: Array[String]) -> void:
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	var bridge: Node = lobby.vista.bridge
	var rig: Node3D = lobby.vista.rig
	var moves := [0]
	rig.moved.connect(func(_kind: String) -> void: moves[0] += 1)
	lobby.set_director(true)
	if lobby.director_on() or bridge.director_on() or not lobby._director.disabled:
		failures.append("the director could be switched on before any Push")
	lobby._on_received({"phase_changed": true, "phase": "push", "events": []})
	if not lobby.director_on() or lobby._director.disabled:
		failures.append("the director did not switch on at a Push's start")
	var beacon := Vector3i(-1, -1, -1)
	for line in FileAccess.get_file_as_string("res://fixtures/view_keyframe.jsonl").split("\n", false):
		var view: Dictionary = bridge.view_apply(line)
		for entity in view.get("entities", []):
			if String(entity.get("kind", "")) == "beacon" and String(entity.get("owner", "")) == lobby.vista.my_seat:
				beacon = entity["at"]
	if beacon == Vector3i(-1, -1, -1):
		failures.append("the view fixture shows no beacon of %s" % lobby.vista.my_seat)
		lobby.queue_free()
		return
	lobby.editor.visible = false
	lobby._direct()
	var shot_at: Vector3 = rig._shot_at
	if not is_equal_approx(shot_at.x, beacon.x + 0.5) or not is_equal_approx(shot_at.z, beacon.y + 0.5) or not rig.focus.is_equal_approx(shot_at):
		failures.append("the director's first shot did not cut to the seat's own beacon: the shot %s, the focus %s, the beacon %s" % [shot_at, rig.focus, beacon])
	if moves[0] != 0:
		failures.append("the director's shot was counted as a move of the player's")
	print("[client-check] the director: its first shot at %s, the focus %s" % [shot_at, rig.focus])
	var viewport := get_viewport()
	var shift := InputEventKey.new()
	shift.keycode = KEY_SHIFT
	shift.pressed = true
	viewport.push_input(shift)
	await get_tree().process_frame
	if not lobby.director_on():
		failures.append("a modifier key alone handed the camera back")
	var key := InputEventKey.new()
	key.keycode = KEY_X
	key.pressed = true
	viewport.push_input(key)
	await get_tree().process_frame
	if lobby.director_on() or bridge.director_on():
		failures.append("a key on the view did not hand the camera back")
	if not bridge.director_shot().is_empty():
		failures.append("the director answered a shot while off")
	lobby.set_director(true)
	var click := InputEventMouseButton.new()
	click.button_index = MOUSE_BUTTON_LEFT
	click.pressed = true
	click.position = Vector2(4, 4)
	viewport.push_input(click)
	await get_tree().process_frame
	if lobby.director_on() or bridge.director_on():
		failures.append("a left-click on the view did not hand the camera back")
	var cases := [
		[InputEventMouseButton.new(), true, false, false],
		[InputEventKey.new(), false, false, false],
	]
	(cases[0][0] as InputEventMouseButton).pressed = true
	(cases[1][0] as InputEventKey).pressed = true
	(cases[1][0] as InputEventKey).keycode = KEY_W
	if lobby.takes_camera(cases[0][0], true, false):
		failures.append("a press on a control took the camera")
	if lobby.takes_camera(cases[1][0], false, true):
		failures.append("a key typed into a text field took the camera")
	if not lobby.takes_camera(cases[1][0], false, false):
		failures.append("a key on the view did not take the camera")
	lobby.set_director(true)
	lobby._follow.button_pressed = true
	lobby._toggle_follow()
	if lobby.director_on() or bridge.director_on():
		failures.append("Follow did not switch the director off")
	lobby._follow.button_pressed = false
	lobby._toggle_follow()
	lobby.set_director(true)
	lobby._on_received({"phase_changed": true, "phase": "recap", "events": []})
	if lobby.director_on() or bridge.director_on() or not lobby._director.disabled:
		failures.append("the director stayed on, or took presses, after the Push")
	lobby._on_received({"phase_changed": true, "phase": "push", "events": []})
	lobby._director.button_pressed = false
	lobby._on_director_pressed()
	lobby._on_received({"phase_changed": true, "phase": "recap", "events": []})
	lobby._on_received({"phase_changed": true, "phase": "push", "events": []})
	if lobby.director_on():
		failures.append("switched off by its toggle, the director came back at the next Push")
	lobby.queue_free()
	await get_tree().process_frame


## **Playtest mode in the real lobby** (S3's `prob`, part 2; the plan's E10): the chooser's check
## button is off at launch and the bridge's recorder with it; switched on, the line says so; the
## window's focus reaches the recorder through the scene tree's own notification and a camera move
## through the rig's `moved`; Export playtest bundle writes exactly one file, at the path chosen,
## whose entries Godot's own zip reader lists as the bundle's four and whose log and metrics carry
## what was forwarded; an export to a folder that is not there writes nothing and is said; and
## switched off, the recorder holds nothing.
func _check_the_playtest_lobby(failures: Array[String]) -> void:
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	var playtest: Node = lobby.get_node_or_null("Playtest")
	var bridge: Node = lobby.vista.bridge
	var toggle: CheckButton = null
	for child in lobby._chooser.get_children():
		if child is CheckButton and (child as CheckButton).text == Strings.text("playtest_toggle"):
			toggle = child
	if playtest == null or toggle == null:
		failures.append("the lobby has no Playtest mode check button in its chooser")
		lobby.queue_free()
		return
	if toggle.button_pressed or bridge.playtest_state().get("on", true):
		failures.append("Playtest mode is on at launch: %s" % bridge.playtest_state())
	toggle.button_pressed = true
	await get_tree().process_frame
	if not bridge.playtest_state().get("on", false) or not playtest._note.visible:
		failures.append("the check button did not switch Playtest mode on, or its line is hidden")
	get_tree().root.propagate_notification(NOTIFICATION_APPLICATION_FOCUS_OUT)
	get_tree().root.propagate_notification(NOTIFICATION_APPLICATION_FOCUS_IN)
	lobby.vista.rig.follow(null)
	var name: String = preload("res://scripts/playtest.gd").BUNDLE_NAME
	var folder := ProjectSettings.globalize_path("user://client_check_playtest")
	if DirAccess.make_dir_recursive_absolute(folder) != OK:
		failures.append("the Playtest check could not make %s" % folder)
		lobby.queue_free()
		return
	for old in DirAccess.get_files_at(folder):
		if DirAccess.remove_absolute(folder + "/" + old) != OK:
			failures.append("the Playtest check could not clear %s" % old)
	var path := folder + "/" + name
	# Review 1's probe: the answer typed one key at a time to the cap and one past it, then
	# Export. The whole export is refused, no file is written, and the words stay until the text
	# changes; no keystroke reached the recorder.
	var limit: int = int(bridge.playtest_state().get("survey_limit", 0))
	var typed := ""
	for i in limit + 1:
		typed += "a"
		playtest._wanted.text = typed
		playtest._wanted_changed()
	var refused: Dictionary = playtest.export_to(path)
	if refused.get("written", true) or String(refused.get("refusal", "")) != "survey_too_long":
		failures.append("an answer past its cap did not refuse the export: %s" % refused)
	if not DirAccess.get_files_at(folder).is_empty():
		failures.append("a refused export wrote a file: %s" % [DirAccess.get_files_at(folder)])
	var words := Strings.text("playtest_export_survey_too_long", {"limit": limit})
	if playtest._said.text != words:
		failures.append("the refusal is not said in the string table's words: `%s`" % playtest._said.text)
	await get_tree().process_frame
	if playtest._said.text != words:
		failures.append("the refusal's words went before the answer changed")
	# A 300-character answer, typed key by key, then Export: the log holds one survey line.
	typed = ""
	for i in 300:
		typed += "b"
		playtest._wanted.text = typed
		playtest._wanted_changed()
	if playtest._said.text != "":
		failures.append("the refusal's words stayed after the answer changed")
	var written: Dictionary = playtest.export_to(path)
	if not written.get("written", false):
		failures.append("Export playtest bundle did not write: %s" % written)
	if Array(DirAccess.get_files_at(folder)) != [name]:
		failures.append("the export did not write exactly one file where it was asked: %s" % [DirAccess.get_files_at(folder)])
	if not String(playtest._said.text).contains(path):
		failures.append("the export's line does not name the file the tester chose: `%s`" % playtest._said.text)
	var reader := ZIPReader.new()
	if reader.open(path) != OK:
		failures.append("Godot's zip reader cannot open the bundle")
	else:
		var entries: PackedStringArray = reader.get_files()
		if entries != PackedStringArray(bridge.playtest_state().get("entries", [])):
			failures.append("the bundle's entries are %s" % entries)
		var log := reader.read_file("diagnostics.log").get_string_from_utf8()
		if not (" focus_out " in log and " focus_in " in log and " playtest_on " in log):
			failures.append("the focus did not reach the diagnostics log: `%s`" % log)
		if log.count(" survey_answered ") != 1 or log.count(" export_failed SURVEY_TOO_LONG ") != 1:
			failures.append("the log does not hold one survey line and the one refusal: `%s`" % log.left(400))
		# 4 301 keystrokes were typed: none of them is a line (a handful of events are).
		if log.count("\n") > 20:
			failures.append("the log holds %d lines after typing: a keystroke reached it" % log.count("\n"))
		var survey: Variant = JSON.parse_string(reader.read_file("survey.json").get_string_from_utf8())
		if not (survey is Dictionary) or String((survey as Dictionary).get("wanted_to_change", {}).get("text", "")) != typed:
			failures.append("the bundle's survey is not the answer exported: %s" % survey)
		var metrics: Variant = JSON.parse_string(reader.read_file("metrics.json").get_string_from_utf8())
		if not (metrics is Dictionary) or int((metrics as Dictionary).get("camera_moves", {}).get("follow", 0)) != 1:
			failures.append("the camera rig's move did not reach the metrics: %s" % metrics)
		reader.close()
	var missing: Dictionary = playtest.export_to(folder + "/no such folder/" + name)
	if missing.get("written", true) or String(playtest._said.text) == "":
		failures.append("an export to a missing folder was not said as not written: %s" % missing)
	if Array(DirAccess.get_files_at(folder)) != [name]:
		failures.append("a refused export left a file: %s" % [DirAccess.get_files_at(folder)])
	toggle.button_pressed = false
	await get_tree().process_frame
	if bridge.playtest_state().get("on", true) or bridge.playtest_state().has("pushes") or playtest._note.visible:
		failures.append("switched off, Playtest mode still holds or shows something: %s" % bridge.playtest_state())
	if DirAccess.remove_absolute(path) != OK or DirAccess.remove_absolute(folder) != OK:
		failures.append("the Playtest check could not remove its bundle")
	lobby.queue_free()
	await get_tree().process_frame
	print("[client-check] Playtest mode: off at launch, on by its button, focus and a camera move forwarded, one bundle written and read back, a missing folder said, off and cleared")


## A stand-in for the bridge that counts every Playtest call made to it.
class CountingBridge extends Node:
	var calls := 0
	var on := false

	func playtest_set(wanted: bool, _focused: bool) -> bool:
		calls += 1
		on = wanted
		return on

	func playtest_state() -> Dictionary:
		calls += 1
		return {"on": on, "phase": "", "survey_limit": 4000}

	func playtest_focus(_focused: bool) -> void:
		calls += 1

	func playtest_camera(_kind: String) -> bool:
		calls += 1
		return true

	func playtest_export(_path: String, _another: String, _understood: String, _text: String) -> Dictionary:
		calls += 1
		return {"written": false, "refusal": "off"}


## **Playtest mode off costs nothing** (fix pass 1, item 5): with the check button off, frames,
## focus changes and camera moves make no bridge call at all; switched on, they do.
func _check_playtest_off_costs_nothing(failures: Array[String]) -> void:
	# The stand-in answers every bridge method playtest.gd calls, read from its source: a new
	# call is a failure naming it, never a script error that counts nothing.
	var source := FileAccess.get_file_as_string("res://scripts/playtest.gd")
	var called := RegEx.create_from_string("bridge\\.([a-z_]+)\\(")
	var probe := CountingBridge.new()
	for found in called.search_all(source):
		if not probe.has_method(found.get_string(1)):
			failures.append("playtest.gd calls bridge.%s, which the counting stand-in does not count" % found.get_string(1))
	probe.free()
	var counting := CountingBridge.new()
	add_child(counting)
	var chooser := HBoxContainer.new()
	var column := VBoxContainer.new()
	add_child(chooser)
	add_child(column)
	var playtest: Node = preload("res://scripts/playtest.gd").new()
	add_child(playtest)
	playtest.setup(counting, null, chooser, column)
	for i in SETTLE_FRAMES:
		await get_tree().process_frame
	get_tree().root.propagate_notification(NOTIFICATION_APPLICATION_FOCUS_OUT)
	get_tree().root.propagate_notification(NOTIFICATION_APPLICATION_FOCUS_IN)
	playtest.camera_moved("zoom")
	if counting.calls != 0:
		failures.append("Playtest mode off made %d bridge call(s)" % counting.calls)
	playtest._toggle.button_pressed = true
	for i in SETTLE_FRAMES:
		await get_tree().process_frame
	if counting.calls < SETTLE_FRAMES:
		failures.append("Playtest mode on made %d bridge call(s) in %d frames" % [counting.calls, SETTLE_FRAMES])
	playtest.queue_free()
	counting.queue_free()
	chooser.queue_free()
	column.queue_free()
	await get_tree().process_frame
	print("[client-check] Playtest mode off: no bridge call in %d frames, a focus change and a camera move" % SETTLE_FRAMES)


## **A lost release does not swallow the next turn's count** (fix pass 1, item 6): a right-button
## drag says `turn` once; after the window loses focus with the button still held, the next drag
## says it again; and a new press starts a new turn even with no release between.
func _check_a_lost_release_counts_the_next_turn(failures: Array[String]) -> void:
	var stage := SubViewport.new()
	stage.size = OWNERS_WINDOW
	stage.own_world_3d = true
	stage.render_target_update_mode = SubViewport.UPDATE_DISABLED
	add_child(stage)
	var vista: Node3D = VistaScene.instantiate()
	stage.add_child(vista)
	vista.set_process(false)
	var rig: Node3D = vista.rig
	var turns: Array[String] = []
	rig.moved.connect(func(kind: String) -> void:
		if kind == "turn":
			turns.append(kind))
	var press := InputEventMouseButton.new()
	press.button_index = MOUSE_BUTTON_RIGHT
	press.pressed = true
	press.position = Vector2(400, 300)
	# The button held, as the input singleton reads it.
	Input.parse_input_event(press)
	await get_tree().process_frame
	var drag := InputEventMouseMotion.new()
	drag.button_mask = MOUSE_BUTTON_MASK_RIGHT
	drag.position = Vector2(410, 300)
	drag.relative = Vector2(10, 0)
	stage.push_input(press)
	stage.push_input(drag)
	stage.push_input(drag)
	if turns.size() != 1:
		failures.append("one drag said `turn` %d time(s)" % turns.size())
	# Focus lost with the button held: its release lands elsewhere.
	get_tree().root.propagate_notification(NOTIFICATION_APPLICATION_FOCUS_OUT)
	stage.push_input(drag)
	if turns.size() != 2:
		failures.append("the drag after a lost focus was not a new turn: %d" % turns.size())
	# A new press with no release between starts a new turn.
	stage.push_input(press)
	stage.push_input(drag)
	if turns.size() != 3:
		failures.append("the drag after a new press was not a new turn: %d" % turns.size())
	var release := press.duplicate()
	release.pressed = false
	Input.parse_input_event(release)
	await get_tree().process_frame
	stage.queue_free()
	await get_tree().process_frame
	print("[client-check] the camera's turn: said once a drag, again after a lost focus and after a new press")


## **A frame on a link no connection has is refused, and the rig is kept** (fix pass 2, item 7):
## `watch_receive` checks the link before it takes the rig.
func _check_a_bad_link_keeps_the_rig(failures: Array[String]) -> void:
	var vista: Node3D = VistaScene.instantiate()
	add_child(vista)
	vista.set_process(false)
	var bridge: Node = vista.bridge
	bridge.watch_begin()
	for link in [-1, 2, 7]:
		var answer: Dictionary = bridge.watch_receive(link, "{}")
		if String(answer.get("refused", "")) != "no_such_link":
			failures.append("a frame on link %d was not refused: %s" % [link, answer])
	if bridge.watch_state().is_empty():
		failures.append("a frame on a link no connection has dropped the rig")
	vista.queue_free()
	await get_tree().process_frame
	print("[client-check] a frame on a link no connection has: refused, the rig kept")


## **A stopped match can be exported** (fix pass 2, item 9): with Playtest mode on, the survey and
## Export show whenever no match is running (the chooser shown), hide while one runs, and show
## again once its host stops; the export then writes its bundle.
func _check_export_after_a_stopped_match(failures: Array[String]) -> void:
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	var playtest: Node = lobby.get_node("Playtest")
	playtest._toggle.button_pressed = true
	await get_tree().process_frame
	if not playtest._survey.visible:
		failures.append("Export is not offered with Playtest on and no match running")
	# A match runs: the chooser is hidden, as the lobby hides it when a match starts.
	lobby._started = true
	lobby._chooser.visible = false
	await get_tree().process_frame
	if playtest._survey.visible:
		failures.append("Export is offered while a match runs")
	# Its host stops: the lobby says why and shows the chooser again.
	lobby._on_failed("the host stopped")
	await get_tree().process_frame
	await get_tree().process_frame
	if not playtest._survey.visible:
		failures.append("Export is not offered after the host stopped")
	var folder := ProjectSettings.globalize_path("user://client_check_playtest_stopped")
	if DirAccess.make_dir_recursive_absolute(folder) != OK:
		failures.append("the stopped-match check could not make %s" % folder)
	else:
		var path := folder + "/stopped.zip"
		var written: Dictionary = playtest.export_to(path)
		if not written.get("written", false):
			failures.append("a stopped match's bundle was not written: %s" % written)
		if FileAccess.file_exists(path) and DirAccess.remove_absolute(path) != OK:
			failures.append("the stopped-match check could not remove its bundle")
		if DirAccess.remove_absolute(folder) != OK:
			failures.append("the stopped-match check could not remove its folder")
	playtest._toggle.button_pressed = false
	lobby.queue_free()
	await get_tree().process_frame
	print("[client-check] Playtest mode: Export offered with no match running, hidden while one runs, offered and written after its host stopped")


## **The Steward's draft** (M4's `draft2`): the draft drawn as the gateway sent it, each
## part's card and line as sent in the gateway's order; a Steward that drafted nothing in the
## gateway's words; an answer the gateway does not file drawn as the bridge's refusal; and the
## lobby's switch, on by default, reaching the bridge as it is toggled off and on again. Which
## doctrine drafts and what it writes are the host's.
func _check_the_stewards_draft(failures: Array[String]) -> void:
	var bridge := get_node("Bridge")
	var answer := JSON.stringify({"jsonrpc": "2.0", "id": 1, "result": {
		"playbook_jsonc": "{}", "doctrine_id": "first.watch", "parts": [
			{"pointer": "/route/0", "card": "4, \"raid\"", "line": "B2 is entered, so vouch it."},
			{"pointer": "/route/1", "card": "2.3", "line": "Cover the seam."},
		], "_status": {"phase": "lull"}}})
	var drafted: Dictionary = bridge.editor_steward_draft_of_response(answer)
	var words := EditorPanel.steward_text(drafted)
	var expected := "\n".join([
		Strings.text("steward_drafted", {"doctrine": "first.watch"}),
		Strings.text("steward_part", {"card": "4, \"raid\"", "line": "B2 is entered, so vouch it."}),
		Strings.text("steward_part", {"card": "2.3", "line": "Cover the seam."}),
	])
	if String(drafted.get("state", "")) != "drafted" or words != expected:
		failures.append("the Steward's draft was drawn as `%s` from %s" % [words, drafted])
	var switched_off := drafted.duplicate()
	switched_off["opens"] = "blank"
	if not EditorPanel.steward_text(switched_off).contains(Strings.text("steward_switched_off")):
		failures.append("the switched-off draft does not say rounds open blank")
	var said := "this seat's Steward drafted nothing this Lull"
	if EditorPanel.steward_text({"state": "undrafted", "said": said}) != Strings.text("steward_undrafted", {"detail": said}):
		failures.append("a Steward that drafted nothing was not said in the gateway's words")
	var unfiled: Dictionary = bridge.editor_steward_draft_of_response(JSON.stringify({"result": {"playbook_jsonc": "{}", "doctrine_id": "d", "parts": []}}))
	if String(unfiled.get("state", "")) != "failed" or String(unfiled.get("failed", "")) != "unreadable":
		failures.append("a draft with no part was drawn: %s" % [unfiled])
	elif not EditorPanel.steward_text(unfiled).begins_with(Strings.text("steward_unreadable", {"detail": ""})):
		failures.append("an unreadable draft was said as `%s`" % EditorPanel.steward_text(unfiled))
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	var switch: CheckButton = lobby._opens_on_draft
	if switch == null or not switch.button_pressed or switch.text != Strings.text("lobby_opens_on_draft"):
		failures.append("the lobby's switch is not there, on, in its words")
	else:
		# The switch is the bridge's as it is toggled, which hands it to each match's editor.
		var bridged: Object = lobby.vista.bridge
		switch.button_pressed = false
		if bridged.editor_opens_on_draft():
			failures.append("the lobby's switch, off, did not reach the bridge")
		switch.button_pressed = true
		if not bridged.editor_opens_on_draft():
			failures.append("the lobby's switch, on again, did not reach the bridge")
	lobby.queue_free()
	await get_tree().process_frame


## **The Steward's rule list** (M4's `stew1`): `get_steward`'s answer (the fixture
## `own_steward.json`, a byte copy of the gateway's golden) through the bridge's own decode,
## drawn by `RuleList.fill_steward` as the panel draws it: one row a card in the gateway's words,
## four controls under each, none taking a click with no door open behind it, and, where the
## bridge says the Steward takes an edit, Up and Down only where the gateway sent a card on that
## side.
func _check_the_stewards_rule_list(failures: Array[String]) -> void:
	var bridge := get_node("Bridge")
	var answer := FileAccess.get_file_as_string("res://fixtures/own_steward.json")
	var sent: Dictionary = (JSON.parse_string(answer) as Dictionary)["result"]["steward"]
	var prose: Array = sent["prose"]
	var steward: Dictionary = bridge.editor_own_steward_of_response(answer)
	var cards: Array = steward.get("cards", [])
	if String(steward.get("state", "")) != "read" or cards.size() != prose.size():
		failures.append("the Steward was read as %s" % [steward])
		return
	var words := EditorPanel.own_steward_text(steward)
	if words != Strings.text("own_steward_read", {"title": sent["title"], "doctrine": sent["doctrine_id"]}):
		failures.append("the Steward was said as `%s`" % words)
	if steward.get("editable", true):
		failures.append("a Steward with no door open behind it takes a click")
	var drawn := _draw_steward(steward)
	var rows: Array = drawn[0]
	var controls: Array = drawn[1]
	if not drawn[2]:
		failures.append("the Steward's list was not drawn once and only once")
	if rows.size() != prose.size() or controls.size() != prose.size():
		failures.append("the Steward's list drew %d rows and %d control rows for %d cards" % [rows.size(), controls.size(), prose.size()])
	else:
		for index in rows.size():
			var text := (rows[index] as RichTextLabel).get_parsed_text()
			if text != String(prose[index]):
				failures.append("the Steward's card %d reads `%s`, not `%s`" % [index, text, prose[index]])
		for row_controls in controls:
			for button in (row_controls as HBoxContainer).get_children():
				if not (button as Button).disabled:
					failures.append("the Steward's control `%s` takes a click with no door open" % (button as Button).text)
		var named: PackedStringArray = []
		for button in (controls[0] as HBoxContainer).get_children():
			named.append(String((button as Button).get_meta("card_edit")))
		if named != PackedStringArray(["earlier", "later", "copy", "remove"]):
			failures.append("the Steward's card controls are %s" % [named])
	# Where the Steward takes an edit, Up and Down follow the neighbours the gateway sent.
	var open := steward.duplicate(true)
	open["editable"] = true
	var opened: Array = _draw_steward(open)[1]
	for index in mini(opened.size(), cards.size()):
		var card: Dictionary = cards[index]
		for button in (opened[index] as HBoxContainer).get_children():
			var edit := String((button as Button).get_meta("card_edit"))
			var expected := true
			if edit == "earlier":
				expected = card.get("has_before", false)
			elif edit == "later":
				expected = card.get("has_after", false)
			if (button as Button).disabled == expected:
				failures.append("the Steward's card %d draws %s %s" % [index, edit, "disabled" if expected else "enabled"])
	var unread: Dictionary = bridge.editor_own_steward_of_response(JSON.stringify({"result": {"steward": {"doctrine_id": "d", "cards": []}}}))
	if String(unread.get("state", "")) != "failed" or String(unread.get("failed", "")) != "unreadable":
		failures.append("a Steward with no fingerprint was drawn: %s" % [unread])
	elif not EditorPanel.own_steward_text(unread).begins_with(Strings.text("own_steward_unreadable", {"detail": ""})):
		failures.append("an unreadable Steward was said as `%s`" % EditorPanel.own_steward_text(unread))
	if EditorPanel.own_steward_text({"state": "unread"}) != Strings.text("own_steward_unread"):
		failures.append("a Steward not read yet was not said so")
	var said := "no Steward advises this seat"
	if EditorPanel.own_steward_text({"state": "none", "said": said}) != Strings.text("own_steward_none", {"detail": said}):
		failures.append("a seat with no Steward of its own was not said in the gateway's words")


## The Steward drawn into a fresh box, as its rows, its rows of controls, and whether it was
## drawn the first time and skipped the second (the same rendering is never drawn twice).
func _draw_steward(steward: Dictionary) -> Array:
	var box := VBoxContainer.new()
	add_child(box)
	var drew := RuleList.fill_steward(box, steward, func(_chip: int) -> void: pass, func(_a: int, _b: String, _c: int, _d: String) -> void: pass)
	var again := RuleList.fill_steward(box, steward, func(_chip: int) -> void: pass, func(_a: int, _b: String, _c: int, _d: String) -> void: pass)
	var rows: Array = []
	var controls: Array = []
	for child in box.get_children():
		if child.has_meta("steward_card"):
			rows.append(child)
		elif child.has_meta("steward_controls"):
			controls.append(child)
	box.queue_free()
	return [rows, controls, drew and not again]


## **The lobby's opponents** (S4's `seat1b`): `gamectl doctrines`' listing through the bridge's
## own decode, the chooser's rows (Easy's own first, then every shipped doctrine but Easy's
## twin), the chosen doctrine written at every built-in seat, and Open's words as sent.
func _check_the_opponents(failures: Array[String]) -> void:
	var bridge := get_node("Bridge")
	var listing := JSON.stringify({"doctrines": [
		{"id": "bastion", "title": "Bastion", "note": "Holds.", "cards": ["1: b.", "2: c."]},
		{"id": "easy", "title": "Easy", "cards": ["1: a."]},
	]})
	var read: Dictionary = bridge.lobby_opponents_of_output(listing)
	if read.has("failed") or (read.get("doctrines", []) as Array).size() != 2:
		failures.append("the bridge read the opponents' listing as %s" % [read])
		return
	if not (bridge.lobby_opponents_of_output("{\"doctrines\": [{\"title\": \"No id\"}]}") as Dictionary).has("failed"):
		failures.append("the bridge drew a listed doctrine with no id")
	if HostLink.doctrines_field("bastion", 3) != "0:first.watch,1:bastion,2:bastion" or HostLink.doctrines_field("") != "0:first.watch":
		failures.append("the doctrine field is `%s`" % HostLink.doctrines_field("bastion", 3))
	if HostLink.doctrines_field("bastion", 3, "") != "1:bastion,2:bastion" or HostLink.doctrines_field("", 3, "") != "":
		failures.append("the doctrine field with no Steward is `%s`" % HostLink.doctrines_field("bastion", 3, ""))
	var line := HostLink.config_line("m-x", "-", 2, "0x1", "custom", "-", "1:bastion")
	if not line.ends_with("\tcustom\t-\t1:bastion\n") or not HostLink.config_line("m-x", "-").ends_with("\t-\n"):
		failures.append("the config line with an opponent is `%s`" % line)
	var lobby: Node = LobbyScene.instantiate()
	add_child(lobby)
	await get_tree().process_frame
	lobby._opponents = read["doctrines"]
	lobby.fill_opponents()
	if lobby._opponent.item_count != 2 or lobby._opponent.get_item_text(1) != "Bastion" or lobby._opponent.get_item_text(0) != Strings.text("lobby_opponent_easy"):
		failures.append("the opponent chooser's rows are %d" % lobby._opponent.item_count)
	if lobby.opponent_chosen() != "" or lobby.opponent_words() != "Easy\n1: a.":
		failures.append("Easy's own is chosen first and shown by its twin's words, not `%s`" % lobby.opponent_words())
	lobby._opponent.select(1)
	if lobby.opponent_chosen() != "bastion" or lobby.opponent_words() != "Bastion\nHolds.\n1: b.\n2: c.":
		failures.append("Bastion chosen: `%s`, words `%s`" % [lobby.opponent_chosen(), lobby.opponent_words()])
	lobby._toggle_opponent_words()
	if not lobby._opponent_words.visible or lobby._opponent_words.text != lobby.opponent_words():
		failures.append("Open did not show the chosen opponent's words")
	# The human seat's own Steward plays `first.watch` (M4's `draft1`), beside the built-in seat's.
	if not lobby.new_match_line().ends_with("\t0:first.watch,1:bastion\n"):
		failures.append("New match writes `%s`, not Bastion at the built-in seat" % lobby.new_match_line().strip_edges())
	lobby._opponent.select(0)
	if lobby.new_match_line().split("\t").size() != 9 or not lobby.new_match_line().ends_with("\t0:first.watch\n"):
		failures.append("Easy's own writes a doctrine at a built-in seat: `%s`" % lobby.new_match_line().strip_edges())
	# A listing that failed leaves Easy's own alone and says why; a listing that left files out
	# says them in the template list's words.
	lobby.take_opponents({"failed": "a reason"})
	if lobby._opponent.item_count != 1 or not lobby._opponents_unread.contains("a reason"):
		failures.append("a failed listing left %d rows, said `%s`" % [lobby._opponent.item_count, lobby._opponents_unread])
	lobby.take_opponents({"doctrines": read["doctrines"], "refused": [{"reason": "not_a_doctrine", "count": 2}]})
	if not lobby._opponents_unread.contains(Strings.text("library_refused_not_a_doctrine", {"count": 2})):
		failures.append("the files left out were said as `%s`" % lobby._opponents_unread)
	lobby.queue_free()
	await get_tree().process_frame
