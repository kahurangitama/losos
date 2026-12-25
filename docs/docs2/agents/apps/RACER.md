# Racer (apps/racer)

Arcade racing game on the `sc-3d` engine: three laps of a closed circuit (about 600 units, 104 spline samples) against three
computer cars, with a countdown, lap timer, best lap, position, speed readout, minimap and a finish screen.

Keys: Up (or 2) gas, Down (or 8) brake / reverse, Left/Right (or 4/6) steer, OK = race again (when finished), Soft-L = 240x320 /
120x160, Soft-R = FPS readout, End = exit. It starts at half size.

* `track.rs`: Catmull-Rom through 13 control points sampled into position, tangent, heading, segment length and the corner
  speed the AI can carry. `nearest` gives the sample and signed lateral offset of any point (used for off-road, lap counting
  and the invisible walls 18 units from the centre line).
* `game.rs`: world building (road and ground in chunks so they can be culled, start line, gantry, 56 trees, car parts),
  player physics (gas follows a speed curve, 13 units/s limit on grass, turn rate falls with speed), AI cars following the
  line at a skill-dependent speed with rubber-banding and a slow lane wobble, simple car contact (the player is pushed out and
  slowed), lap/finish rules, chase camera, HUD.
* Trees have no collision; the AI cars do not react to the player except by their rubber band.

Tests (`cargo test -p app-racer`, 12): track closure/smoothness/tightest radius, heading maths, nearest/lateral, countdown,
a line-following bot finishing three laps, the walls, AI cars staying on the road, braking/reverse/restart, frames at both
sizes through a lap. `RACER_PPM=/tmp/r.ppm RACER_FRAMES=700 RACER_FULL=1 cargo test -p app-racer dump_frame` writes a frame.

Emulator (instruction counts only, so the phone is slower): 86 FPS half size, 50 FPS full size on a mostly empty stretch.
Phone: not measured.
