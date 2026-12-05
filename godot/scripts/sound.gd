# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# THE MATCH'S SOUNDS (the watch pass's W3, decisions-log item 282). This node plays the cues the
# bridge heard (`crates/client-gdext/src/sound.rs`), each one of the sounds the bridge made from
# code (`crates/client-gdext/src/synth.rs`), in 3D at the voxel it came from. The camera is the
# listener, so a far sound is quiet and the director's shot is heard loudest. No sound file is
# fetched or shipped.
#
# The buses are section 2.7, item 3's three: Master, SFX (every sound here, through a hard
# limiter so a crowd of sounds never clips) and Music (none yet). Each sound has a pool of
# players, as many as the bridge's `voices` say. A frame starts at most STARTS_A_FRAME of one
# sound, the nearest the listener first, each at a slightly different pitch so a crowd of one
# sound is not one comb-filtered sound; a cue whose pool is all playing takes the player of the
# farthest one when it is nearer, and is otherwise not played. Every cue not played is counted
# under its reason.
#
# It decides nothing: what is heard is what the bridge heard from what this seat was sent, and
# where is where the bridge said. Volume and mute are the lobby's, on the Master bus.

extends Node3D

const SFX_BUS := "SFX"
const MUSIC_BUS := "Music"
## How the sounds fall off with distance, in voxels: full loudness within UNIT_SIZE, falling as
## the distance grows, silent past MAX_DISTANCE.
## PLACEHOLDER: the sounds' fall-off, starts a frame and pitch spread — OWNER, at the watch pass's demo.
const UNIT_SIZE := 40.0
const MAX_DISTANCE := 900.0
## The most of one sound a frame starts.
const STARTS_A_FRAME := 2
## How far a cue's pitch may stray from its sound's, either way, as a share of it.
const PITCH_SPREAD := 0.04

var bridge: Node = null
## The players of each sound, by its name.
var _pools := {}
## Cues played; not played because more of their sound came in one frame than it starts, or
## every player of it was nearer and playing; and naming a sound this node does not have.
var played := 0
var crowded := 0
var busy := 0
var unknown := 0


## Makes the buses and a pool of players for each sound of `the_bridge`'s bank.
func setup(the_bridge: Node) -> void:
	bridge = the_bridge
	ensure_buses()
	for entry in bridge.sound_bank():
		var stream := AudioStreamWAV.new()
		stream.format = AudioStreamWAV.FORMAT_16_BITS
		stream.mix_rate = int(entry["rate"])
		stream.stereo = false
		stream.data = entry["pcm"]
		var pool: Array[AudioStreamPlayer3D] = []
		for _voice in int(entry["voices"]):
			var player := AudioStreamPlayer3D.new()
			player.stream = stream
			player.bus = SFX_BUS
			player.attenuation_model = AudioStreamPlayer3D.ATTENUATION_INVERSE_DISTANCE
			player.unit_size = UNIT_SIZE
			player.max_distance = MAX_DISTANCE
			player.max_polyphony = 1
			add_child(player)
			pool.append(player)
		_pools[String(entry["name"])] = pool


## Adds the SFX and Music buses, each sent to Master, where they are not there yet, and a hard
## limiter on SFX where it has none.
static func ensure_buses() -> void:
	for name in [SFX_BUS, MUSIC_BUS]:
		if AudioServer.get_bus_index(name) == -1:
			AudioServer.add_bus()
			var index := AudioServer.bus_count - 1
			AudioServer.set_bus_name(index, name)
			AudioServer.set_bus_send(index, "Master")
	var sfx := AudioServer.get_bus_index(SFX_BUS)
	for effect in AudioServer.get_bus_effect_count(sfx):
		if AudioServer.get_bus_effect(sfx, effect) is AudioEffectHardLimiter:
			return
	AudioServer.add_bus_effect(sfx, AudioEffectHardLimiter.new())


## Plays the cues the bridge heard since the last frame: of each sound, the STARTS_A_FRAME
## nearest the listener.
func play_cues() -> void:
	if bridge == null:
		return
	var by_sound := {}
	for cue in bridge.sound_cues():
		var sound := String(cue["sound"])
		if not _pools.has(sound):
			unknown += 1
			continue
		if not by_sound.has(sound):
			by_sound[sound] = []
		by_sound[sound].append(_world(cue["at"]))
	var listener := _listener()
	for sound in by_sound:
		var places: Array = by_sound[sound]
		places.sort_custom(func(a: Vector3, b: Vector3) -> bool: return a.distance_squared_to(listener) < b.distance_squared_to(listener))
		for index in places.size():
			if index >= STARTS_A_FRAME:
				crowded += 1
				continue
			play_at(sound, places[index], listener)


## Plays `sound` at the voxel `at` (the sim's axes): for a check, and the lobby's path's last step.
func play_cue(sound: String, at: Vector3i) -> void:
	if not _pools.has(sound):
		unknown += 1
		return
	play_at(sound, _world(at), _listener())


## Plays `sound` at `place` (the world's axes) on a free player of its pool, or on the player of
## the farthest one playing when that is farther from `listener` than `place`; otherwise it is
## not played and is counted.
func play_at(sound: String, place: Vector3, listener: Vector3) -> void:
	var chosen: AudioStreamPlayer3D = null
	var farthest := place.distance_squared_to(listener)
	for player: AudioStreamPlayer3D in _pools[sound]:
		if not player.playing:
			chosen = player
			break
		var away := player.global_position.distance_squared_to(listener)
		if away > farthest:
			farthest = away
			chosen = player
	if chosen == null:
		busy += 1
		return
	chosen.global_position = place
	chosen.pitch_scale = 1.0 + randf_range(-PITCH_SPREAD, PITCH_SPREAD)
	chosen.play()
	played += 1


## The sounds this node can play, by name, for a check to read.
func sounds() -> Array:
	return _pools.keys()


## The players of `sound`, for a check to read.
func players(sound: String) -> Array:
	return _pools.get(sound, [])


## A voxel in the sim's axes (x east, y north, z up) as a point in the world's (x, y up, z north).
static func _world(at: Vector3i) -> Vector3:
	return Vector3(at.x + 0.5, at.z, at.y + 0.5)


## Where the listener is: the viewport's camera, or the origin with none.
func _listener() -> Vector3:
	var camera := get_viewport().get_camera_3d() if is_inside_tree() else null
	return camera.global_position if camera != null else Vector3.ZERO
