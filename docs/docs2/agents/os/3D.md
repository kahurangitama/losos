# sc-3d: the 3D engine (`os/engine3d`)

A small fixed-point software 3D engine for apps. The SC6531E has no FPU and no 3D hardware; everything is integer maths
(Q16 positions, Q14 matrices and normals, 4096 angle units per turn). `f32` is used only at start-up (sine table, the
racer's track spline). Apps depend on `sc-3d` and `sc-sdk`; the engine needs nothing from the OS beyond `Sys::display_direct`
/ `blit` for `present`.

## Using it

```rust
static mut SLOT: MaybeUninit<Slot> = MaybeUninit::zeroed();      // Slot { engine: EngineSlot, game: ... }: all-zero is valid
let e = unsafe { engine_in(&raw mut slot.engine) };
e.init();                                                       // sine table, defaults (sky, fog, light)
let cube = e.pool.boxm(hx, hy, hz, [0, 1, 0, 1, 0, 1]);        // meshes are built once, from the pool
loop {
    e.begin_frame(&Camera { pos, yaw, pitch });                 // clears to the sky gradient and the z-buffer
    e.draw(&cube, &Mat::rot_y(&e.trig, a).at(position), &palette);   // immediate mode, rigid transform (no scale)
    e.draw_decal(&road, &Mat::IDENT, &palette);                 // flat things lying on other surfaces: no z-fighting
    e.text(x, y, "LAP 1/3", e.unit(), 0xFFFF);                  // 3x5 font, shadowed; also rect / pixel
    e.present(&sys);                                            // 240x320, or 120x160 upscaled 2x after e.set_size(true)
}
```

Conventions: y up, camera looks along +z at yaw 0, negative pitch looks down, model rotation `Mat::rot_y(a)` turns +z towards +x
(so a heading `a` points along `(sin a, cos a)`).

* **Meshes** (`mesh.rs`): `boxm`, `cube`, `grid`, `floor`, `sphere`, `torus`, `cylinder` (axis Y or X), `cone`, plus
  `begin` / `vert` / `tri` / `quad` / `end` for anything else. Triangles are wound automatically to face away from a point
  you give (inside the solid, or far below a surface), normals are stored per triangle, and `end` computes the bounding sphere.
  Pool: 4096 vertices, 5120 triangles; one mesh may have up to 512 vertices (split large surfaces into chunks, as the racer
  does with road and ground, so culling can skip them).
* **Palettes**: each triangle carries a slot 0..3; `draw` takes a 4-colour palette, so one mesh can be reused in many colours.
* **Shading**: flat colour per triangle: ambient + one directional light (`e.light`, `e.ambient`), then distance fog from
  `fog_near` to `fog_far` towards the horizon colour. Objects wholly beyond `fog_far`, behind the camera or off to the side
  are skipped by bounding sphere.
* **Pipeline per mesh**: matrices → model-space back-face culling (eye and light are moved into model space, so no triangle
  is transformed to be shaded or culled) → projection (one 64-bit division per vertex) → near-plane clipping → scanline
  rasteriser with a 16-bit 1/z buffer.
* **Text**: `font.rs` 3x5 capitals, digits, `. : / - !`; `Txt` builds strings without allocation (`.s .n .tenths .time_ms`).

Static RAM: frame 150 KB + z-buffer 150 KB + pool ~115 KB + transform buffers ~12 KB + strip 19 KB ≈ 450 KB, so an app has
~550 KB for itself in the 1 MiB arena. Code is about 25–35 KB per app.

Tests: `cargo test -p sc-3d` (22: maths, mesh winding/counts/bounds, rasteriser coverage/depth/clipping, culling, decals,
fog, text).

## Not in the engine yet
Texture mapping, per-vertex (Gouraud) shading, model scaling, sorting of transparent things, sound. Flat shading with small
triangles is what the frame rate pays for; see `docs/DEMO3D.md` for the numbers.
