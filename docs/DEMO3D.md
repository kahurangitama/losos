# 3D Demo (apps/demo3d)

A test scene for the CPU (now built on the `sc-3d` engine, see ENGINE3D.md): a fixed-point software 3D renderer (no FPU, no GPU) in a `.sexy` app with the `display.direct`
permission. It draws a checkered floor, a spinning cube, a bobbing ball, a torus and four crates (about 560 triangles
after culling), lit by one directional light with distance fog and a sky gradient.

Pipeline per frame: model→camera matrices (Q14 rotation, Q16 translation, sine table from one Taylor pass at start-up) →
model-space back-face culling (the eye is moved into each model's space; shading and culling use stored face normals, so
no per-triangle transform) → projection (one 64-bit division per vertex) → near-plane clipping (Sutherland–Hodgman) →
scanline rasteriser with a 16-bit 1/z buffer, flat colour. Output is 240×320 RGB565 (or 120×160 upscaled 2×2) written to
the display in 40-row strips. Static RAM: 391 KB (frame 150 KB + depth 150 KB + meshes); code 26 KB.

Keys: arrows fly (up/down forward/back, left/right turn), OK = orbiting camera, Soft-L = full / half resolution,
Soft-R = readout on/off (FPS and triangles drawn), End = exit.

Numbers (emulator, which counts CPU instructions only — no memory or LCD wait states, so the phone will be slower):
full resolution about 32 FPS, half resolution about 52 FPS. Phone: not measured yet.

Tests: `cargo test -p app-demo3d` (17: sine table, matrices, mesh winding/counts, rasteriser coverage/depth/clipping, whole
frames at every heading including inside the cube). `DEMO3D_PPM=/tmp/x.ppm DEMO3D_T=4000 cargo test -p app-demo3d dump_frame`
writes one frame as an image.
