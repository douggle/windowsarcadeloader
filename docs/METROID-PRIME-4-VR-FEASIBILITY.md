# Metroid Prime 4: recompilation and VR — feasibility

Assessment for (a) a static recompilation of *Metroid Prime 4: Beyond* and (b) turning that recompilation
into a VR game. Written 2026-11-11 against `linuxopt/mp4-recomp` v2026.11.02 (source inspected at commit
`64c1f21`, 61 commits, GPL-3.0).

## Verdict

| Question | Answer |
|---|---|
| Is a Metroid Prime 4 recompilation feasible? | **Already done.** A working public one exists; this is a fork/contribute job, not a build-from-zero job. |
| Can it be made into a VR game? | **Yes in principle, no shortcut.** Two of the three pieces (stereo rendering, head tracking) are blocked on one unsolved problem: the camera state has not been located in this build. |
| Can we do it today, here? | Only the first tier (headset screen). True VR needs the game dump on this machine and a RE session on the camera. |

## 1. What already exists

`linuxopt/mp4-recomp` — a native Linux build of *your own dumped copy* of Metroid Prime 4: Beyond (Switch
build; the Switch 2 Edition is a separate SKU). It is not an emulator: the game's AArch64 code is
recompiled ahead of time into a native library on the player's machine, and the Switch GPU's command
stream is translated to OpenGL 4.6 by the SwitchRecomp runtime (MZ Labs, Apache-2.0), with ScarletNX as a
native Vulkan path. Setup decrypts the player's `.xci`/`.nsp` with their own `prod.keys`, verifies 445
RomFS files (26.9 GB) against a hash manifest, and compiles the game in a few minutes.

Requires: x86-64 Linux, glibc 2.38+, OpenGL 4.3+, SDL2, zlib, OpenH264 or FFmpeg, ~30 GB free. Reported at
a steady 60 fps on a Radeon RX 9070 XT. Repo contains no Nintendo code, assets or keys.

Related work: `kaiyao7/SwitchRecomp` is a research skeleton (does not run commercial games); several
AI-assisted Switch recompilations appeared in late 2026 (Super Mario Odyssey, Donkey Kong Bananza, Pokopia).
The pattern is established; MP4 was one of the first Switch titles done this way.

**Legal shape.** The project ships GPL-3.0 source and no game data, and requires the user's own dump — the
same posture as other recomp/decomp projects. That posture is what keeps them publishable; it has not
protected projects from Nintendo (Yuzu settled for $2.4M, Suyu forks were DMCA'd in Aug 2026). A VR fork
must keep the same rules: no game code, no RomFS, no keys, no prebuilt binaries containing generated C from
someone else's copy.

## 2. Why "make it VR" is not a flag

VR needs three things this codebase does not have:

1. **A per-eye view.** Two renders per frame with an interpupillary offset.
2. **6DoF head tracking.** The headset's orientation/position must reach the game's camera *before* the
   frame is drawn, or you get stereoscopic-but-static "3D cinema", not VR.
3. **Motion controls.** Aiming with a tracked controller rather than the right stick.

The architecture makes (1) and (2) hard in a specific way: the runtime translates a guest GPU command
stream and per-draw shaders (`runtime/gpu_gl.c`, `runtime/shader.c`); it has no scene graph, no camera
object, and no idea which constant buffer holds the view-projection matrix. Everything the game knows
lives in guest memory, and VR needs to read *and write* it every frame.

The project already proves this is the wall. Its FOV slider is fully implemented — `runtime/cheats.c:202`
tracks a float at a pointer chain, scales the game's own value by a percentage, and picks up new values
when the game writes a new camera — but `beyond/fov_hooks.txt` says, verbatim: *"Metroid Prime 4 Beyond,
build 8275FBE1EC5191C2: not found yet."* The mechanism works; the address does not. The README lists the
result as a known issue: *"The FOV slider has no effect yet (the camera address for this build hasn't been
found)."*

So the camera is findable (the game holds an FOV float that changes when the visor zooms), but nobody has
found it. That hunt is the gate for both stereo and head tracking.

## 3. Three tiers

### Tier 1 — the game on a screen in the headset ("VR cinema")

