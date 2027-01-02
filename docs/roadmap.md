# Roadmap

Precedent says 2–3.5 years to a faithful playable port with a small team (re3 ~2y
with ~6 people; OpenRCT2 ~3.5y). We are one person plus agents, aiming for an
incremental, testable path where each milestone is independently useful.

The playable milestone includes original-style menus, contextual game cursors
and complete interaction feedback (#96, #98, #97), plus native-resolution
world rendering and original effects (#101, #102). Finish these M3/M5 items,
the sidebar work in #86 and repair/sell in #94 before addon/roguelite work or
declaring the continuation schedule complete. This scope was confirmed by
Johnny on 2026-10-31.

## M0: Research and repo (baseline done)

- [x] Share lint and test tasks between development and the required macOS job
      (#1508). Check gameplay evidence paths, issue numbers and Cargo targets,
      and lint Python, packaging shell and GitHub Actions workflows.

- [x] Check authored gameplay across refresh schedules and saves (#1478).
      Track independent observations separately in `docs/gameplay.toml`.

- [x] Publish the workspace repository URL in Cargo metadata for all eight
      crate and tool packages (#701).

- [x] Restore retail-backed presentation and setup regressions (#369, #370, #371).
      Exclude fractional live-unit coverage from the building-only pixel mask;
      retain real rear/front overlap, saved-flight and trail checks. Pin the
      bounded infantry death house ramp while checking source bodies/shadows.
      Explain
      the corrected EB1 initialization hash with a historical-state comparison
      and retain complete legacy-profile save bytes through native loading
      (`docs/formats/effects.md`, `docs/formats/skirmish-setup.md`).

- Precedent study: `docs/research/`
- Repo, licence, method: `docs/legal.md`
- Wine testbed retained as reference oracle at `~/Games/RA2YR`
- [x] Keep the required macOS CI job on an explicit standard Intel runner
      (#184), retaining all checks after hosted arm64 runner acquisition
      failed before any steps ran. Local retail/window verification also
      exercises Apple Silicon.

- [x] Retain retail-art assertions under stable Clippy 1.100 (#374). Bounded
      iterator loops preserve both rotor matrices, all cursor/control/clock/power
      frame counts, literal values and source-pixel checks. Runtime rendering and
      the required warning policy stay unchanged.
- [x] Restore the required check on stable Clippy 1.101 (#1498). Keep the
      Bink revision range and saved-slot display fallback under the existing
      warning policy.
- [x] Compile the exit confirmation recovery test with Rust 1.100.1 and
      1.101.0 by typing its button index explicitly (#1705).
- [x] Upgrade the macOS renderer to Pixels 0.17 and wgpu 29 to remove
      `block 0.1.6` from its dependency tree (#1509).
- [x] Launch the upgraded renderer in a Metal window on hosted Intel
      macOS with an authored startup fixture (#1509).
- [x] Provide a repeatable Linux software OpenGL startup and resize check
      with authored data (#1651). See [the check](window-input.md#linux-software-opengl).
- [ ] Resolve the adapter failure before moving Linux to Pixels 0.17 (#1651).
      Run the software check and verify the candidate on a Linux desktop.

- [x] Guard runtime proof against shared-target executable reuse (#238).
  Reject non-executable build artifacts and proof copies on POSIX (#1476).
      A bounded Cargo/worktree fixture reproduces stale output. Isolated builds
      record source tree, Cargo command and executable size/SHA256; verified
      runs reject changed source or executables (`docs/runtime-proof.md`).

- [x] Publish commit-linked PR artifacts for CI results and authored
      verification reports (#1646, `docs/runtime-proof.md`).
- [x] Require a GitHub attachment link in the linked current-head PR
      verification report (#1764).
- [x] Match PR proof links to the audited GitHub repository, pull request
      and artifact (#1766).
- [x] Check proof links in the GitHub-rendered PR description (#1768).
- [x] Isolate runtime proof from shared Cargo intermediates (#1484).
      Verify each worktree's executable with a fresh target and build directory
      (`docs/runtime-proof.md`).

- [x] Use mise for project Rust/Python tools, local development tasks and CI;
      retain `rust-toolchain.toml` as the Rust toolchain source of truth.
      Showcase in-game features with Markdown tables, screenshots and looping
      GIFs (#251), hosted separately from source, and explain engine/content
      licensing and the clean-room method.

- [x] Build a classic command-console GitHub Pages showcase (#261) with existing
      game captures, source downloads, macOS build orders and legal context.
      Site chrome is original CSS; media remains outside main (`docs/website.md`).

- [x] Put battlefield gameplay before menus in README tables (#339), with
      verified combat, infantry movement and base-operation GIFs from earlier
      native captures. Pin media outside main and record source versions,
      conversion hashes and sampled-tick limits (`docs/demos.md`).
- [x] Publish a fresh retail-backed gameplay recording and README showcase
      (#339, #372). The isolated native EB1 export retains every tick from
      2-3000 with synchronized audio, scripted production/placement/attack orders,
      full MP4 and short gameplay GIFs. Final-build sample exports match exactly;
      README links pin verified media outside main. This is shared-compositor
      headless playback, not interactive desktop capture, original timing or
      physical input evidence (`docs/demos.md`).

## M1: Asset layer (done 2026-10-17; open items carried forward)

- [x] MIX reader: classic + flagged headers, SHA1 trailer, encrypted (RSA/Blowfish) headers
- [x] Reject truncated unencrypted flagged MIX headers before reading fields
      (#365). All short prefixes of authored zero/checksum-flag archives return
      errors without panic; complete payloads remain intact (`docs/formats/mix.md`).
- [x] Keep MIX entry ranges inside the declared body (#795). Direct lookup
      and nested VFS mounts share checked bounds. Authored fixtures cover
      the checksum trailer, empty entries, duplicate IDs and valid sibling
      records. The inspector reports invalid records (`docs/formats/mix.md`).
- [x] Filename hash (TS/CRC32 variant) with known-answer tests
- [x] CSF reader (labels, UTF-16 inverted strings)
- [x] Bound multi-value CSF label storage (#401). Shared immutable names prevent
      multiplicative allocation; checked table/local counts and byte ranges
      reject hostile declarations. Authored parser, CLI and native localization
      checks preserve Unicode, null/sound records and first-value lookup
      (`docs/formats/csf.md`). Retail known-answer checks retain 5,211 entries.
- [x] INI reader (sections, keys, comments, order-preserving)
- [x] `mix-dump` CLI (list/extract/info/names)
- [x] Bound composed SHP/TMP inspection rasters (#397). Wide TMP coordinates
      preserve small extreme translations; checked PNG dimensions, a 1 GiB
      budget and fallible reservation prevent unbounded sheet allocations.
      Actual CLI errors preserve existing/absent destinations, while authored
      translated/extra/empty-sheet controls retain their pixels. Native
      rendering, format acceptance, simulation and saves are unchanged
      (`docs/formats/tmp.md`, `docs/formats/shp.md`). Retail checks need data.
- [x] Exit cleanly when an inspection output pipe closes early (#79).
      All `mix-dump` commands propagate stdout failures; BrokenPipe exits
      successfully without a panic. Input errors and other output failures
      keep a failing exit code. Synthetic CLI tests run without retail assets.
- [x] PAL / colour tables (6-bit RGB palettes)
- [x] SHP reader (cameos, buildings, infantry sprites): every retail frame decodes
- [x] Reject malformed SHP zero-run rows (#375), including missing counts,
      underfilled rows, nontransparent overflow and runs beyond retail padding.
      Preserve the observed one-pixel transparent row overrun; authored
      frame/canvas and CLI checks retain valid neighbors (`docs/formats/shp.md`).
- [x] Reject WSA packets overlapping metadata and empty explicit loop packets
      (#394). Authored initial/chained, palette and loop fixtures retain valid
      ranges and reject every truncated prefix (`docs/formats/wsa.md`). Retail
      WSA playback remains unverified because the install contains no WSA files.
- [x] VXL + HVA readers (vehicles)
- [x] Reject VXL columns outside their declared byte/height bounds (#377).
      Validate complete offset tables and constrain every column read before
      decoding; preserve exact-height empty runs and valid sparse/full columns.
      Authored parser/CLI regressions and the 16-archive retail census pass with
      zero errors (`docs/formats/vxl.md`). Voxel lighting and original animation
      cadence remain separate fidelity work.
- [x] TMP terrain tiles
- [x] Reject incompatible TMP diamond geometry (#386): four-pixel row
      validation prevents accepted 2x1 templates from panicking in rendering.
      Public row generation rejects invalid dimensions before allocation;
      valid TS/RA2 geometry, CLI output preservation and terrain-loader errors
      are checked (`docs/formats/tmp.md`). Simulation/save formats stay intact.
- [x] `mix-dump scan`: recursive census + corpus-wide parser check
- [x] Run the format, asset, simulation and app retail integration suites
      against `OPENYR_GAMEDIR` (#460). Missing required data fails the check.
      The standard home install remains optional when the variable is unset
      (`docs/architecture.md`).
- [x] Fail the corpus check when the census contains parser errors (#111,
      #113), including malformed CSF files. Print the census and first 40
      diagnostics before failing; intentionally closed output pipes still
      exit successfully. Synthetic CLI tests cover malformed archives,
      nested assets and the uncapped error total.
- [x] Isolate closed-stdout CLI tests in their own integration-test process
      (#202). No sibling test can spawn a child while the pipe's reader is
      open. The case with parser errors and the ordinary output, input-error,
      extraction and non-BrokenPipe checks all stay in the workspace suite.
- [x] PCX reader (8-bit paletted + 24-bit planar; all 271 retail files)
- [x] Bound PCX canvas and padded raster allocations (#871, #96). Authored
      checks cover complete images at and above the pixel limit, padded
      scanlines and loading-art fallback (`docs/formats/pcx.md`).
- [x] Reject PCX RLE runs exceeding the declared complete image (#367),
      retaining padding and cross-row/plane runs. Authored boundary and native
      loading-flag rejection/recovery checks preserve valid neighbor pixels;
      retail corpus revalidation remains unavailable without an install
      (`docs/formats/pcx.md`).
- [x] AUD / AUDIO.BAG+IDX / IMA WAV decoders, bit-exact vs ffmpeg
- [x] Reject unrepresentable canonical WAV exports (#390). Fallible encoding
      checks complete mono/stereo frames and RIFF/rate/platform limits before
      allocation. CLI rejection preserves existing output; ordinary PCM/IMA
      and native mixer capture bytes remain unchanged (`docs/formats/audio.md`).
- [x] Isolate map-extent test fixtures when wall-clock names collide (#392).
      Atomically claim bounded scratch candidates and acquire cleanup ownership
      only after creation, preserving preexisting and concurrent test files.
- [x] Reject malformed WAV container and PCM geometry (#387): bound chunks
      by RIFF size, require complete headers/padding and validate mono/stereo
      frame alignment and rates before decoding. Authored parser/CLI/native
      lookup checks preserve existing exports, valid neighbors, bank fallback
      and IMA fact trimming. All 1,223 retail WAVs still pass the corpus scan
      (`docs/formats/audio.md`).
- [x] Bink 1 container metadata (#110): all 146 retail Bink entries validate
      with bounded frame/track tables and packet ranges (`docs/formats/bink.md`).
- [x] WSA metadata: bounded header, offset-table and frame-range parser
      (`yr-formats::WsaFile`), routed in `mix-dump scan` through recovered
      .WSA names. The retail census holds no WSA assets, so synthetic
      known-answer and hostile-header fixtures carry the checks
      (`docs/formats/wsa.md`). LCW/XOR-delta decoding remains future work.
- [x] `yr-assets` VFS: engine-order MIX cascade, nested mounts, theaters, loose overrides
- [x] Reject ambiguous physical loose filenames (#360) instead of letting
      directory traversal order choose rules/art. Actual scratch installs check
      both case-variant creation orders, unchanged source bytes, unique lookup
      and existing empty/non-regular filtering. Explicit ordered in-memory
      fixtures, simulation and save formats retain their policies
      (`docs/formats/mix.md`).
- [x] Name the seven reported Yuri side-archive entries and three Allied menu
      background plates (#311, #310). Literal entry-ID checks and authored MIX
      CLI proof verify resolution; supplied retail PNG sizes/hashes are checked
      separately. The optional retail frame/palette test needs a local install.
      Side mounting, Yuri gameplay and original presentation remain open
      (`docs/formats/menus.md`, `docs/formats/mix.md`).
- [x] Resolve individual loose sidebar files before the selected Allied/Soviet
      archive (#86), keeping shared archive namespaces isolated. Authored native
      source-color crops, malformed/hostile optional-art recovery and exact
      Session-byte checks cover both side geometries (`docs/formats/sidebar.md`).
      Global fonts and ordinary VFS lookup are unchanged.
- [x] Retain selected-side tab geometry when optional art fails (#358).
      Drawing, native fallback and hit boxes share fixed Allied/Soviet dimensions;
      malformed first-tab and palette fixtures preserve valid neighbor pixels
      and all four tab boundaries (`docs/formats/sidebar.md`).
- [ ] Side-specific archives (SIDEC##) and remaining original per-file loader exceptions
- [x] MIX name database: every nested archive named; ~88% of all entries named
      via INI-derived candidates with content-kind collision rejection

## M2: Typed game data

- [x] Reject overflowing exact decimal fractions (#406). Signed checked
      accumulation retains six-digit truncation, percentage scaling and both
      i64 boundaries. Wide lepton conversion keeps valid extremes printable;
      authored parser/CLI checks cover debug and release without retail data
      (`docs/formats/rules.md`).
- [x] Bound public Decimal integer construction and multiplication (#408).
      Constructor saturation and wide multiply/divide followed by final-result
      saturation keep public signatures and ordinary arithmetic. Signed
      debug/release boundaries, both production callers and authored baseline
      combat/save comparisons verify the documented native extreme-value
      policy (`docs/formats/rules.md`). Retail checks still require data.

- [x] Parse `rulesmd.ini`/`artmd.ini` into typed technos/weapons/warheads/projectiles (`yr-rules`)
- [x] `mix-dump rules <gamedir> <ID>`: resolved unit, weapon chain, damage table, art provenance
- [x] INI fidelity: header text after `]` (MirageWH), first-char booleans, map merge
- [x] `[General]`/`[CombatDamage]` globals, houses/countries, skirmish defaults
- [x] Superweapons, `soundmd.ini` (typed data): 12 retail superweapons
      register from `[SuperWeaponTypes]` plus building `SuperWeapon=` grants,
      and 819 sound events plus `[Defaults]` load through `SoundData`.
      Charging, firing, effects and playback wiring remain future work
      (`docs/formats/rules.md`).
- [ ] Engine defaults per key, verified against the Wine oracle
- [ ] Name database: close the remaining ~12% (RA2-only VXLs, PCX, audio)

## M3: Renderer v1

- [x] Keep supported map-unit art synchronized with live state (#351): shared
      bounded art preflight omits reconstructable bodies from match backgrounds
      while previews and unsupported fallback stay static. Transient unit-id/
      kind identity retains map-house colors through movement and save/load;
      native SHP/VXL body/coverage, unioned shadows, ownership and destruction
      checks preserve encoded matches and setup keys. Original/retail depth,
      model orientation, animation cadence and physical checks remain open
      (`docs/formats/map.md`, `docs/formats/shp.md`).

- [x] Preserve native source detail by default (#101, #103): scale 1 retains
      60x30 TMP cells and full-size unit art at zoom 1. Explicit inspection
      scales are limited to 1/2/4. Matched-magnification retail comparisons
      expose the old half-resolution terrain loss (`docs/formats/effects.md`).
- [x] Retail muzzle and vehicle destruction effects (#102): actual firing
      and death events route type/weapon art through ANIM.PAL, bounded caches
      and one-shot presentation clocks. All 78 source frames, colored alpha,
      same-tick fire/death and unchanged sim/save data are checked.
- [x] Run seven app effect tests against configured retail data (#488, #102).
      Effect anchors, shot provenance, smoke and trail bounds, and unchanged
      save assertions run with `OPENYR_GAMEDIR`. Invalid overrides fail and the
      home fallback remains optional (`docs/formats/effects.md`).
- [x] Use configured retail data for eight native app combat compositor tests
      (#588, #102). Native detail, foreground depth, infantry death, smoke and
      missile/trail checks reject missing and incomplete overrides. The home
      install remains optional (`docs/formats/effects.md`).
- [x] Initial damaged-vehicle smoke (#405, #102): explicit retail damage
      systems resolve bounded particle frames and translucency. Exact health
      gates, fixed-world puffs, emission/expiry caps, native composition and
      resumed future emission after load preserve complete Session bytes.
      All 20 source canvases match; original timing, drift, emitter offsets,
      sparks, buildings and aircraft remain open (`docs/formats/effects.md`).
- [x] Keep later effect/smoke definitions available after metadata saturation
      (#430). FIFO eviction bounds positive/negative history to 128 entries;
      authored churn, retail source canvases and native smoke composition
      preserve reconstructed pixels, clocks, alpha, anchors and expiry. The
      64-frame bound and simulation/save policies stay intact; original-game
      timing and cache behavior remain uncalibrated (`docs/formats/effects.md`).
- [x] Recover projectile bodies after source-cache saturation (#432). FIFO
      eviction retains at most 128 positive/negative source records and releases
      their voxel models. Authored SHP/HVA churn and retail source/compositor
      checks retain pixels, anchors, motion, clocks and saved-flight reconstruction.
      Both decoded-frame limits remain 64; simulation/save formats and original
      trajectory/lighting calibration stay unchanged (`docs/formats/effects.md`).
- [x] Put ground-position combat art into world footprint order (#204, #102).
      Muzzle, impact/destruction clips and cannon bodies can pass behind
      foreground units/buildings while front effects retain alpha blending.
      Actual retail fatal shots check rear/front overlap, saved-flight cache
      reconstruction and unchanged sim/save bytes. Original layer overrides,
      muzzle offsets, projectile height and static baked objects remain open.
- [x] Resume visible unit flashes, occupied window flashes and impacts on
      match load (#1091, #102). Direct and menu loads preserve clip age
      without repeating sounds or sim events. History covers the last 256
      visible cues under 120 ticks old.
- [x] Keep vehicle smoke (#1219), missile trails (#1220) and vehicle
      explosions (#1223) in place across a reload. Age them on the match
      clock and check sight before drawing (`docs/formats/effects.md`,
      `docs/formats/save.md`).
- [x] Resume staggered building blasts, window flashes and impact depth
      after a building is lost (#1225). Resume visible infantry deaths
      from the lethal weapon and victim pose (#1226). Verify that shroud,
      rubble, delayed starts and expiry survive a reload
      ([visible effects](formats/effects.md#resuming-visible-effects)).
- [ ] Complete original effects and graphics calibration (#102): special
      warhead impacts, other projectile classes/trails, smoke/fire, debris, environmental and
      special-weapon effects, special infantry deaths, muzzle offsets, depth, timing
      and transparency. Refine display scaling/filtering and indexed voxel
      lighting against original-game captures.
- [x] Ordinary infantry death sequences (#102, #137): explicit lethal-weapon
      `InfDeath=1/2` selects retail `Die1/Die2`, retaining victim house art,
      body/shadow frames and world depth outside simulation state. Saved
      flights work after shooter loss; fatal metadata handles same-tick victim
      spawn or reassignment. One-shot expiry, source pixels and redraw/save
      invariance are checked. Original cadence, corpses and
      special death selectors remain in #102 (`docs/formats/shp.md`).
- [x] Human infantry electrocution (#102, #180): lethal `InfDeath=5` routes
      actual fatal-hit provenance to retail ELECTRO art, including its bounded
      finite loop and tail in world painter order. All 15 source frames,
      eligibility, expiry, saved flights after shooter loss and unchanged
      sim/save bytes are checked. Original cadence/loop semantics, scorch,
      animation reports and other special deaths remain unverified
      (`docs/formats/effects.md`).
- [x] Human infantry Nuke Melt deaths (#102, #182): lethal `InfDeath=7`
      selects the 60-frame retail NUKEDIE clip in world painter order.
      Every source frame, eligibility, expiry, saved flights after shooter
      loss and unchanged sim/save bytes are checked. Original timing,
      lighting, scorch, animation reports and non-human exceptions remain
      unverified (`docs/formats/effects.md`).
- [x] Human infantry Yuri head-pop deaths (#102, #185): lethal `InfDeath=6`
      resolves `[General] InfantryHeadPop` to the 30-frame retail YURIDIE
      clip in world painter order. All source frames, eligibility, expiry,
      general-setting overrides, saved flights after shooter loss and unchanged
      sim/save bytes are checked. Original timing, lighting, scorch and reports
      remain unverified (`docs/formats/effects.md`). Deploying for the wave came
      with #964.
- [x] Human infantry Virus deaths (#102, #187): lethal `InfDeath=8`
      resolves `[General] InfantryVirus` to the 35-frame retail VIRUSD clip
      in world painter order. All source frames, eligibility, expiry,
      general-setting overrides, saved flights after shooter loss and unchanged
      sim/save bytes are checked. Original timing, lighting, gas particles,
      scorch and reports remain unverified (`docs/formats/effects.md`).
- [x] Human infantry Brute smash deaths (#102, #188): lethal `InfDeath=10`
      resolves `[General] InfantryBrute` to the 60-frame retail BRUTDIE
      clip in world painter order. Every source frame, eligibility, expiry,
      general-setting overrides, saved flights after shooter loss and unchanged
      sim/save bytes are checked. Original timing, lighting, scorch and reports
      remain unverified (`docs/formats/effects.md`).
- [x] Human infantry Mutate deaths (#102, #218): lethal `InfDeath=9`
      resolves `[General] InfantryMutate` to the 60-frame retail GENDEATH
      clip in world painter order. Every source frame, eligibility, expiry
      and general-setting overrides are checked. No retail weapon carries
      the Mutate warheads, so selector resolution is exercised directly;
      Genetic Mutator simulation and the mutation transform remain separate
      work. Original timing, lighting, scorch and reports remain unverified
      (`docs/formats/effects.md`).
- [x] Initial human infantry explosion deaths (#102, #191, #192): lethal
      `InfDeath=3` resolves `[General] InfantryExplode` to retail S_BANG34
      with its declared translucency in world painter order. Generic deaths
      use effect blending and bypass unit shadows. All 13 source
      frames, eligibility, expiry, overrides, saved flights after shooter loss
      and unchanged sim/save bytes are checked. Flying fragments, original
      timing/lighting, crater/scorch and reports remain unverified
      (`docs/formats/effects.md`).
- [x] Initial stationary human infantry burn collapse (#102, #194): lethal
      `InfDeath=4` resolves `[General] FlamingInfantry` to retail FLAMEGUY.
      Bounded layout validation separates eight running groups and the
      trailing half from the 60-frame collapse. Source canvases, eligibility,
      expiry, overrides, saved lethal provenance and unchanged sim/save bytes
      are checked. Running motion, original timing, palette lighting, shadows
      and reports remain unverified (`docs/formats/effects.md`).
- [x] Map parsing: LZO/IsoMapPack5 + overlay packs, all 234 retail maps
      (`docs/formats/map.md`); tile-set index maps tile numbers to TMPs
- [x] TMP terrain rendering from real maps as PNG (`mix-dump render-map`;
      heights, cliff extras, eyeballed on urban + temperate retail maps)
- [x] Overlay objects (ore/gems/walls), `[Terrain]` objects and placed
      infantry/aircraft on the map (`mix-dump render-map`, eyeballed)
- [x] Structures on the map (NewTheater letter + generic-`G` art,
      foundation anchoring, shadow frames, owner-colour remap)
- [x] Voxel vehicles on the map (VXL body/turret/barrel projection).
      Authored limb bounds, first HVA poses, fixed camera scale and a
      shared ground anchor replace guessed attachment placement (#73).
- [x] Reduce unit color contrast and coarse voxel sampling (#342): bounded
      house ramps avoid clipped highlights, softer provisional lighting keeps
      dark faces readable, and subpixel voxel coverage preserves fractional
      edges without whole-frame blur. Authored house/facing/depth/anchor checks
      cover map/live agreement and shadow isolation; original/retail calibration
      remains open (`docs/formats/vxl.md`).
- [x] Render ore drills with the theater unit palette (#714). Ordinary trees
      and ore deposits retain their respective terrain and object palettes.
- [x] Use retail voxel light rows for vehicle hulls and house markings
      in map and match rendering (#715). See `docs/formats/vxl.md`.
- [x] Keep one lit surface colour per unit pixel while preserving fractional
      edge coverage and sprite anchors (#941). See `docs/formats/vxl.md`.
- [x] Apply the configured infantry, vehicle and aircraft light before
      blending sprites with terrain in map previews and matches (#942).
      The measured fit and remaining limits are in `docs/formats/map.md`.
- [x] Project vehicle shadows in map previews and live matches (#943).
      The [ground measurements](formats/vxl.md#vehicle-ground-shadows)
      cover two vehicles at five poses on XMP29U2.
- [x] Keep parallel map facing and unit lifetime fixtures in separate
      temporary directories (#974).
- [x] Draw solid vehicle edges in map previews and matches (#973).
      The [outline comparison](formats/vxl.md#vehicle-body-coverage)
      covers five calibration poses and eight separate headings. This
      supersedes fractional coverage for vehicles in #342 and #941.
- [x] Light vehicles at their displayed cell in previews and matches
      (#976). See the [two-map comparison](formats/map.md#local-vehicle-light).
- [x] Preserve eight-bit team shades after the vehicle light table
      selects a palette index (#979).
- [x] Use stored direction indices per vehicle limb in map previews and
      matches (#945). The [direction estimates](formats/vxl.md#vehicle-surface-directions)
      cover modes 2 and 4. Other codes keep geometry-based shading.
- [x] Align vehicle surface samples to the posed body and share the
      sampling grid with attachments (#981). See the [13-view comparison](formats/vxl.md#vehicle-surface-sampling).
- [x] Scale projected vehicle bodies, shadows and clickable pixels from
      the ground anchor at fractional zoom (#1555). Changing the clear
      border as a vehicle turns no longer shifts the sampling grid.
- [x] Find the nearest vehicle surface per pixel without sorting the
      whole model. Check colours and picking at all 256 headings.
- [ ] Check the larger changes in visible body position on three slow
      turns (#983). Compare landmarks with the opaque pixel centre.
- [ ] Reduce extra and missing ground shadows across headings (#977).
- [x] Drive sprite team shades from the retail unit palettes (#532).
      Buildings, infantry and vehicles take their base hues from the rules
      and their bright-to-dark ordering from the source palette entries.
      This supersedes the Yellow adjustment from #524.
- [x] Measure the team shades on buildings and infantry against offline
      Yellow, Blue, Red and Cyan matches (#534). The [SHP measurements](formats/shp.md#team-colours)
      cover two sites and one standing infantry frame. Voxel surface
      lighting uses the measurements in #945.
- [x] Animate pre-placed neutral building idle layers (#341, #6): omit
      reconstructable SHP structures from match backgrounds and reuse live
      body/bib/active layers, original map-house colors and existing foundation/
      shadow ordering. Static previews and unsupported art stay baked. Authored
      background/idle/destruction checks preserve complete Session bytes,
      selected units and pending orders; original/retail calibration remains open.
- [x] Animate the full flag loop on oil derricks and tint the shed
      on capture (#994). See [building layers](formats/shp.md#building-layers).
- [x] Play dedicated building idle layers between work orders (#959, #6).
      Active lights continue independently. The industrial plant and service
      depot return to their saved phase on EB1. See
      [idle building layers](formats/shp.md#idle-building-layers-959).
- [x] Pause powered building loops at the current frame during an outage
      and keep the same timing on reload (#1095, #6). Other attachments
      keep moving. See [powered loops](formats/shp.md#powered-building-loops-1095).
- [x] Play the construction sheet from placement until the normal building
      layers take over (#1003). All three yards resume on the saved frame.
      See [construction after placement](formats/shp.md#construction-after-placement-1003).
- [x] Reuse voxel camera and pose lighting setup per decode (#434).
      One facing projection and one inverse-transpose setup per limb replace
      repeated per-voxel work. Previous-formula comparisons retain exact point,
      depth, brightness, remap, sprite and anchor output across authored and
      retail poses. The optional timing probe measures projection bookkeeping;
      original lighting/cadence calibration remains open (`docs/formats/vxl.md`).
- [x] Geometry-derived voxel lighting (#82): cached local surface normals
      follow HVA poses and facings under a fixed camera light. Palette and
      house colours share bounded ambient/diffuse shading; ambiguous surfaces
      retain their unlit colours. Six retail models keep identical silhouettes
      at eight facings and share map/live shading. This remains the fallback
      for indexed vehicle lighting (#715, #945).
- [x] Native window (`openyr`, winit+pixels/wgpu): rendered map with
      drag/WASD pan and wheel zoom; initial redraw after session loading (#50);
      screenshot-vs-PNG check still open
- [x] SHP + VXL drawing with palette + shadow pass for live sim objects
      (`yr-render::sprites`: building art on the footprint, infantry
      standing frames per octant, voxel tanks, house-colour remap,
      half-alpha shadows; window + `--frames` dumps). Static HVA poses
      apply to map and live voxels (#73)
- [x] Keep the full heading byte for voxel units in previews and live
      matches (#881). All 256 headings match direct projection and the
      ground anchor on an asymmetric fixture. SHP units retain eight screen
      directions. Original turn timing remains open (`docs/formats/vxl.md`).
- [x] Authored HVA frame playback for live voxel units (#78). Each body,
      turret and barrel advances within its own actual frame count on an
      absolute presentation clock. Black Hawk rotor poses match retail HVA
      transforms at all eight facings; one-frame vehicles remain static.
      Models are decoded once and unit sprite caching is capped at 512
      entries. The two-tick cadence remains provisional pending Wine.
- [x] Infantry walk, fire and idle sequences from retail `Sequence=`
      data, with all eight facings and matching shadow frames (#6).
      Presentation clocks observe movement and shots at sim ticks;
      malformed sequences fall back to standing art. Playback cadence
      is provisional pending the Wine comparison (`docs/formats/shp.md`).
- [x] Keep infantry gestures, walking and firing in sync across a match
      reload (#995). Keep previous positions and sight out of the saved
      [infantry history](formats/save.md#infantry-history).
- [x] Interpolate visible unit motion between live ticks and align selection
      and follow with the displayed pose (#934).
- [x] Honour configured retail installs in renderer integration checks (#455).
      `OPENYR_GAMEDIR` selects the data for infantry action/death, building
      layers, standing sprites and terrain; invalid explicit directories fail
      rather than falling back or skipping. The standard home install remains
      optional. Source-pixel checks retain the provisional animation policies;
      original cadence and depth calibration remain in #6.
- [x] Use the configured install in sprite and voxel unit checks (#466, #486).
      Infantry death selection, unit and building cache checks, voxel frame
      playback and attachment poses, and the optional projection probe share
      the renderer integration suite's lookup. An invalid override fails even
      when the standard install is available.
- [x] Use the configured install in all 11 effects unit checks (#478).
      Source-frame and cache checks run with `OPENYR_GAMEDIR`. An invalid
      override fails. The default home install is optional.
- [x] Use the configured install in six projectile renderer checks (#590,
      #102). Source-frame, palette and cache tests honor `OPENYR_GAMEDIR`.
      Missing and incomplete overrides fail and the home fallback remains
      optional (`docs/formats/effects.md`).
- [x] Building active/production overlays and damaged variants from retail
      art, refinery/war-factory bibs below live objects, unioned ground
      shadows and foundation-based adjacent-structure ordering (#6).
- [x] Draw voxel turrets and attached barrels on structures with
      `Turret=yes` and `TurretAnim=` (#1818, part 1). Covers all eight
      installed structures, `TurretAnimX/Y/ZAdjust`, owner remap, lighting,
      Force Shield tint, shroud clipping, muzzle-mount alignment and static
      map previews without changing `yr-sim` saves or hashes. Sheet turrets
      (`TurretAnimIsVoxel=no`) remain unsupported (`docs/formats/vxl.md`,
      `docs/formats/rules.md`).
- [x] Turn armed structure turrets at `ROT` before firing, in new matches
      (#1818, part 2). Older saves keep guns that jump. The tolerance and
      the other [choices](formats/rules.md#structure-guns-that-turn-before-they-fire)
      have not been compared with the original game.
- [x] Turn vehicle turrets, and the hulls of vehicles without one, at `ROT`
      before firing, in new matches (#1784). Older saves keep guns that jump.
      The [choices](formats/rules.md#vehicle-guns-that-turn-before-they-fire)
      have not been compared with the original game.
- [x] Play the [yard crane](formats/shp.md#yard-placement-animation-1210)
      once on accepted placement from either page (#1210, #6). Keep the
      idle pose through payment and Ready. Resume mid-motion on load.
- [x] Align building art and yard selection outlines with the first
      foundation tile (#1021). See [canvas measurements](formats/shp.md#building-canvas-position-1021).
      Check the body, shadows and attached layers throughout construction.
- [x] Keep normal building attachments visible when a damaged body frame
      fails to decode (#512, #6). Authored checks cover active, production and
      one-shot frames, including a working damaged frame and clip completion
      (`docs/formats/shp.md`).
- [x] Fall back to the normal building body and bib when their damaged frames
      cannot decode (#543, #6). Each layer keeps its own shadow, and readable
      damaged art and live attachments remain visible (`docs/formats/shp.md`).
- [x] Remove quadratic animation-clock cleanup (#415). Per-tick observation
      marks retain survivor movement/firing phases and release removed units
      in one traversal. Army churn, same-tick redraw and complete save-byte
      checks preserve playback policy; the optional scaling probe measures
      bookkeeping separately (`docs/animation-performance.md`).
- [x] Bound retained unit sprite memory (#413) to 512 entries and 128 MiB
      of RGBA capacity, sharing the building cache implementation with separate
      budgets. Valid sparse canvases reproduce the old excess; byte-pressure
      infantry/voxel reconstruction and missing-art churn retain exact pixels,
      shadows, remaps and anchors. Simulation/save fields and original-game
      animation calibration stay unchanged (`docs/formats/shp.md`).
- [x] Bound retained unit voxel model payload and positive/negative history
      separately from decoded sprite pixels (#437): 128 records and 128 MiB of
      model capacities, with transient rendering for oversized requests. Authored
      source churn and exact facing/pose/remap reconstruction pass; original
      presentation, simulation and save fields stay unchanged (`docs/formats/vxl.md`).
- [x] Verify unit model eviction with retail live/map art and saved-state
      comparisons (#437): EB1 compositions at 640x480 and 1280x800 retain exact
      frames, Session bytes/hash, selection and pending orders after model and
      decoded-sprite churn and save restore. Retail pose/remap reconstruction
      also runs with a one-model budget (`docs/formats/vxl.md`).
- [x] Reject invalid configured retail data in the native model eviction test
      (#602). Missing paths and regular files fail directory validation. Empty
      directories fail fixture loading. The default home install remains optional.
- [x] Clip shared sprite raster work to the viewport before sampling (#426).
      Body, effect and unioned-shadow passes retain their original sampling
      origin; offscreen axes return immediately. Authored edge/scale/alpha
      checks preserve complete RGBA and coverage masks, with wide bounds for
      extreme coordinates (`docs/sprite-raster-performance.md`). Original
      animation timing and per-overlay depth calibration remain open.
- [x] Bound decoded building-layer history (#411) to 512 entries and
      128 MiB of retained RGBA capacity. Protect the current request's layers
      with base priority; retry optional layers omitted by budget pressure.
      Authored phase/remap and byte-pressure checks plus retail eviction
      comparisons preserve body, shadow, bib, shell and animation pixels.
      Simulation/save formats and original cadence/depth calibration stay intact
      (`docs/formats/shp.md`).
- [x] Bound building definition history (#436) to 128 positive/negative
      records with FIFO eviction. Valid-type and missing-name churn rebuild
      normal/damaged, production, unloading and unpowered layers exactly;
      native redraw checks preserve pixels, complete save bytes and input state.
      Decoded-layer budgets and original cadence/depth calibration stay intact
      (`docs/formats/shp.md`).
- [x] Refinery unloading art follows the actual harvester timer (#68, #6).
      Retail `SpecialAnim=GAREFNOR` plays once, stops at completion,
      and resumes its phase after save/load. Body pixels and damaged
      fallback are checked against all 19 retail frames.
- [x] Complete static war-factory shells (#71): lower shell, roof interior,
      raised side and closed roof panels from retail art. All three factions'
      normal/damaged body pixels and anchors match independent SHP canvases.
- [x] Drive tracked vehicles through the [war factory arch](formats/shp.md#driving-through-the-arch).
      Reserve an open lane, keep the roof selectable over the hull and
      resume a departure from a saved match (#1212).
- [x] Expose the open gate under the arch during rollout and restore the
      closed panel at the landing cell, including damaged factories (#1214).
- [x] Sample shared building animation inputs once per redraw (#428): owner
      power totals and first production hosts avoid repeated full-base scans.
      Independent field comparisons cover stalls, READY work, host destruction,
      owner isolation and save/load; retail unloading compares both paths.
      Refinery docking queries and original cadence remain unchanged
      (`docs/animation-performance.md`).
- [ ] Wine side-by-side infantry and Construction Yard crops; verify
      cadence (including HVA playback), overlay depth adjustments and
      factory doors (#6)
- [x] Warhead target impacts from retained shot provenance (#102, #123), including
      instant shots, projectile arrival and in-flight save/load. Ordinary
      AnimList selection uses delivered damage; AP and SA source pixels and
      shared composition are checked (`docs/formats/effects.md`). Exact
      original cadence, depth, lighting and special overrides remain open.
- [x] Rock visible vehicle bodies on configured direct and nearby impacts
      (#1393). The body and attachments lean together and settle without
      moving the ground anchor. Check repeated hits, sight, pause and
      save continuation. Force and damping still need calibration.
- [x] Keep a direct impact and its last trail segment on the displayed
      vehicle during the hit tick (#1460). Check blast visibility across
      redraws, camera pans at six zoom levels, simultaneous arrivals,
      lost sight, a lethal hit, pause and reload.
- [x] Honour the configured response at the blast radius (#1434).
      Check halfway, at the edge and one lepton outside.
- [x] Rock nearby vehicles on a visible fatal hit when the destroyed
      object has an explicit explosive payload (#1435). Keep sale,
      removal and unverified aircraft crashes out of the response.
- [x] Use each arriving shot's own final approach for the vehicle response
      (#1415). Check simultaneous hits from the same launcher, removal of
      the launcher, visibility, impact order and reload.
- [x] Keep the current lean through repeated explosive hits (#1409).
      Sum simultaneous impulses before limiting the swing. Check opposite
      directions, save continuity and the final resting pose.
- [x] Account for the different diagonal angles on DRAGON and MEDUSA
      (#1395). Detect pre-projected missile frames at load time and keep
      the original source pixels. See `docs/formats/effects.md`.
- [x] Draw single-frame retail cannon bodies at authoritative flight positions
      (#102, #122), including exact source pixels, invisible-weapon exclusion,
      bounded optional decoding and immediate in-flight save/load reconstruction.
      Original arcs, trajectories, lighting and depth remain open.
- [x] Keep the driving heading when a tracked vehicle aims a separate
      turret (#1419). Use the weapon bearing for the barrel, flash and
      projectile. Check all 80 vehicle definitions with a control missile,
      plus moving targets, blast tilt, save continuation and the next move.
      Independent turn rates and off-centre pivots still need measurements.
- [x] Keep the last steering step when a separate turret fires straight
      ahead (#1569). Check both turn directions, crossing north, the
      clickable hull and the rocket through impact and reload.
- [x] Face a fixed gun along the outgoing round on the firing tick (#1563).
      Check the [release pose](formats/effects.md#display-frames-between-flight-steps),
      clickable body and trail against an already aimed vehicle.
- [x] Keep untrailed shells on the same visible path as a projectile with
      a line (#1417). Check firing points at eight headings for 11 vehicle
      weapons, turning targets, overlapping rounds, fog and reload.
      Absolute firing height and turret pivot calibration remain open.
- [x] Directional retail missile bodies (#206, #102): bounded 32-facing SHP
      sheets (including an empty trailing half) follow the current
      homing direction in world depth. All DRAGON/MEDUSA source frames, eight
      firing directions, moving targets, shooter loss and fresh-cache saved
      flights are checked without changing hashes or save bytes. Original
      orientation calibration, original trail behavior, height, offsets and lighting
      remain open.
- [x] Draw shots and trails between the launch and impact elevations
      without snapping to intermediate terrain (#1421). Check elevated
      launchers, a fading trail, visibility, reload and all four spawned
      missile launchers. Obstacle collisions and arc calibration remain open.
- [x] Share travel across the last two intervals of a long pursuit
      (#1474). Check repeated corrections, crossing targets, expiry
      of the firing cue and the damage step.
- [x] Keep a cruising rocket steady through a short step into a cell
      centre (#1473). Check a retreating target at two weapon speeds,
      the trail tip, repeated redraws and damage timing.
- [x] Keep rockets short of a retreating target until the final approach
      (#1468). Check grid waypoints, long flights, impact timing and
      the displayed hit when a unit stops.
- [x] Check the last rocket segment when a unit stops on the damage
      tick (#1471). The line covers the gap from the last body sample
      to the displayed hit, including across a pause.
- [x] Join consecutive rocket positions across turns and changes in
      flight time (#1467). Check closing, retreating and crossing targets,
      movement past the forecast window, trail tips and untrailed rounds.
      Bound the display age of a restored untrailed shell (#1470).
      Exact original trajectories and speed changes remain open.
- [x] Spread the firing step across short rocket flights (#1465).
      Check the trail join, moving targets, repeated launches and reload.
      All 20 loadouts keep their impact ticks in the stationary and
      crossing tests. Original launch timing remains open.
- [x] Keep the muzzle flash and first ordinary round with a vehicle
      driving into range (#1567). Check ramps, fog, trail endpoints,
      immediate hits, picks and reload through the target reaction.
- [x] Rotate the firing point with a vehicle rocking after a hit (#1579).
      Keep the release angle on ordinary rounds and trails through a
      reload or launcher loss. Check both turret modes and fog.
- [x] Draw ordinary rockets from the observed firing point on the first
      redraw (#1463). Check 16 travelling loadouts and four with separate
      lift, paired releases, raised ground, fog and save continuation.
- [x] Sample visible projectile bodies and line tips between live ticks
      (#1397). Check steady flight, homing after launcher loss, sight,
      pause, saved frames and the last step before damage. Original
      trajectories and flight height remain open.
- [x] Preserve the firing point and distance travelled when the oldest
      visible missile segment fades (#1411). Check the deployed infantry
      and occupied vehicle at full range, fog, a turn and a saved flight.
- [x] Keep shots from separate launchers connected to their own line as
      they cross (#1413). Compare with isolated flights and reload at the
      shared point after both firing units have been destroyed.
- [x] Project configured primary, secondary and numbered firing points
      for flashes and visible connected missile lines (#1399). Check
      reload, launcher loss, turns and arrival without moving the
      simulation. Turret pivots and absolute launch heights remain open.
- [x] Resolve spawned missile payloads separately from invisible launcher
      commands (#1400). Check impact timing, warhead selection, reload,
      target loss, launcher loss, fog and primary fire on water.
- [x] Apply configured acceleration after lift and carry fractional travel
      through display sampling and reload (#1403). Check the four launchers
      against a stationary target and keep old saves at constant speed.
- [x] Handle paired missile releases and separate slot replenishment
      (#1404). Recheck the target before the second shot and preserve the
      firing point, pending order and timers across reload.
- [x] Prevent a repeated attack from reviving the second missile after
      an occupied building returns to neutral control (#1597).
- [x] Show the empty vehicle model while every missile slot is recharging
      (#1458). Check the first replenished slot, cancelled pairs, saved
      volleys and optional art across all four missile launchers.
- [x] Fire configured bursts of travelling rounds from ordinary weapon
      slots (#1437). Check passenger changes, cancellation, impacts,
      alternating muzzles and mid-burst saves. Spacing is provisional.
- [x] Cancel unfired rounds when a hit empties an occupied neutral
      building (#1596). Preserve the reload timer and rounds already
      in flight across a save on the impact tick.
- [x] Resolve elite numbered and occupied weapon references without
      changing the active slot on ordinary units (#1438).
- [x] Pitch spawned voxel missiles through lift and descent (#1423).
      Bring the model nose to the visible endpoint (#1424). Check the
      four launcher profiles, simultaneous shots, sight and reload.
- [x] Keep the last observed destination while a projectile remains
      in view (#1426). Check loss of the spotter, unseen turns, volleys,
      elevated targets and reload for missiles, shells and line trails.
- [x] Include the elevation change between endpoints in missile pitch
      (#1428). Compare the angle with the projected path for level,
      uphill and downhill flights and check all four launcher profiles.
- [x] Stop a visible missile, trailed rocket or shell turning back after
      passing a lost target position (#1430). Check pursuit through fog,
      acceleration, volleys, save continuation and return to sight.
- [x] Smooth the change in missile height when a moving target returns
      to view (#1431). Check lateral turns, different retreat distances,
      an uphill target, reload and sight restored just before impact.
- [ ] Calibrate launch spacing, regeneration, interception, acceleration
      units, pitch and elite damage against runtime observations.
- [x] Enforce minimum launch distance on acquisition, approach and each
      release, including targets that move too close (#1406).
- [x] Initial configured missile line trails (#208, #102): actual movement
      segments, including arrival, use DRAGON/MEDUSA color and decrement
      settings in bounded transient world-depth history. Turning, shooter
      loss, source settings, expiry, save continuation and unchanged sim/save
      bytes are checked. Original fade cadence, raster/blend policy, height,
      offsets and precise layer behavior remain uncalibrated.
- [x] Keep an optional line attached to a rising missile (#1455). Check
      the live tip and the fading path through turns, terrain changes,
      paired launches, lost sight, launcher removal and reload.
- [x] Initial explicit projectile trailer animations (#210, #102): actual
      flight movement resolves smoke/bubble clips through retained weapon
      identity, with bounded history and source alpha. Retail canvases,
      turns, shooter loss, arrival, expiry and two fresh-cache save
      continuations are checked. Original emission timing, motion, height
      and surface-layer behavior remain uncalibrated; legacy smoke weapons
      use temporary map references in the proof (`docs/formats/effects.md`).
- [x] Give the controlled cannon proof shooter player ownership (#131), so its
      real tank body is drawn alongside the muzzle, projectile and enemy target.
- [x] Sidebar labels from `ra2md.csf` (#47): all 22 Allied entries show
      CSF names, retail costs and full-power build times. Missing/invalid
      strings warn and fall back to rules names or type ids. Cards dim
      for missing prerequisites/factories or insufficient credits; paid
      structures stay bright until placed. Names and hit boxes share the
      window/headless panel (`docs/formats/csf.md`).
- [x] Sidebar category tabs (#65): structures, defences, infantry and vehicles
      filter all 22 entries without changing production ids. A ready order
      cycles its own tab even on a different page (#1012).
      Window and headless frames share card/tab hit boxes and drawing;
      switching tabs backs out of the ghost while keeping the paid structure.

- [x] Retail Allied sidebar chrome and production clock (#84): native
      168-pixel panel, authored category button states and 60x48 cameos at
      the observed screen coordinates. Names, costs and full-power build
      times move into hover tooltips. Clock coverage follows actual queue
      progress and freezes with credit stalls. Active paid work keeps its
      brightness when credits fall below full price (#85). All 54 unfinished masks
      and source panel/button pixels are checked against retail canvases
      (`docs/formats/sidebar.md`). Original repair/sell animation,
      bottom command bar and clock timing remain open.
- [x] Restore the production controls around the Yuri radar with per-file
      lookup in the expansion and base panels (#1007). Align tab, service
      and cameo hit targets with all three panel layouts (#1009).
- [x] Use the disabled tab frame before deployment and ignore unavailable
      categories on click and shortcut (#1010). Keep queued orders accessible.
- [x] Tint production progress with the panel palette, dim competing building
      slots and show On Hold and Ready over the first row of the icon (#1011).
      See [sidebar measurements](formats/sidebar.md#retail-observations).
      Remaining timing and control work stays in #86.
- [x] Animate the ready tab on visible and hidden pages (#1012). Count
      opening credits, spending and refunds separately from the spendable
      balance and resume a partial count on load (#1013).
      See [the measured sequences](formats/sidebar.md#ready-tab-and-credit-counter-1012-1013).
- [x] Keep [Structures and Defences](formats/sidebar.md#independent-yard-queues-1016)
      independent at one yard (#1016). Each page supports progress, hold,
      resume, cancel, placement and restore. Both draw on the same balance.
- [x] Keep paid orders refundable when the last usable yard goes away.
      Clear the placement preview and resume Ready when an owned yard
      returns (#1559). See [the placement check](formats/sidebar.md#placement-after-yard-loss-1559).
- [x] Retail Unicode text (#88): validated `GAME.FNT` parser and native
      sidebar glyphs for credits, queue counts, READY and hover tooltips.
      Text measures variable widths and wraps wide characters; all 29,655
      glyphs match raw retail records. Exact original spacing and colors
      remain in #86 (`docs/formats/font.md`).
- [x] Powered radar and live minimap (#90): actual owned `Radar=yes`
      providers and player power control the 33-frame Allied transition.
      TMP radar colors, live footprints/units/resources, a viewport outline
      and radar navigation/orders share the window/headless panel. Retail
      frame pixels, power loss/recovery, source-cell clicks and save/load
      reconstruction are checked (`docs/formats/radar.md`). Exact cadence,
      color/scale calibration and shroud remain in #86.
- [x] Native repair/sell controls (#94): authored Allied button states,
      K/L input modes, rules-gated owned structure actions, deterministic
      credit-funded repair jobs and sale refunds. Jobs survive save/load;
      sale frees footprints and uses its retail EVA cue. Source pixels and
      controlled retail damage/stall/repair/sale are checked
      (`docs/formats/structure-services.md`). Original rounding/timing,
      cursor/wrench art, deconstruction and survivors remain unverified.
- [x] Use configured retail data for app terrain and structure-service
      integration tests (#594, #86, #97). The three checks share the EB1
      integration lookup, reject missing and incomplete overrides and keep
      the optional home fallback (`docs/formats/map.md`,
      `docs/formats/structure-services.md`).
- [x] Allied power meter (#92): retail red/yellow/green pips show current
      player output, consumption and spare power. A demand tick shows
      shortages even at zero output; hover gives exact totals. Placement,
      destruction, enemy isolation, compact windows and save/load are checked
      in the shared window/headless panel (`docs/formats/sidebar.md`).
      Display scale and surplus thresholds still need original-game calibration.
- [x] Scale generator output with health fractions (#93): produced power
      uses `power * hp / max_hp` with truncating integer division in the
      shared owner totals, so radar, production and the meter all see the
      reduced output. Drain stays unscaled. Damage, destruction, ownership
      isolation and save/load are checked in `yr-sim`. The manual confirms
      health-dependent output; the exact original rounding still needs
      Wine observation.
- [x] Hold/resume sidebar production (#86, #197): right-click suspends the
      unfinished factory head, left-click resumes without queuing a copy,
      and another right-click cancels with an exact refund. Progress/payment
      freeze while held, other queues continue, and held state survives saves.
      Native hold text and original multi-copy input details still need
      calibration (`docs/formats/sidebar.md`).
- [x] Honour `BuildLimit=` on structures and units in new skirmish matches
      (#1815): `yr-rules` reads `BuildLimit=` (12 `BuildLimit=1` entries in
      installed rules), `yr-sim` enforces positive, negative and zero limits
      for human `Command::Produce` while leaving computer players unchanged,
      allows captures past the limit (keeping already-queued orders), and
      caches per-tick owned counts across field units, factory exits,
      transports, garrisons, packing yards and standing sites. The sidebar
      dims icons at positive limits, suppresses accepted-order EVA cues on
      refusal, and hides zero and exhausted negative limits. Older saves keep
      their bytes, hash, setup key and unlimited restart behaviour. Original
      game comparison remains unverified (`docs/formats/rules.md`,
      `docs/formats/save.md`).
- [x] Scroll overflowing sidebar categories (#201, #86): per-category row
      positions, wheel/trackpad accumulation and bounded bottom controls share
      cameo geometry with drawing, hover and production clicks. Compact retail
      compositions reach every original slot and preserve saved match bytes;
      held and READY queues retain their actions. Wheel input over the panel
      leaves map zoom unchanged. Original arrow styling and timing remain open
      (`docs/formats/sidebar.md`).
- [x] Preserve sidebar scroll position when wheel input cannot scroll (#1360, #86, #97).
      Native resize and wheel checks cover fully visible and hidden lists,
      clamped bounds and fractional motion. Cameo hits follow the restored row,
      and actual scrolling updates that row. Match bytes and queued orders
      remain intact (`docs/formats/sidebar.md`).
- [x] Add classic Q/W/E/R sidebar category shortcuts (#323, #86, #97):
      deliberate match input shares mouse-tab category/row state, preserves
      selection, READY work, pending orders, camera and Session bytes, and
      cancels stale gestures and placement/service modes. Authored full-frame
      mouse/key comparisons, guard cases and compact scroll restoration pass.
      The manual establishes the mappings; original transitions and physical
      Mac/Retina checks remain open (`docs/formats/sidebar.md`).
- [x] Draw authored sidebar category press states (#86): held mouse input
      selects the pre-press inactive/selected sheet variant, tracks origin-tab
      hover and clears on release or pointer/focus/modal cancellation. Native
      Allied/Soviet fixture crops and fallback recovery preserve encoded
      Sessions, selection, camera and queued orders. Original transition
      calibration and physical/retail checks remain open
      (`docs/formats/sidebar.md`).
- [x] Keep held sidebar tabs outside world pointer actions (#356, #86,
      #97, #98): origin-tab ownership suppresses world action/hover previews,
      edge scrolling and wheel actions until release or cancellation. Native
      authored regression checks reproduce the old feedback/edge leakage,
      preserve Session bytes and queued intents, and verify fresh click/pan/
      zoom recovery (`docs/window-input.md`). Original and physical calibration
      remain open.
- [x] Retain held sidebar scroll gesture ownership (#422, #86). Native
      arrows move immediately, repeat with bounded presentation clocks and
      show a held inset. Origin-only leave/reentry, both endpoints and eight
      cancellation routes preserve complete Session bytes; held gestures
      suppress world hover, edge and wheel actions. Compact retail compositor
      proof covers rows 1/2/3. Original art/timing and physical input calibration
      remain open (`docs/formats/sidebar.md`).
- [x] Keep sidebar presses and fractional wheel input during an active
      keyboard pan (#514, #86, #97). Scroll holds repeat across camera
      redraws and OS key repeats. Release and a fresh camera-arrow press
      still cancel the hold (`docs/camera-input.md`, `docs/formats/sidebar.md`).
- [x] Run native sidebar retail checks against `OPENYR_GAMEDIR` (#462).
      Allied/Soviet controls, production clocks, radar, power and font pixels
      use the configured data and reject invalid explicit directories or
      missing required assets. The standard home install remains optional;
      original sidebar calibration stays in #86.
- [x] Run the app sidebar interaction checks against `OPENYR_GAMEDIR`
      (#510, #86, #97). Scroll, held arrows, queue restore and feedback
      checks use the configured retail data. Invalid explicit data fails
      while the optional home fallback remains (`docs/formats/sidebar.md`).
- [x] Keep sidebar tooltips inside compact windows (#835, #86, #97).
      Measured text wraps to the logical frame. Authored compositor checks
      verify the tooltip border and exact save bytes
      (`docs/formats/sidebar.md`).
- [x] Keep fallback glyph rows separate in sidebar tooltips (#838, #97).
      A short bitmap font leaves room for eight-pixel fallback glyphs. An
      authored compact frame checks the two text rows and unchanged save bytes.
- [ ] Complete original sidebar behavior and command bar (#86), including
      radar calibration/shroud, power-meter calibration, repair/sell fidelity, text calibration,
      button transitions,
      scrolling calibration and original-game compositing comparisons.
- [x] Native contextual cursor rendering: YR's 517-frame sheet and its
      palette, shared select/move/attack/service resolution, authored blocked
      states and fixed-size UI composition. Left clicks select/order and
      right clicks cancel (#100); Ctrl+Shift attack-move and Shift toggling
      share input validation. Focus/leave restore the system pointer and clear
      stale gestures. Elevated ground picking and box anchors match drawing
      (#104). Source canvases, route eligibility and native composition are
      checked (`docs/formats/cursors.md`). Hotspots and cadence are provisional.
- [x] Keep the system pointer visible for transparent cursor frames (#1291, #96, #97, #98).
      Authored sheets verify loading and match handoff through the shared
      frame selection (`docs/formats/cursors.md`).
- [x] Keep the system pointer visible when cursor pixels are clipped (#1293, #96, #97, #98).
      The visibility check and compositor clip the same pixels at the window
      edge (`docs/formats/cursors.md`).
- [x] Bounds-aware edge-scroll cursors (#98): retail green/slashed arrows
      use the same guarded direction as camera motion. Partially blocked
      corners show the remaining axis; fully blocked edges show a slash.
      Edge clicks cannot issue world/placement/service commands. Source
      pixels, inward native hotspots, all directions, zoom/bounds and complete
      match save invariance are checked. Original hotspots/behavior remain
      unverified (`docs/formats/cursors.md`).
- [x] Harvest cursor feedback (#98): retail gold chevron frames 90 to 98
      map resource cells under selected harvesters to a harvest state, and
      the shared resolver issues the harvest order on click while other
      selected units keep their move order. Source pixels, resolver
      filtering and the named click acknowledgement are checked
      (`docs/formats/cursors.md`). The frame assignment is provisional
      pending a controlled original-game capture.
- [x] Keep the clicked deposit through the cursor, order marker, voice
      response and gathering trip (#1584). Ctrl+H starts automatic gathering.
- [x] Align Shift-only cursor feedback with additive selection (#290, #98,
      #97). Shared resolution retains Select/Pointer without tactical orders,
      including when A is armed; normal and Ctrl+Shift orders remain intact.
      Synthetic Sim checks cover 70 target/selection/mode cases and unchanged
      save bytes/hash (`docs/formats/cursors.md`). Retail/physical Mac checks
      and original modifier calibration remain open.
- [x] Run cursor source-pixel and hotspot-relative drawing checks against
      `OPENYR_GAMEDIR` (#452, #98). All 517 cached frames, the 450-frame RA2
      prefix and every supported cursor phase are checked
      (`docs/formats/cursors.md`).
- [x] Match building selection, entry and evacuation to observed skirmish
      cursors (#957). Show sloping health bars, selection corners, localised
      names and occupant icons. Selecting an occupied site preserves its
      occupants until a second click or D. See [building actions](formats/cursors.md#observed-building-actions-957).
- [x] Place the [occupant row](formats/shp.md#occupant-row-1139-1140)
      on the lower left edge during hover and selection (#1139). Show
      the short green mark when a map's infantry section omits the
      occupant icon (#1140).
- [x] Draw [building health strips](formats/shp.md#building-health-strips-1028)
      with the installed icons and each building's roof height (#1028).
      Hide them when the pointer leaves an unselected damaged building
      (#1029). See [health visibility](order-feedback.md#unit-selection-and-health).
- [x] Match movement and building [cursor timing](formats/cursors.md#cursor-timing)
      to the skirmish speed (#1110). Keep both resting positions when
      the building entry chevrons loop (#1111).
- [ ] Contextual animated game cursor parity (#98): observed retail frames,
      palettes and hotspots for selection, movement, attack, harvesting,
      placement and other supported commands. Match actual command validation,
      keep size independent of map zoom, handle Retina coordinates and restore
      the system pointer on leave/focus loss/native dialogs. Include cursor
      states in shared headless proof and compare original-game behavior.

- [x] Pin infantry sequence delays and the particle smoke step (#839).
      Walk holds a frame for 6 logic ticks, FireUp for 3, Idle1 for 1,
      Idle2 and Die1 for 3, Die2 for 1. Even-stamp smoke advances on
      `StateAIAdvance`, with age 0 still the emission frame. The 90-tick
      stand before an idle gesture is unchanged (`docs/formats/shp.md`,
      `docs/formats/effects.md`).

- [x] Apply the ARTMD frame delay to building overlays, combat clips and
      projectile trailers (#846). Authored tests cover held frames, the
      first transition and one-shot expiry, including missing `Rate`
      (`docs/formats/shp.md`, `docs/formats/effects.md`).
- [x] Verify the retail animation frame delays in the app and renderer (#851).
      Compare every held GI death frame and check that each death actor leaves
      the scene at its expected age. Restore three saved flights through trailer
      expiry and verify the refinery overlay during ore delivery
      (`docs/formats/shp.md`, `docs/formats/effects.md`).
- [x] Draw laser beams, woven Tesla electric bolts and radiation or temporal
      sine waves from muzzle to impact point with sight clipping, painter
      depth, deterministic per-tick variation and zero simulation or save
      impact (#1805). Magnetron beams, Dolphin waves and
      original-game visual calibration remain open. Split beams land with
      the split shots (#1804)
      (`docs/formats/rules.md`, `docs/formats/effects.md`).

## M4: Simulation v1

- [x] Aim fixed weapons from the firing position to the target after
      movement (#1565). Check idle defence, attack-move, direct fire,
      pursuit, saves and [a target crossing the line of fire](formats/effects.md#aim-after-movement).
      Original tracking rates still need measurement.

- [x] Preserve native scaled projectile damage in saves (#424). Derive the
      applied-damage bound from supported raw damage and verse limits while
      retaining raw-field bounds, wire encoding and damage/timing behavior.
      Authored signed-extreme restores, hostile boundaries and ordinary
      baseline/final saves verify the compatibility policy
      (`docs/formats/save.md`).

- [x] Reject overflowing reloads and unsupported rules weapon fields (#419,
      #420). Checked u32 conversion retains existing reload defaults, and
      resolution reuses the unchanged snapshot damage/range/speed/verse
      validator. Authored signed/boundary/all-armor tests and baseline/final
      combat saves verify ordinary behavior (`docs/formats/rules.md`).

- [x] Reject wrapped and unsupported rules weapon ranges (#417). Validate
      signed i64 lepton values before narrowing, share the unchanged snapshot
      range domain, and saturate the public signed conversion at i32 limits.
      Authored boundary/save checks and baseline/final combat comparisons keep
      ordinary ranges and saved bytes intact (`docs/formats/rules.md`).

- [x] Preserve authored initial map-unit facing (#350): shared bounded byte
      normalization and a scenario heading command cover vehicle, infantry and
      aircraft setup without changing ordinary spawns/production. Static/live
      SHP Ready/shadow and VXL direction/anchor checks use authored art. Old
      unaffected keys survive; affected old matches reject without rewriting
      snapshots (`docs/formats/map.md`, `docs/formats/save.md`). Native direction
      consistency is verified; original/retail compass calibration remains open.

- [x] Apply initial map-unit health fractions (#349) to vehicles, infantry
      and aircraft without reducing their type maximum. Shared bounded integer
      initialization, all three parsed sections, native pip/Attack feedback,
      damage lethality and exact save/load are checked with authored fixtures.
      Normal starting forces/production keep their path; unaffected setup keys
      remain compatible while affected old matches reject without rewriting
      (`docs/formats/map.md`, `docs/formats/save.md`). Retail/original and
      physical calibration remain open.

- [x] Preserve full maximum health for pre-placed damaged map structures
      (#346): bounded map fractions affect current HP only. Authored setup,
      damaged-art predicate, native health pips, generator/repair and save/load
      checks cover full/half/low/zero/overfull health. Unaffected old matches
      retain their setup key; affected old matches reject without rewriting
      saved HP (`docs/formats/map.md`, `docs/formats/save.md`). Retail and
      original malformed-input calibration remain unverified.

- [x] Use raw leptons for physical projectile velocities and preserve
      explicit invisible instant hits (#122). Bound unsafe rules speeds and
      verify launch versus arrival, shooter death and in-flight save/load.
      Correct the retail Rhino duel to use its actual 120mm primary (#128).
      The factor of four and original trajectories still need #19 observation.
- [x] Deterministic core: yr-sim skeleton (fixed-point, RNG, hash);
      terrain grid with passability/speed per locomotor (retail-verified)
- [x] Use the two retail Random2 streams and spend movement and projectile
      speed along the straight line (`docs/formats/native-kernels.md`).
      A diagonal step no longer advances a full step on both axes. Old
      snapshots that stored one integer still load. Weapon range on a new
      match uses the retail lepton distance, and scatter headings match
      the retail sine and cosine (`docs/formats/native-kernels.md`, #834).
- [x] Restore matches saved before the Random2 change (#842).
      Match loading checks the previous setup and state hashes and keeps
      the old RNG and movement for those saves. New matches retain Random2
      and straight-line steps (`docs/formats/save.md`).
- [x] Keep legacy simulation rules on match restart (#844, #96).
      The restart worker retains SplitMix and earlier movement for a resumed
      pre-Random2 match. Authored checks compare the complete starting save,
      cancelled restart and fresh Random2 setup (`docs/formats/save.md`).
- [x] Unit movement on the grid (A*, occupancy)
- [x] Allocate A* search records in 16 x 16 blocks as each preview or
      order needs them. Keep the same route through partial blocks and
      allow a short move to detour to the far edge of the map (#1616).
- [x] Reuse the first exhausted search within a group move preview (#1617).
      Check the starting cell, destination, movement type and building rules
      before rejecting another unit. Field and radar orders still include
      units that can reach the other side of a cliff.
- [x] Check whether a move is possible without calculating the cheapest
      route for the cursor (#1619). Keep weighted routes for issued orders.
- [x] Share a successful detour with other selected units on visited cells
      when they can retrace the steps to a passable start (#1620).
- [x] Stop searching the outside of an enclosure once every possible
      approach to an exact destination has been ruled out (#1622). Keep
      the weighted route through any open gate and allow a unit to stop
      beside a building even when its centre is inaccessible.
- [x] Share costs for long group detours to the same destination in one
      movement phase. Keep each weighted route and tie break (#1623).
- [x] Reuse failures on disconnected ground during that phase. Keep the
      approach when only buildings block the destination (#1625).
- [x] Finish ordinary vehicle moves around a parked three by three group
      without stopping a queue that can still advance (#1628). The choice
      of nearby stops still needs independent measurement.
- [x] Let a walker finish near a surrounded formation stop without
      displacing another walker or taking a reserved place (#1631).
      Keep waiting for a moving queue. The choice of nearby place
      still needs independent measurement.
- [x] Share terrain costs across nearby formation stops without changing
      the assigned places or the routes. Mixed groups keep separate costs
      for walkers and vehicles (#1626).
- [x] Share detours across fast roads without changing the route chosen
      by each vehicle. Retry with the full search when skipping a step
      could change the queue order (#1627).
- [x] Keep sharing a detour when a fast road ends at a cliff. Check
      whether the first skipped step could have reached the front of
      the queue before retrying the search. Count ties (#1638).
- [x] Cache derived connected-component labels on `TerrainGrid` so
      unreachable orders stop searching the whole map on every tick
      (#1828). Keep every match hash, event and save byte unchanged,
      relabel lazily when passability or buildings change and skip
      relabeling on resource bails (`docs/formats/rules.md`).
- [x] Turn moving vehicles using each type's configured rate (#885).
- [x] Keep equal displacements on both axes when a straight diagonal
      crosses a cell centre with one lepton left (#1573). Compare movement
      on the grid with a direct route and check the hull and click map.
- [x] Keep diagonal steps out of occupied side cells after a turn or on
      an exact boundary (#1592). Check both click targets and reloads.
- [x] Calibrate vehicle reversal and travel on a measured flat route
      (#933). Resume and restart preserve the timing of older matches.
      Other vehicle speeds still need independent comparisons.
- [x] Shorten the measured ROT 5 reversal by six ticks in new matches
      without changing the straight stride or older saves (#1761).
      Other turn rates and angles need independent measurements.
- [x] Let vehicles with `Crusher=yes` drive over crushable enemy infantry
      in new matches (#1783). Older saves keep waiting. The contact
      distance is unmeasured.
- [x] Let the Battle Fortress cross and crush non-resistant enemy ground
      units and play its `CrushSound` for vehicles (#1792). Compare the exact
      contact distance, passenger escape and sound with the original.
- [x] Flatten fences and sandbags under any crusher and every wall under a
      Battle Fortress, with the wall's own `CrushSound` (#1792). Infantry
      and the IFV go around.
- [ ] Let the computer choose to crush and check infantry scattering
      (#1792).
- [x] Count kills and promote units to veteran and elite in new matches,
      with a marker on the unit (#1785). Older saves never promote. The
      thresholds come from the installed rules and have not been compared
      with the original.
- [x] Give veteran and elite units the damage, armour, speed, firing and
      healing bonuses their types list in new matches (#1785). Saves from
      before this keep the marker only. Rounding and the healing rate have
      not been compared with the original.
- [x] Fire the elite weapon a type names once a unit is elite, in new
      matches (#1785). Saves from before this keep the ordinary weapons.
      Bouncing electricity is a plain hit. What a promotion does to a burst
      has not been compared with the original.
- [x] Step the Gattling Tank through its three stages while it fires and back
      when it stops, in new matches (#1808). Older saves keep the first
      weapon. Reloading counts as firing. That choice and the falling back
      have not been compared with the original.
- [x] Let the Gattling Cannon `YAGGUN` fire, with the same stages (#1808).
      It fires at ground and air targets in new matches, loses its timer
      when it is sold, captured or destroyed, and falls back while its
      grid is down. Matches saved before this keep the cannon silent.
      None of the cannon timing has been compared with the original.
- [x] Offer the Gattling Tank to Yuri, the Tank Destroyer to Germany, the
      Tesla Tank to Russia, the Mirage Tank to the Allied countries and each
      side's construction vehicle in new matches (#1814, part 1). The rules
      supply the countries, prerequisites and cost. A match keeps the list
      it started with, through saves and restarts. See
      [the vehicle list](formats/skirmish-setup.md#the-vehicle-list-1814).
- [x] Keep the Mirage Tank in place while guarding in new matches (#1814).
      It can fire in range and keeps the normal pursuit of an explicit
      attack. See [guard pursuit](formats/rules.md#guard-pursuit).
- [ ] Disguise a Mirage Tank as a tree while it stands still. OpenYR also
      draws its turret model, although the rules say `Turret=no` (#1814).
      Original guard and attack-move behavior still need comparison.
- [x] Split the bolts of an elite Tesla Tank (#1804). The Tank Destroyer,
      the Gattling Tank and the construction vehicles have no known gap of
      their own.
- [ ] Let the computer build the added vehicles (#1814). It queues its
      side's main tank and the members of its attack team.
- [ ] Sort the sidebar as the original does (#1814). ModEnc gives the order.
- [x] Offer Tanya and the SEAL to the Allied countries, Boris to the Soviet
      countries and Virus to Yuri in new matches (#1814, part 2). The rules
      supply countries, prerequisites (including `PrerequisiteOverride`),
      cost and `BuildLimit`. Older saves with rosters 0 and 1 keep their
      lists, keys and bytes. See
      [the infantry list](formats/skirmish-setup.md#the-infantry-list-1814).
- [ ] Add C4 charges for Tanya and the SEAL, swimming for amphibious
      infantry, Boris's airstrike flare and Virus victim gas clouds (#1814).
- [x] Offer the V3 Launcher to Soviet countries, the Terrorist to Cuba and
      the Demolition Truck to Libya in new matches (#1814, part 3, roster 3).
      Adds `Suicide=yes` single-detonation attacks on units, multi-cell
      building edges and ground (`Ctrl` plus click), `CanPassiveAquire=no`,
      death-weapon explosion art and audio (`MININUKE`,
      `DEMTEXP`, `ExplosionBarrel`), and Terrorist IFV boarding (`IFVMode=11`,
      `CRTerrorBomb`). Older saves with rosters 0, 1 and 2 keep their lists,
      keys, bytes and behaviour. See
      [the rockets and bombers](formats/skirmish-setup.md#the-rockets-and-bombers-1814).
- [x] Send the rocket of a V3 and the cruise missiles of a Boomer to where
      their target stood, so that what drives off gets away (#1900).
- [ ] Let anti-air weapons shoot down V3 rockets and ship missiles (#1868).
- [ ] Turn a unit that is hit on its attacker, unless its type sets
      `CanRetaliate=no` (#1866).
- [x] Let tanks with a turret fire at what they drive past, as
      `OpportunityFire=yes` says (#1897). War Miners defend themselves at work.
      When the original picks another target has not been compared.
- [x] Guard with `G` or Ctrl+Alt, scatter with `X`, cheer with `C`, keep
      camera places on `F1` to `F4` and a tenth team on `0` (#1921). See
      [the orders](formats/rules.md#guard-scatter-and-cheer-1921). The
      original game has not been compared.
- [x] Mark attacks and news on the radar and go through them with Space
      (#1922). See [the marks](formats/radar.md#attack-and-news-marks-1922).
      Drop zones and sensed units have no mark yet.
- [x] Fire ordinary weapons at bare ground with `Ctrl` (#1867).
      Keep the fixed point through approach, flight and reload. The same
      range limits and area hits apply. The original game's order duration
      still needs measurement.
- [ ] Offer the remaining infantry and vehicles that need a new system
      (#1814). Each system has its own issue.
  - [ ] Mind control for Yuri, Yuri Prime, the Mastermind and the Psychic
        Tower (#964).
  - [x] C4 and Crazy Ivan bombs (#1849).
  - [ ] Attack dogs, Terror Drones and the Giant Squid (#1852). Roster 7 adds
        the dogs of all three sides and the Soviet drone, which leap off the
        map into their prey, with depot, repair vehicle and Iron Curtain
        counters. The Giant Squid and the computer's use of either remain
        open. See
        [attack dogs and Terror Drones](formats/rules.md#attack-dogs-and-terror-drones-1852).
  - [x] Radiation from the Desolator and the Demolition Truck (#1853). Roster
        10 offers Iraq's Desolator (`DESO`) with `RadBeamWeapon` /
        `RadBeamWeaponE`, repeating deployed `RadEruptionWeapon` pulses,
        `DesoSequence` art, `IFVMode=9`, `ImmuneToRadiation`, and glowing,
        decaying ground radiation fields shared with `Demobomb` in new
        matches while leaving older saves unchanged. Nuclear missile launch,
        computer Desolator use (#1889) and original-game comparisons remain
        open. See
        [radiation and the Desolator](formats/rules.md#radiation-and-the-desolator-1853).
  - [ ] The Chrono Legionnaire (#1854) and spies (#1855).
  - [x] Hovering and the Robot Tank (#1857). Roster 13 adds `ROBO` for Allied
        countries. Hovercraft cross land and water at the `Hover=` rates, speed
        up to `HoverBoost` on a straight line, bob above the ground and leave
        wakes. A Robot Tank stops on land and sinks over water while its side
        has no working Robot Control Center. The space under bridges, computer
        use (#1889) and original-game comparisons remain open. See
        [hover movement and the Robot Tank](formats/rules.md#hover-movement-and-the-robot-tank-1857).
  - [x] Passengers that fire from the Battle Fortress (#1856) and vehicles
        parked in the Tank Bunker (#1859). Roster 11 adds `BFRT` for Allied
        countries with `OpenTopped=yes`, independent passenger reloads,
        `OpenToppedRangeBonus=2`, `OpenToppedDamageMultiplier=1.2`,
        `OpenTransportWeapon`, `FireInTransport=no`, `OpenToppedAnim`,
        `AlternateFLH0..4` and passenger veterancy/mind control. `NATBNK`
        accepts eligible turreted ground vehicles with `BunkerWallsUpSound`/
        `BunkerWallsDownSound`, front/back wall layering (`NATBNK_A`/`NATBNK_B`),
        `BunkerDamageMultiplier=1.3`, `BunkerROFMultiplier=1.3`,
        `BunkerWeaponRangeBonus=2` and `PenetratesBunker=yes` routing.
        Original-game timing for `BunkerROFMultiplier`, Battle Fortress death
        passenger survival and Chrono Legionnaire `OpenToppedWarpDistance`
        remain open. See [open-topped transports](formats/rules.md#open-topped-transports-and-the-battle-fortress-1856)
        and [Tank Bunkers](formats/rules.md#tank-bunkers-1859).
  - [ ] Shipyards and ships (#1850), aircraft and jumpjets (#1851). Roster 5
        adds water shipyards (`GAYARD`, `NAYARD`, `YAYARD`), the first ship
        per side (`DEST`, `SUB`, `BSUB`) with water placement, naval factory
        queues and water rally points, plus `NavalTargeting` and
        `LandTargeting` rules. Roster 8 adds Allied airfields (`GAAIRC`,
        `AMRADR`) and fixed-wing pad aircraft (`ORCA`, `BEAG`) with four
        docking offsets, takeoff, flight, attack, return, landing, 270-tick
        reload, AA-only targeting, pad-loss and combat crashes, sight-gated
        audio and lifted airborne rendering with separate ground shadows.
        Roster 9 adds the Aegis Cruiser, Sea Scorpion and Dreadnought. The
        Aegis fires while it sails, Dreadnought missiles go to the cell of
        their target and heavy ships go down slowly to `SinkingSound` (#1899).
        `DistributedFire` (#1907) and shooting down missiles (#1868) remain.
        Yards repair ships in new matches. Submarines and Roster 12's Dolphin
        dive out of sight in new matches, sensors find them and the Dolphin's
        wave hurts what it passes. Roster 14 adds the three amphibious hover
        transports (`LCRF`, `SAPC`, `YHVR`) with mixed soldier and vehicle
        boarding by `Size` and `SizeLimit` (capacity 12), beach and land
        unloading, coming ashore from the water for whoever boards, no
        unloading on water, the loss of everybody inside over water,
        stateful passenger rules (harvesters, Battle Fortresses, mind control,
        deactivated Robot Tanks, Ivan bombs, Terror Drones and pending dock
        or bunker orders), 12 pips, wakes, voxel shadows, sounds and icons.
        Remaining ships, spawners, bridges, naval AI (#1873), Rocketeers
        (`JUMPJET`) and other jumpjets remain open.
- [x] Let the Spy Satellite, Gap Generator and Psychic Sensor change what
      each side sees (#1848). SpySat reveals present map cells (unaffected
      by power loss, resetting explored memory when the last uplink is lost,
      with `[AudioVisual]` activation and deactivation cues, including
      garrisoned `CACHIG05`/`CANEWY05`), powered Gap Generators re-shroud
      rivals on battlefield and radar while allowing local sight inside the
      circle, and powered Psychic Sensors draw enemy-house dashed lines to
      targets inside their radius. `DetectDisguise`, `[PSIWARN]` nuclear
      warnings and original-game comparisons remain open.
- [x] Draw the range of a selected Gap Generator or Psychic Sensor (#1875).
      Show the gap's sweep and the sensor's concentric rings. Authored
      frames verify the projected radii and click targets. Comparison with
      the original remains open.
- [x] Build walls (#1858). Offer and place `GAWALL`, `NAWALL` and `GAFWLL`
      as wall overlays with `WallBuildSpeedCoefficient`, cardinal neighbour
      joins, free straight-line auto-fill up to `GuardRange=`, live
      `UNIT*.PAL` and `NewTheater=yes` (`GGFWLL.SHP`) art, `Wall=` /
      `Wood=` / `WallAbsoluteDestroyer=` damage stages, 200 damage to the
      walls beside one that loses a stage, damaged walls that can be built
      over, passable breaches and mid-drive rerouting, while leaving older
      saves unchanged. Gates, computer wall building (#1889) and original-game
      comparisons remain open.
- [x] Let walls stop shots with `SubjectToWalls=yes` (#1888). Read the flag for
      ordinary, elite, IFV, gattling, garrison and defence weapons; block shots
      that cannot hurt the wall with a symmetric fixed-point cell traversal and
      cached reachable firing stands; let `Wall=yes` moving shells hit the
      first wall on their way and instant invisible shots pass it; handle
      dynamic walls mid-flight, dog and Terror Drone leaps, force-fire and air
      units while leaving older saves unchanged. `SubjectToCliffs`,
      `SubjectToElevation`, `Level` and original-game comparisons remain open.
- [x] Drop crates in new skirmish matches (#1860). Place them on free land and
      water, and give money, healing, the map, armour, firepower, speed, a rank
      or a vehicle as `[CrateRules]` and `[Powerups]` say. Crates Appear in the
      setup screen turns them off. Computers do not look for crates, and
      comparisons with the original game remain open.
- [ ] Offer Easy, Medium and Brutal computer opponents (#1861).
- [ ] Plan several orders and start them together (#1862).
- [x] Play the configured veteran and elite cues on local promotions,
      including a jump straight to elite. Loading a save stays silent
      for ranks the player already has (#1785).
- [ ] Flash a newly elite unit and let units that list `SCATTER` move
      out of danger (#1785).
- [x] Give the missiles of an elite `V3`, `DRED` (also `VLAD`) and `BSUB` the
      elite damage and warhead that `[General]` and `[CombatDamage]` give
      them (#1803). Older saves keep ordinary missiles. The rank is taken
      when the shot leaves, and the original game has not been compared.
- [x] Heal the 19 installed types that set `SelfHealing=yes` whatever their
      rank (#1799). New matches heal field units with `SelfHealing=yes` by
      1 HP every `RepairRate` minutes (15 ticks) without double-healing
      elites, while leaving units inside transports and garrisons unhealed
      like rank healing and keeping older saves unchanged. Original-game
      comparison of half vs full health cap and contained units remains open.
- [x] Send a loaded harvester to the nearest refinery it can reach in new
      matches (#1789). Older saves keep the refinery built first. Nearest
      first has not been compared with the original.
- [x] Damage nearby units when a type with `Explodes=yes` and a
      `DeathWeapon` is destroyed in a new match (#1788). Older saves keep
      silent deaths. A chain steps one tick per link. What the original
      does without a death weapon is unmeasured.
- [ ] Fire a primary or default death weapon when `Explodes=yes` names
      none, and settle `DeathWeapon` without `Explodes` (#1795).
- [x] Preserve the length of a diagonal step across tile centres (#1594).
      Check the five-tile reversal at three refresh rates and compare
      the moving hull and click target with equal steps on each axis.
- [x] Replan changed destinations (#886), finish sub-cell moves within
      budget (#887) and carry spare distance along straight routes (#888).
- [x] Keep a vehicle on course through the last fraction of a straight
      step after a redirect (#1571). Check the turn at the next waypoint,
      save and reload, the displayed hull and its clickable area.
- [x] Resume attack-move when the current target leaves range (#1886).
      Dogs and Terror Drones use their range-only secondary's reach.
      Direct attacks, idle pursuit and older saves keep their earlier rules.
      Original-game pursuit timing still needs comparison.
- [x] Keep the same heading and arrival tick on a clear attack-move
      route. Interrupt the last step when a hostile enters range (#1577).
- [x] Keep an attack-move detour on repeated clicks (#1589). Check the
      blocked wait, a reload, contact and the clickable moving hull.
- [x] Check a stored route against new foundations before crossing
      a tile or a diagonal corner, including spare movement after a
      waypoint (#1590). Replan or stop outside a sealed area.
- [x] Keep a pursuing vehicle on course through intermediate waypoints
      (#1581). Check the first shot, hull and pick map against a move to
      firing range. Honour blocked cells, changed routes and saves.
- [x] Drop a missing attack target before scanning for another hostile
      or resuming a guard order in a field match (#1582).
- [x] Reject absent map tiles inside the terrain bounding rectangle (#105).
      Missing coordinates block movement, placement, setup searches and world
      orders; sparse support survives version-3 saves and changes setup keys.
      Authored border tiles outside LocalSize remain available pending original
      playable-bounds observation. Synthetic rectangles remain fully populated.
- [x] Preserve authored clear-sentinel tiles in simulation terrain (#125).
      Resolve them through tile set 0, matching the map renderer, rather than
      treating their records as missing ground.
- [x] Route loaded gatherers to an open cell beside their own refinery
      and retry if all entrances are blocked (#889).
- [x] Keep a tracked miner on course over the last fraction of a cell
      when driving to ore or a refinery berth (#1587). Compare the hull,
      clickable area and timed work against a regular move.
- [x] Interrupt gathering on Stop or a new movement order while keeping
      the cargo. A full miner delivers before resuming collection (#1585).
- [x] Building placement, harvesting loop (production queues in M5 sidebar)
- [x] Give the support buildings their effects in new matches (#1847).
      The Ore Purifier pays `PurifierBonus` on each delivery, the
      Industrial Plant charges its `*CostBonus` shares, the Cloning
      Vats copy trained infantry for free, the Grinder pays `Soylent`
      for own units sent in, and each soldier in a Bio Reactor adds
      `ExtraPower`. Older saves keep all five inert.
- [x] Sell a structure for its own `Soylent` when it has one, so a refinery
      pays 300 and not half its price (#1872).
- [x] Full-footprint refinery docking (#68, #69): harvesters deliver beside
      the retail 4x3 foundation and retain cargo if their refinery is lost.
      Two retail EB1 deliveries earn 1000 credits; a mid-unload snapshot
      follows the uninterrupted sim hash through the next delivery.
- [x] Resolve direct damage from the weapon, warhead and target armour.
- [x] Honour projectile air and ground permissions during orders, defence,
      pursuit and bursts. Use the dedicated air weapon for its own range,
      firing points, reports and cooldown (#1443).
- [x] Fire travelling primary weapons from owned buildings (#1449).
      Check automatic fire, orders, target restrictions, supply, bursts,
      muzzle positions, sounds and reload.
- [x] Fire conventional instant guns and flak from owned buildings (#1450).
      Check simultaneous muzzle and impact cues, power and reload. Apply
      flak spread to aircraft for both buildings and mobile secondaries.
      Special tower abilities and random scatter remain unverified.
- [x] Fire Tesla Coil and Prism Tower beams from owned buildings
      (#1806, part 1). Check damage, reload, range, power, sight, manual
      orders, captured and computer owned sites, and saves on every tick.
      Neither fires at aircraft. Civilian monument beams stay silent.
      The original game's monument behaviour has not been measured.
- [x] Prism Towers help each other through `PrismSupport` (#1806, part 2).
      Check one, two, eight and nine helpers at the exact damage sum, the
      range edge, a reloading helper, two towers firing on one tick, lost
      power, an enemy neighbour, the beam order and saves on every tick.
      Whether the original waits for helpers or lets a busy tower help
      has not been measured.
- [x] Tesla Troopers charge a Tesla Coil (#1806, part 3). Check one, two
      and three troopers on a powered and an unpowered coil, leaving and
      dying troopers, an enemy trooper, the click order and saves on
      every tick. The computer does not charge its coils yet, and how
      long a charge lingers in the original game has not been measured.
- [x] Wind up Prism Towers and Tesla Coils before firing (#1835). In new
      matches buildings with `IsAnimDelayedFire=yes` hold their shot for
      `DelayedFireDelay` ticks, emit `Event::DefenceWindUp`, play their
      `SpecialAnim` (or damaged variant) in place of `ActiveAnim` and
      `IdleAnim` for its 30-tick length, and play its `Report` once in
      sight. Older saves and restarts from them keep their bytes, hashes
      and immediate fire. Reload-from-shot timing, target loss re-targeting,
      helper wind-up and mid-wind-up coil charge changes have not been
      measured against the original game.
- [x] Restore the last frames of the wind-up clip when loading a save
      after the shot (#1844). The final frames match uninterrupted play,
      and the shot and wind-up sound occur once.
- [x] Fire the Prism Tank's `Weapon1` and `EliteWeapon1` through
      `IsChargeTurret` (#1807, part 1). Check idle targets, orders,
      attack-move, a team, elite promotion, minimum range, area, saves on
      every tick, reports, muzzle point and hit effect. `CometWH` has no
      spread, so there is no area or friendly fire. The original firing
      wait is unmeasured, and split shrapnel (#1804) now lands.
- [x] Step a Prism Tank through its four turret models after each shot
      (#1807, part 2). Drawing only: the rank-adjusted reload and its length
      pick the model, missing numbered art falls back to the plain turret,
      and older unarmed matches keep their model. The original game's step
      boundaries and timing are unmeasured.
- [x] Apply travelling projectile blast damage once per nearby ground unit
      or building, including spawned payloads and occupied firing slots (#1441).
- [ ] Measure the distance curve, rounding and building footprint rules (#19).
- [x] Keep fired shells after shooter death (#119), with original damage and
      weapon provenance through arrival and save/load. Target loss still
      discards homing shots; a moving-target regression covers continuation.
- [x] Preserve legacy setup fingerprints when adding shot metadata (#121),
      including AI build profiles and FreeUnit weapons. Version-1 match saves
      remain loadable; version 2 retains full new shot provenance.
- [x] `sim-bench` headless benchmark; state hashing
- [x] Reuse the terrain grid for harvesting and movement (#1614). Mining
      updates the deposit in place and factory exits use the landing cell's
      speed. The cause of the long display stalls remains open in #1342.

## M5: Playable sandbox (the playable baseline)

Decided 2026-10-17: baseline first (sandbox, scripted spawns, no AI),
then basic-AI skirmish, then data-driven addons, then roguelite mode.

- [x] Match the declared American setup with Allied generated bases and
      AMCV/CMIN/MTNK/E1 forces (#124). Validate required types, country
      eligibility and body art, honor the configured force count, and
      return setup errors instead of substituting Soviet types. Authored
      map objects keep their types. Chrono Miner teleportation and original
      starting-force calibration remain future work.

- [x] Let eligible player infantry enter and evacuate buildings (#954).
      The Alamo checks all three sides through entry, save, reload and exit.
      Mixed selections reserve only the available places. See
      [building entry](formats/rules.md#infantry-and-building-entry).
- [x] Select the [unit under the pointer](window-input.md#unit-pixels-and-moving-targets)
      even where its body extends beyond its tile (#1097). Keep hover
      brackets, health and order markers on its displayed position
      between simulation ticks (#1098).
- [x] Select buildings and issue entry, evacuation and service orders
      through visible [roof pixels](formats/shp.md#building-pointer-targets-1068).
      Keep shadows, clear corners and undiscovered roofs out of the
      target area (#1068).
- [x] Show the occupied exterior and team colour on arrival, including
      after reload. Restore the map colour on the last exit (#961).
      See [occupied buildings](formats/shp.md#occupied-buildings-961).
- [x] Draw [civilian rubble](formats/shp.md#civilian-rubble-1093) on
      known, empty foundations after destruction and reload (#1093).
      Keep the remains out of selection, movement and radar.
- [x] Compare the office rubble at the same instant before and after
      reload so an expiring order notice cannot cause a false failure (#1738).
- [x] Block entry at red health. Evacuate civilian buildings and keep
      bunker occupants inside (#962). See [damage and garrisons](formats/rules.md#damage-and-garrisons).
- [x] Keep the group together when damage forces people out of an
      office and the only free tile is the opening. Preserve the group
      across a save and let everyone move once traffic clears (#1122).
- [x] Resolve a lethal hit on a civilian garrison through a real opening.
      A sealed perimeter traps the group. Test both outcomes through
      impact, save, team recall and movement (#1237).
- [x] Empty an occupied building on a second click or D, even when
      the only exit is blocked (#985). Keep a player-built bunker selected
      and release a neutral office (#987). See
      [voluntary evacuation](formats/rules.md#voluntary-evacuation).
- [x] Walk out of a garrison through one opening and spread out on
      nearby ground. Keep everyone at the opening when the next step
      is blocked (#1120). See [exit positions](formats/rules.md#where-people-stand-after-an-exit-1120).
- [x] Let computer infantry contest visible sites (#989). On arrival,
      show the controlling side and switch opposing infantry from entry
      to attack. See [competing orders](formats/rules.md#competing-orders).
- [x] Let occupants respond to nearby units and accept orders against
      visible rivals (#991). Keep the window, report and reload tied to
      the occupant. See [occupied sites](formats/rules.md#responses-from-occupied-sites).
- [x] Preserve the approach on a repeat click and wait for a friendly
      walker to finish entering through [the same door](formats/rules.md#infantry-and-building-entry)
      (#1064, #1065).
- [x] Fill civilian offices on arrival. Keep the remaining walkers
      selected outside (#1124). Let a vehicle follow a mixed group
      and show the [observed cursor](formats/cursors.md#observed-building-actions-957) (#1125).
- [x] Select a full friendly site with infantry or inspect a partly filled
      office with a vehicle (#1088). See [building cursors](formats/cursors.md#observed-building-actions-957).
- [x] Share places in neutral bunkers without granting either side control
      or evacuation (#1089). See [competing orders](formats/rules.md#competing-orders).
- [x] Compare automatic fire with one to four occupants and correct the
      [shared reload interval](formats/rules.md#occupied-building-reload-1205) (#1205).
- [ ] Check allied access at occupied sites (#963).
- [x] Recover infantry and vehicle health while their owner holds a
      hospital or machine shop (#1142). Show the active benefit on hover
      and selection (#1143). See [site recovery](formats/rules.md#hospital-and-machine-shop-recovery-1142).
- [x] Train each side's engineer and distinguish capture from repair
      (#993). Preserve damage on capture, apply oil income and restore
      orders in progress. See [engineer orders](formats/rules.md#engineer-orders).
- [x] Board infantry on friendly ground transports, follow a moving
      carrier and unload into free cells (#1100). See
      [ground transports](formats/rules.md#ground-transports).
- [x] Let more than one walker approach the [last transport seat](formats/rules.md#the-last-transport-seat-1137).
      Keep the earlier reservation, offer it to a waiting walker on
      cancellation and restore both orders after a save (#1137).
- [x] Let a reserved walker take another approach when a waiting
      walker blocks the last step (#1599). Keep the order current when
      the carrier moves but the waiter stays beside it (#1600).
- [x] Skip path searches when every approach to a transport is blocked.
      Respect visibility in the preview and check again on the usual
      retry tick (#1602).
- [x] Show occupied and empty places beside the selected or hovered
      vehicle (#1102). See [passenger indicators](formats/shp.md#vehicle-passenger-indicators-1102).
- [x] Walk passengers out one at a time and resume unloading
      after a reload (#1103). See [transport saves](formats/save.md#ground-transports).
- [x] Stabilize transport reload frame comparisons in CI (#1167).
      Compare each pair at the same presentation time so the transient order
      notice cannot expire between frames (`docs/formats/save.md`).
- [x] Hold the display clock steady while capturing the boarding queue
      so the order marker stays visible on slower machines (#1603).
- [x] Use the carrier's [heading](formats/rules.md#exit-direction) to
      choose a rear exit. Walk a second cell when clear and resume the
      turn and walk after a save (#1113).
- [x] Measure [landing groups](formats/rules.md#landing-groups) and
      release intervals at speed 1. Restore the wait and individual
      positions after a save (#1114). Keep diagonal approaches out of
      occupied side tiles (#1117).
- [x] Keep [infantry groups](formats/rules.md#infantry-group-moves-1116)
      together on field and radar moves. Preserve separate click targets
      after arrival and after a reload (#1116).
- [x] Keep a friendly vehicle's stop clear when a second group moves
      or people leave a building or transport. Let them cross the
      [reserved tile](formats/rules.md#separate-move-orders-1131) on
      the way out (#1131).
- [x] Measure [passenger exit timing](formats/rules.md#passenger-exit-timing)
      at speeds 1, 3 and 5. Apply the map rate and preserve the remaining
      wait across a reload (#1148, #1149).
- [x] Keep the carrier's exit turn and passenger release countdown
      running through Stop and reload (#1152).
- [x] Release the last passenger aboard first on ground transports
      and check numbered team selection after each exit (#1151).
- [x] Repeat the [numbered passenger trials](formats/rules.md#passenger-order-and-direction)
      with different boarding orders (#1151). Use the new rear for
      passengers leaving after the carrier turns (#1203).
- [ ] Check which two places a pair uses within a landing tile, how
      individual waits vary and how Stop works before the first exit (#955).
- [x] Change the carrier's appearance on entry and exit. Keep the
      passenger's [vehicle attachment](formats/vxl.md#passenger-appearance-1104)
      while moving, turning and reloading (#1104).
- [x] Switch [carrier weapons](formats/rules.md#passenger-weapons-and-vehicle-repair)
      and reports on boarding and release (#1216). Use the engineer
      carrier to repair damaged friendly vehicles (#1217).
- [x] [Deploy and pack up ranged infantry](formats/rules.md#infantry-firing-positions)
      with D or a second click. Check the cursor, weapon, sound and both
      transitions across a save (#1231).
- [x] Return [surviving passengers](formats/rules.md#passenger-survival)
      to the field after a ground transport is destroyed. Check health,
      numbered teams and a save during the incoming shot (#1233).
- [ ] Check specialist infantry, remaining passenger abilities and
      area powers against skirmish observations (#955). Compare blocked
      exits, scatter order and interrupted boarding after carrier loss.
      The rules distinguish each action from ordinary building entry.

- [x] Deploy selected Allied and Soviet MCVs into working yards (#693).
      Authored fixtures cover blocked placement, move and retry, the first
      active structure queue and disk restore on both sides of deployment.
      Yuri uses the same order for `PCV` (#741).
      See `docs/formats/rules.md` and `docs/formats/save.md`.
- [x] Observe valid and blocked Allied and Soviet MCV deployment (#693).
      On The Alamo, a nearby unit blocked deployment. Moving clear gave
      each player a full-health primary yard at the vehicle's location.
      See `docs/formats/skirmish-setup.md` for the observations and limits.

- [x] Turn construction vehicles before deploying (#1006). The player and
      computer check the footprint again before the first yard frame.
      Tests cover interruptions, blocked sites and saves during the turn.
      See [deployment measurements](formats/skirmish-setup.md#turning-before-deployment-1006).
- [x] Reserve and recheck the same 4x4 yard site before and after
      turning (#1026). See [yard placement](formats/skirmish-setup.md#yard-placement-1026).
- [x] Follow the selected construction vehicle into its yard and display
      the localised Primary label (#1004). Click the selected yard,
      barracks or war factory to change the host without losing paid work.
      See [the offline observations](formats/skirmish-setup.md#primary-production-buildings-1004).
- [x] Keep the Primary badge inside the world viewport (#1368, #97).
      The selected factory retains its complete label near the top or bottom.
      Shared battlefield captures at 1x and 2x verify the existing label size,
      selection and exact saved match bytes (`docs/formats/skirmish-setup.md`).
- [x] Set a [ground rally point](formats/cursors.md#ground-rally-points-1228)
      on each barracks or war factory. Keep the destination through selection
      changes and reloads, and let a direct order override it (#1228).
- [x] Centre headless captures on the owned base when the last local
      unit deploys (#1022). Keep placement close-ups and army framing.
- [x] Move a selected yard with a ground order when repacking is enabled
      (#1020). Keep the vehicle selected and check the route before packing.
      See [yard movement](formats/skirmish-setup.md#moving-a-yard-1020).
- [x] Keep the yard visible and selectable while it packs. Transfer the
      footprint and selection on conversion and start the engine on the
      first steering or travel step. Cover Stop, retargeting, late blockers,
      paid queues and saves during [packing](formats/skirmish-setup.md#packing-before-driving-1265).
- [ ] Measure normal-rate packing for ground orders and D on all three
      sides, including the sidebar, selection and footprint timing (#1265).

- [x] Run two computer controllers in the free-for-all simulation (#695).
      Each owner pays for its own production and can target either rival.
      Authored tests cover rival elimination, deterministic save continuation
      and exact single-opponent save compatibility
      (`docs/formats/skirmish-setup.md`).

- [x] Track the third free-for-all participant's exploration (#695, #694).
      Three independent viewpoints survive a simulation save and reload.
      Authored checks cover the third scout, neutral exclusion, source loss
      and exact version-5 compatibility (`docs/formats/radar.md`,
      `docs/formats/save.md`).

- [x] Start a three-player free-for-all directly with `--free-for-all` (#695).
      Distinct map starts, separate computer economies and app save reload
      reach the normal match session. Eliminating the first opponent leaves
      play active until the last opponent falls.
- [x] Put Cyan before Purple in the Skirmish colour list without changing
      saved colour IDs (#970). Match all eight selector swatches, including
      the separate Yellow and Blue menu shades (#971).
- [x] Select and start a three-player free-for-all from Skirmish (#695, #96).
      Compatible maps expose a third participant with separate country,
      name, color and start controls. Authored native handlers start the
      match, reload both computers and reach victory after both rivals fall.
- [x] Gate Skirmish Free For All on three distinct, passable start cells
      (#752). Setup shares the match loader's terrain check and omits missing
      or impassable cells from three-player start fields.
- [x] Start menu skirmishes with mobile construction vehicles (#935).
      Each side has space to deploy. The sidebar opens production as
      factories appear. Computer players deploy and build power and income.
      The old demonstration setup and existing saves keep their bases.
- [x] Match the measured spacing of starting pairs and trios. Spread
      infantry to free neighbours around blocked points and keep
      individuals selectable. Preserve both previous save layouts
      (#1002). See [starting positions](formats/skirmish-setup.md#infantry-groups-at-the-start).
- [x] Vary [vehicle and infantry positions](formats/skirmish-setup.md#which-starting-points-fill-first)
      between skirmishes and use clear points before placing groups
      beside obstructions (#1070). Choose a seed once for each new mobile
      match from the menu. Preserve it on restart and reload (#1072).
- [x] Restart older matches with their original opening layout and
      barracks exit behaviour (#1073).
- [x] Let [displaced infantry](formats/skirmish-setup.md#infantry-around-a-partly-blocked-start)
      share ground beside vehicles, groups and obstructions. Preserve the
      previous layout for saved matches and keep each person selectable
      after a reload (#1074).
- [x] Keep a side alive in Short Game with a construction vehicle (#1000).
      Cover an empty escort force, packing the last yard, destruction
      and a mixed three-player skirmish.
- [x] Reserve two-player Skirmish starts across waypoint aliases (#754, #96).
      Pointer and keyboard choices share the cell check. If two retained
      choices refer to one cell after a map change, the computer returns
      to Auto.
- [x] Show the active mode below the Skirmish map preview (#760, #96).
      Free For All and Battle switch with the third slot. Authored window
      captures check that the map title and preview retain their pixels.
- [x] Keep long map titles distinguishable on Skirmish setup (#1384, #96, #97).
      The caption below the map preview retains its measured suffix at
      800x600 and 640x480 (`docs/formats/front-menu.md`).

- [x] Track each skirmish participant's explored and currently visible cells
      (#694). Integer sight updates after simulation movement and combat.
      Save/load keeps both viewpoints and seeds older saves from their loaded
      positions. Authored checks cover scouting, sparse cells and loss of a
      sight source (`docs/formats/radar.md`, `docs/formats/save.md`).
      The retail setup test records the resulting fresh-match hashes and
      checks exact save bytes on restore (#705).
- [x] Paint powered radar from the player's exploration state (#694, #86).
      Authored scouting checks shroud, remembered terrain, current contacts,
      footprint clipping, save/load and radar power cycling
      (`docs/formats/radar.md`).
- [x] Apply current sight to live battlefield contacts, hover, direct orders
      and target markers (#694, #86). Authored tests cover scouting, losing
      sight and restoring a save with explored cells.
- [x] Apply current and remembered sight to battlefield terrain (#694, #86).
      Authored checks cover overlapping raised tiles, transparent tile pixels,
      TMP extras, three render scales and save restoration.
- [x] Shade baked overlays and scenery from their own cells (#727, #694).
      An overhanging sprite uses the object cell. Unexplored objects reveal
      the terrain colour underneath. Authored checks cover a tree crossing a
      raised tile from both viewpoints (`docs/formats/radar.md`).
- [x] Preserve baked voxels over unexplored scenery (#729, #694).
      Authored checks cover opaque pixels, blended edges and untouched
      scenery at all three background render scales.
- [x] Respect the explored-terrain fog setting on the battlefield and radar
      (#893). Authored checks cover merged rules, raised terrain, overhanging
      scenery, hidden contacts and byte-identical saves. Known cells feather
      with the installed shroud and fog masks (`docs/formats/radar.md`).
- [x] Keep unseen obstructions out of battlefield and radar orders.
      Check entry, boarding and yard previews against player sight and
      recheck real orders on the full map (#1107).
- [x] Accept moves to [clear ground inside an enclosure](formats/radar.md#orders-into-an-enclosure).
      Prefer a complete detour and stop outside a closed ring (#1108).
- [x] Load the installed mobile selection outlines and health pips (#907).
      Show remaining health on hover and outline it on selection.
      Hide unselected damage when the pointer leaves (#1127, #1128).
      See [mobile health](formats/shp.md#mobile-health-on-the-field-1127-1128).
- [x] [Inspect visible neutral map units](order-feedback.md#unit-selection-and-health)
      without taking control. Clear the selection on lost sight (#1129).
- [x] Align the shroud with all 900 terrain samples (#903), retain the
      47 installed edge and corner patterns (#904), blend fog and shroud
      independently (#905) and respect the general fog defaults (#906).
      Project raised TMP extras onto their column boundaries (#908).
      See `docs/formats/radar.md` for slope and direction measurements.
- [x] Apply map-wide ambient and RGB lighting to static renders and the
      live battlefield (#892). Authored fixtures compare terrain, building
      pixels, the unchanged sidebar and save bytes.
- [x] Light building sprites from invisible map posts in previews and
      live games (#892). Hide the posts from map, radar and pointer input
      (#968). See [local building light](formats/map.md#local-building-light).
- [x] Apply height, ground offset and coloured light posts to terrain in
      previews and matches (#892). See [terrain light](formats/map.md#terrain-light).
- [x] Use the same light bands up to full visibility on
      [uniform neutral ground](formats/map.md#uniform-neutral-ground) (#1080).
- [ ] Refine brightness changes between adjacent bands on The Alamo and
      Hail Mary, and compare stronger coloured lamps (#1031).
- [x] Vary [repeated ground tiles](formats/map.md#repeated-ground-tiles)
      consistently across preview, radar, scales and reloads (#1077).
- [x] Choose [four-way road tiles](formats/map.md#four-choices-on-three-cell-strips)
      by orientation and strip start, including staggered roads (#1079).
- [ ] Determine what changes the [eight-choice repeat](formats/map.md#eight-choices-across-launches)
      between launches while keeping reloads consistent (#1079).
- [x] Resolve [edges between flat surfaces](formats/map.md#edges-between-flat-surfaces)
      in the preview, battlefield and radar. Preserve roads, ramps and
      decorative paving (#1085).
- [x] Keep live contacts on scouted ground when fog is off, including
      radar, orders and sound after reloading (#946).
- [x] Let engineers capture or repair a scouted building with fog off
      and finish the walk after a reload (#998). See the
      [offline sight checks](formats/radar.md#engineer-orders-after-scouting).
- [ ] Check what a player can see of an unseen building change in a match
      with confirmed active fog (#949).
- [x] Stagger destruction effects across building foundations (#947).
- [x] Mask buildings and blasts at the shroud edge and restrict direct
      orders to exposed foundation cells (#948).
- [x] Gate weapon reports on local battlefield sight (#724, #694).
      Authored cue and waveform checks cover scouting, lost sight, owned
      fire, untracked matches and a visible shooter removed on its firing tick.
- [x] Measure mobile sight and the construction yard's sight origin on
      The Alamo (#1033, #1037). Check all four edges through deployment and
      save reload. See [opening sight](formats/radar.md#opening-sight).
- [x] Clip discovered trees at unexplored ground and restore the overhang
      when a scout reveals the ground beneath it (#1039).
- [x] Fade the light before rounding it on flat ground. Check the
      [partial shroud](formats/radar.md#partial-shroud-on-ground) on
      The Alamo and EB1 without moving the mask (#1038).
- [x] Shade [shared rows on flat ground](formats/radar.md#shared-rows-on-flat-ground)
      from the upper neighbour and keep sprite coverage separate (#1082).
- [x] Measure sight from barracks, a power plant and an occupied office.
      Preserve the final approach and check whether a neutral bunker was
      already scouted on entry (#1041, #1042, #1043). See
      [building sight](formats/radar.md#sight-from-occupied-buildings).
- [x] Align [ore, gems and drills](formats/map.md#resource-overlays) with
      the measured colours and offsets. Clear exhausted deposits without
      hiding the terrain or drill (#1044, #1048, #1049).
- [x] Show [neutral roofs over explored ground](formats/radar.md#neutral-roofs-at-the-shroud-edge)
      without revealing a hidden foundation to the cursor or radar (#1045).
- [x] Keep [mobile starts beside ore](formats/skirmish-setup.md#mobile-starts-beside-deposits)
      on the waypoint while reserving space to move and deploy (#1051).
- [x] Trace [three routes out of the barracks](formats/radar.md#infantry-leaving-the-barracks),
      remember the doorway and use the configured rough-ground speed
      for infantry (#1046, #1055, #1056).
- [x] Walk recruits to a reserved front cell at the normal terrain rate.
      Check orders, cancellation and mid-step saves at two barracks sites
      [in OpenYR](formats/radar.md#infantry-leaving-the-barracks) (#1057).
- [x] Hold a paid recruit when the [barracks perimeter](formats/radar.md#infantry-leaving-the-barracks)
      is sealed. Resume when a neighbouring cell opens (#1229).
- [x] Separate the infantry health strip offset from the body position
      on the first steps outside the barracks (#1127).
- [ ] Measure the first step against a simulation clock in a second
      offline layout and check the precise position in the cell (#1057).
- [x] Check [flat crossings and shoreline access](formats/map.md#land-movement-on-a-flat-course).
      Apply dry terrain rates to route choice and movement, including
      fractional diagonal steps (#1058, #1061).
- [x] Keep the player's vehicle on its clear waypoint beside blocked
      rough ground and reserve a nearby deployment site (#1060).
- [ ] Measure terrain occlusion, radar shades and live sight from occupied
      buildings with active fog (#694, #86, #949).

- [x] Sandbox loop on one map, no AI (scripted spawns), full input
      (session setup + in-window selection/orders + scripted waves:
      5 escalating attack-move waves from the enemy base, stopping once
      its buildings fall; idle wave units hunt the nearest player target,
      base guards join once their base falls; idle units self-defend.
      Production sidebar (#16): retail cameos, `Cost=`, `BuildSpeed`
      build times, gradual payment, stall on no credits, cancel refund,
      low-power slowdown, roll-out from `Factory=` buildings. Headless
      EB1: no production -> Lost, produced army -> Won. Proof frames via
      `openyr <gamedir> EB1.MMX --frames <dir> <tick>...`)
- [x] Playable prototype verified 2026-10-19: EB1.MMX loads and
      renders, the window session goes live with orders and the
      production sidebar, and the scripted skirmish plays to `Won`
      headlessly (`openyr <gamedir> EB1.MMX --frames <dir> 900 1500 1800`).
      Proof frames are kept outside the repo (they contain retail art).
- [x] Audio hookup (#17): retail theme loop, selection/order responses,
      weapon reports, death sounds and EVA notifications through CPAL/CoreAudio;
      M toggles mute. `--frames` exports the shared mix and a cue log alongside
      proof frames. Spatial audio and playlist controls remain
      fidelity work (`docs/formats/audio.md`).
- [x] Play the report of the selected impact animation at the visible
      contact point. Check all weapon references, including spawned
      payloads, removal of the launcher, splash damage and reload (#1447).
- [x] Play each visible missile release from its launcher. Use the missile
      sound when the weapon has no report (#1453). Check paired releases,
      cancellation, explicit silence and loading a flight in progress.
- [x] Acknowledge direct attacks with the selected weapon's voice (#1454).
      Check the submarine against land and water, group orders, fallback
      and attack-move.
- [x] Show and cycle playable normal themes in match Controls (#697).
      An authored shared-mixer capture checks exact track cues, skipped
      entries and unchanged match bytes (`docs/formats/audio.md`).
- [x] Show the localised soundtrack title in match Controls, with the
      theme ID as a fallback (#720).
- [x] Advance to the next playable match track when playback ends (#697).
      The shared mixer reports natural completion. Controls updates while
      paused and WAV captures advance at the frame boundary. Authored tracks
      cover selection order, wraparound and unchanged match bytes
      (`docs/formats/audio.md`).
- [x] Play the MCV's configured deployment sound once when its yard is placed.
      Sidebar placements use the building placement sound (#707).
- [x] Keep hidden placements silent (#1018). A staggered opening on The Alamo
      plays one sound for the visible yard at tick 34.
- [x] Play configured movement effects separately from order responses.
      Keep sustained sounds tied to visible trips (#932).
- [x] Play the first movement effect for a vehicle created with a route.
      Keep restored trips quiet (#1035).
- [x] Keep one engine start across a factory ramp turn and reload (#1213).
- [x] Start the engine on the first steering step (#1260). Finish the
      heading after Stop or a new move order (#1261). See the
      [turn trials](formats/rules.md#vehicle-movement-885-to-888).
- [x] Start the engine when a tracked vehicle turns to drive on
      attack-move or pursuit. Keep stationary aim quiet (#1575).
- [x] Play the engine during construction vehicle turns before deployment
      and after packing, separately from placement (#1262).
- [x] Preserve the spoken line between radio clicks (#938). Play the
      opening and closing groups of visible movement loops (#939).
      See [audio evidence](formats/audio.md).
- [x] Let selection and order replies overlap on the Sound slider (#1238).
      Play replies for new type selections up to the event limit (#1239).
- [x] Pan entry effects towards the building or carrier (#1240) and use
      whole percentage steps for pitch (#1241). See
      [entry sounds](formats/audio.md#unit-replies-and-physical-entry-sounds-1238-1239-1240).
- [x] Choose the garrison reply separately from boarding (#1256). Follow
      moving vehicles in stereo (#1257) and play the engine once when a
      carrier turns to unload (#1258). See the
      [entry trials](formats/audio.md#entry-orders-and-carrier-movement-1256-1257-1258).
- [x] Play the building effect on the first visible local arrival (#1145).
      Announce local entry and evacuation in the player's chosen voice
      (#1146). See [garrison audio](formats/audio.md#garrison-entry-and-evacuation-1145-1146).
- [x] Keep rival entries and later arrivals in shared bunkers quiet (#1245).
      Play each occupied shot at its firing window (#1246). See
      [office and bunker trials](formats/audio.md#rival-entry-and-firing-windows-1245-1246).
- [x] Play the EVA warning for blocked vehicle deployment (#832).
      Authored cue logs cover mute, cooldown and clear retries. The vehicle
      remains selected and its save bytes are preserved
      (`docs/formats/audio.md`).
- [x] Play the unit's configured creation sound when a factory rolls it out
      for either side. Unit-ready EVA stays local to the player (#675).
- [x] Use the class creation sound when the produced type omits its own.
      Map overrides can set a default or silence an individual type (#681).
- [x] Warn the player when an ore miner takes damage (#668). Allied and Soviet
      miners trigger their faction's EVA line, including on a lethal hit.
- [x] Play the general building effect on yellow and red health changes
      at the visible building. Handle type-specific hits between changes
      and the local announcement on evacuation (#631, #1243). See
      [office sound trials](formats/audio.md#health-changes-and-occupied-offices-1243).
- [x] Play the local faction's EVA warning when a building placement click
      is rejected (#623). The structure stays ready for another site.
- [x] Use the configured menu button sound for accepted mouse and keyboard
      activations (#616). An empty setting silences the click.
- [x] Reserve the unit-loss announcement for local units. A destroyed
      structure keeps its death effect and leaves the next unit loss audible (#598).
- [x] Honour `Control=random` for sound variants (#610). Weapon reports and
      unit responses draw from playable samples in live and recorded matches.
- [x] Keep [sound choices and pitch](formats/save.md#sound-choices-1206)
      across skirmish saves (#1206). Resume a headless recording without
      another selection voice (#1208).
- [x] Vary sound playback speed within the retail `FShift` range (#604).
      Live and recorded cues share the resampler and use an independent audio RNG.
- [x] Play the configured Stop sound once when the player orders a unit or
      group to stop with S (#592).
- [x] Announce a new local power outage once. Loading a match during an
      existing outage keeps EVA quiet (#586).
- [x] Play the configured radar sound when the local sidebar starts opening
      or closing (#581). Restoring powered radar starts quietly.
- [x] Play the configured credit counter sounds when the displayed
      balance rises or falls (#576, #1013).
- [x] Play the retail crumble sound when a destroyed building has no
      type-specific death sound (#572).
- [x] Use the engineer's capture reply for a repair order and play the
      repair effect at the building on arrival (#1249, #1250).
- [x] Play the wrench click on start and cancel. Keep the final paid step
      quiet (#567, #1252). See [repair trials](formats/audio.md#engineer-and-wrench-sounds-567-1249-1250-1252).
- [x] Send selected engineers together. Let the first capture, the next
      repair any damage and the rest finish walking outside (#1253).
      See [group orders](formats/rules.md#group-engineer-orders-1253).
- [x] Play the configured building sale sound for each completed sale, alongside
      the existing EVA confirmation (#555).
- [x] Play the Chrono Miner and War Miner harvest responses on ore orders
      (#547). Ordinary moves and miners with only a move voice keep their movement response.
- [x] Apply an external map's sound overrides in live and recorded matches
      (#508). Audio uses the same map lookup as the simulation and renderer.
- [x] Select EVA speech from the local player's country (#398): supported
      Allied/Soviet matches use the retail `Allied`/`Russian` keys for fresh
      and disk-restored sessions. Authored PCM and actual retail infantry
      production captures retain effects, CSF fallback and exact Session/save
      bytes. Physical output and original timing remain uncalibrated
      (`docs/formats/audio.md`).
- [x] Apply the retail default sound volume (#454): `soundmd.ini` documents
      `Volume=` as a percentage and sets `[Defaults] Volume=80` for every
      event without its own. The typed sound data owns that policy, so the
      166 of 819 registered retail events that declare no volume play at 80
      percent instead of full volume. Retail gains, an offline EB1 mix and
      the configured retail directory checks cover it
      (`docs/formats/audio.md`).
- [x] Keep playable audio when a loose sample or an earlier bank entry
      falls outside the playback limits (#482). Lookup continues through
      the paired YR and RA2 banks in their existing order.
- [x] Cycle through playable sound variants when an event lists missing or
      undecodable samples (#494).
- [x] Honour simultaneous effect limits from retail `soundmd.ini` (#496).
      Each event shares its active slots across sample variants in the device
      mixer and offline recordings (`docs/formats/audio.md`).
- [x] Honour retail sound priorities when all 32 voices are busy (#516).
      Lower-priority effects can no longer cut off higher-priority sounds.
      Live output and offline recordings share the same admission rule.
- [x] Submit same-tick weapon reports, death sounds and placement sounds
      individually (#502). The mixer applies each effect's simultaneous
      limit. Unit responses and EVA retain their cooldowns.
- [x] Announce insufficient funds when a player's factory cannot afford its
      next instalment (#522). A held order or a finished structure waiting
      for placement stays quiet at zero credits.
- [x] Play the retail siren and faction EVA warning on local structure damage,
      including lethal hits. The warning returns after a 60-tick gap in hits (#539).
- [x] Play side-specific EVA lines for successful production holds and
      cancellations, including unpaid orders and rapid sidebar clicks (#530).
- [x] Preserve EVA announcement order across audio frame boundaries (#472).
      The next queued line starts on the following frame even when a new cue
      arrives between callbacks or offline ticks.
- [x] Diagnose and recover from live audio device interruptions (#60).
      Backend kind/message diagnostics distinguish active-stream notices
      from device loss. A separate audio worker retries transient failures
      with 0.5-8 second backoff, restarts music and preserves mute; expired
      effects/speech are discarded. Permission/configuration errors disable
      playback with a diagnostic. Device work never waits on sim ticks
      (`docs/formats/audio.md`).
- [x] Structure placement from the sidebar (#46): rules-sourced Allied
      structures gated by `Prerequisite=` (generic `POWER`/`PROC`/...
      groups) and country, built one at a time per yard queue,
      placed through a green/red footprint ghost under the sim's own
      rules (flat clear land, no units, `Adjacent=` reach to a
      `BaseNormal` building); refineries bring their `FreeUnit=`
      harvester; finished structures cancel for a full refund
      (`docs/formats/rules.md`). Power is judged per owner (#52)
- [x] Save/load (#45): versioned integer-only sim snapshots, seed and
      map/rules compatibility checks, atomic disk replacement, F5/F9
      quicksave/load, live `--load` and headless `--save`/`--load` with
      absolute `--ticks`/`--frames`. Retail EB1 round-trips at five
      checkpoints and matches uninterrupted hashes through tick 3000
      to Won (`docs/formats/save.md`). Presentation is rebuilt on load.
- [x] Restore saved installed maps from native front/pause menus (#159).
      The version-2 wrapper carries a bounded map filename; successful loads
      commit the matching terrain, sprites and session together. Legacy
      matching-map saves and explicit CLI compatibility checks remain supported.
- [x] Delete saved matches from front/pause menus (#171, #96): selected-slot
      confirmation defaults to No; stale files and failed deletions refresh
      the list with visible recovery. The last deletion disables the action.
      Temporary-file handler checks and retail compositions preserve complete
      live save bytes and the quicksave target (`docs/formats/menus.md`).
- [x] Wrap front recovery messages by measured font width and word boundaries
      (#161). Explicit paragraph breaks survive; long tokens split at Unicode
      character boundaries. Scrollable overflow retains the full diagnostic
      and keeps Back/Escape available (`docs/formats/front-menu.md`).
- [x] Basic AI skirmish opponent (#21): computer production in `yr-sim`,
      separate owner credits/queues/power, retail costs and build times,
      a refinery-gated income stipend, an infantry scout and periodic
      attack groups. Rebuilds missing power/refinery/factory/barracks
      through normal structure queues and placement. Retail EB1 proof
      runs exercise both Won and Lost. Original AI logic remains in M6;
      see `docs/skirmish-ai.md` for the prototype policy.
- [x] Unambiguous workspace launch command (#54): `cargo run --release -- ...`
      defaults to `yr-app` for live sessions and headless proof captures;
      inspection tools remain available through `-p mix-dump` / `-p sim-bench`
- [x] Finder launch without terminal arguments (#75, #76): `scripts/package-macos.sh`
      builds a local native `OpenYR.app`. Default EB1 skirmish uses discovered
      retail data or a remembered folder chosen through macOS. Startup errors
      appear in a native alert; Finder logs live in `~/Library/Logs/OpenYR`.
      Explicit CLI and headless commands still work (`docs/macos-app.md`).
- [x] Build a versioned, engine-only macOS ZIP candidate (#685). The packager
      signs a fresh bundle ad hoc and names the archive from its version and
      executable architecture. The packaging guide records the release steps.
- [x] Smoke-test the extracted macOS ZIP in CI (#685). Check the signature,
      bundle contents, version, architecture and standalone `--help` without
      game data (`docs/macos-app.md`).
- [x] Use a Mach-O Finder launcher in the macOS bundle (#685). Check argument
      forwarding, launch log rotation and fallback from the extracted ZIP
      (`docs/macos-app.md`).
- [x] Allow release owners to select Developer ID signing for ZIP builds (#923).
- [x] Check that the launcher and engine target the same Mac architecture before signing a ZIP build (#929).
- [x] Build macOS ZIP executables in private Cargo target and build directories (#1482).
      Two-worktree fixtures verify that a shared Cargo cache cannot supply a
      stale engine or launcher.
- [ ] Sign, notarise and verify a downloadable macOS build in Finder (#685).
      Publish it with the game-data setup steps and corresponding source.
- [x] Preserve occupied files when remembering the game-data folder (#362,
      #96): share the interface preference writer's bounded exclusive creation,
      synced replacement and owned cleanup. Actual scratch files verify occupied
      files, Unix symlink targets, failed publication and retry without changing
      discovery order or JSON. Native macOS chooser delivery remains unverified
      (`docs/macos-app.md`).
- [x] Validate newly chosen game-data folders through the actual VFS (#364,
      #96), sharing validation between initial discovery and the menu action.
      Required regular loose archives must be nonempty and parse; ambiguous
      loose names and symlink-only archives reject before remembering. Scratch
      files verify unchanged preferences/source bytes and valid mixed-case retry.
      Native chooser delivery and complete retail content remain unverified
      (`docs/macos-app.md`).
- [x] Validate automatically discovered game folders through the VFS (#658,
      #96). Invalid remembered and standard folders fall through. An explicit
      environment override reports a path-specific error. Authored archive
      checks preserve preferences and verify repair (`docs/macos-app.md`).
- [x] Reject nonregular startup preference files before reading (#660, #96).
      The shared bounded reader keeps discovery fallback and reports invalid
      interface paths. Scratch checks verify repair and preservation of current
      settings (`docs/macos-app.md`, `docs/formats/menus.md`).
- [x] In-match menu flow (#108): retail Allied pause plates and controls,
      named save/load with confirmation, restart/quit, actual mute/zoom settings,
      recoverable loading/errors and Won/Lost actions. Menus stop sim ticks
      without catch-up and isolate map input. Shared-compositor proof and
      source-pixel checks are described in `docs/formats/menus.md`. Exact
      oracle calibration, non-Allied skins and delete remain in #96.
- [x] Animated front menu and match entry (#110, #112): native retail Bink
      playback, shell/warning art, single-player navigation, authored map preview,
      supported EB1 setup, saved matches, actual options and data-folder action.
      Abort/results return to Main Menu. All 431 movie frames match independent
      YUV decoding; limited-range RGB conversion preserves contrast. Explicit
      CLI/headless launches bypass menus (`docs/formats/front-menu.md`).
- [x] Reload pause-menu art with the chosen game-data folder (#118), including
      font, labels and backgrounds. A retail render comparison covers the cache.
- [x] Calibrate static main/single-player shell output against local original
      renderer captures (#133): RGB565 presentation, button/text alignment,
      blank-row palette and bottom-cap placement. Thirteen captured regions
      and five complete enabled buttons match. Timing and broader menus remain
      in #96; captures and limits are in `docs/formats/front-menu.md`.
- [x] Match captured front animation pixels (#135, #136): warning anchor and
      26 warning phases, plus exact visible movie output at 32 original phases.
      Independent full-clip decoding remains checked. Fresh paired captures
      expose a clock-calibration gap (#174) and delayed-export defect (#176);
      transitions and movie/shell synchronization still need calibration (#96).
- [x] Retain renderer exports through helper exit and bounded settling (#176).
      Late/duplicate/partial files and live producers are explicit; nineteen
      synthetic regressions and an original holdout reconcile every source
      and copied hash. Request ownership remains unresolved.
- [x] Remove host scheduling races from export-observer tests (#178). Ordered
      synthetic events cover quiet/deadline and partial-write boundaries;
      real subprocess checks retain after-exit output and use release gates.
- [ ] Calibrate the front-menu warning clock (#174). Historical first-image
      fits have invalid temporal associations. The repaired observer retains
      multiplicity and uncertainty; presentation/export stalls, initial epoch
      and the scheduling rule still need calibration
      (`docs/research/front-warning-clock.md`).
- [x] Keep retail menu-load test waits consistent (#138): the in-match test
      uses the front-menu test's bounded 180-second budget for reconstruction
      while retaining all save/load, cancellation and state assertions.
- [x] Match captured front menu headings (#142, #143): final glyph color,
      authored Skirmish Game caption and compact-header baseline. Three native
      heading regions match original exports (`docs/formats/front-headings.md`).
- [x] Calibrate the Skirmish preview client and raster (#144, #151): measured
      145x113 black control, landscape/portrait image bounds and discrete
      nearest-neighbor sampling. Original crops check unoccluded pixels;
      numbered markers and modal heading state remain separate work.
- [x] Draw original numbered start-position markers in authored Skirmish
      previews (#152), using actual waypoints and retail sprite/font art.
      Seven original regions check two through eight starts, portrait and
      landscape rasters, letterbox composition and marker rounding. Generated
      terrain and chooser projection remain part of the full menu work (#96).
- [x] Match the original setup/chooser backdrops (#160): separate retail
      mountain and portrait canvases with their own palettes. Actual native
      composition matches 106,176 lower Skirmish pixels and 351,566 chooser
      body/control pixels outside the two unavailable game-mode rows
      (`docs/formats/front-backdrop.md`).
- [x] Native Battle map chooser (#96): the 91 active packet entries retain
      authored order and localized titles. Mouse/keyboard selection, scrolling,
      preview loading/errors, cancel, accept and selected-map match entry use
      actual app handlers. Five complete original preview regions match;
      Killer Instinct's second marker retains a one-pixel gap (#164).
- [x] Credits and starting-unit controls in the native Skirmish form (#96):
      bounded rule-derived limits, mouse dragging and keyboard navigation feed
      both participants' match setup (#166). Five complete original control
      regions match, including the numeric wells (#168). Save/load and
      restart retain choices, with explicit legacy setup reconstruction.
- [x] Use real computer harvester income when one is alive (#167), retaining
      the economy-lite fallback without a harvester. Ownership, reload and
      fallback are checked without a simulation schema change.
- [x] Calibrate numeric slider value-well backgrounds (#168) using the classic
      three-part retail skin. All 63720 RGBA samples match across initial,
      endpoint and midpoint controls without exclusions.
- [x] Supported two-participant setup controls within #96: player names,
      nine Allied/Soviet countries, colors, authored starts, opposing teams,
      Short Game and native speed presets. Choices feed side-specific forces,
      production/AI, sidebar art, radar/remaps, country loading and bounded
      version-4 save metadata. Default/legacy save fingerprints stay compatible.
- [x] Estimate a 60 Hz default from a recorded countdown and preserve
      measured travel, earlier saves and restart behaviour (#951).
- [x] Skip unchanged frames and reuse terrain and shroud during a pan
      when the overlapping map samples and visibility match (#952, #1304).
- [x] Sample camera movement, unit positions and turns at the same display
      deadline. The monitor rate sets the redraw interval. The game speed
      still sets the simulation rate (#1305, `docs/formats/front-menu.md`).
- [x] Start a directly launched match on its first usable redraw, input or
      scheduled wake. Keep setup delays out of the first movement step
      and preserve the normal catch-up limit once play starts (#1759).
- [x] Reuse matching terrain and shroud samples when tracking a unit or
      scrolling diagonally at fractional zoom (#1339).
- [x] Keep stationary sprites and their clickable pixels aligned with
      terrain during fractional camera movement at six zoom levels (#1341).
- [x] Keep sprite colours, shadows and click targets steady as a canvas
      edge or vehicle pivot crosses the top or left of the viewport (#1716).
- [x] Keep arrow and edge scrolling steady during long pans at fractional
      zoom, including reversals and recentring near map bounds (#1390).
- [x] Use the fractional pan origin for box selection (#1490, #97).
      An authored boundary check follows a unit's rendered projection across
      a pan and its reversal (`docs/window-input.md`).
- [x] Expire cached body hits when the fractional camera moves (#1492, #97).
      The authored compositor checks the old pixel before redraw and the
      shifted sprite after redraw (`docs/window-input.md`).
- [x] Reset the fractional pan offset when recentering the camera (#1494, #97).
      An authored radar check restores the original frame and body hit after
      a pan that leaves the rounded camera coordinate fixed (`docs/camera-input.md`).
- [x] Keep projectile line trails aligned with fractional camera pans (#1496, #102).
      The authored compositor clears the stale row at tick 3 without changing
      the match snapshot (`docs/formats/effects.md`).
- [x] Clamp the precise camera position at map edges (#1499, #97).
      An authored check keeps the rendered frame and unit hit at the right edge
      and moves inward on the first reverse step (`docs/camera-input.md`).
- [x] Measure frame delivery in a live match and move window title updates
      after submission. Limit counter refreshes to four per second (#1338).
- [x] Record paired wall and thread CPU times by pan stage and frame in
      the headless benchmark (#1342, `docs/animation-performance.md`).
- [x] Measure terrain, objects, shroud and overlays separately in the
      opt-in pan benchmark (#1342). Authored frames check that the probe
      preserves pixels, picking and simulation hashes.
- [x] Reuse matching terrain and shroud pixels when zoom changes. Compare
      against a fresh draw across fractional pans and map edges (#1386).
- [x] Measure zoom transitions separately from steady scrolling in retail
      benchmarks and during live presentation (#1342).
- [x] Reuse a column lookup for short runs of cached terrain and shroud
      during fractional diagonal pans. Compare colours, hit tests and unit
      poses with fresh draws and the previous renderer (#1445).
- [x] Reuse matching columns across gaps when scrolling below 100% zoom.
      Check shroud levels and hit IDs on reversal (#1548).
- [x] Reuse unaffected terrain when a scout reveals ground. Check colour,
      shroud and hit IDs against fresh draws through pan reversals and
      zoom changes (#1692, `docs/animation-performance.md`).
- [x] Reuse terrain shades and fog edges while the camera moves. Refresh
      them when sight, fog settings or exhausted deposits change
      (#1776, `docs/animation-performance.md`).
- [x] Sample each clipped sprite column once per pass. Check colours,
      shadows and click targets at cropped edges and measure object
      drawing on the scouting route (#1693, `docs/animation-performance.md`).
- [x] Share terrain and shroud lookups during fractional pans. Compare
      CPU time with and without stage timers, including camera reversals
      and sight changes (#1695, `docs/animation-performance.md`).
- [x] Fill solid shroud outside known terrain without looking up each
      ground pixel. Keep map borders, explored fog and click targets
      intact during camera pans and reversals (#1718).
- [x] Reuse known terrain bounds when the shade table stays the same (#1719).
      Authored normal-zoom pans and zoomed-out reversals retain terrain,
      shroud and click targets.
- [x] Limit cached copies to known terrain when following a unit. Compare
      normal-zoom, fixed and diagonal camera CPU times in the release app
      and frame pacing probe (#1719, `docs/animation-performance.md`).
- [x] Avoid painting hidden ground outside the map and fill whole border
      blocks after drawing sprites. Keep covered pixels unclickable while
      scrolling in both directions (#1753, `docs/animation-performance.md`).
- [x] Skip redraws while the window is fully covered or has no usable
      surface. Keep the match clock running and restore current vehicle
      pixels and click targets when it becomes visible (#1755).
- [x] Attribute a long headless pan to scheduler preemption with matched
      stage clocks and thread states (#1342, `docs/animation-performance.md`).
- [x] Trace 42 and 58 ms gaps between Metal presentations. Replay the
      missed redraws during a turn and a drive and compare two and three
      drawables (#1342, `docs/animation-performance.md`).
- [x] Start fresh arrow and edge pans on the step that received the input.
      Keep held movement through a missed redraw and compare the first
      two frames and their pick IDs. Preserve travel when an arrow takes
      over from the same edge (#1604, #1606, `docs/camera-input.md`).
- [x] Preserve a held pan when a second key taps or the pointer leaves
      and returns to the edge within one delayed display step. Check both
      sides of the step boundary before zooming (#1743, `docs/camera-input.md`).
- [x] Keep earlier arrow travel at the previous zoom when a key or wheel
      changes scale after missed redraws. Share the 100 ms camera limit
      across zoom events (#1636, `docs/camera-input.md`).
- [x] Keep earlier straight and corner edge travel when a wheel zoom ends
      the pan after missed redraws. Compare the frame and click targets
      with regular redraws (#1732, `docs/camera-input.md`).
- [x] Keep missed edge travel at both zoom limits. Compare frames and
      click targets at 25% and 400% (#1736, `docs/camera-input.md`).
- [x] Let a diagonal edge pan continue at full speed along the free axis
      when the other axis reaches a map boundary during missed redraws.
      Check all four corners, reversal and clickable pixels (#1612).
- [x] Keep that travel when an arrow or straight edge takes over along
      the free axis before the next redraw. Check the camera, vehicle
      pixels, hit IDs and 100 ms limit (#1724, `docs/camera-input.md`).
- [x] Keep both camera coordinates at the corner when an outward arrow
      or edge takes over after the last free axis stops. Compare the frame
      and click targets with regular redraws (#1729, `docs/camera-input.md`).
- [x] Use the final arrow or pointer direction on each delayed display
      step during a corner pan. Check key order, reversals, click targets,
      zoom and recentring (#1730, `docs/camera-input.md`).
- [x] Reserve a full display step for zoom when a corner pan reaches the
      100 ms camera limit. Keep uninterrupted travel and the same cap
      (#1733, `docs/camera-input.md`).
- [x] Keep new orders out of missed simulation ticks. Compare a click to
      move and a keyboard stop after a redraw gap, including the vehicle's
      pose, pick pixels and pending commands (#1607, `docs/camera-input.md`).
- [x] Keep a vehicle from stepping backwards when a queued redraw lands
      between an order and the next scheduled sample. Check the turn, drive,
      click targets and handover from follow to edge scrolling (#1771).
- [x] Keep held arrow and edge pans in step with a queued redraw after
      input. Check corner limits, display changes, repeated draws and the
      clickable vehicle before and after presentation (#1774).
- [x] Keep the displayed unit positions for clicks and box selection
      while earlier ticks run before a redraw. Recheck sight and ownership
      against the live match (#1609, `docs/camera-input.md`).
- [x] Use the frame confirmed by Metal for clicks and selection while
      newer frames wait for display (#1640, `docs/camera-input.md`).
- [x] Resolve a moving edge using the display time at button down when
      Metal reports it before release. Check vacated ground and camera
      reversals (#1641, `docs/camera-input.md`).
- [x] Keep the vehicle or ground visible at button down when AppKit
      queues a click during a draw (#1645, `docs/camera-input.md`).
- [x] Repair, sell or place at the target visible at button down during
      a pan. Check both directions and reject a sale if the building
      has gone by delivery (#1748, `docs/camera-input.md`).
- [x] Resolve a late building or placement target before release or the
      first tick. Keep matching targets immediate and prevent a later
      redraw from changing the fallback (#1751, `docs/camera-input.md`).
- [x] Keep the press frame through eight newer draws. Check the
      delivery-time fallback after nine in the authored test (#1645).
- [x] Repeat the native queued-click comparison with the upgraded Metal
      renderer at 120 and 100 scheduled draws per second on a 120 Hz
      Mac display (#1645, `docs/camera-input.md`).
- [x] Read a recent drawable's display time on release before its callback.
      Check the leading edge and vacated ground with controlled timestamps
      (#1641, `docs/camera-input.md`).
- [x] Measure the interval between display and callback on a Mac. Recheck
      an uncertain edge before the next input or simulation
      advance. Check the first affected tick against an immediate report
      (#1641, `docs/camera-input.md`).
- [x] Keep disputed clicks across redraws that run no ticks. Check the
      vehicle, vacated ground and first order in a catch-up (#1641).
- [x] Check the ground destination and nearest unit during a pan when
      neither pixel contains a body. Allow an earlier display report to
      arrive after a later one (#1704, #1641, `docs/camera-input.md`).
- [x] Keep a released click through pointer motion while its display time
      is pending. Check a right drag and leaving the framebuffer separately
      (#1708, `docs/camera-input.md`).
- [x] Keep a released click across pressure, visibility and theme changes.
      Check the queued move and the next tick against an on-time report
      (#1746, `docs/camera-input.md`).
- [x] Keep a vehicle or ground click when the oldest retained frame reports
      late, or a repeat of the same frame reports first. Check the fallback
      at the first tick and after nine newer draws (#1712, #1713, #1641,
      `docs/camera-input.md`).
- [x] Compare synthetic clicks with independent Metal display times on a
      live Mac and measure the time to a decision (#1641).
- [ ] Measure physical input latency and resolve cases where the report
      arrives during or after the first tick without blocking input or
      retiming orders (#1641).
- [x] Trace a 140 ms live display gap and replay the 13-step recovery.
      Check the held pan limit separately from vehicle motion and picking
      (#1342, `docs/animation-performance.md`).
- [ ] Explain why Metal held a completed frame during the pan. The earlier
      159 ms and 131 ms CPU samples still lack scheduler data (#1342).
- [x] Clip sidebar fills and images once per draw. Check the visible rows
      and compare pixels, picks and poses during camera pans (#1553).
- [x] Apply the slope of the ground to moving units, camera tracking and
      picking on the twelve common incline shapes (#1308, `docs/formats/tmp.md`).
- [x] Lean voxel vehicles and their shadows on slopes as their locomotor says,
      with the turret, the firing point, blasts and picking (#1911,
      `docs/formats/tmp.md`, `docs/formats/vxl.md`). A comparison with the
      original game is open.
- [x] Resume a paused move or turn from the displayed pose without
      rewinding the body or its clickable pixels (#1392).
- [x] Turn the body and turret clockwise between opposite headings.
      Compare the midpoint with a direct aim and its clickable pixels
      (#1561, [vehicle movement](formats/rules.md#vehicle-movement-885-to-888)).
- [x] Use the selected speed for redraw pacing, capture and estimates (#877).
      Authored checks cover exact 10/15/30/60 Hz pacing, bounded redraw stalls,
      pause and result handling, saved-speed WAV duration and sidebar tooltips
      (`docs/formats/front-menu.md`, `docs/formats/audio.md`, `docs/formats/sidebar.md`).
- [x] Record frame playback rates and exact WAV spans in headless exports
      (#879). Authored saves exercise all four speeds, a loaded still, and
      sparse and repeated frame requests (`docs/formats/audio.md`).
- [x] Start a retail skirmish as Yuri (#686). The tenth country uses the
      retail yard, power, refinery, war factory and barracks, with PCV, SMIN,
      LTNK and INIT. EVA reads the `Yuri` speech key. Authored checks cover
      production of an Initiate, a move order and save reload
      (`docs/formats/front-menu.md`).
- [x] Allow a mobile Slave Miner to satisfy player production's PROC
      prerequisite (#738, #686). Authored checks cover owner changes, loss,
      a real queue order and exact saved-session restoration
      (`docs/formats/rules.md`).
- [x] Allow computer production to satisfy PROC with a live owned mobile
      alternate (#739, #686). Authored queue tests cover the refinery, miner
      ownership, loss and save restoration. Earlier saves retain their
      recorded AI build choices (`docs/formats/rules.md`).
- [x] Deploy a selected Yuri construction vehicle into a Yuri yard (#741, #686,
      #693). Retail `PCV` resolves `DeploysInto=YACNST` on a 4x4 foundation.
      Authored checks cover Yuri with the Allied and Soviet cases, including a
      blocked edge, retry, the first structure queue and exact save bytes. A
      retail EB1 check deploys one owned yard on clear land and reloads it
      (`docs/formats/rules.md`).
- [x] Deploy a selected Yuri Slave Miner into its refinery (#746, #686).
      `yr-rules` parses `ResourceDestination=` so `YAREFN` classifies as
      `Role::Refinery` alongside `Refinery=yes` structures. Retail `SMIN`
      resolves `DeploysInto=YAREFN` on a 2x2 foundation with `BaseNormal=no`
      and plays `SlaveMinerDeploy` (`vsladepa`). Authored and retail EB1 checks
      verify blocked footprints, health transfer, `PROC` retention, build-radius
      exclusion and exact save reload. Slave gathering stays open
      (`docs/formats/rules.md`).
- [x] Pack a deployed Slave Miner refinery back into its vehicle (#686).
      Retail `YAREFN` resolves `UndeploysInto=SMIN`, and the construction
      yards resolve the same key to their vehicles. Authored checks cover a
      blocked center cell, health transfer, one consumption of a repeated
      order and the pack sound. A retail EB1 check keeps `PROC` on the
      mobile miner and reloads the packed match (`docs/formats/rules.md`).
- [x] Keep one walkable entrance clear when placing starting forces
      around a worker refinery (#890). Older saves retain their layout.
- [x] Let a deployed Yuri refinery gather with slaves (#686). Retail
      `YAREFN` releases five `SLAV` on `SlaveReloadRate` ticks, each
      carrying `Storage=4` bails, and replaces a loss after
      `SlaveRegenRate`. They unload at that refinery. Packing or losing
      the structure dismisses them. The mobile `SMIN` does not gather
      until it deploys (`docs/formats/rules.md`).
- [x] Use Yuri's authored pause plates and radar in Yuri matches (#734, #686).
      Fixture checks cover all three plate canvases and all 33 radar frames
      with their independent palettes (`docs/formats/menus.md`,
      `docs/formats/sidebar.md`).
- [x] Continue a saved Yuri skirmish through a match result (#686). A retail
      EB1 Short Game resumes the Initiate's move and the active infantry
      queue. Both runs finish production, receive the same slave ore delivery,
      and reach Lost on the same tick after losing the base and last MCV.
      The decisive snapshots match byte for byte.
- [x] Reject invalid configured data in participant integration tests (#608,
      #96). Country, starting-force, AI, Short Game and version-4 save checks
      share the strict lookup. Incomplete installs fail during setup and
      the standard home fallback remains optional (`docs/formats/skirmish-setup.md`).
- [x] Use Home and End to reach available Skirmish choices (#612, #96, #97).
      Focused closed selectors skip unavailable endpoints. Native key-handler
      checks cover sparse starts and reserved colors and teams at three sizes
      (`docs/formats/front-menu.md`).
- [x] Use Home and End within open Skirmish dropdowns (#614, #96, #97).
      Highlights skip unavailable entries. Acceptance, Escape, wrapped arrows
      and desktop modifier guards retain their existing behavior
      (`docs/formats/front-menu.md`).
- [x] Keep Skirmish dropdowns open after clicking disabled rows (#1177, #96).
      Reserved colors and unavailable starts retain the highlight and setup.
      Authored input checks cover available choices and dismissal over Start
      at three sizes (`docs/formats/front-menu.md`).
- [x] Keep Skirmish dropdowns open through auxiliary mouse clicks (#1659,
      #96, #97). Middle and side buttons preserve the highlight. Left-click
      selection and right-click dismissal still work (`docs/formats/front-menu.md`).
- [x] Continue Options Tab navigation from the clicked slider (#1155, #96).
      Native handlers cover both directions at three framebuffer sizes, and
      the shared compositor shows the focus cue (`docs/formats/front-menu.md`).
- [x] Keep Options checkbox captions inside their rows (#1544, #96).
      Long labels stay in the left column. Oversized bitmap glyphs
      leave the compact focus underline clear (`docs/formats/front-menu.md`).
- [x] Keep the Scroll Rate caption clear of the speed value and slider
      (#1534, #96). Long translations fit beside the value. The caption
      and value use fallback glyphs when the bitmap would touch the bevel
      (`docs/formats/front-menu.md`).
- [x] Keep Options volume captions above their own controls (#1488, #96).
      Authored nominal and compact frames verify that long translations fit the
      existing slider and value well width (`docs/formats/front-menu.md`).
- [x] Keep tall Options volume captions clear of slider borders (#1512, #96).
      Nominal and compact frames preserve the caption baseline, the slider
      bevel and fitting bitmap faces (`docs/formats/front-menu.md`).
- [x] Show Options hints when keyboard focus reaches a control (#1181, #96,
      #97). Tab reveals the Sound Volume hint at three framebuffer sizes.
      Hover help follows the pointer over an enabled control
      (`docs/formats/front-menu.md`).
- [x] Show keyboard focus on Skirmish Game Speed (#1157, #96).
      Native Tab and picker checks verify the visible cue across compact and
      unscaled frames (`docs/formats/front-menu.md`).
- [x] Keep front-menu focus underlines visible at compact sizes (#1163, #96).
      The compositor preserves unscaled cues and checks Tab focus on Single
      Player, Sound Volume and Credits (`docs/formats/front-menu.md`).
- [x] Keep tall shell button captions above the focus underline (#1532, #96).
      Both standard and compact menus retain fitting captions and use the
      fallback when the centered bitmap reaches the cue
      (`docs/formats/front-menu.md`).
- [x] Keep Enter from starting a match on Skirmish sliders (#1165, #96).
      Both Enter keys stay with Credits or Unit Count. A focused Start
      still launches loading (`docs/formats/front-menu.md`).
- [x] Reach Yuri in both closed Skirmish country fields (#735, #96, #97).
      The country list sets the keyboard endpoints. Authored input checks
      cover Home, End, arrow steps and desktop modifier guards at three sizes
      (`docs/formats/front-menu.md`).
- [x] Reach exact Credits slider limits with map-defined increments (#618,
      #96). Track clicks and drags reach either limit even with a partial
      final increment. Native input checks retain interior rounding and
      thumb grabs (`docs/formats/skirmish-setup.md`).
- [x] Draw Skirmish slider thumbs without the stock image (#653, #96).
      The fallback uses the existing grab geometry at both endpoints and
      the midpoint. Valid thumb artwork remains available independently
      (`docs/formats/skirmish-setup.md`).
- [x] Show Short Game state without checkbox artwork (#655, #96).
      Normal mouse toggles update the fallback checkbox. Authored frames
      preserve the image-backed appearance (`docs/formats/skirmish-setup.md`).
- [x] Retain Skirmish slider choices through matching map defaults (#652, #96).
      Authored Battle chooser checks keep explicit credits and unit counts
      and let untouched sliders follow the map (`docs/formats/skirmish-setup.md`).
- [x] Preserve Skirmish slider overrides on unchanged input (#1175, #96).
      A key at the Credits limit and a Unit Count thumb drag with no value
      change retain both choices through the Battle chooser round trip
      (`docs/formats/skirmish-setup.md`).
- [x] Preserve Skirmish slider choices across tighter map limits (#1370, #96).
      The authored chooser clamps Credits and Unit Count for the limited
      match and restores the original choices on a compatible map. Restart
      preserves the exact starting snapshot (`docs/formats/skirmish-setup.md`).
- [x] Keep large credit totals inside the Skirmish value well (#1372, #96).
      The authored profile shows all ten digits at 800x600 and 640x480.
      A bounded fallback keeps oversized bitmap glyphs readable
      (`docs/formats/skirmish-setup.md`).
- [x] Keep untouched Skirmish sliders on map defaults after a match (#1183,
      #96). The next map supplies its own Unit Count while retaining custom
      Credits. Restart reproduces the first session's exact save bytes
      (`docs/formats/skirmish-setup.md`).
- [x] Keep long Skirmish name edits visible (#636, #96, #97). Measured suffix
      fitting keeps the last character in view. Native typing and backspace
      checks cover both player rows (`docs/formats/front-menu.md`).
- [x] Restore Battle teams after leaving Free For All (#1329, #96).
      Both the mode toggle and a map with two usable starts recover the
      chosen teams. Three-player save bytes retain their teamless settings
      (`docs/formats/front-menu.md`).
- [x] Remember the second computer across Skirmish mode changes (#1332, #96).
      Its settings survive a mode toggle and map round trip. Colors and starts
      are rechecked, and loading a save uses that match's roster
      (`docs/formats/front-menu.md`).
- [x] Keep Skirmish headings within their columns (#1334, #96).
      Measured localized labels stay apart at 800x600 and 640x480
      (`docs/formats/front-menu.md`).
- [x] Keep tall Skirmish headings clear of participant fields (#1526, #96).
      Both framebuffer sizes use fallback headings for an oversized bitmap
      and keep the fitting face at the 25-row limit (`docs/formats/front-menu.md`).
- [x] Keep Skirmish settings captions inside their columns (#1486, #96).
      Long translations fit the existing checkbox and slider geometry in
      authored 800x600 and 640x480 frames (`docs/formats/front-menu.md`).
- [x] Keep tall Skirmish settings text inside its rows (#1503, #96).
      Authored 800x600 and 640x480 frames preserve the speed underline,
      checkbox and caption rows (`docs/formats/front-menu.md`).
- [x] Keep tall Skirmish preview captions apart (#1505, #96).
      The mode and map title fit separate rows at nominal and compact sizes,
      with title suffixes preserved (`docs/formats/front-menu.md`).
- [x] Show the full front version label with wide fonts (#1710, #96).
      The version keeps its centre and baseline at both menu sizes
      (`docs/formats/front-menu.md`).
- [x] Keep tall status and version text inside the front footer (#1506, #96).
      The shared compositor checks each label's height limit at nominal and
      compact sizes (`docs/formats/front-menu.md`).
- [x] Translate country names in the Skirmish dropdown (#1336, #96).
      The list uses the closed field's country translation and English
      fallback. The authored compositor checks the selected row and choice
      (`docs/formats/front-menu.md`).
- [x] Keep tall Skirmish dropdown labels inside their rows (#1345, #96).
      Use fallback glyphs in the popup when the installed bitmap exceeds
      the row's text area. Verify nominal and compact compositor frames
      (`docs/formats/front-menu.md`).
- [x] Keep tall Skirmish participant labels inside their fields (#1347, #96).
      Keep closed field borders, selector arrows and focus cues readable at
      nominal and compact sizes (`docs/formats/front-menu.md`).
- [x] Take control of minds in new matches (#964). Yuri Clones, Yuri Prime,
      the Psychic Tower and the Master Mind take over what the rules let
      them, hand it back when the link ends, and show the line, the
      animation and the sounds. The Master Mind pays for too many, and both
      Yuris deploy for their psychic wave. New matches offer the clone and
      the Master Mind. Older saves keep their list, bytes and hashes
      (`docs/formats/rules.md`).
- [ ] Draw the pips of a controller and the strain of an overloaded Master
      Mind, and let an IFV with a Yuri fire its wave around itself (#964).
- [x] Plant charges and stick bombs in new matches (#1849). SEALs and Tanya
      mine buildings, Soviet countries train the Crazy Ivan, and an Engineer
      removes his bombs. Older saves keep their list, bytes and hashes
      (`docs/formats/rules.md`).
- [x] Repair vehicles at Service Depots and the tech outpost, and ships at
      shipyards, for credits, one at a time in new matches (#1885). A dock
      also takes off a Crazy Ivan's bomb (#1881) and a Terror Drone. See
      [service depots](formats/rules.md#service-depots-and-shipyard-repairs-1885-1881).
      A captured depot takes the vehicle on its dock along, and depots and the
      outpost take rally points. Computers using depots and original-game
      comparisons remain open.
- [x] Show a score screen after a match (#1923). New matches count what each
      side builds, loses, destroys, earns and spends, and end on a screen with
      a row for each player, the installed art, words and music. Older matches
      keep the result card. See [match score](formats/rules.md#match-score-1923)
      and [the screen](formats/front-menu.md#screen-after-a-match-1923).
      Original-game comparisons remain open.
- [ ] Let Tanya and the SEAL mine vehicles and ships (#1880), blow up
      bridges through their huts (#1882) and let computers use charges and
      bombs (#1889).
- [ ] Complete broader Skirmish modes, country special abilities and remaining game rules. Original
      starting-force composition, speed and timing calibration remain part
      of #96.
- [ ] Calibrate the chooser start projection without map-specific offsets
      (#164), retaining all exact Skirmish comparisons. Free For All, Team
      Alliance, random generation and the complete Skirmish form remain in #96.
- [x] Calibrate heading foreground after dialog refresh (#153). Focus loss,
      chooser selection and modal return match the original refreshed state;
      re-entry restores initial styling. Twelve complete header comparisons
      retain the separately verified Main/Single Player defaults.
- [x] Preserve guarded public Win32 window/control observations and actual
      child exit status in `tools/wine-oracle`, with synthetic geometry,
      private Edit exclusion, silent-exit and absent-target checks. Publish
      the complete fixture before it becomes visible (#150).
- [x] Make original-game reference startup repeatable (#148). Two
      consecutive GUI-attached launches each verified the gamemd.exe Main
      Menu with matching launcher parent PIDs, and the Skirmish preview
      control re-measured 145x113 at `(644,37)`. Shells without GUI access
      or wineserver socket permission prove nothing about the prefix. Keep
      the successful pixel evidence and the failing startup receipts
      separate.
- [x] Reject Alt/Option-modified menu Enter (#384, #96, #97): Enter and
      keypad Enter cannot activate focused confirmations or other controls.
      Protected overwrite/delete files, pending loads and repeat recovery pass
      through native handlers; ordinary Enter and Option text remain usable
      (`docs/window-input.md`, `docs/formats/menus.md`). Physical/original
      modifier calibration remains open.
- [x] Run the eleven frontend retail-art checks against `OPENYR_GAMEDIR`
      (#441, #96). Original-observation regions, source palettes, marker art,
      catalog previews and setup sliders now execute with the cloud install.
      An absent explicit directory fails; the unconfigured home fallback keeps
      its existing skip behavior. The #164 marker exclusion and timing/physical
      limits remain unchanged (`docs/formats/front-menu.md`).
- [x] Run the warning and recovery compositor checks against configured retail
      data (#476, #96, #174). The 26 stored warning phase fingerprints, two
      wrap comparisons and recovery font/layout checks run with the supplied
      install (`docs/formats/front-menu.md`).
- [x] Fail loading-screen retail checks for invalid configured installs
      (#480, #96). The supplied data must exercise the country artwork,
      selected previews and public-reference glyph masks. The home fallback
      stays optional (`docs/formats/loading-screen.md`).
- [x] Fail front-menu flow checks for invalid configured installs (#484, #96).
      All nine handler checks require a directory when configured. The recovery
      check requires successful retail startup before testing diagnostics
      (`docs/formats/front-menu.md`).
- [x] Run nine menu-flow retail checks against `OPENYR_GAMEDIR` (#446,
      #96, #97), covering actual save/load, overwrite/delete confirmation,
      modal recovery, restart/results and owned-yard framing. Explicit missing
      directories fail; the unconfigured home fallback stays optional. Complete
      Session/file assertions remain intact (`docs/formats/menus.md`).
- [x] Isolate menu-flow test scratch directories under concurrent execution
      (#470, #96). Exclusive creation and bounded retries preserve existing
      fixtures and give cleanup ownership only to the successful creator
      (`docs/formats/menus.md`).
- [x] Clear stale saved-match selection after a successful save (#474, #96).
      The refreshed list starts at the top and Load requires a deliberate
      selection before opening confirmation. F5 checks at three sizes verify
      the exact target and preserve saved bytes (`docs/formats/menus.md`).
- [x] Recheck named-save targets when accepting an overwrite (#596, #96).
      Missing and nonregular targets refresh the Save editor and show an
      error. Authored checks cover exact save bytes, protected quicksaves
      and a successful fresh confirmation (`docs/formats/menus.md`).
- [x] Refresh the Save list after a stale selection (#1159, #96).
      Before confirmation, a stale target refreshes the editor. Authored
      input checks verify renamed paths, unreadable folders and preserved file
      bytes (`docs/formats/menus.md`).
- [x] Refresh the Save catalog after a failed F5 (#584, #96). The write
      diagnostic opens a fresh editor on dismissal. Authored checks cover an
      unreadable folder, exact overwrite targets, protected files and unchanged
      Session bytes (`docs/formats/menus.md`).
- [x] Clear cached saved-match rows after a failed catalog read (#541, #96).
      Front and pause recovery discard old rows, selection and scroll. A
      readable folder repopulates the list and Load requires a fresh selection
      (`docs/formats/menus.md`).
- [x] Refresh saved-match lists on entry (#549, #96). Save, Load and Delete
      show the current directory and clear old selection and scroll. Front
      and pause Load can retry after a catalog error. EB1 handler checks
      preserve exact confirmation paths and match bytes
      (`docs/formats/menus.md`).
- [x] Keep Main and Pause usable during save catalog errors (#578, #96).
      Save, Load and Delete still report an unreadable folder and allow a
      fresh retry. Menu checks preserve existing save bytes
      (`docs/formats/menus.md`).
- [x] Return front catalog errors to Single Player (#580, #96). Load can
      retry directly after folder recovery, with fresh selection and the
      existing in-match Pause route (`docs/formats/menus.md`).
- [x] Run the menu movie retail test against `OPENYR_GAMEDIR` (#448, #96).
      The test decodes all 431 frames, checks the stored frame fingerprints
      and exercises the playback worker. A missing explicit directory fails
      and the optional home fallback remains available (`docs/formats/bink.md`).
- [x] Run five menu compositor checks against `OPENYR_GAMEDIR` (#467, #96).
      Source palette and font-backed checks cover pause, save names,
      confirmations and scrolling diagnostics. Invalid configured installs fail
      and the optional home fallback remains available (`docs/formats/menus.md`).
- [x] Reject wrapped map cells in automatic Skirmish starts (#862, #96).
      Preview, match setup and terrain decorations use checked packed-cell
      decoding. Authored checks reproduce the cleaned map's match and exact
      save bytes while rejecting an incompatible older setup
      (`docs/formats/map.md`, `docs/formats/skirmish-setup.md`).
- [x] Use the preview's effective waypoints for automatic Skirmish starts
      (#865, #96). The authored load check covers repeated keys, sparse
      indices, exact save reload and the diagnostic for a superseded layout
      (`docs/formats/skirmish-setup.md`).
- [x] Skip shared waypoint cells when assigning Skirmish Auto starts
      (#873, #96). Authored checks cover distinct placement, single-start
      maps and exact restore of a pre-fix aliased save
      (`docs/formats/skirmish-setup.md`, `docs/formats/save.md`).
- [x] Keep passable waypoint aliases in Free For All (#781, #96).
      The setup counts distinct passable cells and retains all their authored
      numbers. Native menu checks retain a selected alias through enabling the
      third participant, starting the match and reloading the save
      (`docs/formats/skirmish-setup.md`).
- [x] Stop obsolete Battle chooser preview renders (#722, #96, #97).
      Navigation and reopening cancel obsolete work. Controlled results
      verify that a stale success or error cannot affect Use Map.
- [x] Keep authored map start markers visible with missing art (#772, #96).
      Skirmish and Battle use numbered fallback badges at the same projected
      positions. Partial fonts preserve the available source markers
      (`docs/formats/front-preview.md`).
- [x] Show numbered starts on generated map previews (#774, #96).
      Skirmish and Battle place the existing markers from tile height and raster
      geometry. Authored tests cover missing start tiles, scales 1, 2 and 4,
      and the invalid-thumbnail recovery route (`docs/formats/front-preview.md`).
- [x] Cancel final map preview preparation (#816, #96, #97).
      Generated start lookup and authored color conversion check between
      batches. Authored tests retain sparse starts, repeated tiles and
      exact output pixels (`docs/formats/front-preview.md`).
- [x] Reuse the accepted Skirmish preview during fresh starts (#731, #96).
      The match worker builds the background without reloading the preview.
      Authored loader checks verify restart and saved-load previews and exact
      restored session bytes (`docs/formats/loading-screen.md`).
- [x] Reuse loaded maps for generated Skirmish previews (#821, #96, #97).
      The fallback raster and setup use the same parsed map and asset catalog.
      Authored fixtures verify identical pixels and cancellation
      (`docs/formats/front-preview.md`).
- [x] Keep stale Skirmish thumbnails out of saved-match loads (#765, #96).
      The loading pane stays black until the active worker supplies its
      preview, even when the map names match. Fresh starts still reuse the
      accepted preview (`docs/formats/loading-screen.md`).
- [x] Share the loaded map between battle preview and terrain (#827, #96, #97).
      Restarts and saved loads reuse the parsed map and asset catalog after the
      loading preview. Authored checks preserve preview and battlefield pixels
      and exact save bytes (`docs/formats/loading-screen.md`).
- [x] Share the session map through battle rendering (#829, #96, #97).
      Fresh starts, restarts and saved loads reuse the parsed map and mounted
      catalog. Removing the source file at Terrain preserves preview and
      battlefield pixels, live artwork and save bytes
      (`docs/formats/loading-screen.md`).
- [x] Prepare opening match audio on the menu load worker (#849, #96).
      Fresh starts and saved loads retain parsed map audio overrides, prepare
      the opening tracks before playback, and keep optional audio failures
      silent. Authored checks cover cancellation, map removal, exact PCM and
      identical save bytes (`docs/formats/loading-screen.md`).
- [x] Cancel AUD music decoding during match loading (#917, #96).
      The worker stops between AUD chunks. Authored tracks verify
      exact retry PCM and theme order (`docs/formats/audio.md`).
- [x] Cancel WAV and bank audio decoding during match loading (#919, #96).
      The worker checks RIFF chunks, PCM batches and IMA blocks. Authored
      tracks verify exact retry PCM and lookup order (`docs/formats/audio.md`).
- [x] Cancel sound metadata preparation during match loading (#921, #96).
      Authored checks interrupt INI parsing and typed registration, then
      verify retry event indices, cue defaults and PCM (`docs/formats/audio.md`).
- [x] Cancel sound-bank index parsing during match loading (#925, #96).
      Authored loose and archived indexes stop between entry batches.
      Retries preserve duplicate precedence and exact PCM (`docs/formats/audio.md`).
- [x] Reuse and cancel CSF parsing during match loading (#927, #96, #86).
      Catalog preparation loads one table. Authored retries preserve sidebar
      names, localized themes and EVA PCM (`docs/formats/csf.md`).
- [x] Skip unused computer cameo decoding during match setup (#930, #96, #86).
      Catalog preparation checks Cancel across all candidate batches.
      Authored retries preserve player cameo pixels and the production
      setup fingerprint (`docs/formats/sidebar.md`).
- [x] Bound cached production cameo pixels to the sidebar slot (#965, #96, #86).
      The player catalog keeps up to 60x48 pixels per cameo. Authored
      offset and oversized canvases preserve sidebar pixels and complete
      save bytes (`docs/formats/sidebar.md`).
- [x] Decode cameo crops directly into the sidebar canvas (#1024, #96, #86).
      Raw and compressed frames retain their pixels and validate the full
      source, including offscreen rows (`docs/formats/shp.md`).
- [x] Check Cancel within production cameo decoding (#1052, #96, #86).
      The worker stops between row batches and discards the partial
      catalog. Authored retries preserve pixels and the setup fingerprint
      (`docs/formats/sidebar.md`).
- [x] Stop cancelled terrain renders during menu loads (#718, #96, #97).
      Authored tests stop generated previews and fresh and saved match
      backgrounds during rasterization, then verify complete retries.
- [x] Cancel simulation terrain preparation during menu loads (#756, #96, #97).
      Fresh and saved worker requests stop during tile or overlay batches
      before preparing the battlefield raster. Retries reproduce the same
      match and save bytes (`docs/formats/loading-screen.md`).
- [x] Cancel sprite preparation during menu loads (#758, #96, #97).
      The battlefield renderer and live sprite bank stop between object art
      checks. The Artwork test retries with a complete sprite bank and
      identical match bytes (`docs/formats/loading-screen.md`).
- [x] Reuse the battlefield map during live artwork setup (#823, #96, #97).
      The raster and live sprite bank share the parsed map and asset catalog.
      An authored external map can disappear after rasterization without
      changing the sprites or save bytes (`docs/formats/loading-screen.md`).
- [x] Reuse the asset catalog after saved map lookup (#825, #96, #97).
      Session reconstruction uses the catalog that resolved the save's map.
      Authored checks preserve the reported map, simulation and save bytes
      (`docs/formats/save.md`).
- [x] Cancel saved-match reads during menu loads (#762, #96, #97).
      The worker stops between bounded reads before publishing save metadata.
      The saved file and the retried match retain identical bytes
      (`docs/formats/save.md`).
- [x] Reject oversized saved matches before buffering (#859).
      The opened regular file's size is checked against the envelope limit.
      An authored sparse file fails before the first chunk and a corrected
      save retries with exact bytes (`docs/formats/save.md`).
- [x] Cancel saved simulation decoding during menu loads (#769, #96, #97).
      Cancel stops the decoder between 64 KiB inputs. The saved-match retry
      restores the original snapshot bytes (`docs/formats/save.md`).
- [x] Cancel external map reads during loading (#767, #96, #97).
      Preview, session, battlefield and sprite preparation stop between 64 KiB
      reads. The unchanged authored map renders and loads identically on
      retry (`docs/formats/loading-screen.md`).
- [x] Bound decoded terrain and overlay pack output (#807).
      The chunk reader checks the existing map limits before decoding
      each chunk. Authored boundary packs retain valid output
      (`docs/formats/map.md`).
- [x] Cancel packed map decoding during menu loads (#777, #96, #97).
      Preview, session, battlefield and sprite preparation stop between
      compressed terrain chunks. Authored retries reproduce the same preview
      pixels and match bytes (`docs/formats/map.md`).
- [x] Cancel map text decoding during menu loads (#779, #96, #97).
      The same paths stop after every 64 map INI lines and every 4096 bytes
      of terrain or thumbnail base64. A cancelled parse publishes nothing.
      Authored retries reproduce the same preview pixels and match bytes
      (`docs/formats/map.md`, `docs/formats/loading-screen.md`).
- [x] Decode numbered map pack fragments without copying (#811, #96, #97).
      Map and thumbnail paths check Cancel while collecting fragments.
      Authored retries preserve numeric order, split base64 groups and
      thumbnail pixels (`docs/formats/map.md`).
- [x] Cancel decoded terrain tile processing during menu loads (#813, #96, #97).
      The map parser checks during tile conversion and extent validation.
      An authored retry retains tile order, clear tiles and the checked extent
      (`docs/formats/map.md`).
- [x] Cancel placed map record parsing during menu loads (#805, #96, #97).
      Typed terrain and object sections check between batches. Authored
      retries preserve record order, facing, preview pixels and exact
      save bytes (`docs/formats/map.md`, `docs/formats/loading-screen.md`).
- [x] Cancel rules, art and tileset parsing during menu loads (#783, #96,
      #97). Preview, fresh start, saved load, battlefield render and sprite
      preparation stop after every 64 lines. A cancelled parse publishes
      nothing. Authored retries reproduce the same preview pixels and match
      bytes (`docs/formats/loading-screen.md`, `docs/formats/rules.md`).
- [x] Cancel INI override merges during menu loads (#818, #96, #97).
      Map overrides and pack patches check between batches. The session
      and radar share the merged rules for colors. Authored retries retain
      precedence, preview pixels and exact save bytes (`docs/formats/rules.md`).
- [x] Cancel typed rules conversion during menu loads (#785, #96).
      Session, battlefield and sprite preparation check between registry
      entries. The authored fixture cancels both match load paths, then
      reproduces the preview pixels and saved-match bytes
      (`docs/formats/rules.md`).
- [x] Cancel theater tile index expansion during menu loads (#787, #96).
      Terrain setup and both raster paths check between batches of sets
      and filenames. Authored retries reproduce raster pixels and saved-match
      bytes (`docs/formats/map.md`).
- [x] Cancel loose asset scans during menu loads (#789, #96).
      Preview, saved-map lookup, session, battlefield and sprite paths stop
      during loose directory enumeration. Authored retries reproduce preview
      pixels and saved-match bytes (`docs/formats/vfs.md`).
- [x] Recheck loose game assets before mapping (#860, #96).
      The install and add-on scanners check the opened handle and use
      nonblocking, no-follow opens on Unix. Authored fixtures cover skipped
      entries and exact archive fallback bytes (`docs/formats/vfs.md`).
- [x] Cancel installed add-on scans during menu loads (#802, #96, #97).
      Directory scans and patch parsing stop at bounded checkpoints.
      Authored retries keep pack precedence, preview pixels and save bytes
      (`docs/formats/vfs.md`, `docs/formats/loading-screen.md`).
- [x] Cancel base archive mounts during menu loads (#791, #96).
      Ready archives and batches of mount entries have checkpoints. Authored
      retries preserve base lookup precedence, preview pixels and save bytes
      (`docs/formats/vfs.md`).
- [x] Cancel theater archive mounts during menu loads (#800, #96, #97).
      A partial switch restores the previous mount order. Preview, session,
      battlefield and sprite retries preserve authored output
      (`docs/formats/vfs.md`, `docs/formats/loading-screen.md`).
- [x] Index mounted MIX archives in linear time (#793, #96).
      Authored high-count archives preserve lookups, duplicate precedence
      and mount order. The same input exercises the loader before and after
      the optimization (`docs/formats/vfs.md`).
- [x] Cancel radar terrain preparation during match setup (#898, #96, #86).
      Authored checks interrupt INI parsing, tile index expansion and terrain
      painting. Retries produce identical radar cells and colors. Missing
      optional art still uses an empty minimap (`docs/formats/loading-screen.md`).
- [x] Cancel initial placement planning during match setup (#901, #96).
      Authored battle loads stop during map-object and starting-force
      planning before Terrain progress. A retry produces identical save
      bytes (`docs/formats/loading-screen.md`).
- [x] Cancel cursor art decoding during match setup (#913, #96, #98).
      An authored sheet verifies cancellation between frame batches and
      identical RGBA canvases on retry (`docs/formats/cursors.md`).
- [x] Cancel sidebar art decoding during match setup (#915, #96, #86).
      An authored Yuri radar sheet cancels between frame batches and
      reproduces all 33 RGBA canvases on retry (`docs/formats/sidebar.md`).
- [x] Prepare battlefield boundary masks before accepting a match (#1501, #96).
      Artwork reuses the base catalog and checks Cancel between frames.
      Moving both source files after worker completion preserves the mask
      samples, first frame and match snapshot (`docs/formats/loading-screen.md`).
- [x] Keep system and drawn cursor ownership aligned during battle loading
      (#504, #96, #97, #98). The loading cache owns both visibility and drawing.
      Controlled front and pause checks cover missing art, focus recovery
      and exact match bytes (`docs/formats/loading-screen.md`).
- [x] Discard fractional wheel overscroll at dialog text edges (#535, #96,
      #97). The front and pause skins use their actual wrapped text range,
      so the first full reversed event moves a row at either boundary
      (`docs/window-input.md`, `docs/formats/menus.md`).
- [x] Rebuild the front Options and Keyboard pages from original renderer
      captures (#96). The shell animates switch trays and covers on navigation.
      Music, sound, voice, scrolling and sidebar tooltips use persistent settings.
- [ ] Native menu and match flow (#96): original-style main menu, skirmish
      setup/map preview, saved matches, pause/resume, save/load, restart,
      options and quit. Add Won/Lost screens, loading/error feedback and
      confirmation before discarding a match. Pausing stops sim ticks without
      catch-up on resume; modal input never reaches map commands. Preserve
      explicit CLI/headless launches and prove each menu state on its PR.
- [x] Keep tall fonts inside in-match menu fields (#1680, #96).
      Button captions clear the focus line, and the footer, Save editor and
      Controls summary fit their rows (`docs/formats/menus.md`).
- [x] Show the available game data folder route in Controls (#1682, #96, #97).
      The macOS picker is enabled on macOS. Other platforms show the disabled
      action and explain the launch override (`docs/macos-app.md`).
- [x] Keep full Exit captions with wide front-menu fonts (#1684, #96).
      Confirm and Keep current use the built-in face when it fits their full
      captions. Fitting bitmap captions retain their glyphs
      (`docs/formats/front-menu.md`).
- [x] Keep map titles visible with wide bitmap fonts (#1686, #96).
      The Battle list and Skirmish setup use the built-in face when the
      supplied bitmap leaves no room for the omission marker and suffix
      (`docs/formats/front-menu.md`).
- [x] Keep preview loading messages readable with wide bitmap fonts (#1688, #96).
      The stage, cancellation text and Battle chooser's pending caption keep
      their complete messages inside the shell (`docs/formats/front-menu.md`).
- [x] Keep speed values and choices readable in Skirmish (#1726, #96).
      The selector reserves space for the arrow and the popup uses the
      full label when the supplied bitmap is too wide
      (`docs/formats/skirmish-setup.md`).
- [x] Keep participant dropdown arrows inside their Skirmish fields
      (#1728, #96). Authored checks cover the Country and Color arrows,
      swatches, focus and popup selection at two sizes
      (`docs/formats/skirmish-setup.md`).
- [x] Keep Country and Color popup choices readable in Skirmish (#1756, #96).
      Use the shared label fitting rule and verify the complete rows,
      swatches and selection at two sizes (`docs/formats/skirmish-setup.md`).
- [x] Keep selected country names readable in closed Skirmish fields
      (#1779, #96). The same authored check covers full labels, arrows,
      focus and popup selection (`docs/formats/skirmish-setup.md`).
- [x] Label front preview cancellation for mouse and keyboard (#1690, #96).
      The preview shows Cancel as its button and names Escape and Enter in
      its keyboard hint (`docs/formats/front-menu.md`).
- [x] Keep both front startup diagnostics (#1197, #96, #97).
      Missing and malformed movies keep an existing preference warning visible.
      The authored startup returns to Main Menu and preserves preference bytes
      (`docs/formats/front-menu.md`).
- [x] Keep the front diagnostic scroll position when a movie error arrives
      (#1267, #96, #97). The appended detail remains reachable with End.
      The authored dialog retains its return route and resets the offset for a
      new message (`docs/formats/front-menu.md`).
- [x] Preserve Return input when a movie error joins a diagnostic (#1289, #96, #97).
      The underline and held click stay active, and Return uses the original
      destination (`docs/formats/front-menu.md`).
- [x] Keep saved-match recovery after a movie error (#1199, #96, #97).
      The combined diagnostic returns to the selected row and scroll position.
      An authored restore checks the exact save bytes and stays in the front
      menu (`docs/formats/loading-screen.md`).
- [x] Return nested Delete to Load in the in-match menu (#569, #96, #97).
      Back, Escape and right-click follow the caller. The refreshed Load list
      requires a fresh selection. Retail EB1 checks preserve the paused match,
      queued orders, active save target and protected bytes
      (`docs/formats/menus.md`).
- [x] Freeze native matches at the decisive tick (#553, #96). Won and Lost
      discard remaining redraw catch-up time, and restored terminal saves
      display their result at the saved tick. Retail EB1 checks compare exact
      match bytes. Explicit headless stepping retains its requested tick
      (`docs/formats/menus.md`).
- [x] Return cancelled or failed restarts to their originating Won, Lost
      or Abort dialog (#557, #96). Retail EB1 recovery keeps the exact
      active match and saved file bytes (`docs/formats/loading-screen.md`).
- [x] Resume the match when declining F9 quick-load (#559, #96, #97).
      Escape, No and right-click preserve the active match and queued orders.
      Retail EB1 checks also verify fresh ticking and named Load selection
      (`docs/formats/menus.md`).
- [x] Resume the active match after an accepted F9 load is cancelled or fails
      (#561, #96, #97). Retail EB1 checks cover queued retry, frozen error
      state, exact save bytes and a fresh clock on recovery
      (`docs/formats/loading-screen.md`).
- [x] Reject nonregular saved-match files before reading (#571, #96, #97).
      Unix opens avoid waiting on a replaced FIFO and check the opened handle.
      Explicit loads still follow links to regular saves. An EB1 F9 rejection
      releases the worker for a valid named Load (`docs/formats/menus.md`).
- [x] Validate headless export ticks before opening outputs (#662).
      An authored saved match verifies that earlier ticks preserve existing
      frames and audio, and capture at the saved tick still works
      (`docs/formats/save.md`).
- [x] Return cancelled or failed named loads to the selected Load row
      (#574, #96, #97). Both skins keep selection and scroll through recovery.
      Retail EB1 checks preserve paused match bytes and queued orders until
      a valid retry commits (`docs/formats/loading-screen.md`).
- [x] Bound theater tile-index expansion before loading (#292, #96).
      Checked count/storage budgets and fallible parsing reject oversized or
      malformed metadata without truncating tile numbering. Synthetic parser,
      terrain/radar/map-loader and CLI proof cover recovery
      (`docs/formats/map.md`); retail scans remain unavailable.
- [x] Load all five New Urban battle maps despite the retired rubble
      set's malformed count (#1001). Preserve adjacent tile numbers and
      reject malformed counts outside that entry (`docs/formats/map.md`).
- [x] Bound decoded TMP terrain payloads (#911, #96).
      The reader counts colour, depth and extra layers before copying.
      Authored checks cover exact limits with shared offsets and retain
      malformed-cell diagnostics (`docs/formats/tmp.md`).
- [x] Replace missing/malformed TMP panics in terrain setup with contextual
      loader errors (#293), preserving ordinary sparse-grid behavior. In-memory
      fixtures verify valid metadata, clear-sentinel/cache reuse and complete
      synthetic Sim save-byte/hash equivalence (`docs/formats/tmp.md`). Retail
      scans and physical Mac checks remain unavailable.
- [x] Bound map-coordinate-derived terrain/raster extents before allocation
      (#294). Declared tile rectangles use a native 262,144-cell budget; full
      rasters use checked wide bounds and a 1 GiB pre-downscale budget. Parser,
      programmatic terrain/radar and actual tiny raster tests preserve sparse
      behavior and an independently specified sparse Sim save
      (`docs/formats/map.md`). Large-map compatibility remains unverified;
      retail/physical Mac checks remain open.

- [x] Cancel pending loads on asynchronous menu movie failure (#288, #96).
      Normal modal entry clears input, cancels work and drops queued retries;
      late success/error/progress cannot replace recovery. Actual synthetic
      decoder failures, load channels and fallback frames verify three sizes
      (`docs/formats/bink.md`); retail/physical Mac checks remain open.
- [x] Resume Single Player after a menu movie decode error (#1672, #96).
      Return restores the page and cancels an interrupted Skirmish click.
      A fresh Load request opens the saved-match list (`docs/formats/bink.md`).
- [x] Restore Exit confirmation after a menu movie decode error (#1676, #96).
      Return restores the prompt at three sizes. A stale release or held Enter
      cannot quit. Escape and fresh confirmation work (`docs/formats/bink.md`).
- [x] Return to prepared Skirmish setup after a menu movie decode error
      (#1661, #96). Enter and pointer Return preserve the edited settings and
      preview at three sizes (`docs/formats/bink.md`).
- [x] Return to the selected Battle map after a menu movie decode error
      (#1663, #96). Recovery keeps the row, scroll and preview at three
      sizes. A fresh Use Map action changes the active map (`docs/formats/bink.md`).
- [x] Return to the selected save list after a menu movie decode error
      (#1665, #96). Front Load and Delete retain the selected file and scroll
      position at three sizes (`docs/formats/menus.md`).
- [x] Return to the saved-match list when a movie error interrupts confirmation
      (#1667, #96). The selected file and scroll position persist, the held
      Confirm click is cancelled and a fresh request opens confirmation again
      (`docs/formats/menus.md`).
- [x] Return to the front settings page after a menu movie decode error
      (#1669, #96). Options, Keyboard and Controls keep applied settings while
      cancelling an interrupted drag, click or key capture at three sizes
      (`docs/formats/bink.md`).
- [x] Check menu movie limits before allocation (#854, #96).
      Borrowed compressed input is capped before copying. The native
      frame budget applies before reserving the index. Authored checks
      cover packet lookup and Main Menu recovery (`docs/formats/bink.md`).
- [x] Reach the Battle map chooser after a failed Skirmish preview (#606,
      #96). With a catalog available, Return opens map selection and Use Map
      commits only a ready preview. Cancel without an accepted preview returns
      to Single Player. Authored loader and compositor checks preserve the
      save target (`docs/formats/front-menu.md`).
- [x] Clear the old Battle catalog and menu artwork when the game directory
      cannot be opened (#640, #96). Skirmish preview errors return to Single
      Player. A readable directory restores its current maps and art even
      when the front movie is missing (`docs/formats/front-menu.md`).
- [x] Bound Battle catalog input before parsing (#869, #96). A packet over
      4 MiB reports a diagnostic while current-map Skirmish stays available.
      The authored replacement at the limit restores the chooser
      (`docs/formats/front-backdrop.md`).
- [x] Reuse the front menu asset catalog for audio (#852, #96).
      Startup and Game Data Folder share the mounted assets with menu music.
      Authored checks retain the current Battle catalog and exact intro PCM
      after the source directory moves, including missing-movie recovery
      (`docs/formats/front-menu.md`).
- [x] Prepare intro audio off the front menu window thread (#867, #96).
      One worker handles preparation and keeps only the latest pending load.
      Authored checks verify the replacement's PCM and discard results
      superseded by a folder change or match (`docs/formats/front-menu.md`).
- [x] Render a terrain preview when an optional map thumbnail is invalid
      (#628, #96). Skirmish setup and the Battle chooser keep valid maps
      selectable. Failed terrain previews still show a diagnostic
      (`docs/formats/map.md`).
- [x] Preview external maps when returning to Skirmish (#642, #96). Authored
      checks retain the chosen map, thumbnail, starts and setup defaults.
      A removed file reports its path and leaves a usable recovery route
      (`docs/formats/map.md`).
- [x] Show external map filenames in Skirmish and loading labels (#643, #96).
      Authored compositor and loader checks retain installed Battle titles
      and the full lookup path (`docs/formats/map.md`).
- [x] Reject nonregular external map paths before loading (#650, #96).
      The shared reader preserves regular files and links to them. An authored
      preview check verifies the diagnostic and a successful replacement
      (`docs/formats/map.md`).
- [x] Bound source map reads before parsing (#857, #96).
      A shared 64 MiB budget covers installed and external sources. External
      reads check length before buffering and cap the stream if it grows.
      Authored Skirmish checks reject both sources and accept exact
      replacement preview pixels (`docs/formats/map.md`).
- [x] Bound field parsing for map rectangles (#896, #96).
      `Size` and `LocalSize` read four signed values without allocating a list.
      Authored checks preserve the required size diagnostic and optional
      local size fallback (`docs/formats/map.md`).
- [x] Improve native start-flow loading within #96: prepare the sprite bank
      on the worker, show map/save names and actual loading stages, and queue
      an immediate retry behind cancelled work. Cancel removes queued retries;
      stale updates cannot replace the active page. First Tab on Main Menu
      reaches Single Player. Retail handler captures and controlled worker
      regressions cover these native behaviors; physical desktop checks remain.
- [x] Show when a battle retry is waiting on a cancelled worker (#630,
      #96, #97). Fresh and saved battle retries restore the loading label when
      preparation starts (`docs/formats/loading-screen.md`).
- [x] Keep Cancel active when a queued battle retry starts (#1283, #96, #97).
      The held button and keyboard underline survive the worker handoff.
      Cancel returns to the retry's originating page (`docs/formats/loading-screen.md`).
- [x] Keep a loading Cancel click active through completion (#1321, #96, #97).
      A prepared match waits for mouse-up. Release on Cancel preserves the
      prior match and return page. Release outside or focus loss lets the
      prepared result proceed (`docs/formats/loading-screen.md`).
- [x] Keep a held loading Cancel click through modifier presses (#1354, #96, #97).
      Front and pause loading wait for mouse-up after Alt, Super, Control or
      Shift key events (`docs/formats/loading-screen.md`).
- [x] Keep a held loading Cancel click through unused keys (#1358, #96, #97).
      Space, letters and Home leave the ready result waiting for mouse-up in
      both loading flows (`docs/formats/loading-screen.md`).
- [x] Keep loading Cancel clicks through held navigation (#1380, #96, #97).
      Repeats from held Tab and arrows leave the ready result waiting for
      mouse-up in both loading flows (`docs/formats/loading-screen.md`).
- [x] Keep the specialty title readable without the selected country's
      loading art (#645, #96). The authored compositor checks the same glyph
      pixels on the dark fallback and an image-backed screen
      (`docs/formats/loading-screen.md`).
- [x] Keep the player row readable with default loading art (#647, #96).
      Authored compositor checks cover the name, bar border, stage fill and
      supplied rules colors (`docs/formats/loading-screen.md`).
- [x] Show hover and press feedback on battle loading Cancel (#666, #96,
      #97). Shared compositor checks cover both loading surfaces at
      three sizes, release outside and a fresh cancel click
      (`docs/formats/loading-screen.md`).
- [x] Keep battle loading Cancel focus visible at compact sizes (#1161, #96).
      Both loading surfaces retain the keyboard cue at fractional scale
      and return to their previous page on Enter (`docs/formats/loading-screen.md`).
- [x] Show Enter on the Battle loading Cancel control (#1263, #96, #97).
      Authored frames check the shortcut label, and Enter and keypad Enter
      return to the previous page (`docs/formats/loading-screen.md`).
- [x] Keep tall bitmap fonts clear of loading controls (#1301, #96).
      The battle loading compositor keeps the retail bitmap height and
      uses the fallback face for taller glyphs (`docs/formats/loading-screen.md`).
- [x] Keep the full loading Cancel label visible with wide fonts (#1303, #96).
      The label and underline use the fallback face if the bitmap text is
      too wide. A fitting face keeps the same pixels at full size
      (`docs/formats/loading-screen.md`).
- [x] Keep the battle loading progress border visible at compact sizes (#1307, #96).
      The outline survives compact framebuffer sampling. The 800x600
      compositor frame and stage fill are verified
      (`docs/formats/loading-screen.md`).
- [x] Keep long loading names distinguishable (#1323, #96, #97).
      The caption retains the suffix of long map and checkpoint names.
      Authored full-frame checks cover 800x600 and 640x480
      (`docs/formats/loading-screen.md`).
- [x] Keep long map titles distinguishable during preview loading (#1378, #96, #97).
      The shell uses the measured suffix so maps with the same prefix stay
      distinguishable at 800x600 and 640x480 (`docs/formats/front-menu.md`).
- [x] Keep narrow map thumbnails visible in menus and loading (#1516, #96).
      Authored portrait and landscape strips stay inside the preview panes
      at nominal and compact sizes (`docs/formats/front-preview.md`,
      `docs/formats/loading-screen.md`).
- [x] Keep loading player names distinguishable (#1327, #96, #97).
      Names that exceed the field retain both brackets and the identifying
      suffix at 800x600 and 640x480 (`docs/formats/loading-screen.md`).
- [x] Wrap long words in loading briefings (#1325, #96).
      Localized text continues on the next line inside the existing column.
      The authored compositor checks all three rows of the fixture
      (`docs/formats/loading-screen.md`).
- [x] Use retail American country loading artwork and the selected map preview
      for initial match and saved-match loading (#199). Saved-map preview updates
      follow the active worker and cannot reuse a different map's thumbnail.
      Country-map source pixels, scaled cancel controls, missing-art recovery
      and stage captures are checked on Linux and macOS. Retail EB1 reaches
      the same tick-6000 hash on both platforms. macOS display capture remains
      permission-blocked. Exact original text, bar geometry and timing remain
      uncalibrated within #96.
- [x] Calibrate shared loading text and badge placement against a public original
      capture (#213): five complete glyph masks, 16638 samples and 3569
      foreground pixels match; 716 source-badge pixels match at `(117,323)`.
      The specialty title/full briefing, country tag and single local progress
      row replace guessed text and independent AI bars. Map sampling, backdrop
      details, progress fill and runtime timing remain unverified within #96.
- [x] Preserve exact HSV color components in loading/menu swatches and house
      remaps (#214), avoiding float cancellation across an RGB565 quantum.
      Keep the supported Skirmish countries in retail registry order (#215)
      without changing saved country enums or the simulation schema.
- [x] Account for terrain lift when centering world/radar camera targets (#129).
      Shared ground projection keeps targets at the world viewport center
      across supported scales/zooms and three layouts; click/box selection,
      sim/save invariance and retail before/after framing are checked.
- [x] Run the retail terrain-edge and elevated-camera checks against configured
      game data (#545, #97, #98). EB1 verifies blocked clicks and 36 elevated
      camera cases with matching selection and save bytes. An invalid explicit
      directory fails the checks (`docs/camera-input.md`, `docs/formats/cursors.md`).
- [x] Unit team shortcuts (#146, #97): Ctrl+1-9 assignment, surviving owned
      unit recall, Shift additive selection, double-press camera centering and
      visible feedback. Repeat/modal/focus guards and match replacement keep
      input isolated; grouping preserves match save bytes. Native policies and
      physical-input limits are in `docs/control-groups.md`.
- [x] Use the keyboard event time for team recall, order feedback and
      camera input after a delayed redraw (#1769).
- [x] Preserve [numbered teams](control-groups.md#team-recall-in-the-field-1133-1134-1135)
      through boarding, garrison duty and exit. Keep one number per unit,
      clear stale selection on plain empty recall and show the number on
      selection and hover (#1133, #1134, #1135).
- [x] Run native tactical input checks against configured retail data (#528,
      #97). Team shortcuts, world clicks and order feedback use
      `OPENYR_GAMEDIR` when set. An invalid explicit path fails the tests;
      the standard home install remains optional (`docs/control-groups.md`,
      `docs/order-feedback.md`).
- [x] Bound camera movement and add optional edge scrolling (#155, #97).
      Arrow/edge panning uses redraw time with equal diagonal speed; raster
      bounds account for zoom and sidebar width and center oversized views.
      Front/in-match Controls persist the toggle, defaulting off. Focus,
      modal and gesture guards prevent stale orders; complete match saves
      remain unchanged. Native policies and physical-input limits are in
      `docs/camera-input.md`; original bounds/cursor calibration remains open.
- [x] Native tactical order acknowledgements (#97): shared-resolver move,
      attack-move and attack destination markers; Stop/Harvest key feedback
      with eligible unit counts, unavailable-action messages, fixed UI-pixel
      geometry, target tracking and two-second expiry. Focus/modal/selection
      cleanup and complete save-byte/sim-hash invariance are checked in
      `docs/order-feedback.md`. Original appearance/timing and physical
      desktop input remain open.
- [x] Reject pointer input in physical window margins (#223, #97): failed
      framebuffer mappings, focus loss, resize/DPI changes and enter/leave
      cancel stale gestures. Buttons and wheels require fresh valid motion;
      menu-to-match panning retains a local delta. Linux live before/after
      checks at 1600x1000 and 1920x1200 verify ignored margin wheels and working
      in-frame wheels; retail selection and complete save bytes are checked.
      Physical Mac Retina/input checks remain open (`docs/window-input.md`).
- [x] Keep compact clients usable (#224): bounded logical framebuffers shrink
      with the window down to the requested 640x480 logical minimum. Drawing,
      menu/slider hits, sidebar and world camera use the same dimensions.
      Retail start/loading, selection, pause/resume, save-byte invariance and
      Linux live before/after captures cover 640x480 and 1000x700; map zoom is
      preserved. Physical Retina delivery remains open under #97.
- [x] Block pointer input while the window surface is unusable (#882, #97).
      Zero-sized clients and invalid scales retain the buffer and clear
      gestures. An authored map chooser sequence checks ignored motion,
      clicks and wheels until a successful resize and fresh in-frame motion
      (`docs/window-input.md`).
- [x] Reject invalid configured data in retail window tests (#600, #96, #97).
      Pointer guards and compact start-to-pause use the shared strict lookup.
      An incomplete install fails fixture loading and the standard home
      fallback remains optional (`docs/window-input.md`).
- [x] Remove the white selected-unit outline (#343): selected units draw no
      white corner overlay; health, hover/target previews, drag selection and
      command semantics stay unchanged.
- [x] Revise native unit status toward classic UI (#312, #97): selected units
      share corner-bracket geometry with hover/attack previews; bordered health
      pips replace the flat stripe, clip to the world viewport and remain empty
      at zero health. Three-layout/three-zoom compositor and cursor/cancel checks
      preserve encoded Session bytes. Exact original geometry/colors/visibility,
      retail sprite overlap and physical Mac/Retina checks remain open
      (`docs/order-feedback.md`, #97/#98). The selected white outline was
      subsequently removed in #343 at the user's request.
- [x] Preview selectable and attackable world targets (#97): green/red native
      corner brackets use the existing cursor/click resolver and current entity
      ground anchors. Focus/menu/gesture/command-mode guards, Shift routing,
      compact layouts, unavailable attackers and complete save-byte invariance
      are checked. Original appearance and physical Retina input remain open (`docs/order-feedback.md`).
- [x] Apply Ctrl+Shift attack-move to powered radar orders (#506, #97, #86).
      Field and radar clicks share the intent. Retail tests check queued
      commands, feedback, selection, camera state and exact match bytes
      (`docs/formats/radar.md`).
- [x] Reject unreachable powered-radar orders (#563, #97, #86). Move and
      Attack-move share the battlefield reachability check. Retail Bering Strait
      coverage checks zero orders and a blocked notice when no unit can reach the
      destination, plus exact match-byte equivalence for an accepted order
      (`docs/order-feedback.md`, `docs/formats/radar.md`).
- [x] Preview powered-radar movement and blocked destinations (#565, #97,
      #98, #86). Hover and press share reachability and modifier routing.
      Retail EB1 and Bering Strait checks cover empty selection, unavailable
      radar, gesture ownership and exact match bytes (`docs/formats/radar.md`,
      `docs/formats/cursors.md`).
- [x] Keep held keyboard pan in control during camera-only radar clicks
      (#520, #97, #86). Opposing arrows and fresh input after key release
      allow camera navigation, and selected-unit radar orders remain
      available (`docs/formats/radar.md`, `docs/camera-input.md`).
- [x] Acknowledge powered-radar orders (#97): move/attack-move requests reuse
      native world-order text and snapped destination markers without changing
      commands, selection, zoom or order-time camera position. Navigation and
      cancellation clear the notice. Retail pointer routes, three compact/default
      layouts, three zooms, disabled/modal/focus guards and complete snapshot
      equivalence are checked (`docs/order-feedback.md`). Original calibration
      and physical Mac/Retina input remain open.
- [x] Acknowledge repair/sell requests (#97): the existing service resolver
      drives repair, active-job cancellation, sale and unavailable-target
      notices. World/sidebar mode cancellation clears feedback while retaining
      queued commands and selection. Retail pointer routes at three layouts
      and zooms preserve command/save behavior; equivalent stepped snapshots
      match. Appearance/timing and physical Mac/Retina input remain unverified
      (`docs/order-feedback.md`, `docs/formats/structure-services.md`).
- [x] Acknowledge structure-placement requests (#97): queued requests show
      native text and footprint-center markers; invalid clicks retain READY
      state and placement mode. Cancellation, stale modes and pointer guards
      preserve queued work. Retail cameo/world routes at three layouts and
      zooms retain command/save behavior and equivalent stepped snapshots.
      Original appearance/timing and physical Mac/Retina input remain open
      (`docs/order-feedback.md`, `docs/formats/rules.md`).
- [x] Run the retail repair/sell and placement feedback checks against
      configured game data (#537, #97). The checks use `OPENYR_GAMEDIR`
      when set and fail for a missing explicit directory. The standard
      home install remains optional (`docs/order-feedback.md`).
- [x] Acknowledge sidebar production requests (#97): queued builds, holds,
      resumes, cancellations and occupied-queue clicks show native text through
      the shared two-second notice, and READY pickup announces placement.
      Retail cameo routes preserve queued commands and complete pre-step save
      bytes. Original appearance and timing remain open (`docs/order-feedback.md`).
- [x] Show selected units' current attack targets (#97): deduplicated native
      brackets follow living hostile targets from existing sim state, independent
      of pointer hover or brief notices. Selection/context/removal/restoration,
      three layouts/zooms, position updates and complete snapshot invariance are
      checked. No commands, combat or save fields change. Original appearance
      and physical Mac/Retina input remain open (`docs/order-feedback.md`).
- [x] Preview repair and sell targets (#97): green or red corner brackets
      follow the shared service resolver in repair/sell modes, covering
      full-health, damaged and enemy buildings at three layouts and zooms.
      Pointer-only checks keep complete save bytes unchanged, via
      [docs/order-feedback.md](order-feedback.md). Original appearance and
      physical Mac/Retina input remain open.
- [x] Exercise recovery scrolling inside the pause dialog and check that
      the surrounding margins leave partial wheel steps intact (#1551).
- [x] Keep pause-menu recovery diagnostics readable (#234, #96, #97): measured
      word wrapping preserves paragraphs and long tokens without the prior
      400-character cutoff. Shared input/draw geometry supports keyboard and
      wheel scrolling at compact/default sizes while Back/Escape, frozen ticks
      and complete saved-match bytes remain intact (`docs/formats/menus.md`).
      Original layout calibration and physical Mac/Retina checks remain open.
- [x] Clear command modes when F5 opens a save result (#237, #96, #97):
      success and failure share ordinary menu input cleanup, cancelling modes,
      modifiers, gestures and transient recall feedback. Selection, assigned
      teams, queued orders and full saved-match bytes remain intact; recovery
      and stale releases are checked (`docs/formats/menus.md`).
- [x] Confirm successful saved-match menu loads (#97, #96): the world feedback
      strip shows the restored tick and bounded save name after commit. Failures,
      cancellation, restart and fresh setup do not announce a saved load. Retail
      async handler/compositor checks preserve complete save bytes at three sizes
      (`docs/formats/menus.md`); original text/timing and physical input remain open.
- [x] Keep long Save name edits visible (#243, #96, #97): measured suffix
      fitting retains the caret and final typed characters at compact widths,
      with a hidden-prefix indicator. Unicode boundaries, input limits and full
      output filenames remain intact; retail/fallback pixels and handler save
      bytes are checked (`docs/formats/menus.md`).
- [x] Handle Save/player-name shortcuts without inserting shortcut text
      (#248, #96, #97): Ctrl/Command+A selection, replacement, selected Backspace,
      visible Save selection and modifier/focus cleanup. Actual handlers,
      Unicode/input bounds, retail/fallback editor pixels and complete saved
      match bytes are checked. Clipboard and physical Mac input remain outside
      this native editing slice (`docs/formats/menus.md`).
- [x] Show the ends of long filenames in saved-match lists (#1364, #96).
      Front and pause rows distinguish external saves that share a prefix.
      Callback and compositor checks at three sizes preserve the exact
      selected confirmation path (`docs/formats/menus.md`).
- [x] Keep tall fonts inside saved-match rows (#1366, #96).
      Both skins use a fitting face within the shared click geometry.
      Authored font and scrolled-list checks cover Save, Load and Delete at
      640x480 and 800x600 (`docs/formats/menus.md`).
- [x] Keep the empty saved-match notice inside both list skins (#1698, #96).
      The built-in face shows the full message when an installed bitmap font
      is too wide. Authored compositor checks cover 640x480 and 800x600
      (`docs/formats/menus.md`).
- [x] Keep front Load and Delete headings and keyboard hints readable with
      wide fonts (#1700, #1701, #96). Each label keeps its installed face
      when it fits (`docs/formats/menus.md`).
- [x] Identify target files in Save/Load/Delete confirmations (#253, #96, #97).
      Quoted basenames retain long suffixes, escaped controls and spaces within
      measured, scrollable text regions in both skins. Button defaults and
      navigation, cancellation, complete retail match/save bytes and existing
      backend validation remain intact (`docs/formats/menus.md`). Original dialog
      calibration and physical Mac/Retina input remain open.
- [x] Ignore focus-synchronization key presses (#255, #97, #96): synthesized
      and unfocused presses cannot activate menus or world commands. Suppress
      follow-on repeats until release or a fresh focused press; releases still
      clear held input through modal/focus changes. Asset-independent native
      dispatch tests verify temporary-save preservation, deliberate deletion,
      name/navigation guards and normal shortcuts (`docs/window-input.md`).
      Physical Mac/Retina delivery remains unverified.
- [x] Give parallel save storage tests separate directories and preserve
      existing fixtures when a name is taken (#1032).
- [x] Save filesystem-valid long external filenames (#257, #96, #97): bounded
      exclusive sibling names no longer append to or lossily expand the target.
      Actual-file regressions cover ASCII/Unicode/Linux byte names, occupied
      candidates, symlinks and failed-rename cleanup without changing encoded
      save bytes or simulation. Retail reconstruction and physical Mac checks
      remain outside this storage slice (`docs/formats/save.md`).
- [x] Recognize right drags made of small pointer steps (#259, #97): activate
      from cumulative press displacement and include the threshold-crossing
      motion once, retaining incremental panning, bounds and click jitter.
      Handler regressions cover 27 size/zoom/direction cases, out-and-back
      motion and stale releases. Synthetic shared-compositor frames show the
      camera shift without retail data (`docs/camera-input.md`); physical input
      and original threshold calibration remain open.
- [x] Keep the terrain, vehicle and selection aligned through a right drag
      at fractional zoom, including small steps, clamping and reversals
      (#1550, `docs/camera-input.md`).
- [x] Cancel unfinished mouse gestures on right press (#263, #97): clear
      stale left/radar gestures before match routes and redraw the rubber band.
      An active world right-click/pan rejects conflicting left presses; queued
      commands and existing right-click policies remain intact. Handler checks
      cover layouts, routes and release order; synthetic compositor frames
      verify removal without retail data (`docs/window-input.md`). Original
      button-chord calibration and physical Mac/Retina input remain open.
- [x] Align world cursor/hover feedback with gesture ownership (#298, #98,
      #97): nonzero net held arrows and tracked right presses suppress action
      previews before redraw, including service and placement modes. Native
      synthetic Sessions verify 108 arrow/layout/action combinations, real
      queued commands, ready structures, opposing arrows, key-up recovery and
      unchanged encoded saves. Retail, original and physical Mac checks remain.
- [x] Reject new world gestures during held-key camera panning (#286, #97).
      Shared net direction drives redraw and input ownership; opposing keys,
      key-up recovery, sidebar and menu routes retain their behavior. Native
      handlers/compositor verify 60 arrow/layout/mode cases without retail data
      (`docs/camera-input.md`); physical Mac and original parity remain open.
- [x] Cancel world gestures when key-up resumes a keyboard pan (#526, #97).
      Releasing one of two opposing arrows immediately clears left, right
      and radar camera tracking. Sidebar holds and pending commands survive,
      and fresh world input works after the last key-up (`docs/camera-input.md`).
- [x] Cancel pointer gestures at camera key-down before redraw (#284, #97).
      Native dispatch/compositor regressions cover 48 arrow/gesture/layout
      cases, stale releases and fresh post-key-up boxes. Selection, queued
      intents, command modes and camera timing remain intact
      (`docs/camera-input.md`); retail/physical Mac checks remain open.
- [x] Reverse world wheel zoom with equal, opposite input (#638, #97).
      Line and split pixel deltas compose consistently. The existing zoom
      limits and sidebar wheel ownership still apply (`docs/camera-input.md`).
- [x] Clear complete pointer tracking on repair/sell mode changes (#282, #97),
      including stale pan flags and edge arming. Native handlers and fallback
      composer frames verify 72 mode/gesture/layout combinations, inert old
      releases and visible fresh box drags (`docs/window-input.md`). Selection
      and queued intents remain; retail/physical Mac checks are still open.
- [x] Pick units at their exact drawn subcell anchors (#280, #97), replacing
      cell-center snapping while keeping height projection and viewport/owner
      guards. Synthetic Sim checks cover 216 layout/scale/zoom/height/position
      cases and eight movement ticks with unchanged post-tick snapshot bytes
      and hashes (`docs/window-input.md`). Retail/physical Mac checks remain open.
- [x] Bound box selection to the visible world viewport (#278, #97): share
      clipped picking/painting geometry, exclude sidebar-hidden anchors and
      keep ordinary owner/projection behavior. Native compositor pixels and
      synthetic Sim picks at three sizes/zooms preserve full snapshot bytes
      and hashes (`docs/window-input.md`). Retail/physical Mac checks remain open.
- [x] Make native attack-move key activation exclusive and repeat-safe (#276,
      #97): cancel unfinished pointer and placement/service modes before arming;
      OS repeats cannot re-arm after an order or cancellation. Asset-independent
      handlers/compositor checks preserve selection and queued intents, with
      fresh actions and focus/menu guards intact (`docs/order-feedback.md`).
      Retail simulation and physical Mac checks remain open.
- [x] Replace an armed attack-move action when picking up a ready structure
      (#302, #97, #86). Actual sidebar and world handlers verify 27 layout/zoom/
      outcome cases, placement/cancellation recovery, fresh A activation and
      ordinary production, preserving full encoded saves and prior intents.
      Synthetic compositor proof is asset-independent; original mode parity,
      retail reconstruction and physical Mac/Retina input remain unverified.
- [x] Cancel menu pointer tracking on deliberate keyboard input (#274, #96,
      #97): discard held buttons, Skirmish slider and map-thumb drags before
      normal key routing. Actual temporary-file/handler checks prevent stale
      confirmation deletion and preserve fresh actions, popups and focus guards
      at three sizes (`docs/window-input.md`). Physical Mac and retail checks
      remain open.
- [x] Page through native Load/Delete save lists with Page Up/Page Down and
      Home/End (#270, #96, #97). Keep selection visible, bound endpoint arithmetic
      and preserve exact confirmation paths and file bytes on cancellation.
      Native dispatch/fallback frames cover compact/default shells; retail
      reconstruction and physical Mac input remain open (`docs/formats/menus.md`).
- [x] Start Load and Delete keyboard selection on the currently visible page
      (#679, #96, #97). Wheel and key checks verify the exact confirmation
      path and preserve file bytes (`docs/formats/menus.md`).
- [x] Accumulate high-resolution menu wheel input (#268, #96, #97): retain
      fractional pixel/line motion and multi-row magnitude, bound large events
      and discard partial gestures across page/input/focus changes. Dispatch
      and fallback compositor checks preserve selection and selected Save paths
      (`docs/window-input.md`). Retail and physical Mac checks remain open.
- [x] Reverse menu list scrolling immediately at either endpoint (#492,
      #96, #97). Clamp fractional outward motion in the map chooser and
      saved-match lists. Handler checks preserve selection and exact paths
      (`docs/window-input.md`).
- [x] Keep the map chooser scroll position stable while dragging its thumb
      (#498, #96, #97). Whole and fractional wheel packets leave the held
      drag in control. Fresh wheel motion after release preserves the
      selected preview (`docs/window-input.md`).
- [x] Reveal the first Battle map when the thumb reaches the top of its
      track (#621, #96, #97). Three chooser sizes check both ends of travel,
      interior movement and preview selection (`docs/window-input.md`).
- [x] Keep held Skirmish sliders and the Battle thumb moving through the
      menu margins (#671, #96, #97). Two authored layouts check drag
      limits, release and framebuffer invalidation (`docs/window-input.md`).
- [x] Keep Start and Team labels readable in the compact Skirmish controls
      (#677, #96). Shared compositor checks cover complete default
      labels and explicit choices (`docs/formats/front-menu.md`).
- [x] Preserve the available pause artwork when one scoped palette is missing
      (#683, #96). Authored compositor checks cover the plate, controls,
      sidebar, and plain fallback (`docs/formats/menus.md`).
- [x] Preserve available menu artwork when a shell palette is unavailable
      (#673, #96). Authored Skirmish and Battle frames verify independent
      backdrops, scrollbar and value wells (`docs/formats/front-backdrop.md`).
- [x] Show the Battle chooser scrollbar without stock artwork (#664, #96,
      #97). The fallback arrows and thumb align with existing hit targets.
      Authored compositor and drag checks preserve the selected preview
      (`docs/formats/front-menu.md`).
- [x] Keep Battle chooser headings above their list borders (#1529, #96).
      The fallback fits both headings when the bitmap exceeds 28 rows.
      Fitting fonts and the Select Engagement heading keep their face
      (`docs/formats/front-menu.md`).
- [x] Show the resulting Skirmish mode in the map chooser (#1538, #96).
      The highlight follows Free For All until a ready preview lacks three
      distinct passable starts. The active roster still changes on accept
      (`docs/formats/front-menu.md`).
- [x] Keep Battle chooser labels inside their list rows (#1362, #96).
      Long mode labels fit their column. Oversized fonts use the fallback face
      in both lists, including the last visible map row. Authored compositor
      checks cover 800x600 and 640x480 (`docs/formats/front-menu.md`).
- [x] Keep long Battle map titles distinguishable in the chooser (#1382, #96, #97).
      Rows preserve the title suffix through both the catalog and display
      limits and still select the original map (`docs/formats/front-menu.md`).
- [x] Show the Battle chooser's button underline only while a button owns
      keyboard focus (#625, #96, #97). Native Tab and Enter checks cover
      pending and ready previews (`docs/formats/front-menu.md`).
- [x] Keep Battle list keyboard focus after an abandoned button press (#634,
      #96, #97). Enter still uses the selected ready map after an off-button
      release or a keyboard interruption (`docs/formats/front-menu.md`).
- [x] Stop held Battle navigation when focus changes (#1193, #96, #97).
      Arrows held on the list cannot move button focus after Tab. Returning
      to the list preserves the preview until a fresh navigation press
      (`docs/formats/front-menu.md`).
- [x] Keep the Battle scrollbar drag through held navigation (#1277, #96, #97).
      Grabbing the thumb preserves the selected preview while an arrow key
      is held. A fresh arrow press resumes navigation (`docs/formats/front-menu.md`).
- [x] Keep the Battle scrollbar drag through standalone modifiers (#1655, #96,
      #97). Authored input at three sizes keeps scrolling and preserves the
      selected map and ready preview (`docs/formats/front-menu.md`).
- [x] Keep Battle scrollbar clicks through held navigation (#1285, #96, #97).
      Track and arrow clicks preserve the scrolled list and the ready preview
      through repeats (`docs/formats/front-menu.md`).
- [x] Ignore wheel input over the centered menu margins (#1546, #96, #97).
      Black margins inside the framebuffer leave scroll positions and
      partial rows intact (`docs/window-input.md`).
- [x] Keep partial menu scroll through auxiliary mouse clicks (#1674, #96, #97).
      Two half-row packets advance one row in Battle, Load and recovery
      dialogs even when an auxiliary click arrives between them
      (`docs/window-input.md`).
- [x] Keep wheel scrolling through held list navigation (#1287, #96, #97).
      Battle, Load and Delete preserve the selected item and accepted wheel
      motion through repeats (`docs/window-input.md`).
- [x] Keep the clicked Battle map selected through held navigation (#1281, #96, #97).
      A held repeat preserves the clicked row and its preview, including when
      the mouse selects the same row (`docs/formats/front-menu.md`).
- [x] Show the Battle chooser Enter hint for Cancel focus (#1195, #96, #97).
      The authored footer matches Enter dispatch and the list keeps its ready
      and retry hints (`docs/formats/front-menu.md`).
- [x] Keep the Battle Cancel hint after scrollbar clicks (#1234, #96, #97).
      The footer follows Enter after pointer input clears the underline.
      Authored checks preserve ready and failed previews while scrolling
      (`docs/formats/front-menu.md`).
- [x] Clarify Enter while the Battle map preview loads (#1218, #96, #97).
      The footer says Enter uses the map once the preview is ready
      (`docs/formats/front-menu.md`).
- [x] Keep both Battle preview failure reasons visible (#1247, #96).
      Wrap the diagnostic below the map list. The authored invalid thumbnail
      and unknown theater show both reasons with Use Map disabled
      (`docs/formats/front-menu.md`).
- [x] Keep Battle preview failures readable with tall fonts (#1528, #96).
      The fallback shows both reasons at nominal and compact sizes when
      the bitmap clips them (`docs/formats/front-menu.md`).
- [x] Retry a failed Battle map preview with Enter (#1185, #96, #97).
      The list keeps the active map while retrying. A fresh press accepts the
      ready preview after a held repeat is ignored (`docs/formats/front-menu.md`).
- [x] Keep failed Battle previews idle at list ends (#1201, #96, #97).
      Navigation that stays on the selected row preserves its diagnostic.
      A deliberate retry still opens the repaired map (`docs/formats/front-menu.md`).
- [x] Preserve the selected Save file's actual identity (#265, #96): unchanged
      listed paths survive truncated/lossy labels and overwrite decline. Effective
      edits create a new-name request; stale, unlisted or out-of-folder selected
      targets recover without falling back to a different sibling. Actual-file
      handler fixtures check exact confirmation/Commit intents and protected
      sibling bytes without a Session (`docs/formats/menus.md`). Retail overwrite
      and physical Mac/Retina checks remain unverified; save encoding is unchanged.
- [x] Keep the clicked save selected through held navigation (#1279, #96, #97).
      Load and Delete confirmations keep the mouse-selected path through
      held repeats. A fresh key press navigates the list (`docs/formats/menus.md`).
- [x] Keep list button presses through held navigation (#1299, #96, #97).
      Mouse release accepts the ready Battle map or confirms the selected
      save in Load and Delete. Fresh navigation still interrupts a press
      (`docs/formats/front-menu.md`, `docs/formats/menus.md`).
- [x] Preserve occupied paths when creating named saves (#551). Publish the
      complete snapshot only at a free path. Concurrent writes have one winner,
      dangling symlinks survive, and existing regular files require confirmation
      (`docs/formats/save.md`).
- [x] Preserve occupied files and symlink targets when saving interface preferences
      (#299, #96): bounded exclusive sibling creation, synced replacement and
      owned cleanup retain the existing JSON schema. Actual native handler and
      scratch-file checks cover publication errors, Controls recovery and retry;
      physical Mac input remains unverified (`docs/formats/menus.md`).
- [x] Apply normal modal input cleanup to live preference-write recovery (#303,
      #96, #97). Actual M failures and recovery at three sizes cancel old modes
      and gestures while preserving queued orders, selected units, assigned
      teams and encoded Sessions. Successful mute remains nonmodal; authored
      compositor proof is asset-free (`docs/formats/menus.md`).
- [x] Protect an earlier named save when a fresh front-menu match commits
      (#306, #96). The new match targets quicksave in the current save folder;
      actual F5/F9 dispatch preserves old named bytes and writes exact fresh
      Session bytes. Controlled result channels cover load/restart/preview/
      failure/cancel policies at supported layouts (`docs/formats/menus.md`).
      Retail reconstruction and physical Mac/Retina checks remain open.
- [x] Keep saved matches beyond the first 64 reachable (#308, #96). Retain all
      regular saves found in the existing bounded directory scan; native
      Save/Load/Delete handlers verify a newly written 65th slot, exact paths,
      both skins and three layouts while preserving file and Session bytes.
      The 4,096-entry scan and no-follow filters remain; synthetic proof does
      not establish retail reconstruction (`docs/formats/menus.md`).
- [x] Suppress held-key repeats across modal boundaries (#314, #96, #97):
      track physical presses separately from world keys; menu/popup transitions,
      focus loss, native folder selection and prepared loads require release or
      a fresh press before an old repeat can edit, pan or zoom. Native Save,
      dropdown and 24 resume cases at three layouts preserve existing selection,
      command and Session/save policies. Same-editor repeats remain available;
      retail reconstruction and physical Mac/Retina checks remain unverified
      (`docs/formats/menus.md`).
- [x] Stop held arrows when pointer invalidation closes a Skirmish dropdown (#1374, #96, #97).
      Window input tests cover cursor exit and resize at three layouts. Held
      repeats preserve the selected country until a fresh press
      (`docs/window-input.md`).
- [x] Keep dialog clicks through held navigation (#1376, #96, #97).
      Back in recovery messages and No in saved-match confirmations remain
      pressed through stale repeats in both skins at three layouts
      (`docs/formats/menus.md`).
- [x] Keep held menu buttons through standalone modifier presses
      (#1653, #96, #97). Back and No complete their clicks in the front
      and pause skins and preserve the saved match bytes
      (`docs/formats/menus.md`).
- [x] Keep held dialog dismissals through unassigned keys (#1657, #96, #97).
      Space and letters leave Return and No active in both skins at three
      sizes. Scroll shortcuts still end the held click, and No preserves
      the selected save (`docs/formats/menus.md`).
- [x] Add visible-unit type expansion on T (#316, #97): use the shared drawn
      ground bounds to add living owned matching kinds while retaining owned
      seeds, excluding sidebar-hidden candidates and pruning invalid IDs.
      Native count feedback, mode/gesture cleanup, input guards and unchanged
      camera, queued orders and Session bytes are checked across layouts/zooms.
      The manual establishes T's mapping; detailed type-selection scope and
      repeated-press behavior remain native policies pending original comparison
      (`docs/control-groups.md`). Retail/physical checks remain unverified.
- [x] Add battlefield-wide type selection on a second T press (#97): the
      manual's double-press expands the represented living owned types beyond
      the viewport. The native 400 ms window requires the same types and
      selection as the first press; selection changes, focus loss, menu input
      and match replacement interrupt it. Count feedback, camera, queued
      orders and complete Session bytes stay unchanged at two layouts.
      Original timing and physical Mac/Retina checks remain open
      (`docs/control-groups.md`).
- [x] Align H with the documented base-navigation shortcut (#318, #97):
      center the oldest owned living construction yard using drawn ground
      projection and bounded world dimensions. Keep selection, queued orders,
      zoom and armed command modes; cancel stale pointer tracking. Preserve
      Harvest commands on Ctrl+H and document the intentional binding change.
      Native elevated/bounds/layout, mode, guard and command tests preserve
      Session bytes. Yard choice, fallback/cycling and notice calibration remain
      native policies; retail/physical checks remain open (`docs/camera-input.md`).
- [x] Require consecutive deliberate T input for global expansion (#321,
      #97): fresh other keys, accepted Left/Right presses, routed wheels and
      rejected tracked T chords interrupt the prior window. Guarded repeats,
      rejected input and pointer motion preserve normal double-T behavior.
      Native Session regressions reproduce the old offscreen addition and
      verify viewport-only restart, valid global pairs and unchanged camera,
      orders and save bytes (`docs/control-groups.md`). Original timing and
      physical/retail calibration remain open.
- [x] Add battlefield-wide P selection (#325, #97): select living owned
      units of every type without a seed, including offscreen harvesters, and
      prune ineligible IDs. Native handlers cancel old gestures/modes and
      transient double-press state while retaining teams, camera, READY work,
      queued orders and complete Session bytes. Authored compositor, input
      guards and count/empty feedback checks pass. The manual establishes
      mapping/scope; original, retail and physical calibration remain open
      (`docs/control-groups.md`).
- [x] Reject Command-modified team numbers (#327, #97) before recall,
      assignment or camera/mode mutations. Fresh rejected chords end old
      recall timing; assigned membership, selection, pointer gestures, camera,
      queued orders and Session bytes remain intact. Authored baseline/fixed
      regressions cover all nine slots, modifier combinations, ordinary
      shortcuts and shared composition. Original and physical/retail
      calibration remain open (`docs/control-groups.md`).
- [x] Use configured frame dimensions for team centering (#328, #97):
      share `camera_size()` so no-surface handlers honor compact frames while
      retaining the live-texture lookup and default-size result. Authored
      projected-midpoint checks cover all nine slots, three sizes/zooms and
      single/mixed teams; resize/compositor proof preserves selection, teams,
      zoom, orders and Session bytes. Existing redraw bounds and original/
      physical calibration remain unchanged (`docs/control-groups.md`).
- [x] Isolate Command-modified keys from world actions (#331, #97): menu
      editing routes first; rejected keys cannot submit orders, replace modes,
      write save/preferences or change camera input. Suppression prevents old
      repeats after modifier release and ends stale type/team timing on fresh
      chords. Authored dispatch/compositor and actual protected-file checks
      preserve orders, gestures, selection and Session bytes; documented plain/
      Ctrl shortcuts remain. Physical/original calibration is still open
      (`docs/window-input.md`, `docs/order-feedback.md`).
- [x] Add N creation-order unit navigation (#333, #97): cycle living
      owned units by stable ID, including offscreen harvesters, with wrap and
      bounded ground-projected camera centering. Native ordinal/empty feedback,
      input guards and gesture/mode cleanup preserve assigned teams, READY work,
      zoom, pending orders and Session bytes. Authored layout/zoom sequences
      cover filters, seeds, singleton/empty worlds and stale releases; original
      and physical/retail calibration remain open (`docs/control-groups.md`).
- [x] Show health in resolved hover previews (#335, #97/#98): reuse the
      existing pip raster for healthy selection/attack/service targets without
      a separate hit test or selection change. Shared compositor tests cover
      45 layout/zoom/target cases, thirteen ownership guards and unchanged
      camera, orders and Session bytes. Building visibility follows #1029.
      Mobile visibility and physical input calibration remain open
      (`docs/order-feedback.md`).
- [x] Keep a followed unit and its clickable pixels steady during straight
      travel in odd-sized windows at fractional zoom (#1388).
- [x] Follow a selected owned unit with F (#337, #97) by tracking the
      displayed subcell ground position on each redraw,
      preserving zoom and existing raster bounds. Manual gestures/camera input,
      context changes, invalid targets and READY pickup stop follow; ordinary
      sidebar production remains usable. Authored moving/layout/zoom, guards,
      cancellation, READY/team and Session-byte checks pass. Original/retail and
      physical calibration remain open (`docs/camera-input.md`).
- [x] Frame installed matches on the owned base (#379, #97): direct window
      startup and completed fresh/restart/saved menu loads share terrain-aware,
      bounded construction-yard framing, with owned-building/unit and empty-map
      fallbacks. Zoom and exact Session/save bytes remain unchanged; original
      framing and physical input calibration remain open (`docs/camera-input.md`).
- [x] Isolate Alt/Option-modified world keys (#381, #97): retain native Alt
      state, preserve menu text routing and reject unsupported tactical, storage,
      camera and selection chords through the existing desktop-key guard.
      Repeat/focus recovery and protected-file/Session checks preserve ordinary
      bindings (`docs/window-input.md`). Physical Mac/Option and original
      modifier calibration remain open.
- [x] Run retail camera and edge cursor checks against `OPENYR_GAMEDIR`
      (#458, #97). Retail pan, zoom, bounds, gesture guards and scroll feedback
      are checked alongside exact match save bytes (`docs/camera-input.md`).
- [x] Run retail hover and current-target checks against `OPENYR_GAMEDIR`
      (#464, #97). Selection, attack and service previews agree with native
      clicks, and current target feedback follows the match state across
      selection and lifecycle changes (`docs/order-feedback.md`).
- [x] Avoid match redraw overflow below the sidebar width (#500, #97, #86).
      The powered radar still renders where it fits. Its camera outline
      appears only with a nonempty world viewport. Retail EB1 resize
      checks preserve exact saved-match bytes (`docs/formats/radar.md`).
- [x] Prevent collapsed selection boxes from issuing click orders (#518,
      #97). A left drag remains a box gesture through release. Collapsing it
      preserves selection and queued orders, while re-expanding it restores
      box selection (`docs/window-input.md`).
- [ ] Complete world interaction and desktop UX (#97): consistent selection,
      supported control groups/hotkeys, hover/target/order feedback, bounded
      camera movement and configurable edge scrolling. Clear held input on
      focus/menu changes; verify resizing, Retina hit coordinates, tooltip
      clipping and visible save/load feedback. Sidebar queues and command-bar
      controls remain in #86; repair/sell remains in #94.
- [x] Keep long save names distinguishable after loading (#1678, #97).
      The feedback strip preserves the restored tick and the name's suffix.
      Authored replays at three sizes compare the notice pixels and exact
      restored match bytes (`docs/formats/menus.md`).
- [x] Keep Command/Super+Enter outside menu confirmations (#403), alongside
      Alt/Option+Enter. Protected overwrite/delete/load targets, menu focus and
      repeat suppression survive desktop chords; plain Enter, Command+A name
      replacement and Option text retain their routes. Authored native-handler
      and shared-compositor checks preserve complete Session bytes and queued
      orders (`docs/window-input.md`). Physical Mac delivery remains open.
- [x] Preserve held desktop modifier guards through menu transitions
      (#490, #97). Abort and Resume retain Alt/Command state until release
      or focus loss. Modified keys and stale repeats stay guarded, while
      fresh plain keys recover (`docs/window-input.md`).
- [x] Keep desktop-modified Space outside Skirmish activation (#443):
      Alt/Option and Command/Super cannot open/accept dropdowns or toggle Short
      Game. Stale repeats stay suppressed; fresh plain Space, Option-produced
      name text and Command+A replacement retain their routes. Native handlers
      and shared-compositor captures preserve full Session bytes, queued orders
      and selection at three sizes (`docs/window-input.md`). Physical Mac/Retina
      delivery and original-game calibration remain open.
- [x] Keep desktop-modified arrows, Home and End outside Skirmish value
      adjustments (#450). Credits, starting units, choice fields and open
      dropdown highlights survive Alt/Option and Command/Super chords and
      stale repeats. Plain-key recovery, name editing, full Session bytes and
      pending orders are checked at three sizes (`docs/window-input.md`).
      Physical Mac delivery and original-game modifier calibration remain open.
- [x] Stop held camera keys when Alt/Option or Command/Super arrives later
      (#393). Clear active keyboard ownership immediately, retain suppression
      after modifier release, and require key-up or fresh input. Ordinary
      Control/Shift panning, menu editing and complete saved match bytes stay
      intact (`docs/window-input.md`, `docs/camera-input.md`).
- [x] Start a reversal on the current display step when Command or Option
      hands a keyboard pan to edge scrolling. Keep same-direction travel
      and compare the first two frames and pick IDs with an arrow release
      (#1610, `docs/camera-input.md`).

- [x] Animate accepted menu clicks and route their supplied sound event (#344,
      #96): bounded SDBTNANM press/persistent-control phases and MenuClick audio
      preserve immediate navigation and disabled/cancelled/repeated/muted guards.
      Authored frames and mixed PCM verify routing without a physical device;
      original transition order/cadence and retail playback remain uncalibrated
      (`docs/formats/front-menu.md`).
- [x] Show front-menu hover feedback during drawer transitions (#1540, #96).
      The enabled button shows its hover frame and caption while nearby
      outgoing and disabled rows continue animating (`docs/formats/front-menu.md`).
- [x] Keep moving drawer pixels out of active button margins (#1542, #96).
      Hovered, pressed and keyboard-focused buttons match their steady
      appearance at nominal and compact sizes (`docs/formats/front-menu.md`).
- [x] Restore idle art when dragging off a front-menu button (#1169, #96).
      Re-entering its hit box restores pressed art and permits the usual
      release action and sound (`docs/formats/front-menu.md`).
- [x] Restore idle art when dragging off a pause-menu button (#1171, #96).
      Authored frames distinguish idle, hover and held art at three sizes.
      Native release outside cancels and release after re-entry activates the
      control (`docs/formats/menus.md`).
- [x] Suppress held Options slider keys after modifier release (#1173, #96,
      #97). Rejected keys preserve volume, preference bytes and the rendered
      Options page. Fresh plain keys still adjust and save
      (`docs/formats/front-menu.md`).
- [x] Stop held menu adjustments when a modifier arrives (#1187, #96, #97).
      Options Sound and Skirmish Credits stay at their current values through
      a modifier tap and stale repeat. A fresh press adjusts them
      (`docs/formats/front-menu.md`, `docs/window-input.md`).
- [x] Stop held Options adjustments when focus changes (#1189, #96, #97).
      A held adjustment cannot change the next slider after Tab or a mouse
      press. Fresh presses still adjust and save (`docs/formats/front-menu.md`).
- [x] Keep the Options slider drag after a held arrow repeat (#1273, #96, #97).
      A mouse grab of the same slider keeps the value through a stale repeat.
      Dragging and fresh arrow presses still save (`docs/formats/front-menu.md`).
- [x] Keep Options slider drags through rejected modifier chords (#1295, #96, #97).
      Alt/Option, Command/Super and Control adjustments leave the held thumb
      active. Further mouse motion still saves (`docs/formats/front-menu.md`).
- [x] Keep Skirmish slider drags through Control adjustments (#1350, #96, #97).
      Both sliders retain the held thumb through Control chords and stale
      repeats. Pointer motion and fresh plain adjustments still work
      (`docs/formats/skirmish-setup.md`).
- [x] Preserve held slider drags on physical modifier presses (#1352, #96, #97).
      Options and Skirmish keep the thumb active through standalone Alt,
      Super, Control and Shift events (`docs/window-input.md`).
- [x] Stop held Skirmish adjustments when focus changes (#1191, #96, #97).
      Tab and mouse focus changes preserve the Unit Count default during a
      stale Credits repeat. A fresh press records a deliberate override
      (`docs/formats/skirmish-setup.md`).
- [x] Keep Skirmish slider drags through held arrow repeats (#1275, #96, #97).
      Grabbing either slider stops the prior repeat. Dragging and a fresh
      adjustment still set starting resources (`docs/formats/skirmish-setup.md`).
- [x] Stop reserved hotkey repeats from moving Keyboard focus (#1269, #96, #97).
      A held arrow leaves the Reserved diagnostic and preferences intact.
      A fresh arrow navigates, and normal assignment still saves the binding
      (`docs/formats/front-menu.md`).
- [x] Keep Keyboard focus after a hotkey assignment (#1271, #96, #97).
      Saving returns focus to the new-hotkey field. A fresh Enter can reopen
      capture while the saved binding stays active (`docs/formats/front-menu.md`).
- [x] Keep hotkey capture when the pointer leaves the window (#1311, #96, #97).
      Pointer invalidation and resize preserve the prompt while the window
      stays focused. Assign saves the proposed key. Focus loss and Escape
      cancel capture (`docs/formats/front-menu.md`, `docs/window-input.md`).
- [x] Dismiss hotkey capture before leaving Keyboard on right-click (#1518,
      #96, #97). Both cancellation routes retain the editor and saved binding
      at nominal and compact sizes (`docs/formats/front-menu.md`).
- [x] Retry mouse-initiated hotkey capture without resetting the saved binding
      (#1520, #96, #97). Enter reopens the clicked field after Escape or
      right-click at nominal and compact sizes (`docs/formats/front-menu.md`).
- [x] Keep Keyboard hotkey capture through modifier presses (#1356, #96, #97).
      A standalone modifier keeps the prompt active. A rejected key's repeats
      preserve Assign focus after a plain proposal (`docs/formats/front-menu.md`).
- [x] Keep focus on Reset All after a keyboard reset (#1313, #96, #97).
      The default binding saves, the pending key clears and the focus cue
      stays on Reset All (`docs/formats/front-menu.md`).
- [x] Keep the new-hotkey prompt above its focus underline (#1536, #96).
      The idle hint, capture prompt and proposed key fit at nominal and
      compact sizes (`docs/formats/front-menu.md`).
- [x] Keep tall Keyboard action captions clear of focus cues (#1514, #96).
      Authored nominal and compact frames keep Assign and Reset All above
      the underline and retain fitting fonts (`docs/formats/front-menu.md`).
- [x] Fit translated Keyboard action labels inside their buttons (#1524, #96).
      At nominal and compact sizes, both font paths keep long captions
      inside the bevel (`docs/formats/front-menu.md`).
- [x] Keep keyboard focus visible at Controls zoom limits (#1315, #96, #97).
      Both Controls pages focus the opposite zoom button at the limit.
      Held Enter preserves the saved endpoint and a fresh press reverses
      direction (`docs/camera-input.md`).
- [x] Preserve a Controls click while Enter repeats (#1317, #96, #97).
      A held Enter or keypad Enter leaves the Back press active. Mouse-up
      returns to Options or Pause and preserves the saved zoom
      (`docs/formats/menus.md`).
- [x] Keep menu names selected after releasing Ctrl or Command (#1319, #96, #97).
      A select-all repeat keeps the Save name, its listed path and both
      Skirmish player names intact. A fresh plain A press still replaces
      selected text (`docs/formats/menus.md`).
- [x] Keep Enter on Options sliders silent (#1179, #96).
      Enter and keypad Enter preserve the focused value. An authored cue log
      verifies silence on sliders and click playback for ordinary buttons
      (`docs/formats/front-menu.md`).
- [x] Keep menu slider drags through activation keys (#1297, #96, #97).
      Enter and keypad Enter leave a held Options or Skirmish thumb active.
      Space also leaves Skirmish thumbs active. Mouse motion still adjusts the
      focused value, and Options still save (`docs/formats/front-menu.md`,
      `docs/formats/skirmish-setup.md`).
- [x] Keep Options slider drags active through Space (#1522, #96, #97).
      Authored checks at nominal and compact sizes verify continued drag,
      persisted volume and ordinary release (`docs/formats/front-menu.md`).

## M6: Fidelity pass

- [ ] `parity-digest`: state-hash comparison vs Wine oracle runs
- [ ] Issue one original AI attack, then superweapons and chronosphere-style
      teleports (#688, #687).
- [x] Announce public devices, reveal their foundations and show their
      countdowns to every participant (#687). Only implemented powers
      have clickable icons. The missile, storm, time shift, mutation,
      domination, plane, drops and computer orders remain open.
- [x] Protect vehicles and buildings with the Iron Curtain, kill exposed
      infantry and show and hear activation and deflection (#687).
- [x] Share device clocks and Defences slots, and fire Psychic Reveal from
      the Psychic Sensor even with Superweapons off (#687). Original
      recharge and fog boundaries still need comparison.
- [x] Charge and fire the Force Shield in the simulation (#687). A battle
      lab charges one shield. Firing covers the owner's buildings in
      radius, and the owner loses power for the blackout. Older saves keep
      unshielded buildings. The sidebar, art and computer player use are
      still open.
- [x] Fire the Force Shield from the sidebar (#687). While a lab stands
      the button is the first entry of the Defences list, shows the
      production clock while charging and `Ready` when charged, flashes
      the Defences tab when ready, and a targeting click fires it. The
      Superweapons choice in Skirmish setup can leave it out of a new
      match and survives saves and restarts.
- [x] Show and hear the Force Shield (#687). Targeting shows the Force
      Shield cursor over owned buildings and the refused cursor elsewhere
      on the map (`MOUSE.SHA` frames 450..470). Firing plays the configured
      invoke animation once above the target building in world painter order
      and tints covered buildings with the `[ColorAdd]` entry while the
      simulation covers them, including after save/load, capture and packing
      into a unit. The player hears the start sound, fade sound at 75 frames
      left and both side-specific EVA lines, while sight applies. Another
      owner's shield is silent, which is an assumption. Computer player use
      and a comparison with the original look and sound remain open
      (`docs/formats/rules.md`, `docs/formats/cursors.md`,
      `docs/formats/effects.md`, `docs/formats/audio.md`).
- [x] Read retail task forces, scripts, teams and triggers from `AIMD.INI`
      (#797, #688). Allied Bombard - E1 keeps its two prism tanks, six
      verbatim script steps and the trigger row that names the team.
      A member count is stored on one slot. An index or count that does
      not fit in an integer is rejected. The reader stores action numbers
      unnamed (`docs/formats/ai.md`).
- [x] Issue the Allied Bombard script in the sim (#688). Two matching
      units form one team, regroup beside the friendly yard, gather short
      of the enemy base, attack base defenses before other structures, and
      record success. That slice left the session unarmed
      (`docs/formats/ai.md`).
- [x] Read retail `AISafeDistance` for that gather ring (#688).
      `[General]` stores the integer when it parses. Action 53 seats on
      that ring when the value is from 1 to 64 cells. A missing key, a
      non-integer and a value outside that range do not become a search
      size. Retail rules use 20, and a map `[General]` override wins.
      That slice left the session unarmed (`docs/formats/ai.md`).
- [x] Adjust the Allied Bombard trigger weight when the team dissolves
      (#688). Retail success delta is 20, failure delta is -50, and the
      track-record coefficient is 1. The trigger starts at 50, between
      10 and 50. Action 49,0 marks that life a success. Dissolving adds
      the historical term and the matching delta, then clamps
      (`docs/formats/ai.md`).
- [x] Arm Allied Bombard on the live skirmish opponent (#688). The
      session installs the retail task force, script, gather distance
      and weight after the setup fingerprint. Earlier saves still match.
      New matches store the team. `BaseNormal=no` buildings that are not
      walls are the action 7 quarries, capped at 32. Prism tanks join
      the team when they exist and stay out of the generic wave
      (`docs/formats/ai.md`).
- [x] Queue Allied Bombard prism tanks from the live war factory
      (#688). While the team is short, that factory queues `SREF`
      instead of the first generic vehicle. The country's radar and
      the battle lab are offered after the setup fingerprint so the
      retail prerequisites can be met. Two fielded tanks release the
      factory. Earlier saves still match (`docs/formats/ai.md`).
- [x] Have a computer build base defences in new matches (#1813). It follows
      its side's list, count and values from the rules and leans towards
      what answers the enemy's units. The economy, the army and the power
      come first. Older saves stay as they were. When it builds, where and
      how it pays are OpenYR choices that have not been compared with the
      original (`docs/formats/ai.md`).
- [x] Keep earned credits within the save limit (#1832). Deliveries and
      computer substitute income cap each owner's balance at 2,147,483,647.
      Authored tests verify the full delivery, reload and continuation
      (`docs/formats/save.md`).
- [x] Save the computer's chosen ore deposit during an active trip (#1840).
      Authored checks save through travel, loading and unloading. Exhaustion
      and refinery loss clear the choice when the miner goes idle
      (`docs/formats/save.md`).
- [x] Send a computer's idle miners to harvest in new matches (#1826).
      The look runs every 150 ticks and goes through the player's harvest
      order. Older saves keep their bytes and hashes and send none.
      Yuri's miner vehicle cannot gather as a vehicle, so it is left
      standing and its refinery earns through slaves. The interval has
      not been compared with the original (`docs/formats/ai.md`).
- [x] Send every harvester to ore it can reach in new matches (#1830).
      The pick keeps the old distance order and skips only ore that
      cannot be reached, for player and computer harvesters and for
      slaves. A harvester whose way closes turns to other ore. With none
      in reach it takes any load home, waits 150 ticks and looks again.
      Older saves keep their bytes and hashes. How the original game
      chooses in this case has not been measured, so the rule is an
      OpenYR choice (`docs/formats/rules.md`).
- [ ] Give a Yuri computer the Psychic Tower, which works for a player since
      #964, and the Tank Bunker once it works. It builds Gattling Cannons
      for now (#1813).
- [ ] Let a computer build walls in place of a gun and send units home to
      answer an attack (#1813).
- [x] Let a computer give up on a finished ordinary structure that finds no
      room in new matches (#1821). After a bounded wait it refunds the cost,
      rests that kind with growing backoff while building what fits, and
      checks for room before paying again. Older saves keep their bytes and
      hashes. Timings are OpenYR choices not compared with the original
      (`docs/formats/ai.md`, `docs/formats/save.md`).
- [x] Compare an authored command stream across independent simulation runs
      and detect the first changed tick when two orders are reversed (#689).
- [ ] Capture a controlled retail match recording, verify its format and
      re-simulate the observed commands (#689). A
      [base Red Alert 2 guide](https://cncnz.com/features/technical-support-help-guides/recording-red-alert-2-games/)
      describes `SESSION.IPB`. The local RA2/YR install contained no loose
      `.ipb` or `.rmx` files, and `mix-dump vfs` found no `SESSION.IPB` in the
      mounted assets. The expansion's recording format remains unverified.

## M7: Modding surface (pulled forward, right after the baseline)

- [x] Load original sprite, voxel, animation and palette files from
      `addons/<pack>/assets/` in deterministic pack order (#22).
- [x] Apply add-on rule and art INI patches in the same pack order. A unit
      registered by a pack resolves original art in static and live rendering
      (`docs/formats/vfs.md`, #22).
- [x] Prove an original add-on vehicle spawns and fights in the sandbox (#22).
      Patchcrawler queues from the War Factory and fires a pack-defined
      weapon. Removing the pack restores the vanilla roster and setup.
      The example source generates the artwork and rules
      (`docs/formats/vfs.md`).
- [x] Rebind Attack Move and restore its default in Keyboard Options (#696).
- [ ] QoL patch layer (widescreen UI, hotkeys, queue controls, resolution)
- [ ] Docs for adding units

## M8: RA3-style units

- [x] Generate the original Tideline add-on (#23). The American War Factory
      builds a fast Silt Skimmer and a long-range Levee Carrier beside the
      stock Grizzly. All three fight in the same retail-backed sandbox
      engagement, and removing the pack restores the stock setup
      (`docs/formats/vfs.md`).
- [ ] Reference-image-based new sprites/voxels and sounds (original creations,
      inspired-by only, see `docs/legal.md`)
- [ ] Broader balance and skirmish validation beyond the first mixed battle.

## R: Roguelite mode (after the baseline)

- [ ] Run structure: chained short battles, escalating scripted forces,
      survivors/credits carry over, seeded determinism
- [ ] Between-battle upgrade choices (1 of 3) and persistent local unlocks

## Deferred / non-goals

- Network multiplayer (until M6+; needs lockstep or rollback decision)
- Perfect parity with 1.001 bugs (parity mode vs fix mode toggle, OpenRCT2-style
  "(original bug)" annotations)
- Windows/Linux ports (free once wgpu + cpal are in; not the focus)
