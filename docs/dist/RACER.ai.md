---
source_path: none (written with the code)
status: active
---

# Racer (`apps/racer`)

## Scope & Layer

- `OS_CORE`, `soc:all`: game app on `sc-3d` (feature `big-pool`) and the synthesizer extension (`docs/dist/SYNTH.ai.md`).

## Contracts

- **Places**: 4 tracks (`tracks.rs`: control points, hills, canyon walls, colours, scenery), each also driven in reverse. `Track::build` samples a Catmull-Rom spline, 8 samples per control point, at most 24 points.
- **Land**: a height field; the ground within `FLAT` (20 units) of the centre line is the road's height, hills return over 16 units, `walls` raise the land beyond 34. The road lies on it as a decal 5000/65536 above.
- **Modes** (`game::Mode`): race, championship (4 rounds, points 10-7-5-3-2-1, kept in the save between rounds), time trial (ghost of the best lap of the layout, medals = 104/112/124 % of `Track::ideal_ms`, alpine 108/117/130), elimination (last car out each time the leader closes a lap), checkpoint (a third of the bronze lap time each checkpoint, 4 % less each lap).
- **Unlocks** (`save::unlock`): rally car = a podium or a medal; reverse of a track = a podium, an elimination win or a medal on it forward; formula car and gold cup = bronze cup won.
- **Files on the card**: `/RACER.SAV` (records, unlocks, settings, the championship; versioned, checksummed, damage = defaults), `/RACERG0.DAT`..`7` (ghosts: 10 samples a second, 1/8 unit).
- **Sound** (`sound.rs`): music and effects from `music/*.txt` (`tools/score.rs` in `build.rs`); the engine is a held sawtooth note on channel 12, pitch bend over ±12 semitones from the revs; tyres and gravel are drum hits on channel 9. No extension = silence.
- **Picture**: AUTO drops to 120x160 below 20 FPS and goes back above 48 FPS after 8 s. Menus always draw at 240x320.
- **Textures** (`skin.rs`, Options > Textures, on by default, kept in the save): road, land and rock are drawn square by square with `Engine::surface` (the road with `surface_biased`, 1/256 nearer) instead of the flat meshes, which stay in the pool for Off. Made at build: road half 128x128 (kerb to the middle, two samples high), land 128x128 (grass, sand, slabs or snow; 16 texels a unit, from world x and z), rock 128x32 (rows go up, for squares that rise more than 3 units). The rows of a `Tones` table are the fog (63 = none, from the depth of each corner); the sun is in the colours, three tables by how much a square faces it.

## Entrypoints & Refs

- Loop, records, unlocks -> `src/lib.rs`; rules, cars, HUD -> `src/game.rs`; world -> `src/world.rs`; screens -> `src/menu.rs`
- Pictures to look at: `RACER_SHOTS=/tmp/s cargo test --release -p app-racer shots`, `MENU_SHOTS=/tmp/m cargo test --release -p app-racer every_screen`

## Hard Constraints

- Memory: `racer` 2.0.0 image + BSS 1090736 bytes; the textures and their tables are about 135 KB of it. With the synthesizer (about 355 KB) it fits the 1.4 MiB of a build tried from RAM by little.
- Pool use of the largest track: about 5100 vertices, 6800 triangles; `frames_render_within_the_engine_limits_on_every_track_and_weather` checks the margin.
- A changed track shape must keep `every_circuit_is_closed_smooth_wide_enough_and_does_not_cross_itself`: segments 2..9.5 units, radius > 11, parts far apart along the lap at least 38 units apart.

## Open Hypotheses

- Frame rate, sound load and feel are not measured on the phone, nor in the emulator. Check: Options > Frame rate on the phone, on NEON CITY at night in the rain (the most triangles and lights).
- Textures cost about 1.6 times the frame of flat colours on a computer (Rust pixel loops, not the assembly). On the phone it is not measured. Check: Options > Frame rate with Textures on and off on the same track.