Head-locked or world-locked quad layer showing the game's final image, with head tracking on the virtual
screen only. No game changes, no camera addresses.

- Hook point: `runtime/glq.c:208` / `:218` call `backend_gl_swap()`; on X11 that is
  `runtime/backend_x11.c:205` (`glXSwapBuffers`), reached from `runtime/gpu_gl.c:3394 screen_swap()`.
  The composed final image already exists as a texture there (the FXAA/sharpening/FSR pass works on it).
- Work: create an OpenXR session on a separate thread or with the GL context shared; copy the final
  colour texture into an `XrSwapchain` (or hand the same texture to the runtime); submit one quad/cylinder
  layer per frame; route the game's window size to the layer's aspect.
- Effort: ~2–4 days. Risk: low. Works in menus, cutscenes, morph ball, everything.
- Not VR in the sense asked for: no depth, no head-tracked camera, no motion controls.

### Tier 2 — stereoscopic + head-tracked ("real" VR)

Per-eye projection and the headset pose injected into the camera. Two viable routes, and route A is much
cheaper if the hunt succeeds:

**A. Guest-memory camera hook** (same mechanism as the FOV hook, `runtime/cheats.c:202`). Find the camera
struct: view matrix (4×4 float), projection/FOV, and position. Then per frame: write a view matrix rotated
by the headset pose, and render twice with the projection's eye offset baked in by shifting the projection's
horizontal centre (`m[8] += ±ipd/2 / …`) rather than modifying the view matrix — an asymmetric frustum is
cheaper and stops the world from sliding. Caveat: any screen-space effect the game computes from its own
projection (bloom, depth of field, scan visor distortion, the HUD) will disagree slightly with the second
eye; this is the class of bug DolphinVR fought for years.

**B. Draw-time matrix composition.** Intercept the view-projection constant buffer in the draw path
(`runtime/gpu_gl.c`) and multiply by an eye offset per draw. Implementation-free of game addresses, but
needs per-draw knowledge of which uniform is the camera matrix, which requires either a heuristic (the
matrix that is stable across a frame and identical for every opaque draw) or the same RE session to label
it. Only worth it if A fails.

- Also needed: render the frame twice. The runtime renders to `g_fbo` render targets that mirror guest
  memory, so a naive "draw everything twice" doubles guest render-target writes. The practical shape is
  two eyes, two framebuffers, doubled draws, then a stereo composite — i.e. 2× GPU cost. On the RTX 3070
  here that is fine at 1080p-ish internal resolution; on the 1050 Ti it is not.
- Wide FOV: at 100°+ the game's culling and some shaders break (dolphinXR ships "wide culling" patches for
  exactly this). Expect artifacts at the edges and clipped geometry behind the camera.
- Effort: 1–3 weeks *after* the camera is found, dominated by the second-eye correctness bugs. Risk: medium.

### Tier 3 — full VR: tracked hands, arm cannon, decoupled aim

- **Motion input does not exist yet.** `runtime/svc_hid.c:69` reports a fake six-axis state
  (`acceleration = {0,0,-1}`) for player 1; there is no gyro pass-through from SDL2. Prime 4's own controls
  are stick/mouse-driven. Getting tracked aiming means either feeding real SDL2 sensor data into the HID
  service plus a "decouple look from movement" camera hook, or bypassing the game's aiming entirely and
  driving the reticle from the headset pose.
- **Weapon/hand transform.** The arm cannon is game geometry; attaching it to a tracked controller needs
  the weapon's world transform (another guest-memory hunt) and per-frame override. dolphinXR's Prime 1–3
  patches do this per game version with hand-written patches — it is the most fragile part of any VR mod.
- **HUD/visor as overlay**, morph ball camera, cutscene cameras, and the scan visor's fixed reticle all need
  per-case decisions.
- Effort: 2–4 months of part-time work, and it will break on game updates (the build ID changes; every
  address moves). Risk: high.

## 4. Prerequisites on this machine

- Game dump: *Metroid Prime 4: Beyond*, program `010019A01E2F2000`, update whose `main` build ID starts
  `8275FBE1EC5191C2…`, 26.9 GB, plus `prod.keys`. Nothing can be tested without it.
- OpenGL 4.3+ (present: RTX 3070 / GTX 1050 Ti, NVIDIA driver), 72 GB free on `/home` (enough).
- OpenXR: `libopenxr_loader` and Monado are installed (`monado-git`, `envision-xr-git`), with
  `/usr/share/openxr/1/openxr_monado.json`. A headset must be connected and the Monado service running
  before any stereo work can be judged by eye.
- The recomp's own test hooks are a gift for this work: `SWR_TEST_SCRIPT` replays recorded input frame by
  frame, `SWR_TEST_CAPTURE_FRAMES` captures frames, `SWR_TRACE`/`SWR_DBG_FS` dump and debug draws. A camera
  hunt and every stereo regression can run headless and repeatably.

## 5. Order of work

1. Install the recomp from the user's own dump and get it playing (prerequisite for everything else).
2. **Camera hunt** (the gate). While walking in a fixed direction, dump the heap region around candidate
   pointers each frame and look for: (a) a float in 50–90 that changes with the visor zoom — the FOV hook's
   target; (b) sixteen floats forming an orthonormal 3×3 plus translation, stable across frames, whose
   translation changes exactly when the player moves — the view matrix. Confirm by writing a small delta and
   watching the image move. Record the chain in `beyond/fov_hooks.txt` first, since that fixes the FOV
   slider as a free by-product.
3. Tier 1 (screen in the headset) — small, self-contained, and immediately useful.
4. Tier 2 with route A on the found camera: one eye first (render the left eye only into both headset eyes
   to validate the projection math), then the pair.
5. Tier 3 only if 2–4 hold up in real play.

## 6. The honest alternative

For VR Metroid *today*, Prime 1–3 already work: dolphinXR (Dolphin VR fork) v0.5 ships per-game VR patches
with arm-cannon tracking, modern controls, visor gestures and wide culling for Prime 1, Prime 2 and
Prime 3/Trilogy, plus a flat-screen-in-headset mode. That is a finished, playable VR Metroid experience on
this machine's hardware, and it is the right place to learn what "good" feels likebefore rebuilding it for Prime 4.

## 7. Verified on this machine (2026-11-11)

The recompilation side is no longer theory. Repo at `/home/douggle/mp4-recomp` (commit `64c1f21`); runtime built
with system gcc to `bin/runtime_linux_x11`; installed from the owner's own dump into `games/`:

| Check | Result |
|---|---|
| Source dump | base `hr-bgw5a.xci` (31.9 GB) + update NSP v1.1.0, overlaid by the bundled extractor |
| Program / build | `010019A01E2F2000`, update `main` accepted as build `8275FBE1…` (RS15) — the version the port targets |
| ROM FS | 445 files, 28.2 GB, verified against the hash manifest |
| Output | `Metroid Prime 4 Beyond_code.so`, 208 MB, 253 translated C files compiled |
| Boot (120 s, windowed) | 60.0 FPS; frames=2927, draws=11517; shaders translated 23034; 0 no-shader / 0 failed-shader / 0 waiting-for-shader; audio 1 active voice, peak 0.13, 6-channel sink; 2520 NVDEC pictures decoded |

Notes for anyone repeating this:

- **Keys must be firmware 18.0.0 or newer.** The base NCA is key generation 20 and the update's is 18, so the setup
  needs `titlekek_11`/`master_key_11` or above. An older `prod.keys` (generation 9–10) fails with an explicit message.
  The emulator key set at `~/.local/share/eden/keys/prod.keys` (generation `0x15`) works; several older copies on this
  machine do not.
- The wrapper `linux/setup_and_build_runtime.sh` exits without building when the system's `libvpx.a` is missing; the
  underlying `python3 switchrecomp.py --build-runtime --cc gcc --target linux --backend x11` succeeds. Videos fall back
  to system OpenH264/FFmpeg.
- The setup copies its runtime to `games/<name>` before wiring the extractor, and takes both the game and the update as
  files rather than folders.

Still unverified: a screenshot captured through `--shot=<prefix>` produced no file (the run itself exited cleanly at
its time limit), and nothing VR has been rendered yet — the OpenXR work of §3 is untouched.
